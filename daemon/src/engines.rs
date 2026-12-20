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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackendTarget {
    MacLocal { port: u16, model: String },
    PersonalGpu { url: String, model: String },
    ExternalApi { url: String, model: String },
}

fn probe_ollama_model(preferred: &str) -> Option<(u16, String)> {
    if let Ok((200, raw)) = loopback_http_request(11434, "GET", "/api/tags", None, 900)
        && let Ok(v) = serde_json::from_str::<Value>(&raw)
        && let Some(models) = v["models"].as_array()
        && !models.is_empty()
    {
        if !preferred.trim().is_empty()
            && models.iter().any(|m| m["name"].as_str() == Some(preferred.trim()))
        {
            return Some((11434, preferred.trim().to_string()));
        }
        if let Some(first) = models.iter().filter_map(|m| m["name"].as_str()).find(|s| !s.is_empty() && !s.contains("cloud")) {
            return Some((11434, first.to_string()));
        }
    }
    if let Ok((200, raw)) = loopback_http_request(8080, "GET", "/v1/models", None, 700)
        && let Ok(v) = serde_json::from_str::<Value>(&raw)
        && let Some(first) = v["data"].as_array().and_then(|a| a.first()).and_then(|m| m["id"].as_str())
        && !first.is_empty()
    {
        return Some((8080, first.to_string()));
    }
    None
}

fn probe_remote_openai(url: &str, api_key: Option<&str>) -> bool {
    let base = url.trim().trim_end_matches('/');
    if base.is_empty() {
        return false;
    }
    let models_url = if base.ends_with("/v1") {
        format!("{base}/models")
    } else if base.ends_with("/chat/completions") {
        base.trim_end_matches("/chat/completions").to_string() + "/models"
    } else {
        format!("{base}/v1/models")
    };
    let mut cmd = std::process::Command::new("/usr/bin/curl");
    cmd.args(["-sS", "--max-time", "2", "-o", "/dev/null", "-w", "%{http_code}"]);
    let tmp_cfg = if let Some(k) = api_key.filter(|s| !s.trim().is_empty()) {
        let p = std::env::temp_dir().join(format!(".koino-probe-{}", crate::config::random_hex_token(6)));
        if let Ok(mut f) = std::fs::OpenOptions::new().create_new(true).write(true).open(&p) {
            use std::io::Write;
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
            let safe = k.trim().replace('"', "\\\"");
            let _ = writeln!(f, "header = \"Authorization: Bearer {safe}\"");
            cmd.args(["-K", p.to_str().unwrap_or("")]);
            Some(p)
        } else {
            None
        }
    } else {
        None
    };
    let out = cmd.arg(&models_url).output();
    if let Some(p) = tmp_cfg {
        let _ = std::fs::remove_file(p);
    }
    out.ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u16>().ok())
        .is_some_and(|code| (200..300).contains(&code) || code == 401)
}

pub fn failover_status(s: &SharedState) -> Value {
    let p = s.lab.policy.lock().unwrap().clone();
    let cfg = s.config.read().unwrap().clone();
    let colab_ready = s.current_state() == crate::state::ServerState::Running && cfg.execution_mode == "colab";
    let mac = probe_ollama_model(&p.mac_local_model);
    let pg_key = crate::config::read_local_secret(&s.data_dir, "personal_gpu_key");
    let pg_configured = !p.personal_gpu_url.trim().is_empty()
        && (p.personal_gpu_url.trim().starts_with("http://") || p.personal_gpu_url.trim().starts_with("https://"));
    let pg_ready = pg_configured && probe_remote_openai(&p.personal_gpu_url, pg_key.as_deref());
    let ext_configured = p.external_api_url.trim().starts_with("https://") && !p.external_api_model.trim().is_empty();
    let ext_key_present = crate::config::has_local_secret(&s.data_dir, "external_api_key");

    json!({
        "auto_failover": p.auto_failover,
        "fallback_order": p.fallback_order,
        "allow_external_fallback": p.allow_external_fallback,
        "tiers": [
            {
                "id": "colab",
                "label_fr": "Google Colab",
                "label_en": "Google Colab",
                "configured": true,
                "ready": colab_ready,
                "detail": if colab_ready { format!("{} ({})", cfg.model_alias, cfg.gpu_type) } else { "Idle / Offline".into() }
            },
            {
                "id": "mac_local",
                "label_fr": "Mac local (Ollama / MLX)",
                "label_en": "Mac local (Ollama / MLX)",
                "configured": true,
                "ready": mac.is_some(),
                "detail": mac.map(|(pt, m)| format!("{m} (:{pt})")).unwrap_or_else(|| "Not running".into())
            },
            {
                "id": "personal_gpu",
                "label_fr": "Serveur GPU personnel",
                "label_en": "Personal GPU server",
                "configured": pg_configured,
                "ready": pg_ready,
                "key_present": pg_key.is_some(),
                "detail": if pg_configured { p.personal_gpu_url.clone() } else { "Not configured".into() }
            },
            {
                "id": "external_api",
                "label_fr": "API externe autorisée",
                "label_en": "Authorized external API",
                "configured": ext_configured,
                "authorized": p.allow_external_fallback,
                "ready": p.allow_external_fallback && ext_configured && ext_key_present,
                "key_present": ext_key_present,
                "detail": if !p.allow_external_fallback { "Opt-in disabled".into() } else if ext_configured { p.external_api_url.clone() } else { "HTTPS URL required".into() }
            }
        ]
    })
}

