use crate::config::{escape_json, home_dir, read_local_secret};
use crate::json_util::{JsonValue, parse_json};
use crate::presets::model_presets;
use crate::state::{
    LocalModelRecord, SharedState, TaskRecord, TaskStep, array_json, format_hms, opt_json_str,
    sanitize_text, unix_now,
};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub fn read_hf_token(state: &SharedState) -> Option<String> {
    read_local_secret(&state.data_dir, "hf_token")
}

#[derive(Clone, Debug)]
pub struct OllamaRuntimeSummary {
    pub installed: bool,
    pub running: bool,
    pub version: String,
    pub models: Vec<OllamaLocalModel>,
}

#[derive(Clone, Debug)]
pub struct OllamaLocalModel {
    pub name: String,
    pub size: u64,
    pub digest: String,
    pub family: String,
}

#[derive(Clone, Debug)]
pub struct CatalogItem {
    pub id: String,
    pub display_name: String,
    pub author: String,
    pub source: String,
    pub usage: String,
    pub formats: Vec<String>,
    pub license: String,
    pub downloads: u64,
    pub likes: u64,
    pub gated: bool,
    pub estimated_bytes: u64,
    pub default_file: String,
    pub local_state: String,
    pub description: String,
    pub compat_status: String,
    pub compat_label_en: String,
    pub compat_label_fr: String,
    pub gguf_search_hint: Option<String>,
}

#[derive(Clone, Debug)]
pub struct HfFileInfo {
    pub filename: String,
    pub size: u64,
    pub sha256: Option<String>,
    pub quant_label: String,
    pub runnable_on_colab: bool,
    pub shard_count: u32,
}

pub fn models_storage_dir(state: &SharedState) -> PathBuf {
    state.data_dir.join("Models")
}

pub fn normalize_hf_repo_input(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for prefix in [
        "https://huggingface.co/",
        "http://huggingface.co/",
        "https://hf.co/",
        "http://hf.co/",
        "hf.co/",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.to_string();
            break;
        }
    }
    if let Some(q) = s.split('?').next() {
        s = q.to_string();
    }
    let parts: Vec<&str> = s.trim_matches('/').split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() >= 2 {
        format!("{}/{}", parts[0], parts[1])
    } else {
        s.trim_matches('/').to_string()
    }
}

pub fn ollama_binary() -> Option<PathBuf> {
    for candidate in ["/opt/homebrew/bin/ollama", "/usr/local/bin/ollama"] {
        let p = Path::new(candidate);
        if p.exists() {
            return Some(p.to_path_buf());
        }
    }
    let extra = home_dir().join(".ollama/bin/ollama");
    if extra.exists() {
        return Some(extra);
    }
    Command::new("/usr/bin/which")
        .arg("ollama")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
}

