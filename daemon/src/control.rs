use crate::colab_runtime;
use crate::config::{delete_local_secret, escape_json, save_local_secret};
use crate::connectors;
use crate::json_util::parse_json;
use crate::models_hub;
use crate::presets::evaluate_vram_fit;
use crate::state::SharedState;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;

pub fn spawn_control_server(state: Arc<SharedState>) -> std::io::Result<u16> {
    let port = state.config.read().expect("config").control_port;
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let bound = listener.local_addr()?.port();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let st = Arc::clone(&state);
            thread::spawn(move || handle_control_connection(stream, st));
        }
    });
    Ok(bound)
}

pub fn handle_control_connection(mut stream: TcpStream, state: Arc<SharedState>) {
    let Some((method, target, body)) = read_http_request(&mut stream, &state.admin_key) else {
        return;
    };
    let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));

    match (method.as_str(), path) {
        ("GET", "/health") => write_json(&mut stream, 200, "OK", "{\"ok\":true}"),
        ("GET", "/keys") => {
            let json = state.api_keys.lock().unwrap().list_public_json();
            write_json(&mut stream, 200, "OK", &json.to_string());
        }
        ("POST", "/keys") => {
            let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
            let name = v["name"].as_str().unwrap_or("");
            let allow_llm = v.get("allow_llm").and_then(|x| x.as_bool()).unwrap_or(true);
            let allow_tts = v.get("allow_tts").and_then(|x| x.as_bool()).unwrap_or(false);
            let allow_wake = v.get("allow_wake").and_then(|x| x.as_bool()).unwrap_or(false);
            let allow_ext = v.get("allow_external_failover").and_then(|x| x.as_bool()).unwrap_or(false);
            let rpm = v.get("rate_limit_rpm").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            let expires_days = v.get("expires_in_days").and_then(|x| x.as_u64());
            match state.api_keys.lock().unwrap().create(name, allow_llm, allow_tts, allow_wake, allow_ext, rpm, expires_days) {
                Ok((raw_key, record)) => {
                    let resp = serde_json::json!({
                        "ok": true,
                        "api_key": raw_key,
                        "record": record,
                    });
                    state.push_log(&format!("Created API key for '{}' (stored as SHA-256 hash).", record["name"].as_str().unwrap_or("app")));
                    write_json(&mut stream, 201, "Created", &resp.to_string());
                }
                Err(e) => write_json(&mut stream, 400, "Bad Request", &serde_json::json!({"ok": false, "error": e}).to_string()),
            }
        }
        ("POST", "/keys/update") => {
            let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
            match state.api_keys.lock().unwrap().update(&v) {
                Ok(keys) => write_json(&mut stream, 200, "OK", &keys.to_string()),
                Err(e) => write_json(&mut stream, 400, "Bad Request", &serde_json::json!({"ok": false, "error": e}).to_string()),
            }
        }
        ("POST", "/keys/revoke") | ("DELETE", "/keys") => {
            let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
            let id = v["id"].as_str().map(String::from).or_else(|| query_param(query, "id")).unwrap_or_default();
            match state.api_keys.lock().unwrap().revoke(&id) {
                Ok(keys) => {
                    state.push_log("Revoked an application API key.");
                    write_json(&mut stream, 200, "OK", &keys.to_string());
                }
                Err(e) => write_json(&mut stream, 404, "Not Found", &serde_json::json!({"ok": false, "error": e}).to_string()),
            }
        }
        ("POST","/context/preview")=>{
            let value=serde_json::from_str(&body).unwrap_or_default();
            if state.lab.policy.lock().unwrap().compression && let Ok(v)=crate::context::preview(&value){
                write_json(&mut stream,200,"OK",&v.to_string())
            }else{write_json(&mut stream,409,"Conflict",r#"{"error":"Preview disabled, invalid or already managed"}"#)}
        },
        ("GET","/lab/recommend")=>{
            let selected=crate::engines::recommend(&state,&query_param(query,"task").unwrap_or_default(),query_param(query,"context").and_then(|x|x.parse().ok()).unwrap_or(0),query_param(query,"privacy").as_deref()!=Some("colab"));
            let result=selected.map(|r|serde_json::json!({"model":r.model,"local":r.local})).unwrap_or_else(||serde_json::json!({"model":null}));
            write_json(&mut stream,200,"OK",&result.to_string())
        },
        ("GET","/lab/engines")=>write_json(&mut stream,200,"OK",&crate::engines::probe(&state,&query_param(query,"name").unwrap_or_default()).to_string()),
        ("GET","/lab/failover")=>write_json(&mut stream,200,"OK",&crate::engines::failover_status(&state).to_string()),
        ("GET","/lab/advisor")=>{
            let req=serde_json::json!({
                "gpu": query_param(query,"gpu"),
                "use_case": query_param(query,"use_case"),
                "prefer_uncensored": query_param(query,"uncensored").map(|v|v=="1"||v=="true").unwrap_or(false),
                "enable_tts": query_param(query,"tts").map(|v|v=="1"||v=="true").unwrap_or(false),
                "budget_tier": query_param(query,"budget_tier")
            });
            write_json(&mut stream,200,"OK",&crate::advisor::recommend_setup(&state,&req).to_string())
        },
        ("POST","/lab/advisor")=>{
            let req=serde_json::from_str(&body).unwrap_or_else(|_|serde_json::json!({}));
            write_json(&mut stream,200,"OK",&crate::advisor::recommend_setup(&state,&req).to_string())
        },
        ("GET","/lab/compare")=>{
            let uc=query_param(query,"use_case").unwrap_or_else(||"assistant".into());
            write_json(&mut stream,200,"OK",&crate::comparator::matrix(&state,&uc).to_string())
        },
        ("POST","/lab/compare")=>{
            let req=serde_json::from_str(&body).unwrap_or_else(|_|serde_json::json!({}));
            match crate::comparator::run_comparison(&state,&req){
                Ok(v)=>write_json(&mut stream,200,"OK",&v.to_string()),
                Err(e)=>write_json(&mut stream,400,"Bad Request",&serde_json::json!({"error":e}).to_string())
            }
        },
        ("GET","/lab/benchmark")=>write_json(&mut stream,200,"OK",&crate::bench::summary(&state).to_string()),
        ("POST","/lab/benchmark")=>{
            match crate::bench::start(&state,&serde_json::from_str(&body).unwrap_or_default()){
                Ok(v)=>write_json(&mut stream,202,"Accepted",&v.to_string()),
                Err(e)=>write_json(&mut stream,409,"Conflict",&serde_json::json!({"error":e}).to_string())
            }
        },
        ("POST","/lab/cancel")=>{
            let _=std::fs::write(state.data_dir.join("cancel-bench"),b"1");
            write_json(&mut stream,202,"Accepted","{}")
        },
        ("POST","/lab/policy")=>match crate::cost::set_policy(&state,&serde_json::from_str(&body).unwrap_or_default()){
            Ok(v)=>write_json(&mut stream,200,"OK",&v.to_string()),
            Err(e)=>write_json(&mut stream,400,"Bad Request",&serde_json::json!({"error":e}).to_string())
        },
        ("GET","/lab") => write_json(&mut stream,200,"OK",&crate::lab::snapshot(&state).to_string()),
        ("GET", "/status") => {
            connectors::refresh_connectors(&state);
            write_json(&mut stream, 200, "OK", &state.to_status_json());
        }
        ("POST", "/onboarding/refresh") => {
            colab_runtime::inspect_prerequisites(&state, true);
            connectors::refresh_connectors(&state);
            write_json(&mut stream, 200, "OK", &state.to_status_json());
        }
        ("POST", "/onboarding/install-tools") => {
            let json = colab_runtime::install_colab_tools_async(Arc::clone(&state));
            write_json(&mut stream, 202, "Accepted", &json);
        }
        ("POST", "/onboarding/google-auth") => match colab_runtime::trigger_google_auth_async(Arc::clone(&state)) {
            Ok(json) => write_json(&mut stream, 202, "Accepted", &json),
            Err(e) => write_json(&mut stream, 400, "Bad Request", &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e))),
        },
        ("POST", "/onboarding/logout") => match colab_runtime::google_logout(&state) {
            Ok(json) => write_json(&mut stream, 200, "OK", &json),
            Err(e) => write_json(&mut stream, 400, "Bad Request", &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e))),
        },
        ("POST", "/onboarding/open-billing") => {
            colab_runtime::open_colab_billing();
            write_json(&mut stream, 200, "OK", "{\"ok\":true}");
        }
        ("POST", "/config") => {
            let Ok(val) = parse_json(&body) else {
                write_json(&mut stream, 400, "Bad Request", "{\"ok\":false,\"error\":\"Invalid JSON\"}");
                return;
            };
            if let Some(mcp) = val.get("remote_mcp_url").and_then(|v| v.as_str())
                && !mcp.trim().is_empty()
                && !mcp.trim().starts_with("https://")
            {
                write_json(&mut stream, 400, "Bad Request", "{\"ok\":false,\"error\":\"Remote MCP URL must use https://\"}");
                return;
            }
            let runtime_change=["execution_mode","gpu_type","high_mem","context_length","model_preset_id","model_source","model_repo","model_file","model_alias","model_vram_gb","enable_tts","use_drive_cache","tts_model"].iter().any(|key|val.get(key).is_some());
            let _guard=if runtime_change{
                let Ok(lock)=state.lab.op.try_lock() else{
                    write_json(&mut stream,409,"Conflict",r#"{"error":"Runtime transition in progress"}"#);return
                };
                if state.lab.busy()||matches!(state.current_state(),crate::state::ServerState::Running|crate::state::ServerState::Starting|crate::state::ServerState::Stopping){
                    write_json(&mut stream,409,"Conflict",r#"{"error":"Stop the active model before changing hardware, voice or weights"}"#);return
                }
                Some(lock)
            }else{None};
            let updated = {
                let mut cfg = state.config.write().expect("config");
                if let Some(s) = val.get("language").and_then(|v| v.as_str())
                    && matches!(s, "en" | "fr")
                {
                    cfg.language = s.to_string();
                }
                if let Some(s) = val.get("appearance_mode").and_then(|v| v.as_str())
                    && matches!(s, "system" | "dark" | "light")
                {
                    cfg.appearance_mode = s.to_string();
                }
                if let Some(b) = val.get("onboarding_completed").and_then(|v| v.as_bool()) {
                    cfg.onboarding_completed = b;
                }
                if let Some(s) = val.get("execution_mode").and_then(|v| v.as_str())
                    && matches!(s, "colab" | "mac_local")
                {
                    cfg.execution_mode = s.to_string();
                }
                if let Some(s) = val.get("gpu_type").and_then(|v| v.as_str())
                    && !s.trim().is_empty()
                {
                    cfg.gpu_type = s.trim().to_ascii_uppercase();
                }
                if let Some(b) = val.get("high_mem").and_then(|v| v.as_bool()) {
                    cfg.high_mem = b;
                }
                if let Some(n) = val.get("context_length").and_then(|v| v.as_u64()) {
                    cfg.context_length = (n as u32).clamp(2048, 262144);
                }
                if let Some(s) = val.get("model_preset_id").and_then(|v| v.as_str()) {
                    cfg.model_preset_id = s.to_string();
                }
                if let Some(s) = val.get("model_source").and_then(|v| v.as_str()) {
                    cfg.model_source = s.to_string();
                }
                if let Some(s) = val.get("model_repo").and_then(|v| v.as_str())
                    && !s.trim().is_empty()
                {
                    cfg.model_repo = models_hub::normalize_hf_repo_input(s);
                }
                if let Some(s) = val.get("model_file").and_then(|v| v.as_str())
                    && !s.trim().is_empty()
                {
                    cfg.model_file = s.trim().to_string();
                }
                if let Some(s) = val.get("model_alias").and_then(|v| v.as_str())
                    && !s.trim().is_empty()
                {
                    cfg.model_alias = s.trim().to_string();
                }
                if let Some(f) = val.get("model_vram_gb").and_then(|v| v.as_f64())
                    && f >= 0.5
                {
                    cfg.model_vram_gb = f;
                }
                if let Some(b) = val.get("enable_tts").and_then(|v| v.as_bool()) {
                    cfg.enable_tts = b;
                }
                if let Some(b) = val.get("use_drive_cache").and_then(|v| v.as_bool()) {
                    cfg.use_drive_cache = b;
                }
                if let Some(s) = val.get("tts_model").and_then(|v| v.as_str())
                    && !s.trim().is_empty()
                {
                    cfg.tts_model = s.trim().to_string();
                }
                if let Some(n) = val.get("idle_timeout_seconds").and_then(|v| v.as_u64()) {
                    cfg.idle_timeout_seconds = n.clamp(300, 14400);
                }
                if let Some(b) = val.get("auto_wake").and_then(|v| v.as_bool()) {
                    cfg.auto_wake = b;
                }
                if let Some(s) = val.get("remote_mcp_url").and_then(|v| v.as_str()) {
                    let t = s.trim();
                    cfg.remote_mcp_url = if t.is_empty() { None } else { Some(t.to_string()) };
                }
                cfg.clone()
            };
            let _ = updated.save(&state.config_path);
            connectors::refresh_connectors(&state);
            state.push_log("KOINO labstudio configuration updated.");
            write_json(&mut stream, 200, "OK", &state.to_status_json());
        }
        ("POST", "/vram/check") => {
            let cfg = state.config.read().expect("config").clone();
            let val = parse_json(&body).ok();
            let gpu = val.as_ref().and_then(|v| v.get("gpu_type")).and_then(|v| v.as_str()).unwrap_or(&cfg.gpu_type);
            let weight = val.as_ref().and_then(|v| v.get("model_vram_gb")).and_then(|v| v.as_f64()).unwrap_or(cfg.model_vram_gb);
            let ctx = val.as_ref().and_then(|v| v.get("context_length")).and_then(|v| v.as_u64()).map(|n| n as u32).unwrap_or(cfg.context_length);
            let tts = val.as_ref().and_then(|v| v.get("enable_tts")).and_then(|v| v.as_bool()).unwrap_or(cfg.enable_tts);
            let fit = evaluate_vram_fit(gpu, weight, ctx, tts);
            write_json(
                &mut stream,
                200,
                "OK",
                &format!(
                    "{{\"status\":\"{}\",\"estimated_vram_gb\":{:.1},\"available_vram_gb\":{:.1},\"message_en\":\"{}\",\"message_fr\":\"{}\"}}",
                    escape_json(&fit.status),
                    fit.estimated_vram_gb,
                    fit.available_vram_gb,
                    escape_json(&fit.message_en),
                    escape_json(&fit.message_fr),
                ),
            );
        }
        ("POST", "/runtime/start") => {
            let cfg = state.config.read().expect("config").clone();
            let confirmed = parse_json(&body)
                .ok()
                .and_then(|v| v.get("confirmed").and_then(|b| b.as_bool()))
                .unwrap_or(false);
            if cfg.execution_mode == "colab" && cfg.gpu_type != "CPU" && !confirmed {
                write_json(
                    &mut stream,
                    400,
                    "Bad Request",
                    "{\"ok\":false,\"error\":\"Explicit user confirmation required before allocating a billable Colab GPU\"}",
                );
                return;
            }
            let st = Arc::clone(&state);
            thread::spawn(move || colab_runtime::start_runtime(st));
            write_json(&mut stream, 202, "Accepted", "{\"ok\":true}");
        }
        ("POST", "/runtime/stop") => {
            if state.lab.active.load(std::sync::atomic::Ordering::SeqCst)>0||state.lab.benching.load(std::sync::atomic::Ordering::SeqCst){
                write_json(&mut stream,409,"Conflict",r#"{"error":"Wait for generation or cancel the benchmark first"}"#);return
            }
            let st = Arc::clone(&state);
            thread::spawn(move || colab_runtime::stop_runtime(st));
            write_json(&mut stream, 202, "Accepted", "{\"ok\":true}");
        }
        ("GET", "/runtime/sessions") | ("POST", "/runtime/sessions/refresh") => {
            let _ = colab_runtime::refresh_detected_sessions(&state);
            write_json(&mut stream, 200, "OK", &state.to_status_json());
        }
        ("POST", "/runtime/attach") => {
            let target = parse_json(&body)
                .ok()
                .and_then(|v| v.get("target").and_then(|t| t.as_str()).map(|s| s.to_string()))
                .unwrap_or_default();
            if state.no_colab.load(std::sync::atomic::Ordering::Relaxed) {
                write_json(
                    &mut stream,
                    409,
                    "Conflict",
                    "{\"ok\":false,\"error\":\"Offline test mode (--no-colab): cannot attach a Colab notebook\"}",
                );
            } else {
                match colab_runtime::attach_existing_colab_session(&state, &target) {
                    Ok(json) => write_json(&mut stream, 202, "Accepted", &json),
                    Err(e) => write_json(
                        &mut stream,
                        400,
                        "Bad Request",
                        &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e)),
                    ),
                }
            }
        }
        ("POST", "/runtime/stop-session") => {
            let target = parse_json(&body)
                .ok()
                .and_then(|v| v.get("target").and_then(|t| t.as_str()).map(|s| s.to_string()))
                .unwrap_or_default();
            if target.trim().is_empty() {
                write_json(
                    &mut stream,
                    400,
                    "Bad Request",
                    "{\"ok\":false,\"error\":\"target (session name, endpoint, or 'all') is required\"}",
                );
            } else if state.no_colab.load(std::sync::atomic::Ordering::Relaxed) {
                write_json(
                    &mut stream,
                    409,
                    "Conflict",
                    "{\"ok\":false,\"error\":\"Offline test mode (--no-colab): no Colab session to release\"}",
                );
            } else {
                match colab_runtime::stop_colab_session(&state, &target) {
                    Ok(json) => write_json(&mut stream, 200, "OK", &json),
                    Err(e) => write_json(
                        &mut stream,
                        500,
                        "Internal Server Error",
                        &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e)),
                    ),
                }
            }
        }
        ("POST", "/runtime/open-notebook") => match colab_runtime::open_colab_notebook(&state) {
            Ok(url) => write_json(
                &mut stream,
                200,
                "OK",
                &format!("{{\"ok\":true,\"url\":\"{}\"}}", escape_json(&url)),
            ),
            Err(e) => write_json(
                &mut stream,
                500,
                "Internal Server Error",
                &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e)),
            ),
        },
        ("POST", "/runtime/test-inference") => {
            let cfg = state.config.read().expect("config").clone();
            let started = std::time::Instant::now();
            let payload = format!(
                "{{\"model\":\"{}\",\"messages\":[{{\"role\":\"user\",\"content\":\"Reply with OK.\"}}],\"max_tokens\":16,\"stream\":false}}",
                escape_json(&cfg.model_alias)
            );
            match models_hub::loopback_request_auth(cfg.llm_listen_port, "POST", "/v1/chat/completions", Some(&payload), 120_000, Some(&state.gateway_key)) {
                Ok((code, resp)) if (200..300).contains(&code) => {
                    let latency = started.elapsed().as_millis();
                    let preview = parse_json(&resp)
                        .ok()
                        .and_then(|v| v.get("choices")?.as_array()?.first()?.get("message")?.get("content")?.as_str().map(|s| s.trim().to_string()))
                        .unwrap_or_else(|| "OK".to_string());
                    write_json(
                        &mut stream,
                        200,
                        "OK",
                        &format!("{{\"ok\":true,\"status\":{},\"latency_ms\":{},\"reply\":\"{}\"}}", code, latency, escape_json(&preview)),
                    );
                }
                Ok((code, resp)) => {
                    write_json(
                        &mut stream,
                        502,
                        "Bad Gateway",
                        &format!("{{\"ok\":false,\"error\":\"Gateway HTTP {}: {}\"}}", code, escape_json(&crate::state::sanitize_text(&resp))),
                    );
                }
                Err(e) => {
                    write_json(&mut stream, 502, "Bad Gateway", &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e)));
                }
            }
        }
        ("GET", "/models/catalog") => {
            let q = query_param(query, "q").unwrap_or_default();
            let src = query_param(query, "source").unwrap_or_else(|| "all".to_string());
            let gguf = query_param(query, "gguf").map(|v| v == "1" || v == "true").unwrap_or(false);
            let sort = query_param(query, "sort").unwrap_or_default();
            let limit = query_param(query, "limit")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(40);
            let cursor = query_param(query, "cursor").filter(|s| !s.trim().is_empty());
            write_json(
                &mut stream,
                200,
                "OK",
                &models_hub::search_catalog(&state, &q, &src, gguf, &sort, limit, cursor.as_deref()),
            );
        }
        ("GET", "/models/hf/inspect") => {
            let repo = query_param(query, "repo").unwrap_or_default();
            match models_hub::inspect_hf_repo(&state, &repo) {
                Ok(json) => write_json(&mut stream, 200, "OK", &json),
                Err(e) => write_json(&mut stream, 400, "Bad Request", &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e))),
            }
        }
        ("POST", "/models/hf/download") => {
            let Ok(val) = parse_json(&body) else {
                write_json(&mut stream, 400, "Bad Request", "{\"ok\":false,\"error\":\"Invalid JSON\"}");
                return;
            };
            let repo = val.get("repo").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let file = val.get("filename").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let sha = val.get("sha256").and_then(|v| v.as_str()).map(|s| s.to_string());
            match models_hub::start_hf_download(Arc::clone(&state), repo, file, sha) {
                Ok(json) => write_json(&mut stream, 202, "Accepted", &json),
                Err(e) => write_json(&mut stream, 400, "Bad Request", &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e))),
            }
        }
        ("GET", "/models/ollama/local") => write_json(&mut stream, 200, "OK", &models_hub::ollama_local_json()),
        ("POST", "/models/ollama/start") => match models_hub::start_ollama_service(&state) {
            Ok(json) => write_json(&mut stream, 200, "OK", &json),
            Err(e) => write_json(&mut stream, 400, "Bad Request", &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e))),
        },
        ("POST", "/models/ollama/pull") => {
            let model = parse_json(&body).ok().and_then(|v| v.get("model").and_then(|s| s.as_str()).map(|s| s.to_string())).unwrap_or_default();
            match models_hub::start_ollama_pull(Arc::clone(&state), model) {
                Ok(json) => write_json(&mut stream, 202, "Accepted", &json),
                Err(e) => write_json(&mut stream, 400, "Bad Request", &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e))),
            }
        }
        ("POST", "/connectors/apply") => {
            let target_id = parse_json(&body).ok().and_then(|v| v.get("id").and_then(|s| s.as_str()).map(|s| s.to_string())).unwrap_or_default();
            let cfg = state.config.read().expect("config").clone();
            match target_id.as_str() {
                "hermes" => match connectors::apply_hermes_connector(&cfg, &state.gateway_key) {
                    Ok(p) => {
                        connectors::refresh_connectors(&state);
                        state.push_log(&format!("Hermes Agent configured in {}", p.display()));
                        write_json(&mut stream, 200, "OK", &format!("{{\"ok\":true,\"path\":\"{}\"}}", escape_json(&p.display().to_string())));
                    }
                    Err(e) => write_json(&mut stream, 400, "Bad Request", &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e))),
                },
                "claude_code" => match connectors::apply_claude_mcp_connector() {
                    Ok(msg) => {
                        colab_runtime::inspect_prerequisites(&state, false);
                        connectors::refresh_connectors(&state);
                        state.push_log(&msg);
                        write_json(&mut stream, 200, "OK", &format!("{{\"ok\":true,\"message\":\"{}\"}}", escape_json(&msg)));
                    }
                    Err(e) => write_json(&mut stream, 400, "Bad Request", &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e))),
                },
                "koino_mcp" => match connectors::apply_koino_mcp_connector() {
                    Ok(msg) => {
                        colab_runtime::inspect_prerequisites(&state, false);
                        connectors::refresh_connectors(&state);
                        state.push_log(&msg);
                        write_json(&mut stream, 200, "OK", &format!("{{\"ok\":true,\"message\":\"{}\"}}", escape_json(&msg)));
                    }
                    Err(e) => write_json(&mut stream, 400, "Bad Request", &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e))),
                },
                _ => write_json(&mut stream, 400, "Bad Request", "{\"ok\":false,\"error\":\"Unsupported auto-configure connector\"}"),
            }
        }
        ("POST", "/connectors/reveal-key") => {
            write_json(&mut stream, 200, "OK", &format!("{{\"api_key\":\"{}\"}}", escape_json(&state.gateway_key)));
        }
        ("POST", "/secrets/hf-token") => {
            let val = parse_json(&body)
                .ok()
                .and_then(|v| v.get("value").and_then(|s| s.as_str()).map(|s| s.trim().to_string()))
                .unwrap_or_default();
            if val.is_empty() {
                delete_local_secret(&state.data_dir, "hf_token");
                colab_runtime::inspect_prerequisites(&state, false);
                state.push_log("Removed Hugging Face token from private 0600 vault.");
                write_json(&mut stream, 200, "OK", &state.to_status_json());
            } else {
                match save_local_secret(&state.data_dir, "hf_token", &val) {
                    Ok(()) => {
                        colab_runtime::inspect_prerequisites(&state, false);
                        state.push_log("Saved Hugging Face token in private 0600 vault (no Keychain nag).");
                        write_json(&mut stream, 200, "OK", &state.to_status_json());
                    }
                    Err(e) => write_json(&mut stream, 400, "Bad Request", &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e.to_string()))),
                }
            }
        }
        ("DELETE", "/secrets/hf-token") => {
            delete_local_secret(&state.data_dir, "hf_token");
            colab_runtime::inspect_prerequisites(&state, false);
            state.push_log("Removed Hugging Face token from private 0600 vault.");
            write_json(&mut stream, 200, "OK", &state.to_status_json());
        }
        ("POST", "/secrets/fallback-key") => {
            let v = serde_json::from_str::<serde_json::Value>(&body).unwrap_or_default();
            let target = v["target"].as_str().unwrap_or("");
            let secret_name = match target {
                "personal_gpu" => "personal_gpu_key",
                "external_api" => "external_api_key",
                _ => {
                    write_json(&mut stream, 400, "Bad Request", "{\"ok\":false,\"error\":\"target must be personal_gpu or external_api\"}");
                    return;
                }
            };
            let val = v["value"].as_str().unwrap_or("").trim();
            if val.is_empty() {
                delete_local_secret(&state.data_dir, secret_name);
                state.push_log(&format!("Removed {target} key from private 0600 vault."));
                write_json(&mut stream, 200, "OK", &crate::engines::failover_status(&state).to_string());
            } else {
                match save_local_secret(&state.data_dir, secret_name, val) {
                    Ok(()) => {
                        state.push_log(&format!("Saved {target} key in private 0600 vault."));
                        write_json(&mut stream, 200, "OK", &crate::engines::failover_status(&state).to_string());
                    }
                    Err(e) => write_json(&mut stream, 400, "Bad Request", &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e.to_string()))),
                }
            }
        }
        ("POST", "/system/launchd") => {
            let enabled = parse_json(&body).ok().and_then(|v| v.get("enabled").and_then(|b| b.as_bool())).unwrap_or(false);
            match colab_runtime::set_launchd_autostart(&state, enabled) {
                Ok(()) => write_json(&mut stream, 200, "OK", &state.to_status_json()),
                Err(e) => write_json(&mut stream, 400, "Bad Request", &format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e))),
            }
        }
        _ => write_json(&mut stream, 404, "Not Found", "{\"ok\":false,\"error\":\"Not found\"}"),
    }
}

