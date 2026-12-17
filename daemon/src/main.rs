mod colab_runtime;
mod config;
mod connectors;
mod control;
mod json_util;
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

    colab_runtime::inspect_prerequisites(&state);
    connectors::refresh_connectors(&state);
    state.push_log(&format!(
        "KOINO labstudio v{} daemon started (PID {}, LLM :{}, TTS :{}, Control :{}).",
        state::DAEMON_VERSION,
        std::process::id(),
        cfg.llm_listen_port,
        cfg.tts_listen_port,
        cfg.control_port
    ));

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
    }

    #[test]
    fn config_roundtrip_and_sanitization_are_portable() {
        let (st, dir) = isolated_state("cfg");
        {
            let mut cfg = st.config.write().unwrap();
            cfg.language = "fr".to_string();
            cfg.gpu_type = "L4".to_string();
            cfg.context_length = 65536;
            cfg.model_repo = models_hub::normalize_hf_repo_input("https://huggingface.co/huihui-ai/Qwen3-14B-abliterated");
            cfg.save(&st.config_path).unwrap();
        }
        let reloaded = AppConfig::load_or_create(&st.config_path);
        assert_eq!(reloaded.language, "fr");
        assert_eq!(reloaded.gpu_type, "L4");
        assert_eq!(reloaded.model_repo, "huihui-ai/Qwen3-14B-abliterated");

        let clean = state::sanitize_text("Header Authorization: Bearer supersecret123 and hf_abcXYZ987654 and sk-koino-123456");
        assert!(!clean.contains("supersecret123"));
        assert!(!clean.contains("hf_abcXYZ987654"));
        assert!(!clean.contains("sk-koino-123456"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn connectors_include_all_agents_and_preserve_hermes_yaml() {
        let cfg = AppConfig::default();
        let list = connectors::build_connectors(&cfg, "sk-koino-demo");
        let ids: Vec<&str> = list.iter().map(|c| c.id.as_str()).collect();
        assert!(ids.contains(&"hermes"));
        assert!(ids.contains(&"claude_code"));
        assert!(ids.contains(&"antigravity"));
        assert!(ids.contains(&"openai_universal"));
        assert!(ids.contains(&"chatgpt"));

        let merged = connectors::merge_hermes_yaml("existing_key: preserve_me\n", &cfg, "sk-koino-demo");
        assert!(merged.contains("existing_key: preserve_me"));
        assert!(merged.contains("127.0.0.1:18080/v1"));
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
        c1.write_all(format!("POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nUser-Agent: hermes-agent/1.0\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", b1.len(), b1).as_bytes()).unwrap();
        let mut r1 = String::new();
        c1.read_to_string(&mut r1).unwrap();
        assert!(r1.contains("[DONE]"));

        thread::sleep(Duration::from_millis(40));
        let mut c2 = TcpStream::connect(("127.0.0.1", llm_port)).unwrap();
        let b2 = r#"{"model":"koino-llm","stream":false}"#;
        c2.write_all(format!("POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", b2.len(), b2).as_bytes()).unwrap();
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

        // Verify unconfirmed billable start is rejected
        let ctrl_port = control::spawn_control_server(Arc::clone(&st)).unwrap();
        let mut sc = TcpStream::connect(("127.0.0.1", ctrl_port)).unwrap();
        let sb = r#"{"confirmed":false}"#;
        sc.write_all(format!("POST /runtime/start HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", sb.len(), sb).as_bytes()).unwrap();
        let mut sr = String::new();
        sc.read_to_string(&mut sr).unwrap();
        assert!(sr.contains("400 Bad Request"));

        let _ = std::fs::remove_dir_all(dir);
    }
}