pub fn inspect_ollama_runtime() -> OllamaRuntimeSummary {
    let Some(bin) = ollama_binary() else {
        return OllamaRuntimeSummary {
            installed: false,
            running: false,
            version: String::new(),
            models: Vec::new(),
        };
    };

    let version = Command::new(&bin)
        .arg("--version")
        .output()
        .ok()
        .map(|o| {
            format!(
                "{} {}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            )
            .lines()
            .find(|l| l.contains("version"))
            .unwrap_or("")
            .trim()
            .to_string()
        })
        .unwrap_or_default();

    let (running, models) = match loopback_http_request(11434, "GET", "/api/tags", None, 900) {
        Ok((200, body)) => (true, parse_ollama_tags(&body)),
        _ => (false, Vec::new()),
    };

    OllamaRuntimeSummary {
        installed: true,
        running,
        version,
        models,
    }
}

fn parse_ollama_tags(body: &str) -> Vec<OllamaLocalModel> {
    let Ok(val) = parse_json(body) else {
        return Vec::new();
    };
    let Some(arr) = val.get("models").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let size = item.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let digest = item.get("digest").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let family = item
            .get("details")
            .and_then(|d| d.get("family"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        out.push(OllamaLocalModel {
            name: name.to_string(),
            size,
            digest,
            family,
        });
    }
    out
}

pub fn ollama_local_json() -> String {
    let info = inspect_ollama_runtime();
    let models_json = array_json(&info.models, |m| {
        format!(
            "{{\"name\":\"{}\",\"size\":{},\"digest\":\"{}\",\"family\":\"{}\"}}",
            escape_json(&m.name),
            m.size,
            escape_json(&m.digest),
            escape_json(&m.family),
        )
    });
    format!(
        "{{\"installed\":{},\"running\":{},\"version\":\"{}\",\"models\":{}}}",
        info.installed,
        info.running,
        escape_json(&info.version),
        models_json
    )
}

pub fn start_ollama_service(state: &Arc<SharedState>) -> Result<String, String> {
    let Some(bin) = ollama_binary() else {
        return Err("Ollama is not installed on this Mac.".to_string());
    };
    if inspect_ollama_runtime().running {
        return Ok(ollama_local_json());
    }
    Command::new(&bin)
        .arg("serve")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to start ollama serve: {e}"))?;

    for _ in 0..15 {
        thread::sleep(Duration::from_millis(300));
        if loopback_http_request(11434, "GET", "/api/tags", None, 500).is_ok() {
            state.push_log("Local Ollama service started on 127.0.0.1:11434.");
            return Ok(ollama_local_json());
        }
    }
    Err("Ollama started but API is not responding on :11434 yet.".to_string())
}

pub fn start_ollama_pull(state: Arc<SharedState>, model: String) -> Result<String, String> {
    let clean = model.trim().to_string();
    if clean.is_empty() {
        return Err("Model identifier required".to_string());
    }
    let info = inspect_ollama_runtime();
    if !info.installed {
        return Err("Ollama not installed on this Mac".to_string());
    }
    if !info.running {
        let _ = start_ollama_service(&state);
    }

    let task_id = format!("ollama-pull-{}", unix_now());
    let now = unix_now();
    state.upsert_task(TaskRecord {
        id: task_id.clone(),
        kind: "model_download".to_string(),
        title: format!("Ollama pull {clean}"),
        target: "Ollama → Mac Local".to_string(),
        status: "running".to_string(),
        steps: vec![TaskStep {
            id: "pull".to_string(),
            title: "Pulling weights".to_string(),
            status: "active".to_string(),
            detail: "Connecting to Ollama registry".to_string(),
            timestamp: Some(format_hms(now)),
        }],
        bytes_done: None,
        bytes_total: None,
        indeterminate: true,
        started_at: now,
        updated_at: now,
        error_cause: None,
    });
    let tid_ret = task_id.clone();

    thread::spawn(move || {
        let addr: SocketAddr = ([127, 0, 0, 1], 11434).into();
        let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(3)) else {
            mark_task_err(&state, &task_id, "Ollama service offline on :11434");
            return;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        let body = format!("{{\"model\":\"{}\",\"stream\":true}}", escape_json(&clean));
        let req = format!(
            "POST /api/pull HTTP/1.1\r\nHost: 127.0.0.1:11434\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        if stream.write_all(req.as_bytes()).is_err() {
            mark_task_err(&state, &task_id, "Failed sending Ollama /api/pull request");
            return;
        }
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        let mut headers_done = false;
        let mut ok_done = false;
        let mut last_total = 0u64;

        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let trimmed = line.trim();
                    if !headers_done {
                        if trimmed.is_empty() {
                            headers_done = true;
                        }
                        continue;
                    }
                    if let Ok(json) = parse_json(trimmed) {
                        if let Some(err) = json.get("error").and_then(|v| v.as_str()) {
                            mark_task_err(&state, &task_id, err);
                            return;
                        }
                        let status_txt = json.get("status").and_then(|v| v.as_str()).unwrap_or("");
                        let total = json.get("total").and_then(|v| v.as_u64());
                        let completed = json.get("completed").and_then(|v| v.as_u64());
                        if let Some(t) = total
                            && t > 0
                        {
                            last_total = t;
                        }
                        let mut guard = state.inner.lock().expect("state");
                        if let Some(t) = guard.tasks.iter_mut().find(|t| t.id == task_id) {
                            t.updated_at = unix_now();
                            if let (Some(c), Some(tot)) = (completed, total)
                                && tot > 0
                            {
                                t.bytes_done = Some(c);
                                t.bytes_total = Some(tot);
                                t.indeterminate = false;
                            }
                            if let Some(st) = t.steps.first_mut()
                                && !status_txt.is_empty()
                            {
                                st.detail = status_txt.to_string();
                            }
                        }
                        if status_txt == "success" {
                            ok_done = true;
                        }
                    }
                }
                Err(_) => break,
            }
        }

        if ok_done {
            state.record_local_model(LocalModelRecord {
                id: clean.clone(),
                source: "Ollama".to_string(),
                usage: "text".to_string(),
                destination: "mac_local".to_string(),
                local_path: None,
                state: "downloaded".to_string(),
                bytes: last_total,
                sha256: None,
                updated_at: unix_now(),
            });
            let mut guard = state.inner.lock().expect("state");
            if let Some(t) = guard.tasks.iter_mut().find(|t| t.id == task_id) {
                t.status = "done".to_string();
                t.updated_at = unix_now();
                if let Some(st) = t.steps.first_mut() {
                    st.status = "done".to_string();
                    st.detail = "Ready in Ollama".to_string();
                }
            }
            drop(guard);
            state.push_log(&format!("Ollama model '{clean}' pulled cleanly."));
        } else {
            mark_task_err(&state, &task_id, "Ollama pull ended before completion");
        }
    });

    Ok(format!("{{\"ok\":true,\"task_id\":\"{}\"}}", escape_json(&tid_ret)))
}

