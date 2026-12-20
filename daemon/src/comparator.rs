use crate::bench;
use crate::config::{random_hex_token, read_local_secret};
use crate::models_hub::loopback_http_request;
use crate::state::{ServerState, SharedState, unix_now};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn percentile(sorted: &[f64], p: f64) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let idx = ((sorted.len() as f64 * p).ceil() as usize).saturating_sub(1).min(sorted.len() - 1);
    Some(sorted[idx])
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn use_case_weights(use_case: &str) -> (f64, f64, f64, f64) {
    // (speed_weight, latency_weight, quality_weight, cost_weight)
    match use_case.trim().to_ascii_lowercase().as_str() {
        "coding" | "code" => (0.25, 0.15, 0.50, 0.10),
        "reasoning" | "raisonnement" => (0.15, 0.10, 0.65, 0.10),
        "agents" | "agent" => (0.30, 0.25, 0.35, 0.10),
        "content" | "contenu" => (0.25, 0.15, 0.45, 0.15),
        "multimodal" | "vision" => (0.20, 0.15, 0.55, 0.10),
        _ => (0.30, 0.25, 0.25, 0.20), // assistant default
    }
}

pub fn available_targets(state: &SharedState) -> Vec<Value> {
    let mut targets = Vec::new();
    let cfg = state.config.read().unwrap().clone();
    let policy = state.lab.policy.lock().unwrap().clone();
    let active_state = state.current_state();

    if active_state == ServerState::Running && cfg.execution_mode == "colab" {
        targets.push(json!({
            "id": format!("colab::{}", cfg.model_alias),
            "backend": "colab",
            "label": format!("{} (Colab {})", cfg.model_alias, cfg.gpu_type),
            "model": cfg.model_alias,
            "gpu": cfg.gpu_type,
            "ready": true
        }));
    }

    if let Ok((200, raw)) = loopback_http_request(11434, "GET", "/api/tags", None, 900)
        && let Ok(parsed) = serde_json::from_str::<Value>(&raw)
        && let Some(models) = parsed["models"].as_array()
    {
        for m in models.iter().take(12) {
            if let Some(name) = m["name"].as_str()
                && !name.is_empty()
            {
                targets.push(json!({
                    "id": format!("ollama::{name}"),
                    "backend": "mac_local",
                    "port": 11434,
                    "label": format!("{name} (Ollama Local)"),
                    "model": name,
                    "gpu": "Mac Local",
                    "ready": true
                }));
            }
        }
    }

    for (backend, port, label_suffix) in [("mlx", 8080u16, "MLX Local"), ("vllm", 8000u16, "vLLM Local")] {
        if let Ok((200, raw)) = loopback_http_request(port, "GET", "/v1/models", None, 800)
            && let Ok(parsed) = serde_json::from_str::<Value>(&raw)
            && let Some(data) = parsed["data"].as_array()
        {
            for m in data.iter().take(6) {
                if let Some(id) = m["id"].as_str()
                    && !id.is_empty()
                {
                    targets.push(json!({
                        "id": format!("{backend}::{id}"),
                        "backend": backend,
                        "port": port,
                        "label": format!("{id} ({label_suffix})"),
                        "model": id,
                        "gpu": label_suffix,
                        "ready": true
                    }));
                }
            }
        }
    }

    if !policy.personal_gpu_url.trim().is_empty() && !policy.personal_gpu_model.trim().is_empty() {
        targets.push(json!({
            "id": format!("personal_gpu::{}", policy.personal_gpu_model.trim()),
            "backend": "personal_gpu",
            "label": format!("{} (Serveur GPU perso)", policy.personal_gpu_model.trim()),
            "model": policy.personal_gpu_model.trim(),
            "gpu": "Personal GPU",
            "ready": true
        }));
    }

    if policy.allow_external_fallback
        && policy.external_api_url.trim().starts_with("https://")
        && !policy.external_api_model.trim().is_empty()
    {
        targets.push(json!({
            "id": format!("external_api::{}", policy.external_api_model.trim()),
            "backend": "external_api",
            "label": format!("{} (API externe autorisée)", policy.external_api_model.trim()),
            "model": policy.external_api_model.trim(),
            "gpu": "External API",
            "ready": true
        }));
    }

    targets
}

