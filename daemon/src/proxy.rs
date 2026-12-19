use crate::json_util::parse_json;
use crate::state::SharedState;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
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
    let _ = client.set_read_timeout(Some(Duration::from_millis(350)));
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

    let (intent, endpoint, client_name) = extract_request_meta(&initial_buf);
    if initial_buf.is_empty() { return; }
    let authorized = find_header_end(&initial_buf).is_some_and(|end| {
        String::from_utf8_lossy(&initial_buf[..end]).lines().skip(1).any(|line| {
            line.split_once(':').is_some_and(|(k, v)| {
                k.eq_ignore_ascii_case("authorization")
                    && v.trim().strip_prefix("Bearer ") == Some(state.gateway_key.as_str())
            })
        })
    });
    if !authorized && !(endpoint == "/health" && initial_buf.starts_with(b"GET ")) {
        let _ = client.write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    let channel = match kind {
        ProxyKind::Llm => "text",
        ProxyKind::Tts => "voice",
    };

    let cfg = state.config.read().expect("config").clone();
    let upstream_port = match kind {
        ProxyKind::Llm => {
            if cfg.execution_mode == "mac_local" {
                11434
            } else {
                cfg.llm_upstream_port
            }
        }
        ProxyKind::Tts => cfg.tts_upstream_port,
    };
    let upstream_addr: SocketAddr = ([127, 0, 0, 1], upstream_port).into();

    let _admission=if intent==RequestIntent::Inference{
        match crate::lab::admit(&state,&client,&client_name){
            Ok(permit)=>Some(permit),
            Err(msg)=>{write_503(&mut client,&serde_json::json!({"error":{"message":msg}}).to_string());return}
        }
    }else{None};
    let session_key = state.inner.lock().expect("state").colab_session_key.clone();
    let forward_buf = if cfg.execution_mode != "mac_local" {
        if let Some(ref sk) = session_key {
            rewrite_upstream_auth(&initial_buf, sk)
        } else {
            initial_buf
        }
    } else {
        initial_buf
    };

    match TcpStream::connect_timeout(&upstream_addr, Duration::from_secs(2)) {
        Ok(mut upstream) => {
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
                &endpoint,
            );
        }
        Err(_) => {
            write_503(&mut client,r#"{"status":"unavailable"}"#);
        }
    }
}

pub(crate) fn rewrite_upstream_auth(raw: &[u8], session_key: &str) -> Vec<u8> {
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
        if line.to_ascii_lowercase().starts_with("authorization:") {
            lines.push(format!("Authorization: Bearer {session_key}"));
            replaced = true;
        } else if line.to_ascii_lowercase().starts_with("connection:") {
            continue;
        } else {
            lines.push(line.to_string());
        }
    }
    lines.push("Connection: close".to_string());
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
    endpoint: String,
    started: Instant,
    inspector: ResponseTokenInspector,
    finished: bool,
}

impl ActiveInferenceGuard {
    fn new(state: Arc<SharedState>, channel: &str, client_name: &str, endpoint: &str) -> Self {
        state.begin_inference_request(channel, client_name, endpoint);
        Self {
            state,
            channel: channel.to_string(),
            client_name: client_name.to_string(),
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
    line_buf: String,
    json_buf: Vec<u8>,
    streaming_deltas: u64,
    prompt_tokens: u64,
    completion_tokens: u64,
    predicted_per_second_tenths: u64,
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
            line_buf: String::new(),
            json_buf: Vec::with_capacity(4096),
            streaming_deltas: 0,
            prompt_tokens: 0,
            completion_tokens: 0,
            predicted_per_second_tenths: 0,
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
                }
            }
        }
    }

    fn feed_body(&mut self, body_chunk: &[u8], state: &Arc<SharedState>) {
        self.body_bytes_seen += body_chunk.len();
        if self.is_sse {
            let txt = String::from_utf8_lossy(body_chunk);
            self.line_buf.push_str(&txt);
            while let Some(nl) = self.line_buf.find('\n') {
                let line = self.line_buf[..nl].trim().to_string();
                self.line_buf.drain(..nl + 1);
                if let Some(payload) = line.strip_prefix("data:") {
                    let data = payload.trim();
                    if data == "[DONE]" {
                        self.response_complete = true;
                    } else if !data.is_empty() {
                        self.inspect_json_fragment(data, state);
                    }
                }
            }
        } else if self.json_buf.len() < 262_144 {
            let remaining = 262_144 - self.json_buf.len();
            let take = body_chunk.len().min(remaining);
            self.json_buf.extend_from_slice(&body_chunk[..take]);
            if self.is_chunked && self.json_buf.windows(5).any(|w| w == b"0\r\n\r\n") {
                self.response_complete = true;
            }
        }
        if let Some(cl) = self.content_length
            && self.body_bytes_seen >= cl
        {
            self.response_complete = true;
        }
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
            let has_reasoning = delta.get("reasoning_content").and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty());
            if has_content || has_reasoning {
                self.streaming_deltas += 1;
                state.update_inflight_tokens(self.streaming_deltas);
            }
        }
        self.extract_usage_and_timings(&val);
    }

    fn extract_usage_and_timings(&mut self, val: &crate::json_util::JsonValue) {
        if let Some(usage) = val.get("usage") {
            if let Some(pt) = usage.get("prompt_tokens").and_then(|v| v.as_u64()) {
                self.prompt_tokens = pt;
            }
            if let Some(ct) = usage.get("completion_tokens").and_then(|v| v.as_u64()) {
                self.completion_tokens = ct;
            }
        }
        if let Some(timings) = val.get("timings") {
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
        } else if self.is_sse && !self.line_buf.trim().is_empty() {
            let line = self.line_buf.trim().to_string();
            if let Some(payload) = line.strip_prefix("data:") {
                let data = payload.trim();
                if data != "[DONE]" && !data.is_empty()
                    && let Ok(val) = parse_json(data)
                {
                    self.extract_usage_and_timings(&val);
                }
            }
        }

        let completion = if self.completion_tokens > 0 { self.completion_tokens } else { self.streaming_deltas };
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

fn pipe_bidirectional(
    mut client: TcpStream,
    mut upstream: TcpStream,
    state: Arc<SharedState>,
    track_inference: bool,
    channel: &str,
    client_name: &str,
    endpoint: &str,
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
        Some(ActiveInferenceGuard::new(Arc::clone(&state), channel, client_name, endpoint))
    } else {
        None
    };

    let mut buf = [0u8; 4096];
    loop {
        match upstream_r.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if let Some(ref mut g) = guard_opt {
                    g.inspector.feed(&buf[..n], &state);
                }
                if client_w.write_all(&buf[..n]).is_err() {
                    break;
                }
                let _ = client_w.flush();
                if let Some(ref mut g) = guard_opt
                    && g.inspector.response_complete
                {
                    g.complete();
                }
            }
            Err(_) => break,
        }
    }

    if let Some(mut g) = guard_opt {
        g.complete();
    }
    let _ = client_w.shutdown(Shutdown::Both);
    let _ = t.join();
    if track_inference {
        state.touch_activity();
    }
}