pub fn classify_hf_compatibility(
    id: &str,
    pipeline: &str,
    tags: &[String],
    gguf_filter_active: bool,
) -> (String, String, String, Option<String>) {
    const NON_LLM_PIPELINES: &[&str] = &[
        "text-to-image",
        "image-to-image",
        "text-to-video",
        "text-to-audio",
        "text-to-speech",
        "automatic-speech-recognition",
        "audio-classification",
        "image-classification",
        "object-detection",
        "feature-extraction",
        "sentence-similarity",
        "depth-estimation",
        "fill-mask",
        "token-classification",
        "image-segmentation",
        "zero-shot-image-classification",
    ];
    let p_low = pipeline.to_ascii_lowercase();
    let id_low = id.to_ascii_lowercase();
    let has_gguf = gguf_filter_active
        || tags.iter().any(|t| t.eq_ignore_ascii_case("gguf"))
        || id_low.contains("gguf");

    if NON_LLM_PIPELINES.contains(&p_low.as_str())
        || tags
            .iter()
            .any(|t| t.eq_ignore_ascii_case("diffusers") || t.eq_ignore_ascii_case("stable-diffusion"))
    {
        return (
            "incompatible".to_string(),
            "Non-LLM · Image/Audio".to_string(),
            "Non-LLM · Image/Audio".to_string(),
            None,
        );
    }

    let is_mlx = !has_gguf
        && (tags.iter().any(|t| t.eq_ignore_ascii_case("mlx"))
            || id_low.contains("-mlx")
            || id_low.contains("/mlx"));
    if is_mlx {
        return (
            "incompatible".to_string(),
            "MLX Only (Apple Silicon)".to_string(),
            "MLX uniquement (Mac)".to_string(),
            None,
        );
    }

    if has_gguf {
        return (
            "gguf_ready".to_string(),
            "GGUF Ready · Colab".to_string(),
            "Prêt GGUF · Colab".to_string(),
            None,
        );
    }

    let hint = id.split('/').next_back().unwrap_or(id).trim().to_string();
    (
        "safetensors_needs_gguf".to_string(),
        "Safetensors · Find GGUF".to_string(),
        "Safetensors · Chercher GGUF".to_string(),
        (!hint.is_empty()).then_some(hint),
    )
}

fn is_valid_hf_cursor(c: &str) -> bool {
    !c.is_empty()
        && c.len() <= 512
        && c.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'%' | b'=' | b'+' | b'/')
        })
}

pub fn extract_hf_next_cursor(headers: &str) -> Option<String> {
    for line in headers.lines() {
        let Some((name, val)) = line.split_once(':') else {
            continue;
        };
        if !name.trim().eq_ignore_ascii_case("link") {
            continue;
        }
        for segment in val.split(',') {
            let low = segment.to_ascii_lowercase();
            if !(low.contains("rel=\"next\"") || low.contains("rel='next'") || low.contains("rel=next")) {
                continue;
            }
            let Some(lt) = segment.find('<') else {
                continue;
            };
            let Some(gt_rel) = segment[lt + 1..].find('>') else {
                continue;
            };
            let url = &segment[lt + 1..lt + 1 + gt_rel];
            if let Some(c_pos) = url.find("cursor=") {
                let raw_c = &url[c_pos + 7..];
                let cursor = raw_c.split('&').next().unwrap_or("").trim();
                if is_valid_hf_cursor(cursor) {
                    return Some(cursor.to_string());
                }
            }
        }
    }
    None
}