pub fn select_failover(s: &SharedState, privacy_local_only: bool) -> Option<BackendTarget> {
    let p = s.lab.policy.lock().unwrap().clone();
    if !p.auto_failover {
        return None;
    }
    for tier in &p.fallback_order {
        match tier.as_str() {
            "mac_local" => {
                if let Some((port, model)) = probe_ollama_model(&p.mac_local_model) {
                    return Some(BackendTarget::MacLocal { port, model });
                }
            }
            "personal_gpu" => {
                let url = p.personal_gpu_url.trim();
                if !url.is_empty() && (url.starts_with("http://") || url.starts_with("https://")) {
                    let is_loopback = url.starts_with("http://127.0.0.1")
                        || url.starts_with("http://localhost")
                        || url.starts_with("https://127.0.0.1");
                    if !privacy_local_only || is_loopback {
                        return Some(BackendTarget::PersonalGpu {
                            url: url.to_string(),
                            model: p.personal_gpu_model.trim().to_string(),
                        });
                    }
                }
            }
            "external_api" => {
                let url = p.external_api_url.trim();
                if p.allow_external_fallback && !privacy_local_only && url.starts_with("https://") {
                    return Some(BackendTarget::ExternalApi {
                        url: url.to_string(),
                        model: p.external_api_model.trim().to_string(),
                    });
                }
            }
            _ => {}
        }
    }
    None
}

pub fn rewrite_json_model_in_request(raw: &[u8], model_override: &str) -> Vec<u8> {
    if model_override.trim().is_empty() {
        return raw.to_vec();
    }
    let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4) else {
        return raw.to_vec();
    };
    let head = String::from_utf8_lossy(&raw[..end]);
    let body_slice = &raw[end..];
    let Ok(mut body) = serde_json::from_slice::<Value>(body_slice) else {
        return raw.to_vec();
    };
    if !body.is_object() {
        return raw.to_vec();
    }
    body["model"] = json!(model_override.trim());
    let new_body = serde_json::to_vec(&body).unwrap_or_else(|_| body_slice.to_vec());
    let mut lines = Vec::new();
    let mut replaced_len = false;
    for line in head.split("\r\n") {
        if line.is_empty() {
            continue;
        }
        let low = line.to_ascii_lowercase();
        if low.starts_with("content-length:") {
            lines.push(format!("Content-Length: {}", new_body.len()));
            replaced_len = true;
        } else if low.starts_with("connection:") {
            continue;
        } else {
            lines.push(line.to_string());
        }
    }
    if !replaced_len {
        lines.push(format!("Content-Length: {}", new_body.len()));
    }
    lines.push("Connection: close".to_string());
    let mut out = lines.join("\r\n").into_bytes();
    out.extend_from_slice(b"\r\n\r\n");
    out.extend_from_slice(&new_body);
    out
}