#[derive(Default)]
struct Agg {
    model: String,
    gpu: String,
    quant: String,
    engine: String,
    samples: usize,
    passed: usize,
    tps: Vec<f64>,
    ttft_ms: Vec<f64>,
    total_ms: Vec<f64>,
    peak_vram_mib: Option<u64>,
    cu_sum: f64,
    cu_tokens: u64,
    quality_scores: Vec<f64>,
    tps_estimated_any: bool,
}

fn read_jsonl(path: &PathBuf, limit: usize) -> Vec<Value> {
    let mut rows: Vec<Value> = fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .rev()
        .take(limit)
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    rows.reverse();
    rows
}

pub fn matrix(state: &SharedState, use_case: &str) -> Value {
    let bench_summary = bench::summary(state);
    let mut groups: BTreeMap<String, Agg> = BTreeMap::new();

    let ingest = |groups: &mut BTreeMap<String, Agg>, row: &Value| {
        let model = row["model"].as_str().unwrap_or("").trim();
        if model.is_empty() {
            return;
        }
        let gpu = row["gpu"].as_str().unwrap_or("—").trim();
        let quant = row["quant"].as_str().unwrap_or("—").trim();
        let engine = row["engine"].as_str().unwrap_or("llama.cpp").trim();
        let key = format!("{model}\u{1f}{gpu}\u{1f}{quant}\u{1f}{engine}");
        let g = groups.entry(key).or_insert_with(|| Agg {
            model: model.to_string(),
            gpu: gpu.to_string(),
            quant: quant.to_string(),
            engine: engine.to_string(),
            ..Default::default()
        });
        g.samples += 1;
        if row["ok"] == true {
            g.passed += 1;
        }
        if let Some(t) = row["tps"].as_f64().filter(|x| *x > 0.0) {
            g.tps.push(t);
        }
        if row["tps_estimated"] == true {
            g.tps_estimated_any = true;
        }
        if let Some(ttft) = row["ttft_ms"].as_f64().filter(|x| *x >= 0.0) {
            g.ttft_ms.push(ttft);
        }
        if row["error"].is_null()
            && let Some(ms) = row["total_ms"].as_f64().filter(|x| *x >= 0.0)
        {
            g.total_ms.push(ms);
        }
        if let Some(v) = row["peak_used_mib"].as_u64() {
            g.peak_vram_mib = Some(g.peak_vram_mib.unwrap_or(0).max(v));
        }
        if let Some(cu) = row["estimated_cu"].as_f64().filter(|x| *x >= 0.0)
            && let Some(tok) = row["completion"].as_u64().filter(|x| *x > 0)
        {
            g.cu_sum += cu;
            g.cu_tokens += tok;
        }
        if let Some(q) = row["quality_score"].as_f64() {
            g.quality_scores.push(q);
        }
    };

    if let Some(rows) = bench_summary["rows"].as_array() {
        for r in rows {
            ingest(&mut groups, r);
        }
    }
    for r in read_jsonl(&state.data_dir.join("comparisons.jsonl"), 500) {
        ingest(&mut groups, &r);
    }

    let mut entries: Vec<Value> = groups
        .into_values()
        .map(|mut g| {
            g.total_ms.sort_by(f64::total_cmp);
            let avg_tps = if g.tps.is_empty() {
                None
            } else {
                Some(round1(g.tps.iter().sum::<f64>() / g.tps.len() as f64))
            };
            let avg_ttft_ms = if g.ttft_ms.is_empty() {
                None
            } else {
                Some(round1(g.ttft_ms.iter().sum::<f64>() / g.ttft_ms.len() as f64))
            };
            let pass_rate = if g.samples == 0 {
                0.0
            } else {
                round1(g.passed as f64 / g.samples as f64 * 100.0)
            };
            let quality_score = if g.quality_scores.is_empty() {
                pass_rate
            } else {
                round1(g.quality_scores.iter().sum::<f64>() / g.quality_scores.len() as f64)
            };
            let cu_per_m = if g.cu_tokens > 0 {
                Some(round3(g.cu_sum * 1_000_000.0 / g.cu_tokens as f64))
            } else {
                None
            };
            json!({
                "model": g.model,
                "gpu": g.gpu,
                "quant": g.quant,
                "engine": g.engine,
                "samples": g.samples,
                "avg_tps": avg_tps,
                "tps_estimated": g.tps_estimated_any,
                "avg_ttft_ms": avg_ttft_ms,
                "p50_ms": percentile(&g.total_ms, 0.5).map(round1),
                "p95_ms": percentile(&g.total_ms, 0.95).map(round1),
                "peak_vram_mib": g.peak_vram_mib,
                "estimated_cu_per_million": cu_per_m,
                "pass_rate": pass_rate,
                "quality_score": quality_score
            })
        })
        .collect();

    let winner = pick_winner(&entries, use_case);
    entries.sort_by(|a, b| {
        b["quality_score"]
            .as_f64()
            .unwrap_or(0.0)
            .total_cmp(&a["quality_score"].as_f64().unwrap_or(0.0))
            .then_with(|| {
                b["avg_tps"]
                    .as_f64()
                    .unwrap_or(0.0)
                    .total_cmp(&a["avg_tps"].as_f64().unwrap_or(0.0))
            })
    });

    json!({
        "use_case": use_case,
        "entries": entries,
        "winner": winner,
        "available_targets": available_targets(state),
        "recent_comparisons": read_jsonl(&state.data_dir.join("comparisons.jsonl"), 30)
    })
}