pub fn search_catalog(
    state: &Arc<SharedState>,
    raw_query: &str,
    source_filter: &str,
    gguf_only: bool,
    sort: &str,
    limit: usize,
    cursor: Option<&str>,
) -> String {
    let normalized = normalize_hf_repo_input(raw_query);
    let query = normalized.trim();
    let local_records = state.inner.lock().expect("state").local_models.clone();
    let mut items: Vec<CatalogItem> = Vec::new();
    let mut next_cursor: Option<String> = None;

    // 1. Live Hugging Face Search — COMPLETELY UNRESTRICTED across ALL public & open-weight models
    //    with cursor pagination & honest compatibility badges.
    if source_filter == "all" || source_filter == "Hugging Face" {
        let tok = read_hf_token(state);
        if let Ok((hf_items, hf_next)) =
            fetch_hf_search(query, gguf_only, sort, limit, cursor, &local_records, tok.as_deref())
        {
            items.extend(hf_items);
            next_cursor = hf_next;
        }
    }

    // 2. Installed Local Ollama models + Live Ollama.com registry search (first page only)
    let q_low = query.to_ascii_lowercase();
    if cursor.is_none() && (source_filter == "all" || source_filter == "Ollama") {
        let ollama = inspect_ollama_runtime();
        for om in &ollama.models {
            if !q_low.is_empty() && !om.name.to_ascii_lowercase().contains(&q_low) {
                continue;
            }
            items.push(CatalogItem {
                id: om.name.clone(),
                display_name: om.name.clone(),
                author: "Ollama Local".to_string(),
                source: "Ollama".to_string(),
                usage: "text".to_string(),
                formats: vec![if om.family.is_empty() { "GGUF Ollama".to_string() } else { om.family.clone() }],
                license: "local".to_string(),
                downloads: 0,
                likes: 0,
                gated: false,
                estimated_bytes: om.size,
                default_file: om.name.clone(),
                local_state: "downloaded".to_string(),
                description: "Installed locally in Ollama (~/.ollama/models).".to_string(),
                compat_status: "ollama_ready".to_string(),
                compat_label_en: "Ollama Ready · Mac".to_string(),
                compat_label_fr: "Prêt Ollama · Mac".to_string(),
                gguf_search_hint: None,
            });
        }
        if !query.is_empty()
            && let Ok(remote_ollama) = fetch_ollama_registry_search(query)
        {
            for r in remote_ollama {
                if !items.iter().any(|e| e.source == "Ollama" && e.id.eq_ignore_ascii_case(&r.id)) {
                    items.push(r);
                }
            }
        }
    }

    // 3. Fallback / quick-start presets when offline or on initial blank view (first page only)
    if cursor.is_none() && (items.is_empty() || query.is_empty()) {
        for p in model_presets() {
            if !items.iter().any(|e| e.id.eq_ignore_ascii_case(p.repo)) {
                items.push(CatalogItem {
                    id: p.repo.to_string(),
                    display_name: p.display_name.to_string(),
                    author: p.repo.split('/').next().unwrap_or("HF").to_string(),
                    source: "Hugging Face".to_string(),
                    usage: "text".to_string(),
                    formats: vec!["GGUF".to_string()],
                    license: "open".to_string(),
                    downloads: 0,
                    likes: 0,
                    gated: false,
                    estimated_bytes: (p.weight_gb * 1_000_000_000.0) as u64,
                    default_file: p.filename.to_string(),
                    local_state: resolve_local_state(p.repo, &local_records),
                    description: format!("{} ({})", p.description_en, p.category),
                    compat_status: "gguf_ready".to_string(),
                    compat_label_en: "GGUF Ready · Colab".to_string(),
                    compat_label_fr: "Prêt GGUF · Colab".to_string(),
                    gguf_search_hint: None,
                });
            }
        }
    }

    let filtered: Vec<CatalogItem> = items
        .into_iter()
        .filter(|it| source_filter == "all" || it.source.eq_ignore_ascii_case(source_filter))
        .collect();

    let sort_used = normalize_hf_sort(sort, query);
    let has_more = next_cursor.is_some();
    let total_returned = filtered.len();

    let json = array_json(&filtered, |it| {
        let formats = array_json(&it.formats, |f| format!("\"{}\"", escape_json(f)));
        format!(
            concat!(
                "{{",
                "\"id\":\"{}\",\"display_name\":\"{}\",\"author\":\"{}\",\"source\":\"{}\",",
                "\"usage\":\"{}\",\"formats\":{},\"license\":\"{}\",\"downloads\":{},\"likes\":{},",
                "\"gated\":{},\"estimated_bytes\":{},\"default_file\":\"{}\",\"local_state\":\"{}\",\"description\":\"{}\",",
                "\"compat_status\":\"{}\",\"compat_label_en\":\"{}\",\"compat_label_fr\":\"{}\",\"gguf_search_hint\":{}",
                "}}"
            ),
            escape_json(&it.id),
            escape_json(&it.display_name),
            escape_json(&it.author),
            escape_json(&it.source),
            escape_json(&it.usage),
            formats,
            escape_json(&it.license),
            it.downloads,
            it.likes,
            it.gated,
            it.estimated_bytes,
            escape_json(&it.default_file),
            escape_json(&it.local_state),
            escape_json(&it.description),
            escape_json(&it.compat_status),
            escape_json(&it.compat_label_en),
            escape_json(&it.compat_label_fr),
            opt_json_str(it.gguf_search_hint.as_deref()),
        )
    });
    format!(
        "{{\"items\":{json},\"next_cursor\":{},\"has_more\":{has_more},\"total_returned\":{total_returned},\"sort\":\"{}\"}}",
        opt_json_str(next_cursor.as_deref()),
        escape_json(sort_used)
    )
}

fn normalize_hf_sort<'a>(sort: &str, query: &str) -> &'a str {
    match sort.trim() {
        "trending" | "trendingScore" => "trendingScore",
        "downloads" => "downloads",
        "likes" => "likes",
        "recent" | "lastModified" => "lastModified",
        _ => {
            if query.is_empty() {
                "trendingScore"
            } else {
                "downloads"
            }
        }
    }
}

