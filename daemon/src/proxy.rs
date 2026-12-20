use crate::json_util::parse_json;
use crate::state::SharedState;
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

const POOL_MAX_IDLE_PER_PORT: usize = 4;
const POOL_IDLE_TTL: Duration = Duration::from_secs(45);

fn upstream_pool() -> &'static Mutex<HashMap<u16, Vec<(TcpStream, Instant)>>> {
    static POOL: OnceLock<Mutex<HashMap<u16, Vec<(TcpStream, Instant)>>>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn clear_upstream_pool() {
    if let Ok(mut map) = upstream_pool().lock() {
        map.clear();
    }
}

fn checkout_upstream(port: u16) -> Option<TcpStream> {
    loop {
        let candidate = {
            let mut map = upstream_pool().lock().ok()?;
            map.get_mut(&port).and_then(|v| v.pop())
        }?;
        let (stream, stored_at) = candidate;
        if stored_at.elapsed() >= POOL_IDLE_TTL {
            let _ = stream.shutdown(Shutdown::Both);
            continue;
        }
        let _ = stream.set_nonblocking(true);
        let alive = matches!(stream.peek(&mut [0u8; 1]), Err(ref e) if e.kind() == ErrorKind::WouldBlock);
        let _ = stream.set_nonblocking(false);
        if alive {
            let _ = stream.set_nodelay(true);
            return Some(stream);
        }
        let _ = stream.shutdown(Shutdown::Both);
    }
}

fn checkin_upstream(port: u16, stream: TcpStream) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(None);
    if let Ok(mut map) = upstream_pool().lock() {
        let list = map.entry(port).or_default();
        list.retain(|(_, ts)| ts.elapsed() < POOL_IDLE_TTL);
        if list.len() < POOL_MAX_IDLE_PER_PORT {
            list.push((stream, Instant::now()));
        } else {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

fn can_keep_alive_request(initial_buf: &[u8]) -> Option<usize> {
    let hdr_end = find_header_end(initial_buf)?;
    let head = String::from_utf8_lossy(&initial_buf[..hdr_end]);
    let mut lines = head.split("\r\n");
    let first = lines.next()?;
    if !first.contains("HTTP/1.1") {
        return None;
    }
    let mut content_len: usize = 0;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            if key.eq_ignore_ascii_case("transfer-encoding") {
                return None;
            }
            if key.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().ok()?;
            }
        }
    }
    if content_len > 8 * 1024 * 1024 {
        return None;
    }
    Some(hdr_end + content_len)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ProxyKind {
    Llm,
    Tts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestIntent {
    HealthOrDiscovery,
    Inference,
}

#[allow(dead_code)]
pub fn classify_http_request(raw_head: &[u8]) -> RequestIntent {
    let (intent, _, _) = extract_request_meta(raw_head);
    intent
}

fn extract_request_meta(raw_head: &[u8]) -> (RequestIntent, String, String) {
    let head = String::from_utf8_lossy(raw_head);
    let mut lines = head.lines();
    let first_line = lines.next().unwrap_or("").trim();
    if first_line.is_empty() {
        return (RequestIntent::HealthOrDiscovery, "/".to_string(), "AI Client".to_string());
    }
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_ascii_uppercase();
    let path_full = parts.next().unwrap_or("/");
    let path = path_full.split('?').next().unwrap_or("/").to_string();

    let mut client = "OpenAI Client".to_string();
    for line in lines {
        if line.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("x-title") && !val.is_empty() {
                client = normalize_client_name(val);
                break;
            } else if key.eq_ignore_ascii_case("user-agent") && !val.is_empty() {
                client = normalize_client_name(val);
            }
        }
    }

    if matches!(method.as_str(), "HEAD" | "OPTIONS") {
        return (RequestIntent::HealthOrDiscovery, path, client);
    }
    if method == "GET"
        && matches!(
            path.as_str(),
            "/" | "/health" | "/v1" | "/v1/models" | "/metrics" | "/status" | "/favicon.ico"
        )
    {
        return (RequestIntent::HealthOrDiscovery, path, client);
    }
    if method == "POST" {
        return (RequestIntent::Inference, path, client);
    }
    (RequestIntent::HealthOrDiscovery, path, client)
}