fn pick_winner(entries: &[Value], use_case: &str) -> Value {
    if entries.is_empty() {
        return Value::Null;
    }
    let (w_spd, w_lat, w_qual, w_cost) = use_case_weights(use_case);
    let get_tps = |e: &Value| e["avg_tps"].as_f64().or_else(|| e["tps"].as_f64());
    let get_lat = |e: &Value| e["p50_ms"].as_f64().or_else(|| e["total_ms"].as_f64());
    let max_tps = entries.iter().filter_map(get_tps).fold(0.0f64, f64::max).max(1.0);
    let min_lat = entries
        .iter()
        .filter_map(get_lat)
        .filter(|x| *x > 0.0)
        .fold(f64::INFINITY, f64::min);
    let min_cost = entries
        .iter()
        .filter_map(|e| e["estimated_cu_per_million"].as_f64())
        .filter(|x| *x > 0.0)
        .fold(f64::INFINITY, f64::min);

    let mut best: Option<(f64, &Value)> = None;
    for e in entries {
        let passed = e["pass_rate"]
            .as_f64()
            .unwrap_or(if e["ok"] == true { 100.0 } else { 0.0 });
        let spd = get_tps(e).unwrap_or(0.0) / max_tps;
        let lat = get_lat(e)
            .filter(|x| *x > 0.0 && min_lat.is_finite())
            .map(|x| min_lat / x)
            .unwrap_or(0.5);
        let qual = e["quality_score"].as_f64().unwrap_or(0.0) / 100.0;
        let cost = match e["estimated_cu_per_million"].as_f64() {
            Some(c) if c > 0.0 && min_cost.is_finite() => min_cost / c,
            Some(0.0) | None => 1.0, // local/free or unbilled
            _ => 0.5,
        };
        // Never let a failing/invalid-JSON model win on raw speed alone.
        let reliability = if passed <= 0.0 { 0.15 } else { 1.0 };
        let total = (w_spd * spd + w_lat * lat + w_qual * qual + w_cost * cost) * reliability;
        if best.is_none_or(|(b, _)| total > b) {
            best = Some((total, e));
        }
    }
    let Some((score, win)) = best else {
        return Value::Null;
    };
    let model = win["model"].as_str().unwrap_or("?");
    let gpu = win["gpu"].as_str().unwrap_or("—");
    json!({
        "model": model,
        "gpu": gpu,
        "engine": win["engine"],
        "score": round1(score * 100.0),
        "reason_fr": format!("Meilleur compromis mesuré pour « {use_case} » : {model} ({gpu})."),
        "reason_en": format!("Best measured tradeoff for '{use_case}': {model} ({gpu}).")
    })
}

