use serde_json::{Value,json};
use crate::state::SharedState;
use crate::models_hub::loopback_http_request;

#[derive(Clone, Copy, PartialEq,Debug)]
pub enum Engine{Llama, Ollama, Mlx, Vllm}
impl Engine {
    pub fn id(self)->&'static str{match self{Self::Llama=>"llama.cpp",Self::Ollama=>"ollama",Self::Mlx=>"mlx",Self::Vllm=>"vllm"}}
    pub fn model_list(self,port:u16)->Vec<String>{
        let Ok((200,body))=loopback_http_request(port,"GET","/v1/models",None,1500) else{return vec![]};
        let Ok(data)=serde_json::from_str::<Value>(&body) else{return vec![]};
        data["data"].as_array().into_iter().flatten().filter_map(|m|m["id"].as_str().map(String::from)).collect()
    }
    fn capability(self)->Value{
        let (formats,quant,cache,spec,parallel,vision,audio,tools)=match self{
            Self::Llama=>("GGUF","GGML / K / IQ","prefix + KV","probe --help","slots","requires projector","model-dependent","template-dependent"),
            Self::Ollama=>("Ollama / GGUF","model tags","runner-dependent","probe runner","runner limit","model-dependent","probe runner","model-dependent"),
            Self::Mlx=>("MLX safetensors","groupwise","prompt cache","draft model","check KV format","separate MLX-VLM","external","template-dependent"),
            Self::Vllm=>("HF safetensors","AWQ / GPTQ / FP8","prefix","model-dependent","continuous batching","model-dependent","model-dependent","parser required")
        };
        json!({"engine":self.id(),"formats":formats,"quantization":quant,"streaming":true,"tools":tools,"vision":vision,
            "audio":audio,"context":"probe loaded model","cache":cache,"speculation":spec,"parallel":parallel,
            "managed":matches!(self,Self::Llama|Self::Ollama)})
    }
}
pub fn catalog()->Value{Value::Array([Engine::Llama,Engine::Ollama,Engine::Mlx,Engine::Vllm].map(|e|e.capability()).to_vec())}
pub fn active(s:&SharedState)->Engine{
    if s.config.read().unwrap().execution_mode=="mac_local"{Engine::Ollama}else{Engine::Llama}
}
pub fn probe(s:&SharedState,engine:&str)->Value{
    let (e,port)=match engine{"mlx"=>(Engine::Mlx,8080),"vllm"=>(Engine::Vllm,8000),"ollama"=>(Engine::Ollama,11434),
        _=>return json!({"active":active(s).id(),"capabilities":catalog()})};
    json!({"engine":e.id(),"loopback_port":port,"advertised_models":e.model_list(port),"capabilities":e.capability()})
}
#[test]
fn managed_engines(){
    let all=catalog();
    assert_eq!(all.as_array().unwrap().iter().filter(|v|v["managed"]==true).count(),2);
    assert_eq!(all[0]["formats"],"GGUF")
}

#[derive(Debug,Clone)]
pub struct Route {pub model:String,pub local:bool}
pub fn recommend(s:&SharedState,task:&str,min_context:u64,local_only:bool)->Option<Route>{
    let cfg=s.config.read().unwrap().clone();
    let local=cfg.execution_mode=="mac_local";
    let ready=s.current_state()==crate::state::ServerState::Running;
    let loaded=if let Ok((200,data))=loopback_http_request(11434,"GET","/api/ps",None,600){
        serde_json::from_str::<Value>(&data).unwrap_or_default()
    }else{Value::Null};
    let small=loaded["models"].as_array().into_iter().flatten().filter(|v| {
        let n=v["name"].as_str().unwrap_or("");
        !n.is_empty()&&!n.contains("cloud")&& v["context_length"].as_u64().unwrap_or_default()>=min_context
    }).min_by_key(|m|m["size"].as_u64().unwrap_or(u64::MAX))
    .and_then(|v|v["name"].as_str()).map(|n|Route{model:n.into(),local:true});
    let benchmarks=crate::bench::summary(s);
    let supported=|name:&str,kind:&str|benchmarks["rows"].as_array().into_iter().flatten().rev()
        .find(|r|r["model"]==name&&r["task"]==kind).is_some_and(|r|r["ok"]==true);
    if local_only||task=="simple"{
        if let Some(r)=&small && (task!="tools"||supported(&r.model,"tool")){return small}
    }
    if (!local_only||local)&&ready&&min_context<=cfg.context_length as u64&&crate::lab::allowed(s,false)
        &&(task!="tools"||supported(&cfg.model_alias,"tool")){
        return Some(Route{model:cfg.model_alias,local});
    }
    small.filter(|r|task!="tools"||supported(&r.model,"tool"))
}

// Routing requires a deliberate per-request opt-in and only uses already-running backends.
pub fn route(s:&SharedState,socket:&mut std::net::TcpStream,buf:&mut Vec<u8>)->Result<Option<Route>,String>{
    use std::io::Read;
    let Some(end)=buf.windows(4).position(|w|w==b"\r\n\r\n").map(|i|i+4) else{return Err("Header incomplete".into())};
    let head=String::from_utf8_lossy(&buf[..end]).into_owned();
    let header=|name:&str|head.lines().filter_map(|s|s.split_once(':')).find(|(k,_)|k.eq_ignore_ascii_case(name)).map(|(_,v)|v.trim());
    if header("X-Koino-Route")!=Some("auto"){return Ok(None)}
    if !s.lab.policy.lock().unwrap().router{return Err("Router disabled".into())}
    let size=header("Content-Length").and_then(|v|v.parse::<usize>().ok()).filter(|v|*v<=8*1024*1024).ok_or("Bounded body required")?;
    if buf.len()>end+size || header("Transfer-Encoding").is_some(){return Err("Use a single JSON request".into())}
    let have=buf.len();buf.resize(end+size,0);
    let _=socket.set_read_timeout(Some(std::time::Duration::from_secs(10)));
    socket.read_exact(&mut buf[have..]).map_err(|_|"Body interrupted")?;
    let _=socket.set_read_timeout(None);
    let mut body:Value=serde_json::from_slice(&buf[end..]).map_err(|_|"Invalid JSON")?;
    if !body.is_object(){return Err("Object expected".into())}
    let task=if body["tools"].is_array(){"tools"}else{header("X-Koino-Task").unwrap_or("general")};
    let context=header("X-Koino-Context").and_then(|v|v.parse().ok()).unwrap_or(size as u64);
    let route=recommend(s,task,context,header("X-Koino-Privacy")!=Some("colab")).ok_or("No eligible loaded model")?;
    body["model"]=json!(route.model);
    let payload=serde_json::to_vec(&body).unwrap();
    *buf=format!("POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",payload.len()).into_bytes();
    buf.extend(payload);
    Ok(Some(route))
}