fn normalize_client_name(raw: &str) -> String {
    let low = raw.to_ascii_lowercase();
    if low.contains("hermes") {
        "Hermes Agent".to_string()
    } else if low.contains("cursor") {
        "Cursor".to_string()
    } else if low.contains("claude") {
        "Claude Code".to_string()
    } else if low.contains("open-webui") || low.contains("openwebui") {
        "Open WebUI".to_string()
    } else if low.contains("antigravity") {
        "Antigravity".to_string()
    } else if low.contains("openai") || low.contains("httpx") || low.contains("python") {
        "AI Agent (OpenAI SDK)".to_string()
    } else if low.contains("curl") {
        "curl / Local".to_string()
    } else {
        raw.split(['/', ' ']).next().unwrap_or("Client").chars().take(26).collect()
    }
}

pub fn spawn_proxy_listener(state: Arc<SharedState>, kind: ProxyKind) -> std::io::Result<u16> {
    let listen_port = {
        let cfg = state.config.read().expect("config");
        match kind {
            ProxyKind::Llm => cfg.llm_listen_port,
            ProxyKind::Tts => cfg.tts_listen_port,
        }
    };
    let listener = TcpListener::bind(("127.0.0.1", listen_port))?;
    let bound_port = listener.local_addr()?.port();
    thread::spawn(move || {
        for incoming in listener.incoming() {
            let Ok(client) = incoming else {
                continue;
            };
            let st = Arc::clone(&state);
            thread::spawn(move || handle_client(client, st, kind));
        }
    });
    Ok(bound_port)
}