fn fetch_hf_search(
    query: &str,
    gguf_only: bool,
    sort: &str,
    limit: usize,
    cursor: Option<&str>,
    records: &[LocalModelRecord],
    hf_token: Option<&str>,
) -> Result<(Vec<CatalogItem>, Option<String>), String> {
    let encoded = percent_encode(query);
    let sort_key = normalize_hf_sort(sort, query);
    let clean_limit = limit.clamp(10, 100);
    let mut url = String::from("https://huggingface.co/api/models?");
    if !query.is_empty() {
        url.push_str(&format!("search={encoded}&"));
    }
    if gguf_only {
        url.push_str("filter=gguf&");
    }
    url.push_str(&format!("sort={sort_key}&direction=-1&limit={clean_limit}"));
    if let Some(c) = cursor.map(str::trim).filter(|c| is_valid_hf_cursor(c)) {
        url.push_str(&format!("&cursor={c}"));
    }

    let (headers, raw) = curl_get_with_headers(&url, hf_token)?;
    let next_cursor = extract_hf_next_cursor(&headers);
    let val = parse_json(&raw)?;
    let Some(arr) = val.as_array() else {
        return Ok((Vec::new(), next_cursor));
    };
    let mut out = Vec::new();
    for item in arr {
        let Some(id) = item.get("id").and_then(|v| v.as_str()) else {
            continue;
        };
        let author = item
            .get("author")
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| id.split('/').next().unwrap_or("HF"))
            .to_string();
        let gated = item
            .get("gated")
            .map(|g| match g {
                JsonValue::Bool(b) => *b,
                JsonValue::Str(s) => !s.is_empty() && s != "false",
                _ => false,
            })
            .unwrap_or(false);
        let downloads = item.get("downloads").and_then(|v| v.as_u64()).unwrap_or(0);
        let likes = item.get("likes").and_then(|v| v.as_u64()).unwrap_or(0);
        let pipeline = item.get("pipeline_tag").and_then(|v| v.as_str()).unwrap_or("");
        let tags: Vec<String> = item
            .get("tags")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let license = tags
            .iter()
            .find_map(|t| t.strip_prefix("license:").map(|s| s.to_string()))
            .unwrap_or_else(|| "open".to_string());
        let formats: Vec<String> = ["gguf", "safetensors", "onnx", "mlx"]
            .iter()
            .filter(|ext| tags.iter().any(|t| t.eq_ignore_ascii_case(ext)))
            .map(|s| s.to_uppercase())
            .collect();
        let usage = if pipeline.contains("text-to-speech") || pipeline.contains("audio") {
            "voice"
        } else if pipeline.contains("image") {
            "image"
        } else {
            "text"
        };
        let (compat_status, compat_label_en, compat_label_fr, gguf_search_hint) =
            classify_hf_compatibility(id, pipeline, &tags, gguf_only);
        out.push(CatalogItem {
            id: id.to_string(),
            display_name: id.split('/').next_back().unwrap_or(id).to_string(),
            author,
            source: "Hugging Face".to_string(),
            usage: usage.to_string(),
            formats: if formats.is_empty() { vec!["HF".to_string()] } else { formats },
            license,
            downloads,
            likes,
            gated,
            estimated_bytes: 0,
            default_file: "auto".to_string(),
            local_state: resolve_local_state(id, records),
            description: if pipeline.is_empty() {
                "Hugging Face Hub repository (unrestricted)".to_string()
            } else {
                format!("Pipeline: {pipeline}")
            },
            compat_status,
            compat_label_en,
            compat_label_fr,
            gguf_search_hint,
        });
    }
    Ok((out, next_cursor))
}

fn fetch_ollama_registry_search(query: &str) -> Result<Vec<CatalogItem>, String> {
    let encoded = percent_encode(query);
    let url = format!("https://ollama.com/search?q={encoded}");
    let html = curl_get(&url, None)?;
    Ok(parse_ollama_search_html(&html))
}

pub fn parse_ollama_search_html(html: &str) -> Vec<CatalogItem> {
    const IGNORED_TOP: &[&str] = &[
        "blog", "pricing", "public", "download", "privacy", "terms", "contact-sales",
        "signin", "signup", "search", "models", "settings", "static", "library", "api", "assets",
    ];
    let mut out = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    for seg in html.split("href=\"/") {
        let Some(end) = seg.find('"') else {
            continue;
        };
        let raw = seg[..end].split('?').next().unwrap_or("").trim_matches('/');
        if raw.is_empty() || raw.contains('.') {
            continue;
        }
        let parts: Vec<&str> = raw.split('/').collect();
        let slug = match parts.as_slice() {
            ["library", model] if !model.is_empty() => (*model).to_string(),
            [owner, model] if !owner.is_empty() && !model.is_empty() && !IGNORED_TOP.contains(owner) => {
                format!("{owner}/{model}")
            }
            _ => continue,
        };
        if seen.iter().any(|s| s.eq_ignore_ascii_case(&slug)) {
            continue;
        }
        seen.push(slug.clone());
        let is_community = slug.contains('/');
        out.push(CatalogItem {
            id: slug.clone(),
            display_name: slug.clone(),
            author: if is_community {
                slug.split('/').next().unwrap_or("ollama.com").to_string()
            } else {
                "ollama.com/library".to_string()
            },
            source: "Ollama".to_string(),
            usage: "text".to_string(),
            formats: vec!["Ollama Registry".to_string()],
            license: "registry".to_string(),
            downloads: 0,
            likes: 0,
            gated: false,
            estimated_bytes: 0,
            default_file: format!("{slug}:latest"),
            local_state: "not_installed".to_string(),
            description: format!("Ollama registry — pull `{slug}` on Mac or inspect HF/GGUF for Colab."),
            compat_status: "ollama_ready".to_string(),
            compat_label_en: "Ollama Ready · Mac".to_string(),
            compat_label_fr: "Prêt Ollama · Mac".to_string(),
            gguf_search_hint: None,
        });
        if out.len() >= 20 {
            break;
        }
    }
    out
}