fn quality_eval(text: &str, prompt: &str, error: Option<&str>) -> (bool, f64) {
    if error.is_some() {
        return (false, 0.0);
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return (false, 10.0);
    }
    let wants_json = prompt.to_ascii_lowercase().contains("json");
    if wants_json {
        let cleaned = trimmed
            .trim_start_matches("```json")
            .trim_start_matches("```")
            .trim_end_matches("```")
            .trim();
        if serde_json::from_str::<Value>(cleaned).is_ok() {
            return (true, 95.0);
        }
        return (false, 45.0);
    }
    let len_bonus = (trimmed.len() as f64 / 40.0).clamp(0.0, 15.0);
    (true, round1((75.0 + len_bonus).min(100.0)))
}

fn normalize_chat_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/chat/completions") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1") {
        format!("{trimmed}/chat/completions")
    } else {
        format!("{trimmed}/v1/chat/completions")
    }
}

struct TempSecretFile(PathBuf);
impl Drop for TempSecretFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn send_http_chat_local(port: u16, api_key: Option<&str>, body_bytes: &[u8], timeout_ms: u64) -> Result<(u16, String), String> {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(2000))
        .map_err(|e| format!("connect {port}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(timeout_ms)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let auth_hdr = api_key
        .filter(|k| !k.trim().is_empty())
        .map(|k| format!("Authorization: Bearer {}\r\n", k.trim()))
        .unwrap_or_default();
    let req = format!(
        "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n{auth_hdr}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body_bytes.len()
    );
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    stream.write_all(body_bytes).map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    let mut raw = Vec::new();
    stream.take(4 * 1024 * 1024).read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or("Incomplete HTTP response")?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(502);
    let body_slice = &raw[split + 4..];
    let body = if head.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        decode_chunked(body_slice)
    } else {
        String::from_utf8_lossy(body_slice).into_owned()
    };
    Ok((status, body))
}

