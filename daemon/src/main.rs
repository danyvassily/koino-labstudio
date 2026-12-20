mod advisor;
mod api_keys;
mod colab_runtime;
mod comparator;
mod config;
mod lab;
mod cost;
mod bench;
mod engines;
mod context;
mod connectors;
mod control;
mod json_util;
mod mcp_cli;
mod models_hub;
mod presets;
mod proxy;
mod state;

use config::{AppConfig, data_dir, default_config_path, load_or_create_gateway_key};
use proxy::ProxyKind;
use state::SharedState;
use std::env;
use std::fs::OpenOptions;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

unsafe extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
}
const LOCK_EX: i32 = 2;
const LOCK_NB: i32 = 4;

fn main() {
    unsafe { unsafe extern "C" { fn umask(mask:u16)->u16; } umask(0o077); }
    let cli_args: Vec<String> = env::args().skip(1).collect();
    if let Some(code) = mcp_cli::try_run_cli(&cli_args) {
        std::process::exit(code);
    }

    let mut cfg_override: Option<PathBuf> = None;
    let mut no_colab = false;
    let mut control_port_override: Option<u16> = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => {
                if let Some(v) = args.next() {
                    cfg_override = Some(PathBuf::from(v));
                }
            }
            "--control-port" => {
                if let Some(v) = args.next() {
                    control_port_override = v.parse::<u16>().ok();
                }
            }
            "--no-colab" => no_colab = true,
            _ => {}
        }
    }

    let d_dir = data_dir();
    let cfg_path = cfg_override.unwrap_or_else(default_config_path);
    let mut cfg = AppConfig::load_or_create(&cfg_path);
    if let Some(p) = control_port_override {
        cfg.control_port = p;
    }

    let lock_path = d_dir.join("daemon.lock");
    let _ = std::fs::create_dir_all(&d_dir);
    let lock_file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .expect("lock file");
    if unsafe { flock(lock_file.as_raw_fd(), LOCK_EX | LOCK_NB) } != 0 {
        eprintln!("Another KOINO labstudio daemon is already running.");
        std::process::exit(0);
    }

    let gateway_key = load_or_create_gateway_key(&d_dir);
    let state = SharedState::new(cfg.clone(), cfg_path, d_dir, gateway_key, no_colab);
    *state.lock_file.lock().expect("lock") = Some(lock_file);

    colab_runtime::inspect_prerequisites(&state, true);
    connectors::refresh_connectors(&state);
    state.push_log(&format!(
        "KOINO labstudio v{} daemon started (PID {}, LLM :{}, TTS :{}, Control :{}).",
        state::DAEMON_VERSION,
        std::process::id(),
        cfg.llm_listen_port,
        cfg.tts_listen_port,
        cfg.control_port
    ));

    crate::lab::recover(&state);
    let _llm = proxy::spawn_proxy_listener(Arc::clone(&state), ProxyKind::Llm).expect("LLM proxy port");
    let _tts = proxy::spawn_proxy_listener(Arc::clone(&state), ProxyKind::Tts).expect("TTS proxy port");
    let _ctrl = control::spawn_control_server(Arc::clone(&state)).expect("Control HTTP port");

    colab_runtime::spawn_background_monitor(Arc::clone(&state));

    loop {
        thread::sleep(Duration::from_secs(60));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};

    fn isolated_state(suffix: &str) -> (Arc<SharedState>, PathBuf) {
        let dir = env::temp_dir().join(format!("koino-unit-{suffix}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cfg_path = dir.join("config.json");
        let mut cfg = AppConfig::default();
        cfg.llm_listen_port = 0;
        cfg.tts_listen_port = 0;
        cfg.control_port = 0;
        let st = SharedState::new(cfg, cfg_path, dir.clone(), "sk-koino-testkey123456".to_string(), true);
        (st, dir)
    }

    #[test]
    fn refused_gateway_key_does_not_wake_or_queue(){
        let (st,_)=isolated_state("bad-key");
        let port=proxy::spawn_proxy_listener(st.clone(),ProxyKind::Llm).unwrap();
        let mut c=TcpStream::connect(("127.0.0.1",port)).unwrap();
        c.write_all(b"POST /v1/chat/completions HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer wrong\r\nContent-Length: 2\r\n\r\n{}").unwrap();
        let mut answer=String::new();c.read_to_string(&mut answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 401"));assert!(!st.lab.busy());
        assert_eq!(st.current_state(),state::ServerState::Stopped);
    }

    #[test]
    fn restart_preserves_verified_identity_and_foreign_session_cannot_be_released(){
        let (st,dir)=isolated_state("resume-check");
        std::fs::create_dir_all(&dir).unwrap();
        let lease=lab::Lease{name:"own".into(),endpoint:"machine".into(),since:0,balance:10.,owned:true};
        lab::save(&dir.join("lease.json"),&serde_json::to_vec(&lease).unwrap()).unwrap();
        let restored=lab::Lab::new(&dir);
        assert_eq!(restored.lease.lock().unwrap().as_ref().unwrap().endpoint,"machine");
        *st.lab.lease.lock().unwrap()=Some(lease);
        assert!(lab::close(&st,"unrelated").is_err());
        assert!(st.lab.lease.lock().unwrap().is_some());
        st.lab.lease.lock().unwrap().as_mut().unwrap().owned=false;
        assert!(!lab::close(&st,"own").unwrap());
        assert!(!dir.join("lease.json").exists());
    }

    #[test]
    fn reject_invalid_budget_and_stale_wake(){
        let (st,dir)=isolated_state("budgets");
        std::fs::create_dir_all(dir).unwrap();
        for bad in [serde_json::json!({"session_cu":-1}),serde_json::json!({"allow_wake":true}),serde_json::json!({"slots":7}),serde_json::json!({"spec_verdict":{}})]{
            assert!(cost::set_policy(&st,&bad).is_err());
        }
        cost::set_policy(&st,&serde_json::json!({"allow_wake":true,"session_cu":0.1})).unwrap();
        st.inner.lock().unwrap().balance=Some(10.);
        assert!(!lab::allowed(&st,true));
        *st.lab.units.lock().unwrap()=serde_json::json!({"sample_at":state::unix_now()});
        assert!(lab::allowed(&st,true));
        *st.lab.lease.lock().unwrap()=Some(lab::Lease{name:"lease".into(),endpoint:"machine".into(),owned:true,since:state::unix_now()-60,balance:10.});
        st.inner.lock().unwrap().usage_rate=Some(10.);
        assert!(!lab::allowed(&st,false))
    }

    #[test]
    fn disconnected_client_leaves_queue_and_active_request_blocks_idle_stop(){
        let (st,_)=isolated_state("admission");
        let listener=TcpListener::bind("127.0.0.1:0").unwrap();
        let client=TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (socket,_)=listener.accept().unwrap();
        let permit=lab::admit(&st,&socket,"first",false).unwrap();
        assert!(st.lab.busy());drop(permit);
        assert!(!st.lab.busy());drop(client);
        assert!(lab::admit(&st,&socket,"cancel",false).is_err());assert!(!st.lab.busy());
    }

    #[test]
    fn vram_fit_calculator_checks_gpu_capacities_accurately() {
        let ok_t4 = presets::evaluate_vram_fit("T4", 5.1, 16384, false);
        assert_eq!(ok_t4.status, "ok");

        let tight_t4 = presets::evaluate_vram_fit("T4", 11.2, 32768, false);
        assert_eq!(tight_t4.status, "tight");

        let overflow_t4 = presets::evaluate_vram_fit("T4", 17.8, 32768, true);
        assert_eq!(overflow_t4.status, "overflow");

        let ok_l4 = presets::evaluate_vram_fit("L4", 17.8, 32768, false);
        assert!(ok_l4.status == "ok" || ok_l4.status == "tight");

        let cpu_small = presets::evaluate_vram_fit("CPU", 2.6, 8192, false);
        assert_eq!(cpu_small.status, "ok");

        let h100_big = presets::evaluate_vram_fit("H100", 45.0, 65536, true);
        assert_eq!(h100_big.status, "ok");
    }

    #[test]
    fn config_roundtrip_bounds_and_portable_data_dir() {
        let (st, dir) = isolated_state("cfg");
        {
            let mut cfg = st.config.write().unwrap();
            cfg.language = "fr".to_string();
            cfg.gpu_type = "L4".to_string();
            cfg.context_length = 65536;
            cfg.idle_timeout_seconds = 999_999; // clamped on reload
            cfg.model_repo = models_hub::normalize_hf_repo_input("https://huggingface.co/huihui-ai/Qwen3-14B-abliterated");
            cfg.save(&st.config_path).unwrap();
        }
        let reloaded = AppConfig::load_or_create(&st.config_path);
        assert_eq!(reloaded.language, "fr");
        assert_eq!(reloaded.gpu_type, "L4");
        assert_eq!(reloaded.model_repo, "huihui-ai/Qwen3-14B-abliterated");
        assert_eq!(reloaded.idle_timeout_seconds, 14400);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sanitize_text_redacts_all_secret_types_and_terminates() {
        let raw = "Header Authorization: Bearer supersecret123 Bearer secondSecret and hf_abcXYZ987654 and sk-koino-123456 and https://colab.research.google.com/tun/m/gpu-t4-secret\n-----BEGIN PRIVATE KEY-----\nABC";
        let clean = state::sanitize_text(raw);
        assert!(!clean.contains("supersecret123"));
        assert!(!clean.contains("secondSecret"));
        assert!(!clean.contains("hf_abcXYZ987654"));
        assert!(!clean.contains("sk-koino-123456"));
        assert!(!clean.contains("gpu-t4-secret"));
        assert!(!clean.contains("ABC"));
        assert!(clean.contains("[REDACTED]"));
        assert!(clean.contains("[REDACTED_PRIVATE_KEY]"));
    }

    #[test]
    fn normalize_hf_repo_input_handles_urls_and_paths() {
        assert_eq!(
            models_hub::normalize_hf_repo_input("https://huggingface.co/unsloth/Qwen3-14B-GGUF/tree/main"),
            "unsloth/Qwen3-14B-GGUF"
        );
        assert_eq!(
            models_hub::normalize_hf_repo_input("hf.co/huihui-ai/Qwen3-14B-abliterated?download=true"),
            "huihui-ai/Qwen3-14B-abliterated"
        );
        assert_eq!(
            models_hub::normalize_hf_repo_input("bartowski/Dolphin3.0-Llama3.1-8B-GGUF"),
            "bartowski/Dolphin3.0-Llama3.1-8B-GGUF"
        );
    }

    #[test]
    fn parse_ollama_search_html_extracts_library_and_community_abliterated_models() {
        let html = r#"
          <a href="/pricing">Pricing</a>
          <a href="/blog">Blog</a>
          <a href="/library/qwen3">qwen3</a>
          <a href="/huihui_ai/Qwen4-abliterated">Qwen4-abliterated</a>
          <a href="/orcarouter/Qwen4-35B-A3B-abliterated">Uncensored</a>
          <a href="/public/favicon.png">Icon</a>
        "#;
        let parsed = models_hub::parse_ollama_search_html(html);
        let ids: Vec<&str> = parsed.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["qwen3", "huihui_ai/Qwen4-abliterated", "orcarouter/Qwen4-35B-A3B-abliterated"]);
        assert_eq!(parsed[1].author, "huihui_ai");
        assert_eq!(parsed[0].author, "ollama.com/library");
    }

    #[test]
    fn parse_colab_usage_updates_balance_rate_and_idle_reset() {
        let (st, dir) = isolated_state("usage");
        colab_runtime::parse_colab_usage("Current balance: 557.60 compute units\nUsage rate: 1.32/hr\nActive assignments: 1\n", &st);
        {
            let g = st.inner.lock().unwrap();
            assert_eq!(g.balance, Some(557.60));
            assert_eq!(g.usage_rate, Some(1.32));
            assert_eq!(g.active_sessions, 1);
            assert_eq!(g.cost_status, "1.32/hr");
        }
        colab_runtime::parse_colab_usage("Current balance: 557.60 compute units\nUsage rate: 0.00/hr\nActive assignments: 0\n", &st);
        {
            let g = st.inner.lock().unwrap();
            assert_eq!(g.active_sessions, 0);
            assert_eq!(g.cost_status, "0.00");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rewrite_upstream_auth_injects_and_replaces_bearer_cleanly() {
        let raw_with_auth = b"POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer client-key\r\n\r\n{\"a\":1}";
        let out1 = String::from_utf8(proxy::rewrite_upstream_auth(raw_with_auth, "remote-sess-999")).unwrap();
        assert!(out1.contains("Authorization: Bearer remote-sess-999"));
        assert!(!out1.contains("client-key"));
        assert!(out1.ends_with("{\"a\":1}"));

        let raw_no_auth = b"POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n{}";
        let out2 = String::from_utf8(proxy::rewrite_upstream_auth(raw_no_auth, "remote-sess-999")).unwrap();
        assert!(out2.contains("Authorization: Bearer remote-sess-999\r\n\r\n{}"));
    }

    #[test]
    fn classify_http_request_never_wakes_on_health_probes() {
        assert_eq!(
            proxy::classify_http_request(b"GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer fixture-admin\r\n\r\n"),
            proxy::RequestIntent::HealthOrDiscovery
        );
        assert_eq!(
            proxy::classify_http_request(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer fixture-admin\r\n\r\n"),
            proxy::RequestIntent::HealthOrDiscovery
        );
        assert_eq!(
            proxy::classify_http_request(b"POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"),
            proxy::RequestIntent::Inference
        );
    }

    #[test]
    fn connectors_include_all_agents_respect_custom_port_and_mask_keys() {
        let mut cfg = AppConfig::default();
        cfg.llm_listen_port = 18280;
        let prereqs = state::PrerequisiteStatus {
            claude_installed: true,
            claude_mcp_ready: true,
            colab_mcp_installed: true,
            ..Default::default()
        };
        let list = connectors::build_connectors(&cfg, "sk-koino-1122334455667788", &prereqs);
        let hermes = list.iter().find(|c| c.id == "hermes").unwrap();
        assert!(hermes.snippet.contains("http://127.0.0.1:18280/v1"));
        assert!(!hermes.snippet.contains("1122334455667788"));
        assert!(hermes.snippet.contains("sk-koino-"));

        let claude = list.iter().find(|c| c.id == "claude_code").unwrap();
        assert!(claude.ready);
        assert_eq!(claude.status_label, "MCP Connected");

        let chatgpt = list.iter().find(|c| c.id == "chatgpt").unwrap();
        assert!(chatgpt.snippet.contains("18280"));

        let koino_mcp = list.iter().find(|c| c.id == "koino_mcp").unwrap();
        assert!(koino_mcp.can_auto_configure);
        assert!(koino_mcp.snippet.contains("koino"));

        let merged = connectors::merge_hermes_yaml("existing_key: preserve_me\n", &cfg, "sk-koino-demo");
        assert!(merged.contains("existing_key: preserve_me"));
        assert!(merged.contains("127.0.0.1:18280/v1"));
    }

    #[test]
    fn proxy_counts_sse_and_non_streaming_tokens_and_gates_start() {
        let upstream = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let upstream_port = upstream.local_addr().unwrap().port();
        thread::spawn(move || {
            for inc in upstream.incoming().take(2) {
                let Ok(mut s) = inc else { break };
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.contains("\"stream\":true") {
                    let sse = concat!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
                        "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\n",
                        "data: {\"choices\":[{\"delta\":{\"content\":\" world\"}}],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":2},\"timings\":{\"predicted_per_second\":42.0}}\n\n",
                        "data: [DONE]\n\n"
                    );
                    let _ = s.write_all(sse.as_bytes());
                } else {
                    let body = r#"{"choices":[{"message":{"content":"OK"}}],"usage":{"prompt_tokens":12,"completion_tokens":4}}"#;
                    let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
                    let _ = s.write_all(resp.as_bytes());
                }
            }
        });

        let (st, dir) = isolated_state("proxy");
        {
            let mut cfg = st.config.write().unwrap();
            cfg.llm_upstream_port = upstream_port;
            cfg.auto_wake = false;
        }
        let llm_port = proxy::spawn_proxy_listener(Arc::clone(&st), ProxyKind::Llm).unwrap();

        let mut c1 = TcpStream::connect(("127.0.0.1", llm_port)).unwrap();
        let b1 = r#"{"model":"koino-llm","stream":true}"#;
        c1.write_all(format!("POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer sk-koino-testkey123456\r\nUser-Agent: hermes-agent/1.0\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", b1.len(), b1).as_bytes()).unwrap();
        let mut r1 = String::new();
        c1.read_to_string(&mut r1).unwrap();
        assert!(r1.contains("[DONE]"));

        thread::sleep(Duration::from_millis(40));
        let mut c2 = TcpStream::connect(("127.0.0.1", llm_port)).unwrap();
        let b2 = r#"{"model":"koino-llm","stream":false}"#;
        c2.write_all(format!("POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer sk-koino-testkey123456\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", b2.len(), b2).as_bytes()).unwrap();
        let mut r2 = String::new();
        c2.read_to_string(&mut r2).unwrap();
        assert!(r2.contains("\"completion_tokens\":4"));

        thread::sleep(Duration::from_millis(50));
        let g = st.inner.lock().unwrap();
        assert_eq!(g.telemetry.session_completion_tokens, 6);
        assert_eq!(g.telemetry.session_prompt_tokens, 22);
        assert_eq!(g.telemetry.session_requests, 2);
        assert_eq!(g.telemetry.recent_requests.back().unwrap().client, "Hermes Agent");
        drop(g);

        let ctrl_port = control::spawn_control_server(Arc::clone(&st)).unwrap();
        let mut sc = TcpStream::connect(("127.0.0.1", ctrl_port)).unwrap();
        let sb = r#"{"confirmed":false}"#;
        sc.write_all(format!("POST /runtime/start HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer fixture-admin\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", sb.len(), sb).as_bytes()).unwrap();
        let mut sr = String::new();
        sc.read_to_string(&mut sr).unwrap();
        assert!(sr.contains("400 Bad Request"));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn control_api_validates_https_mcp_and_returns_fast_status() {
        let (st, dir) = isolated_state("ctrl");
        let ctrl_port = control::spawn_control_server(Arc::clone(&st)).unwrap();

        let mut c_bad = TcpStream::connect(("127.0.0.1", ctrl_port)).unwrap();
        let body_bad = r#"{"remote_mcp_url":"http://insecure.example.com/mcp"}"#;
        c_bad.write_all(format!("POST /config HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer fixture-admin\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body_bad.len(), body_bad).as_bytes()).unwrap();
        let mut resp_bad = String::new();
        c_bad.read_to_string(&mut resp_bad).unwrap();
        assert!(resp_bad.contains("400 Bad Request"));

        let t0 = std::time::Instant::now();
        let mut c_st = TcpStream::connect(("127.0.0.1", ctrl_port)).unwrap();
        c_st.write_all(b"GET /status HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer fixture-admin\r\nConnection: close\r\n\r\n").unwrap();
        let mut resp_st = String::new();
        c_st.read_to_string(&mut resp_st).unwrap();
        assert!(resp_st.contains("200 OK"));
        assert!(resp_st.contains("\"claude_mcp_ready\""));
        assert!(t0.elapsed().as_millis() < 250);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn single_instance_flock_blocks_second_owner() {
        let dir = env::temp_dir().join(format!("koino-flock-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let lock_path = dir.join("daemon.lock");
        let f1 = OpenOptions::new().create(true).read(true).write(true).truncate(false).open(&lock_path).unwrap();
        assert_eq!(unsafe { flock(f1.as_raw_fd(), LOCK_EX | LOCK_NB) }, 0);
        let f2 = OpenOptions::new().create(true).read(true).write(true).truncate(false).open(&lock_path).unwrap();
        assert_ne!(unsafe { flock(f2.as_raw_fd(), LOCK_EX | LOCK_NB) }, 0);
        drop(f1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn local_secret_vault_sets_0600_and_roundtrips_without_keychain() {
        use std::os::unix::fs::PermissionsExt;
        let dir = env::temp_dir().join(format!("koino-vault-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        config::save_local_secret(&dir, "hf_token", "hf_dummy_vault_secret_123").unwrap();
        assert!(config::has_local_secret(&dir, "hf_token"));
        assert_eq!(config::read_local_secret(&dir, "hf_token").as_deref(), Some("hf_dummy_vault_secret_123"));
        let mode = std::fs::metadata(dir.join("secrets/hf_token")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        config::delete_local_secret(&dir, "hf_token");
        assert!(!config::has_local_secret(&dir, "hf_token"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn use_drive_cache_config_persists_cleanly() {
        let (st, dir) = isolated_state("drive");
        {
            let mut cfg = st.config.write().unwrap();
            cfg.use_drive_cache = true;
            cfg.save(&st.config_path).unwrap();
        }
        let reloaded = AppConfig::load_or_create(&st.config_path);
        assert!(reloaded.use_drive_cache);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn hf_token_control_endpoint_stores_and_deletes_secret() {
        let (st, dir) = isolated_state("hfep");
        let ctrl_port = control::spawn_control_server(Arc::clone(&st)).unwrap();

        let mut c1 = TcpStream::connect(("127.0.0.1", ctrl_port)).unwrap();
        let b1 = r#"{"value":"hf_dummy_ep_999"}"#;
        c1.write_all(format!("POST /secrets/hf-token HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer fixture-admin\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", b1.len(), b1).as_bytes()).unwrap();
        let mut r1 = String::new();
        c1.read_to_string(&mut r1).unwrap();
        assert!(r1.contains("200 OK"));
        assert!(r1.contains("\"hf_token_present\":true"));

        let mut c2 = TcpStream::connect(("127.0.0.1", ctrl_port)).unwrap();
        c2.write_all(b"DELETE /secrets/hf-token HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer fixture-admin\r\nConnection: close\r\n\r\n").unwrap();
        let mut r2 = String::new();
        c2.read_to_string(&mut r2).unwrap();
        assert!(r2.contains("\"hf_token_present\":false"));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn hf_compatibility_classification_and_shard_grouping() {
        let (c_gguf, ..) = models_hub::classify_hf_compatibility("unsloth/Qwen3-14B-GGUF", "text-generation", &[], false);
        assert_eq!(c_gguf, "gguf_ready");

        let (c_safe, _, _, hint) =
            models_hub::classify_hf_compatibility("meta-llama/Llama-3.1-8B-Instruct", "text-generation", &["safetensors".into()], false);
        assert_eq!(c_safe, "safetensors_needs_gguf");
        assert_eq!(hint.as_deref(), Some("Llama-3.1-8B-Instruct"));

        let (c_img, ..) = models_hub::classify_hf_compatibility("black-forest-labs/FLUX.1-dev", "text-to-image", &[], false);
        assert_eq!(c_img, "incompatible");

        let (c_mlx, ..) = models_hub::classify_hf_compatibility("mlx-community/Qwen3-14B-4bit", "text-generation", &["mlx".into()], false);
        assert_eq!(c_mlx, "incompatible");

        let link_hdr = "content-type: application/json\r\nLink: <https://huggingface.co/api/models?search=qwen&filter=gguf&limit=40&cursor=eyJvciI6MSwiX2lkIjoiMSJ9>; rel=\"next\"\r\n";
        assert_eq!(
            models_hub::extract_hf_next_cursor(link_hdr).as_deref(),
            Some("eyJvciI6MSwiX2lkIjoiMSJ9")
        );

        let files = vec![
            models_hub::HfFileInfo {
                filename: "BigModel-Q4_K_M-00001-of-00003.gguf".into(),
                size: 10_000,
                sha256: Some("aa".into()),
                quant_label: "Q4_K_M".into(),
                runnable_on_colab: true,
                shard_count: 1,
            },
            models_hub::HfFileInfo {
                filename: "BigModel-Q4_K_M-00002-of-00003.gguf".into(),
                size: 12_000,
                sha256: None,
                quant_label: "Q4_K_M".into(),
                runnable_on_colab: true,
                shard_count: 1,
            },
            models_hub::HfFileInfo {
                filename: "BigModel-Q4_K_M-00003-of-00003.gguf".into(),
                size: 8_000,
                sha256: None,
                quant_label: "Q4_K_M".into(),
                runnable_on_colab: true,
                shard_count: 1,
            },
            models_hub::HfFileInfo {
                filename: "Small-IQ4_XS.gguf".into(),
                size: 5_000,
                sha256: None,
                quant_label: "IQ4_XS".into(),
                runnable_on_colab: true,
                shard_count: 1,
            },
        ];
        let grouped = models_hub::group_gguf_shards(files);
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped[0].filename, "BigModel-Q4_K_M-00001-of-00003.gguf");
        assert_eq!(grouped[0].size, 30_000);
        assert_eq!(grouped[0].shard_count, 3);
        assert!(grouped[0].quant_label.contains("3 parts"));
        assert_eq!(grouped[1].filename, "Small-IQ4_XS.gguf");
        assert_eq!(grouped[1].shard_count, 1);
    }

    #[test]
    fn open_colab_notebook_url_falls_back_safely() {
        let (st, dir) = isolated_state("nb");
        let url = colab_runtime::resolve_colab_notebook_url(&st);
        assert_eq!(url, "https://colab.research.google.com/");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn parse_colab_sessions_output_handles_tracked_and_orphaned() {
        let txt = "[koino-abc123] gpu-t4-s-xyz | Hardware: T4 | Shape: HIGHMEM | Variant: GPU\n[?] gpu-l4-s-orphan | Hardware: L4 | Shape: STANDARD | Variant: GPU\n[colab] No noise\nrandom line\n";
        let s = colab_runtime::parse_colab_sessions_output(txt);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].name, "koino-abc123");
        assert_eq!(s[0].endpoint, "gpu-t4-s-xyz");
        assert_eq!(s[0].gpu, "T4");
        assert_eq!(s[0].shape, "HIGHMEM");
        assert!(s[0].tracked);
        assert_eq!(s[1].name, "?");
        assert_eq!(s[1].gpu, "L4");
        assert!(!s[1].tracked);
        assert!(colab_runtime::parse_colab_sessions_output("[colab] No active sessions found on server.").is_empty());
    }

    #[test]
    fn private_colab_keyring_env_avoids_macos_keychain() {
        let (st, dir) = isolated_state("keyring");
        let (pp, kf) = colab_runtime::ensure_colab_keyring_env(&st.data_dir);
        let module = st.data_dir.join("py-keyring/koino_keyring.py");
        assert!(module.exists());
        assert!(pp.starts_with(&st.data_dir.join("py-keyring").display().to_string()));
        assert!(kf.ends_with("secrets/colab_oauth.json"));
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(st.data_dir.join("secrets")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        std::fs::write(&kf, "{\"google-colab-cli\":{\"oauth_token\":\"redacted-test\"}}").unwrap();
        assert!(colab_runtime::has_colab_oauth_token(&st.data_dir));
        let src = include_str!("colab_runtime.rs");
        assert!(!src.contains(&["/usr/bin/", "security"].concat()), "must never call macOS Keychain");
        let status = st.to_status_json();
        assert!(status.contains("\"detected_sessions\":[]"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn mcp_stdio_protocol_tools_and_safety_gate() {
        let (st, dir) = isolated_state("mcp");
        let ctrl_port = control::spawn_control_server(Arc::clone(&st)).unwrap();

        let init_resp = mcp_cli::handle_mcp_line(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#, ctrl_port).unwrap();
        assert!(init_resp.contains("\"koino-labstudio\""));
        assert!(init_resp.contains(state::DAEMON_VERSION));

        assert!(mcp_cli::handle_mcp_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, ctrl_port).is_none());

        let tools_resp = mcp_cli::handle_mcp_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, ctrl_port).unwrap();
        for tool in [
            "koino_status",
            "koino_search_models",
            "koino_inspect_repo",
            "koino_check_vram",
            "koino_configure",
            "koino_apply_connector",
            "koino_start_runtime",
            "koino_stop_runtime",
            "koino_test_inference",
            "koino_open_notebook",
            "koino_attach_session",
            "koino_release_session",
        ] {
            assert!(tools_resp.contains(tool), "missing MCP tool {tool}");
        }

        let release_resp = mcp_cli::handle_mcp_line(
            r#"{"jsonrpc":"2.0","id":30,"method":"tools/call","params":{"name":"koino_release_session","arguments":{}}}"#,
            ctrl_port,
        )
        .unwrap();
        assert!(release_resp.contains("\"isError\":true"));
        let attach_resp = mcp_cli::handle_mcp_line(
            r#"{"jsonrpc":"2.0","id":31,"method":"tools/call","params":{"name":"koino_attach_session","arguments":{"target":"x"}}}"#,
            ctrl_port,
        )
        .unwrap();
        assert!(attach_resp.contains("\"isError\":true"), "offline attach must be refused");

        let st_resp = mcp_cli::handle_mcp_line(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"koino_status","arguments":{}}}"#,
            ctrl_port,
        )
        .unwrap();
        assert!(st_resp.contains("\"isError\":false"));
        assert!(st_resp.contains(state::DAEMON_VERSION));
        assert!(st_resp.contains("hf_token_present"));
        assert!(!st_resp.contains("sk-koino-testkey123456"));

        let vram_resp = mcp_cli::handle_mcp_line(
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"koino_check_vram","arguments":{"gpu_type":"L4","model_vram_gb":17.8,"context_length":32768,"enable_tts":false}}}"#,
            ctrl_port,
        )
        .unwrap();
        assert!(vram_resp.contains("\"isError\":false"));

        let cfg_resp = mcp_cli::handle_mcp_line(
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"koino_configure","arguments":{"gpu_type":"L4","context_length":65536}}}"#,
            ctrl_port,
        )
        .unwrap();
        assert!(cfg_resp.contains("\"isError\":false"));
        let persisted = AppConfig::load_or_create(&st.config_path);
        assert_eq!(persisted.gpu_type, "L4");
        assert_eq!(persisted.context_length, 65536);

        let unconf_resp = mcp_cli::handle_mcp_line(
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"koino_start_runtime","arguments":{"confirmed":false}}}"#,
            ctrl_port,
        )
        .unwrap();
        assert!(unconf_resp.contains("\"isError\":true"));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cli_commands_work_against_control_server() {
        let (st, dir) = isolated_state("cli");
        let ctrl_port = control::spawn_control_server(Arc::clone(&st)).unwrap();
        let port_s = ctrl_port.to_string();

        let (c_st, out_st, _) = mcp_cli::run_cli_command(&["status".into(), "--port".into(), port_s.clone(), "--json".into()]);
        assert_eq!(c_st, 0);
        assert!(out_st.contains(state::DAEMON_VERSION));

        let (c_vr, out_vr, _) = mcp_cli::run_cli_command(&["vram".into(), "--port".into(), port_s.clone(), "--gpu".into(), "T4".into()]);
        assert_eq!(c_vr, 0);
        assert!(out_vr.contains("available_vram_gb"));

        let (c_cf, _, _) = mcp_cli::run_cli_command(&[
            "configure".into(),
            "--port".into(),
            port_s.clone(),
            "--gpu".into(),
            "A100".into(),
            "--ctx".into(),
            "131072".into(),
        ]);
        assert_eq!(c_cf, 0);
        assert_eq!(AppConfig::load_or_create(&st.config_path).gpu_type, "A100");

        let (c_start, _, err_start) = mcp_cli::run_cli_command(&["start".into(), "--port".into(), port_s]);
        assert_ne!(c_start, 0);
        assert!(err_start.contains("confirmation"));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn proxy_auto_failover_routes_to_personal_gpu_when_colab_stopped() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let stub = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let stub_port = stub.local_addr().unwrap().port();
        thread::spawn(move || {
            if let Ok((mut s, _)) = stub.accept() {
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf);
                let body = r#"{"choices":[{"message":{"role":"assistant","content":"FAILOVER_OK"}}]}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(resp.as_bytes());
            }
        });

        let (mut st_arc, dir) = isolated_state("failover");
        let st = Arc::get_mut(&mut st_arc).unwrap();
        st.no_colab.store(false, std::sync::atomic::Ordering::SeqCst);
        let st = st_arc;
        {
            let mut p = st.lab.policy.lock().unwrap();
            p.auto_failover = true;
            p.fallback_order = vec!["personal_gpu".into()];
            p.personal_gpu_url = format!("http://127.0.0.1:{stub_port}");
            p.personal_gpu_model = "local-backup".into();
        }
        let listen_port = proxy::spawn_proxy_listener(Arc::clone(&st), ProxyKind::Llm).unwrap();
        let payload = r#"{"model":"koino-llm","messages":[{"role":"user","content":"hi"}]}"#;
        let req = format!(
            "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1:{listen_port}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            st.gateway_key,
            payload.len()
        );
        let mut client = std::net::TcpStream::connect(("127.0.0.1", listen_port)).unwrap();
        client.write_all(req.as_bytes()).unwrap();
        let mut raw = String::new();
        client.read_to_string(&mut raw).unwrap();
        assert!(raw.contains("X-Koino-Backend: personal_gpu"), "got: {raw}");
        assert!(raw.contains("FAILOVER_OK"), "got: {raw}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn proxy_reuses_keepalive_upstream_connection_across_requests() {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let upstream = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let up_port = upstream.local_addr().unwrap().port();
        let accepted = Arc::new(AtomicUsize::new(0));
        let accepted_srv = Arc::clone(&accepted);

        let srv = thread::spawn(move || {
            let Ok((stream, _)) = upstream.accept() else { return };
            accepted_srv.fetch_add(1, Ordering::SeqCst);
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut writer = stream;
            for idx in 0..2 {
                let mut line = String::new();
                let mut cl = 0usize;
                loop {
                    line.clear();
                    let n = reader.read_line(&mut line).unwrap_or(0);
                    if n == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some((k, v)) = line.split_once(':')
                        && k.eq_ignore_ascii_case("content-length")
                    {
                        cl = v.trim().parse().unwrap_or(0);
                    }
                }
                if cl > 0 {
                    let mut body = vec![0u8; cl];
                    let _ = reader.read_exact(&mut body);
                }
                if idx == 0 {
                    let b = r#"{"choices":[{"message":{"role":"assistant","content":"KA1"}}],"usage":{"prompt_tokens":3,"completion_tokens":2}}"#;
                    let r = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{b}",
                        b.len()
                    );
                    let _ = writer.write_all(r.as_bytes());
                } else {
                    let c1 = "data: {\"choices\":[{\"delta\":{\"content\":\"KA2\"}}]}\n\n";
                    let c2 = "data: [DONE]\n\n";
                    let r = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: keep-alive\r\n\r\n{:x}\r\n{c1}\r\n{:x}\r\n{c2}\r\n0\r\n\r\n",
                        c1.len(),
                        c2.len()
                    );
                    let _ = writer.write_all(r.as_bytes());
                }
                let _ = writer.flush();
            }
        });

        let (st, dir) = isolated_state("keepalive");
        st.config.write().unwrap().llm_upstream_port = up_port;
        st.inner.lock().unwrap().state = state::ServerState::Running;
        st.inner.lock().unwrap().colab_session_key = Some("sess-ka".into());
        let listen_port = proxy::spawn_proxy_listener(Arc::clone(&st), ProxyKind::Llm).unwrap();

        let send = |body: &str| -> String {
            let req = format!(
                "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1:{listen_port}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                st.gateway_key,
                body.len()
            );
            let mut c = std::net::TcpStream::connect(("127.0.0.1", listen_port)).unwrap();
            c.write_all(req.as_bytes()).unwrap();
            let mut out = String::new();
            c.read_to_string(&mut out).unwrap();
            out
        };

        let r1 = send(r#"{"model":"m","messages":[{"role":"user","content":"1"}]}"#);
        let r2 = send(r#"{"model":"m","stream":true,"messages":[{"role":"user","content":"2"}]}"#);
        let _ = srv.join();
        assert!(r1.contains("KA1"), "r1={r1}");
        assert!(r2.contains("KA2"), "r2={r2}");
        assert_eq!(accepted.load(Ordering::SeqCst), 1, "expected 1 reused TCP socket");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn proxy_app_key_x_api_key_auth_usage_and_revoke() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let upstream = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let up_port = upstream.local_addr().unwrap().port();
        let srv = thread::spawn(move || {
            if let Ok((mut s, _)) = upstream.accept() {
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf);
                let b = r#"{"choices":[{"message":{"role":"assistant","content":"APPKEY_OK"}}],"usage":{"prompt_tokens":11,"completion_tokens":7}}"#;
                let r = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}",
                    b.len()
                );
                let _ = s.write_all(r.as_bytes());
            }
        });

        let (st, dir) = isolated_state("appkey");
        st.config.write().unwrap().llm_upstream_port = up_port;
        st.inner.lock().unwrap().state = state::ServerState::Running;
        st.inner.lock().unwrap().colab_session_key = Some("sess-ak".into());
        let (raw_key, rec) = st.api_keys.lock().unwrap().create("Freefall", true, false, false, false, 10, None).unwrap();
        let kid = rec["id"].as_str().unwrap().to_string();

        let llm_port = proxy::spawn_proxy_listener(Arc::clone(&st), ProxyKind::Llm).unwrap();
        let tts_port = proxy::spawn_proxy_listener(Arc::clone(&st), ProxyKind::Tts).unwrap();

        let send = |port: u16, key: &str, body: &str| -> String {
            let req = format!(
                "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-API-Key: {key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let mut c = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            c.write_all(req.as_bytes()).unwrap();
            let mut out = String::new();
            c.read_to_string(&mut out).unwrap();
            out
        };

        let body = r#"{"model":"m","messages":[{"role":"user","content":"hi"}]}"#;
        let tts_resp = send(tts_port, &raw_key, body);
        assert!(tts_resp.starts_with("HTTP/1.1 403"), "got: {tts_resp}");

        let ok_resp = send(llm_port, &raw_key, body);
        assert!(ok_resp.contains("APPKEY_OK"), "got: {ok_resp}");
        let _ = srv.join();

        let pub_list = st.api_keys.lock().unwrap().list_public_json();
        assert_eq!(pub_list["keys"][0]["name"], "Freefall");
        assert_eq!(pub_list["keys"][0]["request_count"], 1);
        assert_eq!(pub_list["keys"][0]["prompt_tokens"], 11);
        assert_eq!(pub_list["keys"][0]["completion_tokens"], 7);

        st.api_keys.lock().unwrap().revoke(&kid).unwrap();
        let rev_resp = send(llm_port, &raw_key, body);
        assert!(rev_resp.starts_with("HTTP/1.1 401"), "got: {rev_resp}");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn extract_colab_bootstrap_error_surfaces_sanitized_koino_error() {
        let stdout = "\
KOINO_STAGE loading\n\
KOINO_DIAG Primary llama-server failed (rc=1): GGML_ASSERT(false) failed\n\
KOINO_DIAG Retrying llama-server in safe compatibility mode...\n\
KOINO_ERROR llama-server failed (rc=1): unknown projector type gemma4uv token=sk-koino-deadbeef123456\n";
        let stderr = "RuntimeError: KOINO bootstrap failed\n";
        let (msg, diags) = colab_runtime::extract_bootstrap_error(stdout, stderr);
        assert!(msg.starts_with("Colab bootstrap failed: llama-server failed (rc=1):"), "msg={msg}");
        assert!(msg.contains("gemma4uv"), "msg={msg}");
        assert!(!msg.contains("sk-koino-deadbeef123456"), "secret leaked: {msg}");
        assert_eq!(diags.len(), 2);
        assert!(diags[0].contains("GGML_ASSERT"));

        let (fallback, d2) = colab_runtime::extract_bootstrap_error("", "RuntimeError: KOINO bootstrap failed\n");
        assert_eq!(fallback, "Remote Colab bootstrap failed. Check hardware, context and model access.");
        assert!(d2.is_empty());
    }
}