pub fn parse_gguf_shard_info(filename: &str) -> Option<(String, u32, u32)> {
    let lower = filename.to_ascii_lowercase();
    if !lower.ends_with(".gguf") {
        return None;
    }
    let stem = &filename[..filename.len() - 5];
    let (left, total_str) = stem.rsplit_once("-of-")?;
    if total_str.len() != 5 || !total_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let dash_pos = left.len().checked_sub(6)?;
    if left.as_bytes()[dash_pos] != b'-' {
        return None;
    }
    let part_str = &left[dash_pos + 1..];
    if !part_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let part: u32 = part_str.parse().ok()?;
    let total: u32 = total_str.parse().ok()?;
    if total >= 2 && part >= 1 && part <= total {
        Some((left[..dash_pos].to_string(), part, total))
    } else {
        None
    }
}

pub fn group_gguf_shards(files: Vec<HfFileInfo>) -> Vec<HfFileInfo> {
    enum Entry {
        Single(HfFileInfo),
        ShardGroup(String, u32),
    }
    let mut order: Vec<Entry> = Vec::new();
    let mut groups: std::collections::HashMap<(String, u32), (u64, Option<HfFileInfo>)> =
        std::collections::HashMap::new();

    for f in files {
        if let Some((prefix, part, total)) = parse_gguf_shard_info(&f.filename) {
            let key = (prefix.to_ascii_lowercase(), total);
            if !groups.contains_key(&key) {
                order.push(Entry::ShardGroup(key.0.clone(), key.1));
                groups.insert(key.clone(), (0, None));
            }
            if let Some(entry) = groups.get_mut(&key) {
                entry.0 = entry.0.saturating_add(f.size);
                if part == 1 {
                    entry.1 = Some(f);
                }
            }
        } else {
            order.push(Entry::Single(f));
        }
    }

    let mut out = Vec::new();
    for item in order {
        match item {
            Entry::Single(f) => out.push(f),
            Entry::ShardGroup(p, total) => {
                if let Some((total_size, Some(mut first))) = groups.remove(&(p, total)) {
                    if total_size > 0 {
                        first.size = total_size;
                    }
                    first.shard_count = total;
                    first.quant_label = format!("{} ({} parts)", first.quant_label, total);
                    out.push(first);
                }
            }
        }
    }
    out
}