fn read_http_request(stream: &mut TcpStream, secret:&str) -> Option<(String, String, String)> {
    use std::io::{BufRead, BufReader};
    stream.set_read_timeout(Some(std::time::Duration::from_secs(8))).ok()?;
    let mut reader=BufReader::new(stream.take(32768+1_048_576));
    let mut line=String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts=line.split_whitespace();
    let method=parts.next()?.to_ascii_uppercase();
    let target=parts.next()?.to_owned();
    let mut size=None;
    let mut total=line.len();
    let mut auth=false;
    loop {
        line.clear();
        let n=reader.read_line(&mut line).ok()?;
        total+=n;
        if n==0 || total>32768 {return None}
        if line=="\r\n"{break}
        let (k,v)=line.split_once(':')?;
        match k.to_ascii_lowercase().as_str(){
            "content-length" if size.is_none()=>size=Some(v.trim().parse::<usize>().ok()?),
            "authorization"=>auth=v.trim().strip_prefix("Bearer ")==Some(secret),
            "content-length"|"transfer-encoding"|"origin"=>return None,
            _=>()
        }
    }
    let count=size.unwrap_or(0);
    if count>1_048_576{return None}
    let mut bytes=vec![0;count];
    reader.read_exact(&mut bytes).ok()?;
    if !auth && !(method=="GET" && target=="/health") {
        write_json(stream,401,"Unauthorized",r#"{"error":"authorization required"}"#); return None
    }
    Some((method,target,String::from_utf8(bytes).ok()?))
}

fn query_param(query: &str, name: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k == name
        {
            return Some(percent_decode(v));
        }
    }
    None
}

fn percent_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len()
            && let Ok(val) = u8::from_str_radix(&String::from_utf8_lossy(&b[i + 1..i + 3]), 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn write_json(stream: &mut TcpStream, code: u16, reason: &str, json: &str) {
    let resp = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
        json.len(),
        json
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}