fn decode_chunked(mut data: &[u8]) -> String {
    let mut out = Vec::new();
    while let Some(pos) = data.windows(2).position(|w| w == b"\r\n") {
        let sz_line = String::from_utf8_lossy(&data[..pos]);
        let hex = sz_line.split(';').next().unwrap_or("").trim();
        let Ok(n) = usize::from_str_radix(hex, 16) else { break };
        if n == 0 {
            break;
        }
        data = &data[pos + 2..];
        if data.len() < n {
            out.extend_from_slice(data);
            break;
        }
        out.extend_from_slice(&data[..n]);
        data = if data.len() >= n + 2 { &data[n + 2..] } else { &[] };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn send_http_chat_remote(
    data_dir: &PathBuf,
    url: &str,
    api_key: Option<&str>,
    body_bytes: &[u8],
    timeout_s: u64,
) -> Result<(u16, String), String> {
    let _ = fs::create_dir_all(data_dir);
    let cfg_file = TempSecretFile(data_dir.join(format!(".cmp-curl-{}", random_hex_token(6))));
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&cfg_file.0)
        .map_err(|e| e.to_string())?;
    writeln!(f, "header = \"Content-Type: application/json\"").map_err(|e| e.to_string())?;
    if let Some(k) = api_key.filter(|s| !s.trim().is_empty()) {
        let safe = k.trim().replace('"', "\\\"");
        writeln!(f, "header = \"Authorization: Bearer {safe}\"").map_err(|e| e.to_string())?;
    }
    drop(f);

    let mut child = Command::new("/usr/bin/curl")
        .args([
            "-sS",
            "--max-time",
            &timeout_s.to_string(),
            "-K",
            cfg_file.0.to_str().unwrap_or(""),
            "-X",
            "POST",
            "--data-binary",
            "@-",
            "-w",
            "\n__KOINO_HTTP__%{http_code}",
            url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("curl spawn: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(body_bytes);
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(crate::state::sanitize_text(String::from_utf8_lossy(&out.stderr).trim()));
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if let Some((body, code_str)) = text.rsplit_once("\n__KOINO_HTTP__") {
        let code = code_str.trim().parse::<u16>().unwrap_or(502);
        return Ok((code, body.to_string()));
    }
    Ok((200, text))
}

pub fn run_comparison(state: &Arc<SharedState>, body: &Value) -> Result<Value, String> {
    let prompt = body.get("prompt").and_then(|v| v.as_str()).unwrap_or("").trim();
    if prompt.is_empty() {
        return Err("prompt is required".into());
    }
    if prompt.len() > 16_384 {
        return Err("prompt exceeds 16 KB limit".into());
    }
    let use_case = body.get("use_case").and_then(|v| v.as_str()).unwrap_or("assistant");
    let max_tokens = body.get("max_tokens").and_then(|v| v.as_u64()).unwrap_or(256).clamp(16, 1024);
    let targets = body
        .get("targets")
        .and_then(|v| v.as_array())
        .ok_or("targets array is required (1-6 entries)")?;
    if targets.is_empty() || targets.len() > 6 {
        return Err("Select between 1 and 6 targets to compare".into());
    }

    let cfg = state.config.read().unwrap().clone();
    let policy = state.lab.policy.lock().unwrap().clone();
    let rate = state.inner.lock().unwrap().usage_rate;
    let live_vram = state.lab.hw.lock().unwrap()["live"]["peak_used_mib"].as_u64();
    let series_id = format!("cmp-{}", random_hex_token(4));

    let mut results = Vec::new();
    let mut persisted_rows = Vec::new();

    for t in targets {
        let backend = t["backend"].as_str().unwrap_or("colab");
        let model = t["model"].as_str().unwrap_or(&cfg.model_alias).trim().to_string();
        let label = t["label"].as_str().unwrap_or(&model).to_string();

        if backend == "external_api" && !policy.allow_external_fallback {
            return Err("External API comparison requires enabling authorized external fallback in Smart Router settings.".into());
        }

        let payload = json!({
            "model": model,
            "messages": [{"role": "user", "content": prompt}],
            "temperature": 0,
            "max_tokens": max_tokens,
            "stream": false
        })
        .to_string();

        let started = Instant::now();
        let resp: Result<(u16, String), String> = match backend {
            "colab" => {
                if state.current_state() != ServerState::Running && !state.no_colab.load(std::sync::atomic::Ordering::SeqCst) {
                    Err("Colab runtime is not running (comparator never auto-allocates a GPU)".into())
                } else {
                    send_http_chat_local(cfg.llm_listen_port, Some(&state.gateway_key), payload.as_bytes(), 90_000)
                }
            }
            "mac_local" | "ollama" => {
                let port = t["port"].as_u64().unwrap_or(11434) as u16;
                send_http_chat_local(port, None, payload.as_bytes(), 90_000)
            }
            "mlx" => {
                let port = t["port"].as_u64().unwrap_or(8080) as u16;
                send_http_chat_local(port, None, payload.as_bytes(), 90_000)
            }
            "vllm" => {
                let port = t["port"].as_u64().unwrap_or(8000) as u16;
                send_http_chat_local(port, None, payload.as_bytes(), 90_000)
            }
            "personal_gpu" => {
                let url = policy.personal_gpu_url.trim();
                if url.is_empty() {
                    Err("Personal GPU URL not configured".into())
                } else {
                    let key = read_local_secret(&state.data_dir, "personal_gpu_key");
                    send_http_chat_remote(&state.data_dir, &normalize_chat_url(url), key.as_deref(), payload.as_bytes(), 90)
                }
            }
            "external_api" => {
                let url = policy.external_api_url.trim();
                if !url.starts_with("https://") {
                    Err("External API URL must use https://".into())
                } else {
                    let key = read_local_secret(&state.data_dir, "external_api_key");
                    send_http_chat_remote(&state.data_dir, &normalize_chat_url(url), key.as_deref(), payload.as_bytes(), 90)
                }
            }
            _ => Err(format!("Unsupported backend: {backend}")),
        };
        let elapsed_s = started.elapsed().as_secs_f64();
        let total_ms = round1(elapsed_s * 1000.0);

        let (answer, prompt_tok, comp_tok, tps, tps_est, err_opt) = match resp {
            Ok((code, raw)) if (200..300).contains(&code) => {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    let content = v["choices"][0]["message"]["content"]
                        .as_str()
                        .unwrap_or("")
                        .to_string();
                    let p_tok = v["usage"]["prompt_tokens"]
                        .as_u64()
                        .or_else(|| v["timings"]["prompt_n"].as_u64());
                    let c_tok = v["usage"]["completion_tokens"]
                        .as_u64()
                        .or_else(|| v["timings"]["predicted_n"].as_u64());
                    let native_tps = v["timings"]["predicted_per_second"].as_f64().filter(|x| *x > 0.0);
                    let (calc_tps, est_flag) = match (native_tps, c_tok) {
                        (Some(nt), _) => (Some(round1(nt)), false),
                        (None, Some(ct)) if ct > 0 => {
                            (Some(round1(ct as f64 / elapsed_s.max(0.0001))), true)
                        }
                        _ => (None, false),
                    };
                    (content, p_tok, c_tok, calc_tps, est_flag, None)
                } else {
                    (String::new(), None, None, None, false, Some("Invalid JSON response".to_string()))
                }
            }
            Ok((code, raw)) => {
                let snippet = crate::state::sanitize_text(&raw.chars().take(180).collect::<String>());
                (String::new(), None, None, None, false, Some(format!("HTTP {code}: {snippet}")))
            }
            Err(e) => (String::new(), None, None, None, false, Some(crate::state::sanitize_text(&e))),
        };

        let (ok, quality_score) = quality_eval(&answer, prompt, err_opt.as_deref());
        let gpu_label = match backend {
            "colab" => cfg.gpu_type.clone(),
            "mac_local" | "ollama" => "Mac Local".to_string(),
            "mlx" => "MLX Local".to_string(),
            "vllm" => "vLLM Local".to_string(),
            "personal_gpu" => "Personal GPU".to_string(),
            "external_api" => "External API".to_string(),
            _ => backend.to_string(),
        };
        let engine_label = match backend {
            "colab" => "llama.cpp",
            "mac_local" | "ollama" => "ollama",
            "mlx" => "mlx",
            "vllm" => "vllm",
            _ => "openai-http",
        };
        let est_cu = if backend == "colab" {
            rate.filter(|r| *r > 0.0).map(|r| round3(r * total_ms / 3_600_000.0))
        } else {
            Some(0.0)
        };
        let vram_mib = if backend == "colab" { live_vram } else { None };

        // Prompt-free metrics record written to disk (privacy preserved)
        persisted_rows.push(json!({
            "series": series_id,
            "at": unix_now(),
            "use_case": use_case,
            "model": model,
            "gpu": gpu_label,
            "quant": "live",
            "engine": engine_label,
            "tps": tps,
            "tps_estimated": tps_est,
            "ttft_ms": total_ms,
            "total_ms": total_ms,
            "prompt": prompt_tok,
            "completion": comp_tok,
            "peak_used_mib": vram_mib,
            "estimated_cu": est_cu,
            "ok": ok,
            "quality_score": quality_score,
            "error": err_opt
        }));

        results.push(json!({
            "backend": backend,
            "label": label,
            "model": model,
            "gpu": gpu_label,
            "engine": engine_label,
            "answer": answer,
            "tps": tps,
            "tps_estimated": tps_est,
            "total_ms": total_ms,
            "prompt_tokens": prompt_tok,
            "completion_tokens": comp_tok,
            "peak_used_mib": vram_mib,
            "estimated_cu": est_cu,
            "ok": ok,
            "quality_score": quality_score,
            "error": err_opt
        }));
    }

    // Persist metrics ONLY (never user prompt or model answer text)
    let path = state.data_dir.join("comparisons.jsonl");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).mode(0o600).open(&path) {
        for r in &persisted_rows {
            let _ = writeln!(f, "{}", r);
        }
    }

    let winner = pick_winner(&persisted_rows, use_case);
    Ok(json!({
        "series": series_id,
        "use_case": use_case,
        "results": results,
        "winner": winner
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use std::net::TcpListener;
    use std::thread;

    fn spawn_stub_openai(reply: &'static str, tps: Option<f64>) -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for stream in listener.incoming().flatten().take(2) {
                let mut s = stream;
                let mut reader = std::io::BufReader::new(s.try_clone().unwrap());
                let mut cl = 0usize;
                let mut line = String::new();
                loop {
                    line.clear();
                    let n = std::io::BufRead::read_line(&mut reader, &mut line).unwrap_or(0);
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
                    let mut body_in = vec![0u8; cl];
                    let _ = reader.read_exact(&mut body_in);
                }
                let mut resp_json = json!({
                    "choices": [{"message": {"role": "assistant", "content": reply}}],
                    "usage": {"prompt_tokens": 12, "completion_tokens": 18}
                });
                if let Some(rate) = tps {
                    resp_json["timings"] = json!({"predicted_per_second": rate, "predicted_n": 18});
                }
                let body = resp_json.to_string();
                let raw = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(raw.as_bytes());
            }
        });
        port
    }

    #[test]
    fn comparator_runs_side_by_side_without_persisting_prompts() {
        let p1 = spawn_stub_openai("{\"answer\": 42}", Some(45.5));
        let p2 = spawn_stub_openai("not json", None);

        let dir = std::env::temp_dir().join(format!("koino-cmp-{}", random_hex_token(4)));
        let _ = fs::create_dir_all(&dir);
        let st = SharedState::new(AppConfig::default(), dir.join("config.json"), dir.clone(), "k".into(), true);

        let secret_prompt = "Return valid JSON for SECRET_MARKER_991";
        let res = run_comparison(
            &st,
            &json!({
                "prompt": secret_prompt,
                "use_case": "coding",
                "max_tokens": 64,
                "targets": [
                    {"backend": "mlx", "port": p1, "model": "fast-json", "label": "Fast"},
                    {"backend": "vllm", "port": p2, "model": "plain", "label": "Plain"}
                ]
            }),
        )
        .unwrap();

        let arr = res["results"].as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0]["ok"], true);
        assert_eq!(arr[0]["tps"], 45.5);
        assert_eq!(arr[0]["tps_estimated"], false);
        assert_eq!(arr[1]["ok"], false);
        assert_eq!(arr[1]["tps_estimated"], true);
        assert_eq!(res["winner"]["model"], "fast-json");

        let disk = fs::read_to_string(dir.join("comparisons.jsonl")).unwrap();
        assert!(!disk.contains("SECRET_MARKER_991"), "prompt text must never be persisted");
        assert!(!disk.contains("not json"), "answer text must never be persisted");

        let m = matrix(&st, "coding");
        assert_eq!(m["entries"].as_array().unwrap().len(), 2);
        assert_eq!(m["winner"]["model"], "fast-json");

        // External target blocked when allow_external_fallback is false
        let blocked = run_comparison(
            &st,
            &json!({
                "prompt": "hi",
                "targets": [{"backend": "external_api", "model": "ext"}]
            }),
        );
        assert!(blocked.is_err());

        let _ = fs::remove_dir_all(dir);
    }
}