pub fn inspect_hf_repo(state: &SharedState, raw_repo: &str) -> Result<String, String> {
    let clean = normalize_hf_repo_input(raw_repo);
    if clean.is_empty() || clean.contains("..") {
        return Err("Invalid Hugging Face repository identifier".to_string());
    }
    let url = format!("https://huggingface.co/api/models/{clean}?blobs=true");
    let tok = read_hf_token(state);
    let raw = curl_get(&url, tok.as_deref())?;
    let val = parse_json(&raw)?;
    if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
        return Err(sanitize_text(err));
    }
    let author = val.get("author").and_then(|v| v.as_str()).unwrap_or("");
    let sha = val.get("sha").and_then(|v| v.as_str()).unwrap_or("main");
    let pipeline = val.get("pipeline_tag").and_then(|v| v.as_str()).unwrap_or("");
    let tags: Vec<String> = val
        .get("tags")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();
    let gated = val
        .get("gated")
        .map(|g| match g {
            JsonValue::Bool(b) => *b,
            JsonValue::Str(s) => !s.is_empty() && s != "false",
            _ => false,
        })
        .unwrap_or(false);

    let mut files = Vec::new();
    if let Some(siblings) = val.get("siblings").and_then(|v| v.as_array()) {
        for sib in siblings {
            let Some(name) = sib.get("rfilename").and_then(|v| v.as_str()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if !(lower.ends_with(".gguf") || lower.ends_with(".safetensors")) {
                continue;
            }
            let size = sib
                .get("size")
                .and_then(|v| v.as_u64())
                .or_else(|| sib.get("lfs").and_then(|l| l.get("size")).and_then(|v| v.as_u64()))
                .unwrap_or(0);
            let sha256 = sib
                .get("lfs")
                .and_then(|l| l.get("sha256"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let quant_label = detect_quant_label(name);
            files.push(HfFileInfo {
                filename: name.to_string(),
                size,
                sha256,
                quant_label,
                runnable_on_colab: lower.ends_with(".gguf"),
                shard_count: 1,
            });
        }
    }

    let files = group_gguf_shards(files);
    let has_gguf = files.iter().any(|f| f.runnable_on_colab);
    let (compat_status, compat_label_en, compat_label_fr, gguf_search_hint) =
        classify_hf_compatibility(&clean, pipeline, &tags, has_gguf);

    let files_json = array_json(&files, |f| {
        format!(
            "{{\"filename\":\"{}\",\"size\":{},\"sha256\":{},\"quant\":\"{}\",\"runnable_on_colab\":{},\"shard_count\":{}}}",
            escape_json(&f.filename),
            f.size,
            opt_json_str(f.sha256.as_deref()),
            escape_json(&f.quant_label),
            f.runnable_on_colab,
            f.shard_count,
        )
    });
    Ok(format!(
        "{{\"id\":\"{}\",\"author\":\"{}\",\"revision\":\"{}\",\"gated\":{},\"has_gguf\":{},\"compat_status\":\"{}\",\"compat_label_en\":\"{}\",\"compat_label_fr\":\"{}\",\"gguf_search_hint\":{},\"files\":{}}}",
        escape_json(&clean),
        escape_json(author),
        escape_json(sha),
        gated,
        has_gguf,
        escape_json(&compat_status),
        escape_json(&compat_label_en),
        escape_json(&compat_label_fr),
        opt_json_str(gguf_search_hint.as_deref()),
        files_json
    ))
}

fn detect_quant_label(filename: &str) -> String {
    let up = filename.to_ascii_uppercase();
    for tag in ["IQ4_XS", "Q4_K_M", "Q4_K_S", "UD-Q4_K_XL", "Q5_K_M", "Q6_K", "Q8_0", "F16", "IQ3_M", "Q3_K_M", "Q2_K"] {
        if up.contains(tag) {
            return tag.to_string();
        }
    }
    if up.ends_with(".GGUF") { "GGUF".to_string() } else { "Weights".to_string() }
}

pub fn start_hf_download(
    state: Arc<SharedState>,
    raw_repo: String,
    filename: String,
    expected_sha256: Option<String>,
) -> Result<String, String> {
    let clean_repo = normalize_hf_repo_input(&raw_repo);
    let clean_file = filename.trim().trim_start_matches('/').to_string();
    if clean_repo.is_empty() || clean_file.is_empty() || clean_file.contains("..") {
        return Err("Valid repository and filename required".to_string());
    }
    let dir = models_storage_dir(&state).join(clean_repo.replace('/', "__"));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest_path = dir.join(Path::new(&clean_file).file_name().unwrap_or_else(|| std::ffi::OsStr::new("model.gguf")));
    let url = format!("https://huggingface.co/{clean_repo}/resolve/main/{clean_file}");

    let task_id = format!("hf-dl-{}", unix_now());
    let now = unix_now();
    state.upsert_task(TaskRecord {
        id: task_id.clone(),
        kind: "model_download".to_string(),
        title: format!("Downloading {clean_file}"),
        target: "Hugging Face → Mac Local".to_string(),
        status: "running".to_string(),
        steps: vec![TaskStep {
            id: "download".to_string(),
            title: "Downloading GGUF".to_string(),
            status: "active".to_string(),
            detail: "Connecting to Hugging Face Hub".to_string(),
            timestamp: Some(format_hms(now)),
        }],
        bytes_done: None,
        bytes_total: None,
        indeterminate: true,
        started_at: now,
        updated_at: now,
        error_cause: None,
    });
    let tid_ret = task_id.clone();

    thread::spawn(move || {
        let token = read_hf_token(&state);
        let mut args = vec!["-fL", "-sS", "-o", dest_path.to_str().unwrap_or("")];
        if token.is_some() {
            args.push("--config");
            args.push("-");
        }
        args.push(&url);

        let mut cmd = Command::new("/usr/bin/curl");
        cmd.args(&args).stdout(Stdio::piped()).stderr(Stdio::piped());
        if token.is_some() {
            cmd.stdin(Stdio::piped());
        } else {
            cmd.stdin(Stdio::null());
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                mark_task_err(&state, &task_id, &format!("curl spawn error: {e}"));
                return;
            }
        };
        if let Some(tok) = token
            && let Some(mut stdin) = child.stdin.take()
        {
            let _ = stdin.write_all(format!("header = \"Authorization: Bearer {tok}\"\n").as_bytes());
        }
        loop {
            if let Ok(Some(exit)) = child.try_wait() {
                if !exit.success() {
                    let mut err_txt = String::new();
                    if let Some(mut se) = child.stderr.take() {
                        let _ = se.read_to_string(&mut err_txt);
                    }
                    mark_task_err(&state, &task_id, &sanitize_text(&err_txt));
                    return;
                }
                break;
            }
            if let Ok(meta) = fs::metadata(&dest_path) {
                let mut g = state.inner.lock().expect("state");
                if let Some(t) = g.tasks.iter_mut().find(|t| t.id == task_id) {
                    t.bytes_done = Some(meta.len());
                    t.updated_at = unix_now();
                }
            }
            thread::sleep(Duration::from_millis(500));
        }

        let actual_size = fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(0);
        if actual_size == 0 {
            let _ = fs::remove_file(&dest_path);
            mark_task_err(&state, &task_id, "Downloaded file was empty.");
            return;
        }
        if let Some(exp) = expected_sha256.as_deref()
            && !exp.is_empty()
            && let Some(actual_sha) = compute_sha256(&dest_path)
            && !actual_sha.eq_ignore_ascii_case(exp)
        {
            let _ = fs::remove_file(&dest_path);
            mark_task_err(&state, &task_id, "SHA-256 verification failed; file removed.");
            return;
        }

        state.record_local_model(LocalModelRecord {
            id: clean_repo.clone(),
            source: "Hugging Face".to_string(),
            usage: "text".to_string(),
            destination: "mac_local".to_string(),
            local_path: Some(dest_path.display().to_string()),
            state: "downloaded".to_string(),
            bytes: actual_size,
            sha256: expected_sha256,
            updated_at: unix_now(),
        });
        let mut g = state.inner.lock().expect("state");
        if let Some(t) = g.tasks.iter_mut().find(|t| t.id == task_id) {
            t.status = "done".to_string();
            t.bytes_done = Some(actual_size);
            t.bytes_total = Some(actual_size);
            t.indeterminate = false;
            t.updated_at = unix_now();
            if let Some(st) = t.steps.first_mut() {
                st.status = "done".to_string();
                st.detail = "Verified".to_string();
            }
        }
        drop(g);
        state.push_log(&format!("Downloaded & verified {clean_file} ({actual_size} bytes)."));
    });

    Ok(format!("{{\"ok\":true,\"task_id\":\"{}\"}}", escape_json(&tid_ret)))
}

fn mark_task_err(state: &Arc<SharedState>, task_id: &str, msg: &str) {
    let clean = sanitize_text(msg);
    state.push_log(&format!("Model task failed: {clean}"));
    let mut g = state.inner.lock().expect("state");
    g.last_error = Some(clean.clone());
    if let Some(t) = g.tasks.iter_mut().find(|t| t.id == task_id) {
        t.status = "failed".to_string();
        t.error_cause = Some(clean);
        t.updated_at = unix_now();
        if let Some(st) = t.steps.first_mut() {
            st.status = "failed".to_string();
        }
    }
}

fn resolve_local_state(id: &str, records: &[LocalModelRecord]) -> String {
    records
        .iter()
        .find(|r| r.id.eq_ignore_ascii_case(id))
        .map(|r| r.state.clone())
        .unwrap_or_else(|| "not_installed".to_string())
}

fn curl_get(url: &str, token: Option<&str>) -> Result<String, String> {
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args(["-sS", "-L", "--max-time", "18"]);
    if token.is_some() {
        cmd.args(["--config", "-"]).stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    cmd.arg(url).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    if let Some(tok) = token
        && let Some(mut stdin) = child.stdin.take()
    {
        let _ = stdin.write_all(format!("header = \"Authorization: Bearer {tok}\"\n").as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(sanitize_text(&String::from_utf8_lossy(&out.stderr)));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn curl_get_with_headers(url: &str, token: Option<&str>) -> Result<(String, String), String> {
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args(["-sS", "-L", "-D", "-", "--max-time", "18"]);
    if token.is_some() {
        cmd.args(["--config", "-"]).stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    cmd.arg(url).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    if let Some(tok) = token
        && let Some(mut stdin) = child.stdin.take()
    {
        let _ = stdin.write_all(format!("header = \"Authorization: Bearer {tok}\"\n").as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(sanitize_text(&String::from_utf8_lossy(&out.stderr)));
    }
    let raw = String::from_utf8_lossy(&out.stdout).to_string();
    let mut rest = raw.as_str();
    let mut last_headers = String::new();
    while rest.starts_with("HTTP/") {
        if let Some((hdr, body_part)) = rest.split_once("\r\n\r\n") {
            last_headers = hdr.to_string();
            rest = body_part;
        } else if let Some((hdr, body_part)) = rest.split_once("\n\n") {
            last_headers = hdr.to_string();
            rest = body_part;
        } else {
            break;
        }
    }
    Ok((last_headers, rest.to_string()))
}

fn compute_sha256(path: &Path) -> Option<String> {
    let out = Command::new("/usr/bin/shasum")
        .args(["-a", "256", path.to_str()?])
        .output()
        .ok()?;
    out.status.success().then(|| {
        String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_string()
    })
}

pub fn loopback_http_request(
    port: u16,
    method: &str,
    path: &str,
    body: Option<&str>,
    timeout_ms: u64,
) -> Result<(u16, String), String> {
    loopback_request_auth(port, method, path, body, timeout_ms, None)
}

pub fn loopback_request_auth(port: u16, method: &str, path: &str, body: Option<&str>, timeout_ms: u64,
                             key: Option<&str>) -> Result<(u16, String), String> {
    let auth = key.map(|s|format!("Authorization: Bearer {s}\r\n")).unwrap_or_default();
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms.min(2000)))
        .map_err(|e| format!("Connection to 127.0.0.1:{port} failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(timeout_ms)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(2000)));
    let req = if let Some(b) = body {
        format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{auth}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            b.len(),
            b
        )
    } else {
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{auth}Connection: close\r\n\r\n")
    };
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut raw = String::new();
    stream.read_to_string(&mut raw).map_err(|e| e.to_string())?;
    let Some((head, resp_body)) = raw.split_once("\r\n\r\n") else {
        return Err("Invalid HTTP response".to_string());
    };
    let code = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .unwrap_or(500);
    Ok((code, resp_body.to_string()))
}

pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