pub fn forward_fallback_via_curl(
    data_dir: &std::path::Path,
    client: &mut std::net::TcpStream,
    base_url: &str,
    api_key: Option<&str>,
    model_override: &str,
    request_body: &[u8],
    backend_id: &str,
) -> Result<(), String> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::OpenOptionsExt;
    use std::process::{Command, Stdio};

    let body_bytes = if model_override.trim().is_empty() {
        request_body.to_vec()
    } else if let Ok(mut v) = serde_json::from_slice::<Value>(request_body)
        && v.is_object()
    {
        v["model"] = json!(model_override.trim());
        serde_json::to_vec(&v).unwrap_or_else(|_| request_body.to_vec())
    } else {
        request_body.to_vec()
    };

    let trimmed = base_url.trim().trim_end_matches('/');
    let url = if trimmed.ends_with("/chat/completions") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1") {
        format!("{trimmed}/chat/completions")
    } else {
        format!("{trimmed}/v1/chat/completions")
    };

    let _ = std::fs::create_dir_all(data_dir);
    let cfg_path = data_dir.join(format!(".fb-curl-{}", crate::config::random_hex_token(6)));
    let mut f = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&cfg_path)
        .map_err(|e| e.to_string())?;
    writeln!(f, "header = \"Content-Type: application/json\"").map_err(|e| e.to_string())?;
    if let Some(k) = api_key.filter(|s| !s.trim().is_empty()) {
        let safe = k.trim().replace('"', "\\\"");
        writeln!(f, "header = \"Authorization: Bearer {safe}\"").map_err(|e| e.to_string())?;
    }
    drop(f);

    let spawn_res = Command::new("/usr/bin/curl")
        .args([
            "-sS",
            "-N",
            "--http1.1",
            "-i",
            "--max-time",
            "300",
            "-K",
            cfg_path.to_str().unwrap_or(""),
            "-X",
            "POST",
            "--data-binary",
            "@-",
            &url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match spawn_res {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&cfg_path);
            return Err(e.to_string());
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&body_bytes);
    }
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_file(&cfg_path);
        return Err("Missing curl stdout".into());
    };
    let mut reader = BufReader::new(stdout);
    let mut header_lines = Vec::new();
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        if line.to_ascii_lowercase().starts_with("http/") && !header_lines.is_empty() {
            // Skip intermediate 100 Continue headers
            header_lines.clear();
        }
        header_lines.push(line.trim_end_matches(['\r', '\n']).to_string());
    }
    if header_lines.is_empty() {
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_file(&cfg_path);
        return Err("Fallback backend returned empty response".into());
    }
    let mut out_head = header_lines.join("\r\n");
    out_head.push_str(&format!("\r\nX-Koino-Backend: {backend_id}\r\n\r\n"));
    let _ = client.write_all(out_head.as_bytes());
    let _ = std::io::copy(&mut reader, client);
    let _ = client.flush();
    let _ = child.wait();
    let _ = std::fs::remove_file(&cfg_path);
    Ok(())
}

#[cfg(test)]
mod failover_tests {
    use super::*;
    use crate::config::AppConfig;

    fn test_state(tag: &str) -> (std::sync::Arc<SharedState>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("koino-fo-{tag}-{}", crate::config::random_hex_token(4)));
        let _ = std::fs::create_dir_all(&dir);
        let st = SharedState::new(AppConfig::default(), dir.join("config.json"), dir.clone(), "k".into(), true);
        (st, dir)
    }

    #[test]
    fn failover_disabled_by_default_and_respects_privacy_and_https() {
        let (st, dir) = test_state("priv");
        assert!(select_failover(&st, false).is_none());

        {
            let mut p = st.lab.policy.lock().unwrap();
            p.auto_failover = true;
            p.fallback_order = vec!["external_api".into()];
            p.allow_external_fallback = true;
            p.external_api_url = "https://api.example.com".into();
            p.external_api_model = "gpt-4o-mini".into();
        }
        // Privacy local blocks external API even when allow_external_fallback is true
        assert!(select_failover(&st, true).is_none());
        // Allowed when caller permits external
        assert_eq!(
            select_failover(&st, false),
            Some(BackendTarget::ExternalApi {
                url: "https://api.example.com".into(),
                model: "gpt-4o-mini".into(),
            })
        );
        // Non-HTTPS external URL is rejected by set_policy
        let bad = crate::cost::set_policy(&st, &json!({"external_api_url": "http://insecure.example.com"}));
        assert!(bad.is_err());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rewrite_json_model_updates_content_length_cleanly() {
        let req = b"POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 17\r\nConnection: keep-alive\r\n\r\n{\"model\":\"a\"}";
        let out = rewrite_json_model_in_request(req, "longer-model-name");
        let txt = String::from_utf8_lossy(&out);
        assert!(txt.contains("\"longer-model-name\""));
        assert!(txt.contains("Connection: close"));
        assert!(txt.contains("Content-Length: 29"));
    }
}
