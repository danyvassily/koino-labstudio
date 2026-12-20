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