fn handle_client(mut client: TcpStream, state: Arc<SharedState>, kind: ProxyKind) {
    let received=Instant::now();
    let _=client.set_nodelay(true);
    let _ = client.set_read_timeout(Some(Duration::from_secs(5)));
    let mut initial_buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    while initial_buf.len() < 16_384 {
        match client.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                initial_buf.extend_from_slice(&tmp[..n]);
                if find_header_end(&initial_buf).is_some() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let _ = client.set_read_timeout(None);

    let (intent, endpoint, detected_client_name) = extract_request_meta(&initial_buf);
    if initial_buf.is_empty() { return; }
    let provided_token = find_header_end(&initial_buf).and_then(|end| {
        let head = String::from_utf8_lossy(&initial_buf[..end]).into_owned();
        let mut x_api_key: Option<String> = None;
        for line in head.lines().skip(1) {
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim();
                let val = v.trim();
                if key.eq_ignore_ascii_case("authorization")
                    && let Some(tok) = val.strip_prefix("Bearer ")
                {
                    return Some(tok.trim().to_string());
                }
                if key.eq_ignore_ascii_case("x-api-key") && !val.is_empty() {
                    x_api_key = Some(val.to_string());
                }
            }
        }
        x_api_key
    });
    let is_tts = kind == ProxyKind::Tts;
    let auth_outcome = match provided_token.as_deref() {
        Some(tok) => state
            .api_keys
            .lock()
            .unwrap()
            .authenticate(tok, &state.gateway_key, is_tts),
        None => crate::api_keys::AuthOutcome::Unauthorized,
    };
    let (authorized, api_key_id, client_name, key_allow_wake, key_allow_external) = match auth_outcome {
        crate::api_keys::AuthOutcome::Primary => (true, None, detected_client_name, true, true),
        crate::api_keys::AuthOutcome::AppKey {
            id,
            name,
            allow_wake,
            allow_external_failover,
        } => (true, Some(id), name, allow_wake, allow_external_failover),
        crate::api_keys::AuthOutcome::Forbidden(reason) => {
            let body = serde_json::json!({"error": {"message": reason}}).to_string();
            let resp = format!(
                "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = client.write_all(resp.as_bytes());
            return;
        }
        crate::api_keys::AuthOutcome::RateLimited => {
            let body = r#"{"error":{"message":"API key rate limit exceeded"}}"#;
            let resp = format!(
                "HTTP/1.1 429 Too Many Requests\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = client.write_all(resp.as_bytes());
            return;
        }
        crate::api_keys::AuthOutcome::Unauthorized => (false, None, detected_client_name, false, false),
    };
    if !authorized && endpoint == "/health" && initial_buf.starts_with(b"GET ") {
        // Never forward anonymous traffic or append a private upstream credential.
        let g=state.inner.lock().unwrap();
        let ready=match kind {ProxyKind::Llm=>g.llm_online,ProxyKind::Tts=>g.tts_online};
        drop(g);
        if ready{let _=client.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: 15\r\n\r\n{\"status\":\"ok\"}");}
        else {write_503(&mut client,r#"{"status":"offline"}"#)}
        return;
    }
    if !authorized {
        let _ = client.write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    let _=client.set_write_timeout(Some(Duration::from_secs(60)));
    let channel = match kind {
        ProxyKind::Llm => "text",
        ProxyKind::Tts => "voice",
    };

    let cfg = state.config.read().expect("config").clone();
    let route=if endpoint=="/v1/chat/completions"{
        match crate::engines::route(&state,&mut client,&mut initial_buf){
            Ok(r)=>r,
            Err(_)=>{write_503(&mut client,r#"{"error":"No authorized route"}"#);return}
        }
    }else{None};
    let local=route.as_ref().map(|r|r.local).unwrap_or(cfg.execution_mode=="mac_local");
    let upstream_port = match kind {
        ProxyKind::Llm => {
            if local {
                11434
            } else {
                cfg.llm_upstream_port
            }
        }
        ProxyKind::Tts => cfg.tts_upstream_port,
    };
    let upstream_addr: SocketAddr = ([127, 0, 0, 1], upstream_port).into();

    let privacy_local_only = !key_allow_external || find_header_end(&initial_buf).is_some_and(|end| {
        String::from_utf8_lossy(&initial_buf[..end]).lines().any(|line| {
            line.split_once(':').is_some_and(|(k, v)| {
                k.eq_ignore_ascii_case("x-koino-privacy") && v.trim().eq_ignore_ascii_case("local")
            })
        })
    });

    let admission=Instant::now();
    let _admission=if intent==RequestIntent::Inference{
        match crate::lab::admit_with_wake(&state,&client,&client_name,local,key_allow_wake){
            Ok(permit)=>Some(permit),
            Err(msg)=>{
                if kind == ProxyKind::Llm
                    && try_auto_failover(&state, &mut client, &mut initial_buf, privacy_local_only)
                {
                    return;
                }
                write_503(&mut client,&serde_json::json!({"error":{"message":msg}}).to_string());return
            }
        }
    }else{None};
    let session_key = state.inner.lock().expect("state").colab_session_key.clone();
    let auth_bearer = if !local {
        if let Some(sk) = session_key {
            sk
        } else if state.no_colab.load(std::sync::atomic::Ordering::SeqCst) {
            "fixture".to_string()
        } else {
            if kind == ProxyKind::Llm
                && intent == RequestIntent::Inference
                && try_auto_failover(&state, &mut client, &mut initial_buf, privacy_local_only)
            {
                return;
            }
            write_503(&mut client, r#"{"error":"No authenticated upstream"}"#);
            return;
        }
    } else {
        "local".to_string()
    };

    let dialing = Instant::now();
    if let Some(needed) = can_keep_alive_request(&initial_buf) {
        if initial_buf.len() < needed {
            let mut extra = vec![0u8; needed - initial_buf.len()];
            let _ = client.set_read_timeout(Some(Duration::from_secs(10)));
            if client.read_exact(&mut extra).is_err() {
                let _ = client.shutdown(Shutdown::Both);
                return;
            }
            let _ = client.set_read_timeout(None);
            initial_buf.extend_from_slice(&extra);
        }
        let forward_buf = rewrite_upstream_auth_with_mode(&initial_buf[..needed], &auth_bearer, true);
        let ok = pipe_keepalive(
            &mut client,
            upstream_port,
            upstream_addr,
            &forward_buf,
            Arc::clone(&state),
            intent == RequestIntent::Inference,
            channel,
            &client_name,
            api_key_id.as_deref(),
            &endpoint,
            [received, admission, dialing],
        );
        if !ok {
            if kind == ProxyKind::Llm
                && intent == RequestIntent::Inference
                && try_auto_failover(&state, &mut client, &mut initial_buf, privacy_local_only)
            {
                return;
            }
            write_503(&mut client, r#"{"status":"unavailable"}"#);
        }
        return;
    }

    let forward_buf = rewrite_upstream_auth_with_mode(&initial_buf, &auth_bearer, false);
    match TcpStream::connect_timeout(&upstream_addr, Duration::from_secs(2)) {
        Ok(mut upstream) => {
            let _ = upstream.set_nodelay(true);
            let _ = upstream.set_read_timeout(Some(Duration::from_secs(1200)));
            if intent == RequestIntent::Inference {
                state.touch_activity();
            }
            if !forward_buf.is_empty() && upstream.write_all(&forward_buf).is_err() {
                let _ = client.shutdown(Shutdown::Both);
                return;
            }
            pipe_bidirectional(
                client,
                upstream,
                state,
                intent == RequestIntent::Inference,
                channel,
                &client_name,
                api_key_id.as_deref(),
                &endpoint,
                [received, admission, dialing],
            );
        }
        Err(_) => {
            if kind == ProxyKind::Llm
                && intent == RequestIntent::Inference
                && try_auto_failover(&state, &mut client, &mut initial_buf, privacy_local_only)
            {
                return;
            }
            write_503(&mut client, r#"{"status":"unavailable"}"#);
        }
    }
}

fn try_auto_failover(
    state: &Arc<SharedState>,
    client: &mut TcpStream,
    initial_buf: &mut Vec<u8>,
    privacy_local_only: bool,
) -> bool {
    let Some(target) = crate::engines::select_failover(state, privacy_local_only) else {
        return false;
    };
    let Some(hdr_end) = find_header_end(initial_buf) else {
        return false;
    };
    let head = String::from_utf8_lossy(&initial_buf[..hdr_end]).into_owned();
    let content_len = head
        .lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse::<usize>().ok())
        .unwrap_or(0);
    if content_len > 8 * 1024 * 1024 {
        return false;
    }
    let needed = hdr_end + content_len;
    if initial_buf.len() < needed {
        let mut extra = vec![0u8; needed - initial_buf.len()];
        let _ = client.set_read_timeout(Some(Duration::from_secs(10)));
        if client.read_exact(&mut extra).is_err() {
            return false;
        }
        let _ = client.set_read_timeout(None);
        initial_buf.extend_from_slice(&extra);
    }
    let body_bytes = &initial_buf[hdr_end..needed.min(initial_buf.len())];
    match target {
        crate::engines::BackendTarget::MacLocal { port, model } => {
            let rewritten = crate::engines::rewrite_json_model_in_request(&initial_buf[..needed.min(initial_buf.len())], &model);
            let fwd = rewrite_upstream_auth(&rewritten, "local");
            let addr: SocketAddr = ([127, 0, 0, 1], port).into();
            let Ok(mut upstream) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) else {
                return false;
            };
            let _ = upstream.set_nodelay(true);
            let _ = upstream.set_read_timeout(Some(Duration::from_secs(300)));
            if upstream.write_all(&fwd).is_err() {
                return false;
            }
            let mut resp_buf = Vec::new();
            let _ = upstream.take(16 * 1024 * 1024).read_to_end(&mut resp_buf);
            let resp_with_hdr = if let Some(split) = find_header_end(&resp_buf) {
                let mut out = resp_buf[..split - 2].to_vec();
                out.extend_from_slice(b"X-Koino-Backend: mac_local\r\n\r\n");
                out.extend_from_slice(&resp_buf[split..]);
                out
            } else {
                resp_buf
            };
            let _ = client.write_all(&resp_with_hdr);
            let _ = client.flush();
            state.push_log(&format!("Smart Router failover -> mac_local ({model} on :{port})"));
            true
        }
        crate::engines::BackendTarget::PersonalGpu { url, model } => {
            let key = crate::config::read_local_secret(&state.data_dir, "personal_gpu_key");
            if crate::engines::forward_fallback_via_curl(&state.data_dir, client, &url, key.as_deref(), &model, body_bytes, "personal_gpu").is_ok() {
                state.push_log(&format!("Smart Router failover -> personal_gpu ({model})"));
                true
            } else {
                false
            }
        }
        crate::engines::BackendTarget::ExternalApi { url, model } => {
            let key = crate::config::read_local_secret(&state.data_dir, "external_api_key");
            if crate::engines::forward_fallback_via_curl(&state.data_dir, client, &url, key.as_deref(), &model, body_bytes, "external_api").is_ok() {
                state.push_log(&format!("Smart Router failover -> external_api ({model})"));
                true
            } else {
                false
            }
        }
    }
}

pub(crate) fn rewrite_upstream_auth(raw: &[u8], session_key: &str) -> Vec<u8> {
    rewrite_upstream_auth_with_mode(raw, session_key, false)
}

pub(crate) fn rewrite_upstream_auth_with_mode(raw: &[u8], session_key: &str, keep_alive: bool) -> Vec<u8> {
    let Some(hdr_end) = find_header_end(raw) else {
        return raw.to_vec();
    };
    let head = String::from_utf8_lossy(&raw[..hdr_end]);
    let mut lines: Vec<String> = Vec::new();
    let mut replaced = false;
    for line in head.split("\r\n") {
        if line.is_empty() {
            continue;
        }
        let low = line.to_ascii_lowercase();
        if low.starts_with("authorization:") {
            lines.push(format!("Authorization: Bearer {session_key}"));
            replaced = true;
        } else if low.starts_with("connection:") || low.starts_with("keep-alive:") {
            continue;
        } else {
            lines.push(line.to_string());
        }
    }
    lines.push(if keep_alive {
        "Connection: keep-alive".to_string()
    } else {
        "Connection: close".to_string()
    });
    if !replaced && !lines.is_empty() {
        lines.push(format!("Authorization: Bearer {session_key}"));
    }
    let mut out = lines.join("\r\n").into_bytes();
    out.extend_from_slice(b"\r\n\r\n");
    out.extend_from_slice(&raw[hdr_end..]);
    out
}

fn write_503(client: &mut TcpStream, body: &str) {
    let resp = format!(
        "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = client.write_all(resp.as_bytes());
    let _ = client.flush();
    let _ = client.shutdown(Shutdown::Both);
}

struct ActiveInferenceGuard {
    state: Arc<SharedState>,
    channel: String,
    client_name: String,
    api_key_id: Option<String>,
    endpoint: String,
    started: Instant,
    inspector: ResponseTokenInspector,
    finished: bool,
}

impl ActiveInferenceGuard {
    fn new(state: Arc<SharedState>, channel: &str, client_name: &str, api_key_id: Option<&str>, endpoint: &str) -> Self {
        state.begin_inference_request(channel, client_name, endpoint);
        Self {
            state,
            channel: channel.to_string(),
            client_name: client_name.to_string(),
            api_key_id: api_key_id.map(str::to_string),
            endpoint: endpoint.to_string(),
            started: Instant::now(),
            inspector: ResponseTokenInspector::new(),
            finished: false,
        }
    }

    fn complete(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        let duration_ms = self.started.elapsed().as_millis().max(1) as u64;
        let metrics = self.inspector.finalize(duration_ms);
        let i=&self.inspector;
        let [arrival,queue,dial]=i.stages;
        let mut log=self.state.lab.history.lock().unwrap();
        log.push_front(serde_json::json!({"at":crate::state::unix_now(),"client":self.client_name,"channel":self.channel,
            "status":metrics.status_code,"receive_ms":(queue-arrival).as_millis(),"wait_ms":(dial-queue).as_millis(),
            "upstream_connect_ms":i.upstream.saturating_duration_since(dial).as_millis(),"prompt_ms":i.prompt_ms,
            "ttft_ms":i.first,"visible_ms":i.visible,"total_ms":arrival.elapsed().as_millis(),"cached":i.cached,
            "prompt":metrics.prompt_tokens,"completion":metrics.completion_tokens,"reasoning":i.reason,
            "drafted":i.drafted,"accepted":i.accepted,"native_tps":(i.predicted_per_second_tenths>0).then_some(i.predicted_per_second_tenths as f64/10.)}));
        log.truncate(100);drop(log);
        if let Some(ref kid) = self.api_key_id {
            self.state
                .api_keys
                .lock()
                .unwrap()
                .record_usage(kid, metrics.prompt_tokens, metrics.completion_tokens);
        }
        self.state.finish_inference_request(
            &self.channel,
            &self.client_name,
            &self.endpoint,
            metrics.status_code,
            metrics.prompt_tokens,
            metrics.completion_tokens,
            metrics.tokens_per_second_tenths,
            duration_ms,
        );
    }
}

impl Drop for ActiveInferenceGuard {
    fn drop(&mut self) {
        self.complete();
    }
}

struct ExtractedMetrics {
    status_code: u16,
    prompt_tokens: u64,
    completion_tokens: u64,
    tokens_per_second_tenths: u64,
}

struct ResponseTokenInspector {
    headers_done: bool,
    header_buf: Vec<u8>,
    status_code: u16,
    is_sse: bool,
    is_chunked: bool,
    content_length: Option<usize>,
    body_bytes_seen: usize,
    line_buf: Vec<u8>,
    chunks: Vec<u8>,
    stages:[Instant;3], upstream:Instant,
    first:Option<u64>, visible:Option<u64>,prompt_ms:Option<f64>,cached:Option<u64>,reason:Option<u64>,
    accepted:Option<u64>,drafted:Option<u64>,
    json_buf: Vec<u8>,
    streaming_deltas: u64,
    prompt_tokens: u64,
    completion_tokens: u64,
    predicted_per_second_tenths: u64,
    upstream_wants_close: bool,
    response_complete: bool,
}

impl ResponseTokenInspector {
    fn new() -> Self {
        Self {
            headers_done: false,
            header_buf: Vec::with_capacity(1024),
            status_code: 200,
            is_sse: false,
            is_chunked: false,
            content_length: None,
            body_bytes_seen: 0,
            line_buf: Vec::new(),chunks:Vec::new(),stages:[Instant::now();3],upstream:Instant::now(),
            first:None,visible:None,prompt_ms:None,cached:None,reason:None,accepted:None,drafted:None,
            json_buf: Vec::with_capacity(4096),
            streaming_deltas: 0,
            prompt_tokens: 0,
            completion_tokens: 0,
            predicted_per_second_tenths: 0,
            upstream_wants_close: false,
            response_complete: false,
        }
    }

    fn feed(&mut self, chunk: &[u8], state: &Arc<SharedState>) {
        if !self.headers_done {
            self.header_buf.extend_from_slice(chunk);
            if let Some(pos) = find_header_end(&self.header_buf) {
                let head = String::from_utf8_lossy(&self.header_buf[..pos]).into_owned();
                self.parse_headers(&head);
                let tail = self.header_buf[pos..].to_vec();
                self.header_buf.clear();
                self.headers_done = true;
                if !tail.is_empty() {
                    self.feed_body(&tail, state);
                }
            }
            return;
        }
        self.feed_body(chunk, state);
    }

    fn parse_headers(&mut self, head: &str) {
        let mut lines = head.lines();
        if let Some(status_line) = lines.next()
            && let Some(code_str) = status_line.split_whitespace().nth(1)
            && let Ok(code) = code_str.parse::<u16>()
        {
            self.status_code = code;
        }
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim();
                let val = v.trim();
                if key.eq_ignore_ascii_case("content-type") && val.to_ascii_lowercase().contains("text/event-stream") {
                    self.is_sse = true;
                } else if key.eq_ignore_ascii_case("transfer-encoding") && val.to_ascii_lowercase().contains("chunked") {
                    self.is_chunked = true;
                } else if key.eq_ignore_ascii_case("content-length")
                    && let Ok(len) = val.parse::<usize>()
                {
                    self.content_length = Some(len);
                } else if key.eq_ignore_ascii_case("connection")
                    && val.to_ascii_lowercase().contains("close")
                {
                    self.upstream_wants_close = true;
                }
            }
        }
    }

    fn feed_body(&mut self, body_chunk: &[u8], state: &Arc<SharedState>) {
        if self.is_chunked {
            self.chunks.extend_from_slice(body_chunk);
            loop {
                let Some(i)=self.chunks.windows(2).position(|w|w==b"\r\n") else{break};
                let Ok(n)=usize::from_str_radix(String::from_utf8_lossy(&self.chunks[..i]).split(';').next().unwrap().trim(),16) else{break};
                if n>4194304 {self.chunks.clear();return}
                if self.chunks.len()<i+4+n{break}
                let content=self.chunks[i+2..i+2+n].to_vec();
                self.chunks.drain(..i+4+n);
                if n==0{self.response_complete=true;break}
                self.payload(&content,state);
            }
            if self.chunks.len()>4194304{self.chunks.clear()}
        }else{self.payload(body_chunk,state)}
    }
    fn payload(&mut self,bytes:&[u8],state:&Arc<SharedState>){
        self.body_bytes_seen+=bytes.len();
        if self.is_sse{
            self.line_buf.extend_from_slice(bytes);
            while let Some(n)=self.line_buf.iter().position(|b|*b==10){
                let row:Vec<_>=self.line_buf.drain(..=n).collect();
                if let Some(txt)=String::from_utf8_lossy(&row).trim().strip_prefix("data:"){
                    if txt.trim()=="[DONE]"{self.response_complete=true}
                    else{self.inspect_json_fragment(txt.trim(),state)}
                }
            }
            if self.line_buf.len()>1048576{self.line_buf.clear()}
        }else if self.json_buf.len()+bytes.len()<=4194304{self.json_buf.extend_from_slice(bytes)}
        if self.content_length.is_some_and(|n|self.body_bytes_seen>=n){self.response_complete=true}
    }

    fn inspect_json_fragment(&mut self, json_str: &str, state: &Arc<SharedState>) {
        let Ok(val) = parse_json(json_str) else {
            return;
        };
        if let Some(choices) = val.get("choices").and_then(|v| v.as_array())
            && let Some(first) = choices.first()
            && let Some(delta) = first.get("delta")
        {
            let has_content = delta.get("content").and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty());
            let has_reasoning = delta.get("reasoning_content").or_else(||delta.get("reasoning")).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty());
            if has_content || has_reasoning || delta.get("tool_calls").and_then(|v|v.as_array()).is_some_and(|v|!v.is_empty()) {
                let ms=self.stages[0].elapsed().as_millis() as u64;
                self.first.get_or_insert(ms);
                if has_content{self.visible.get_or_insert(ms);}
                self.streaming_deltas += 1;
            }
        }
        self.extract_usage_and_timings(&val);
        if self.completion_tokens>0{state.update_inflight_tokens(self.completion_tokens)}
    }

    fn extract_usage_and_timings(&mut self, val: &crate::json_util::JsonValue) {
        if let Some(usage) = val.get("usage") {
            self.cached=usage.get("prompt_tokens_details").and_then(|d|d.get("cached_tokens")).and_then(|n|n.as_u64()).or(self.cached);
            self.reason=usage.get("completion_tokens_details").and_then(|d|d.get("reasoning_tokens")).and_then(|n|n.as_u64()).or(self.reason);
            if let Some(pt) = usage.get("prompt_tokens").and_then(|v| v.as_u64()) {
                self.prompt_tokens = pt;
            }
            if let Some(ct) = usage.get("completion_tokens").and_then(|v| v.as_u64()) {
                self.completion_tokens = ct;
            }
        }
        if let Some(timings) = val.get("timings") {
            self.cached=timings.get("cache_n").and_then(|n|n.as_u64()).or(self.cached);
            self.prompt_ms=timings.get("prompt_ms").and_then(|n|n.as_f64()).or(self.prompt_ms);
            self.drafted=timings.get("draft_n").and_then(|n|n.as_u64()).or(self.drafted);
            self.accepted=timings.get("draft_n_accepted").and_then(|n|n.as_u64()).or(self.accepted);
            if self.prompt_tokens == 0
                && let Some(pn) = timings.get("prompt_n").and_then(|v| v.as_u64())
            {
                self.prompt_tokens = pn;
            }
            if self.completion_tokens == 0
                && let Some(cn) = timings.get("predicted_n").and_then(|v| v.as_u64())
            {
                self.completion_tokens = cn;
            }
            if let Some(tps) = timings.get("predicted_per_second").and_then(|v| v.as_f64())
                && tps > 0.0
            {
                self.predicted_per_second_tenths = (tps * 10.0).round() as u64;
            }
        }
    }

    fn finalize(&mut self, duration_ms: u64) -> ExtractedMetrics {
        if !self.is_sse && !self.json_buf.is_empty() {
            let raw = String::from_utf8_lossy(&self.json_buf);
            if let Some(start) = raw.find('{')
                && let Some(end) = raw.rfind('}')
                && end >= start
                && let Ok(val) = parse_json(&raw[start..=end])
            {
                self.extract_usage_and_timings(&val);
            }
        } else if self.is_sse && !String::from_utf8_lossy(&self.line_buf).trim().is_empty() {
            let line = String::from_utf8_lossy(&self.line_buf).trim().to_string();
            if let Some(payload) = line.strip_prefix("data:") {
                let data = payload.trim();
                if data != "[DONE]" && !data.is_empty()
                    && let Ok(val) = parse_json(data)
                {
                    self.extract_usage_and_timings(&val);
                }
            }
        }

        let completion = self.completion_tokens;
        let tps_tenths = if self.predicted_per_second_tenths > 0 {
            self.predicted_per_second_tenths
        } else if completion > 0 && duration_ms > 0 {
            ((completion as f64 / (duration_ms as f64 / 1000.0)) * 10.0).round() as u64
        } else {
            0
        };

        ExtractedMetrics {
            status_code: self.status_code,
            prompt_tokens: self.prompt_tokens,
            completion_tokens: completion,
            tokens_per_second_tenths: tps_tenths,
        }
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4)
}

#[allow(clippy::too_many_arguments)]
fn pipe_keepalive(
    client: &mut TcpStream,
    upstream_port: u16,
    upstream_addr: SocketAddr,
    forward_buf: &[u8],
    state: Arc<SharedState>,
    track_inference: bool,
    channel: &str,
    client_name: &str,
    api_key_id: Option<&str>,
    endpoint: &str,
    stages: [Instant; 3],
) -> bool {
    let mut from_pool = true;
    let mut upstream = match checkout_upstream(upstream_port) {
        Some(s) => s,
        None => {
            from_pool = false;
            match TcpStream::connect_timeout(&upstream_addr, Duration::from_secs(2)) {
                Ok(s) => s,
                Err(_) => return false,
            }
        }
    };

    for attempt in 0..2 {
        let _ = upstream.set_nodelay(true);
        let _ = upstream.set_read_timeout(Some(Duration::from_secs(1200)));
        if upstream.write_all(forward_buf).is_err() {
            let _ = upstream.shutdown(Shutdown::Both);
            if from_pool && attempt == 0 {
                from_pool = false;
                if let Ok(fresh) = TcpStream::connect_timeout(&upstream_addr, Duration::from_secs(2)) {
                    upstream = fresh;
                    continue;
                }
            }
            return false;
        }
        if track_inference {
            state.touch_activity();
        }

        let mut buf = [0u8; 4096];
        let mut first_bytes_read = false;
        let mut retry_fresh = false;
        let mut inspector = ResponseTokenInspector::new();
        inspector.stages = stages;
        let mut guard_opt = if track_inference {
            let mut guard = ActiveInferenceGuard::new(Arc::clone(&state), channel, client_name, api_key_id, endpoint);
            guard.inspector.stages = stages;
            Some(guard)
        } else {
            None
        };
        let mut reusable = false;

        loop {
            match upstream.read(&mut buf) {
                Ok(0) => {
                    if !first_bytes_read && from_pool && attempt == 0 {
                        retry_fresh = true;
                    }
                    break;
                }
                Ok(n) => {
                    first_bytes_read = true;
                    // Deliver bytes to Hermes BEFORE running JSON telemetry parsing/mutex work.
                    if client.write_all(&buf[..n]).is_err() {
                        break;
                    }
                    let _ = client.flush();
                    let done = if let Some(ref mut g) = guard_opt {
                        g.inspector.feed(&buf[..n], &state);
                        if g.inspector.response_complete {
                            reusable = !g.inspector.upstream_wants_close
                                && ((g.inspector.is_chunked && g.inspector.chunks.is_empty())
                                    || g.inspector
                                        .content_length
                                        .is_some_and(|cl| g.inspector.body_bytes_seen == cl));
                            true
                        } else {
                            false
                        }
                    } else {
                        inspector.feed(&buf[..n], &state);
                        if inspector.response_complete {
                            reusable = !inspector.upstream_wants_close
                                && ((inspector.is_chunked && inspector.chunks.is_empty())
                                    || inspector
                                        .content_length
                                        .is_some_and(|cl| inspector.body_bytes_seen == cl));
                            true
                        } else {
                            false
                        }
                    };
                    if done {
                        break;
                    }
                }
                Err(_) => break,
            }
        }

        if retry_fresh {
            if let Some(mut g) = guard_opt {
                g.complete();
            }
            let _ = upstream.shutdown(Shutdown::Both);
            from_pool = false;
            if let Ok(fresh) = TcpStream::connect_timeout(&upstream_addr, Duration::from_secs(2)) {
                upstream = fresh;
                continue;
            }
            return false;
        }

        if let Some(mut g) = guard_opt {
            g.complete();
        }
        if reusable {
            checkin_upstream(upstream_port, upstream);
        } else {
            let _ = upstream.shutdown(Shutdown::Both);
        }
        let _ = client.shutdown(Shutdown::Both);
        if track_inference {
            state.touch_activity();
        }
        return true;
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn pipe_bidirectional(
    mut client: TcpStream,
    mut upstream: TcpStream,
    state: Arc<SharedState>,
    track_inference: bool,
    channel: &str,
    client_name: &str,
    api_key_id: Option<&str>,
    endpoint: &str,
    stages:[Instant;3],
) {
    let Ok(mut client_w) = client.try_clone() else {
        return;
    };
    let Ok(mut upstream_r) = upstream.try_clone() else {
        return;
    };

    let t = thread::spawn(move || {
        let _ = std::io::copy(&mut client, &mut upstream);
        let _ = upstream.shutdown(Shutdown::Write);
    });

    let mut guard_opt = if track_inference {
        let mut guard=ActiveInferenceGuard::new(Arc::clone(&state), channel, client_name, api_key_id, endpoint);
        guard.inspector.stages=stages;
        Some(guard)
    } else {
        None
    };

    let mut buf = [0u8; 4096];
    loop {
        match upstream_r.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                // Deliver bytes to Hermes BEFORE running JSON telemetry parsing/mutex work.
                if client_w.write_all(&buf[..n]).is_err() {
                    break;
                }
                let _ = client_w.flush();
                if let Some(ref mut g) = guard_opt {
                    g.inspector.feed(&buf[..n], &state);
                    if g.inspector.response_complete {
                        g.complete();
                    }
                }
            }
            Err(_) => break,
        }
    }

    if let Some(mut g) = guard_opt {
        g.complete();
    }
    let _ = upstream_r.shutdown(Shutdown::Both);
    let _ = client_w.shutdown(Shutdown::Both);
    let _ = t.join();
    if track_inference {
        state.touch_activity();
    }
}
