use crate::config::{AppConfig, escape_json, mask_key_preview};
use crate::presets::{evaluate_vram_fit, gpus_json, presets_json};
use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DAEMON_VERSION: &str = "2.2.0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerState {
    Stopped,
    Starting,
    Running,
    Stopping,
    Error,
}

impl ServerState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Stopping => "stopping",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub ts: String,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct PrerequisiteStatus {
    pub uv_installed: bool,
    pub colab_cli_installed: bool,
    pub colab_mcp_installed: bool,
    pub ssh_installed: bool,
    pub ollama_installed: bool,
    pub ollama_running: bool,
    pub claude_installed: bool,
    pub claude_mcp_ready: bool,
    pub google_authenticated: bool,
    pub hf_token_present: bool,
    pub ssh_key_ready: bool,
    pub secret_vault_ready: bool,
    pub colab_cli_version: String,
}

impl Default for PrerequisiteStatus {
    fn default() -> Self {
        Self {
            uv_installed: false,
            colab_cli_installed: false,
            colab_mcp_installed: false,
            ssh_installed: true,
            ollama_installed: false,
            ollama_running: false,
            claude_installed: false,
            claude_mcp_ready: false,
            google_authenticated: false,
            hf_token_present: false,
            ssh_key_ready: false,
            secret_vault_ready: true,
            colab_cli_version: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ConnectorInfo {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub ready: bool,
    pub status_label: String,
    pub endpoint: String,
    pub summary_en: String,
    pub summary_fr: String,
    pub snippet: String,
    pub can_auto_configure: bool,
}

#[derive(Clone, Debug)]
pub struct RequestActivity {
    pub id: u64,
    pub ts: String,
    pub channel: String,
    pub client: String,
    pub endpoint: String,
    pub model: String,
    pub gpu: String,
    pub status_code: u16,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub tokens_per_second: f64,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, Default)]
pub struct InferenceTelemetry {
    pub active_llm_requests: u64,
    pub active_tts_requests: u64,
    pub active_client: Option<String>,
    pub active_channel: Option<String>,
    pub active_endpoint: Option<String>,
    pub active_started_at: Option<u64>,
    pub inflight_tokens: u64,
    pub session_prompt_tokens: u64,
    pub session_completion_tokens: u64,
    pub session_requests: u64,
    pub total_prompt_tokens: u64,
    pub total_completion_tokens: u64,
    pub total_requests: u64,
    pub last_tokens_per_second: f64,
    pub last_request_duration_ms: u64,
    pub last_request_at: Option<u64>,
    pub recent_requests: VecDeque<RequestActivity>,
    pub next_request_id: u64,
}

impl InferenceTelemetry {
    pub fn load_persisted(path: &PathBuf) -> Self {
        let mut t = Self::default();
        let Ok(raw) = fs::read_to_string(path) else {
            return t;
        };
        if let Ok(val) = crate::json_util::parse_json(&raw) {
            if let Some(n) = val.get("total_prompt_tokens").and_then(|v| v.as_u64()) {
                t.total_prompt_tokens = n;
            }
            if let Some(n) = val.get("total_completion_tokens").and_then(|v| v.as_u64()) {
                t.total_completion_tokens = n;
            }
            if let Some(n) = val.get("total_requests").and_then(|v| v.as_u64()) {
                t.total_requests = n;
            }
        }
        t
    }

    pub fn save_persisted(&self, path: &PathBuf) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let body = format!(
            "{{\"total_prompt_tokens\":{},\"total_completion_tokens\":{},\"total_requests\":{}}}\n",
            self.total_prompt_tokens, self.total_completion_tokens, self.total_requests
        );
        let tmp = path.with_extension("json.tmp");
        if let Ok(mut f) = OpenOptions::new().create(true).write(true).truncate(true).open(&tmp) {
            let _ = f.write_all(body.as_bytes());
            let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
            let _ = fs::rename(&tmp, path);
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct LocalModelRecord {
    pub id: String,
    pub source: String,
    pub usage: String,
    pub destination: String,
    pub local_path: Option<String>,
    pub state: String,
    pub bytes: u64,
    pub sha256: Option<String>,
    pub updated_at: u64,
}

#[derive(Clone, Debug)]
pub struct TaskStep {
    pub id: String,
    pub title: String,
    pub status: String,
    pub detail: String,
    pub timestamp: Option<String>,
}

#[derive(Clone, Debug)]
pub struct DetectedColabSession {
    pub name: String,
    pub endpoint: String,
    pub gpu: String,
    pub shape: String,
    pub variant: String,
    pub tracked: bool,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct TaskRecord {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub target: String,
    pub status: String,
    pub steps: Vec<TaskStep>,
    pub bytes_done: Option<u64>,
    pub bytes_total: Option<u64>,
    pub indeterminate: bool,
    pub started_at: u64,
    pub updated_at: u64,
    pub error_cause: Option<String>,
}

pub struct InnerState {
    pub state: ServerState,
    pub llm_online: bool,
    pub tts_online: bool,
    pub active_sessions: u32,
    pub session_name: Option<String>,
    pub balance: Option<f64>,
    pub usage_rate: Option<f64>,
    pub cost_status: String,
    pub gpu_active: Option<String>,
    pub vram_total_mb: Option<u64>,
    pub vram_free_mb: Option<u64>,
    pub started_at: Option<u64>,
    pub last_activity_at: Option<u64>,
    pub last_error: Option<String>,
    pub last_message: Option<String>,
    pub colab_session_key: Option<String>,
    pub launchd_autostart: bool,
    pub prerequisites: PrerequisiteStatus,
    pub connectors: Vec<ConnectorInfo>,
    pub local_models: Vec<LocalModelRecord>,
    pub detected_sessions: Vec<DetectedColabSession>,
    pub tasks: Vec<TaskRecord>,
    pub telemetry: InferenceTelemetry,
    pub logs: VecDeque<LogEntry>,
}

pub struct SharedState {
    pub config: RwLock<AppConfig>,
    pub config_path: PathBuf,
    pub data_dir: PathBuf,
    pub telemetry_path: PathBuf,
    pub gateway_key: String,
    pub admin_key:String,
    pub api_keys: Mutex<crate::api_keys::KeyStore>,
    pub lab:crate::lab::Lab,
    pub no_colab: AtomicBool,
    pub tunnel_child: Mutex<Option<std::process::Child>>,
    pub lock_file: Mutex<Option<File>>,
    pub inner: Mutex<InnerState>,
}

impl SharedState {
    pub fn new(config: AppConfig, config_path: PathBuf, data_dir: PathBuf, gateway_key: String, no_colab: bool) -> Arc<Self> {
        let telemetry_path = data_dir.join("telemetry.json");
        let telemetry = InferenceTelemetry::load_persisted(&telemetry_path);
        Arc::new(Self {
            config: RwLock::new(config),
            config_path,
            admin_key:crate::lab::admin(&data_dir),
            api_keys: Mutex::new(crate::api_keys::KeyStore::load(&data_dir)),
            lab:crate::lab::Lab::new(&data_dir),
            data_dir,
            telemetry_path,
            gateway_key,
            no_colab: AtomicBool::new(no_colab),
            tunnel_child: Mutex::new(None),
            lock_file: Mutex::new(None),
            inner: Mutex::new(InnerState {
                state: ServerState::Stopped,
                llm_online: false,
                tts_online: false,
                active_sessions: 0,
                session_name: None,
                balance: None,
                usage_rate: None,
                cost_status: "0.00".to_string(),
                gpu_active: None,
                vram_total_mb: None,
                vram_free_mb: None,
                started_at: None,
                last_activity_at: None,
                last_error: None,
                last_message: None,
                colab_session_key: None,
                launchd_autostart: false,
                prerequisites: PrerequisiteStatus::default(),
                connectors: Vec::new(),
                local_models: Vec::new(),
                detected_sessions: Vec::new(),
                tasks: Vec::new(),
                telemetry,
                logs: VecDeque::with_capacity(200),
            }),
        })
    }

    pub fn current_state(&self) -> ServerState {
        self.inner.lock().expect("state").state
    }

    pub fn push_log(&self, msg: &str) {
        let clean = sanitize_text(msg);
        let entry = LogEntry {
            ts: format_hms(unix_now()),
            message: clean,
        };
        let mut g = self.inner.lock().expect("state");
        if g.logs.len() >= 180 {
            g.logs.pop_front();
        }
        g.logs.push_back(entry);
    }

    pub fn touch_activity(&self) {
        self.inner.lock().expect("state").last_activity_at = Some(unix_now());
    }

    pub fn begin_inference_request(&self, channel: &str, client: &str, endpoint: &str) {
        let now = unix_now();
        let mut g = self.inner.lock().expect("state");
        g.last_activity_at = Some(now);
        if channel == "voice" {
            g.telemetry.active_tts_requests = g.telemetry.active_tts_requests.saturating_add(1);
        } else {
            g.telemetry.active_llm_requests = g.telemetry.active_llm_requests.saturating_add(1);
            g.telemetry.inflight_tokens = 0;
        }
        g.telemetry.active_client = Some(client.to_string());
        g.telemetry.active_channel = Some(channel.to_string());
        g.telemetry.active_endpoint = Some(endpoint.to_string());
        g.telemetry.active_started_at = Some(now);
    }

    pub fn update_inflight_tokens(&self, tokens: u64) {
        let mut g = self.inner.lock().expect("state");
        if tokens > g.telemetry.inflight_tokens {
            g.telemetry.inflight_tokens = tokens;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn finish_inference_request(
        &self,
        channel: &str,
        client: &str,
        endpoint: &str,
        status_code: u16,
        prompt_tokens: u64,
        completion_tokens: u64,
        tps_tenths: u64,
        duration_ms: u64,
    ) {
        let now = unix_now();
        let cfg = self.config.read().expect("config").clone();
        let mut g = self.inner.lock().expect("state");
        if channel == "voice" {
            g.telemetry.active_tts_requests = g.telemetry.active_tts_requests.saturating_sub(1);
        } else {
            g.telemetry.active_llm_requests = g.telemetry.active_llm_requests.saturating_sub(1);
        }
        if g.telemetry.active_llm_requests == 0 && g.telemetry.active_tts_requests == 0 {
            g.telemetry.active_client = None;
            g.telemetry.active_channel = None;
            g.telemetry.active_endpoint = None;
            g.telemetry.active_started_at = None;
            g.telemetry.inflight_tokens = 0;
        }
        g.telemetry.session_prompt_tokens = g.telemetry.session_prompt_tokens.saturating_add(prompt_tokens);
        g.telemetry.session_completion_tokens = g.telemetry.session_completion_tokens.saturating_add(completion_tokens);
        g.telemetry.session_requests = g.telemetry.session_requests.saturating_add(1);
        g.telemetry.total_prompt_tokens = g.telemetry.total_prompt_tokens.saturating_add(prompt_tokens);
        g.telemetry.total_completion_tokens = g.telemetry.total_completion_tokens.saturating_add(completion_tokens);
        g.telemetry.total_requests = g.telemetry.total_requests.saturating_add(1);

        let tps = (tps_tenths as f64) / 10.0;
        if tps > 0.0 {
            g.telemetry.last_tokens_per_second = tps;
        }
        g.telemetry.last_request_duration_ms = duration_ms;
        g.telemetry.last_request_at = Some(now);

        let req_id = g.telemetry.next_request_id + 1;
        g.telemetry.next_request_id = req_id;
        let gpu_label = g.gpu_active.clone().unwrap_or_else(|| {
            if cfg.execution_mode == "mac_local" {
                "Mac Local".to_string()
            } else {
                cfg.gpu_type.clone()
            }
        });
        let rec = RequestActivity {
            id: req_id,
            ts: format_hms(now),
            channel: channel.to_string(),
            client: client.to_string(),
            endpoint: endpoint.to_string(),
            model: cfg.model_alias.clone(),
            gpu: gpu_label,
            status_code,
            prompt_tokens,
            completion_tokens,
            tokens_per_second: tps,
            duration_ms,
        };
        if g.telemetry.recent_requests.len() >= 20 {
            g.telemetry.recent_requests.pop_back();
        }
        g.telemetry.recent_requests.push_front(rec);
        let snap = g.telemetry.clone();
        drop(g);
        snap.save_persisted(&self.telemetry_path);
    }

    pub fn upsert_task(&self, task: TaskRecord) {
        let mut g = self.inner.lock().expect("state");
        if let Some(existing) = g.tasks.iter_mut().find(|t| t.id == task.id) {
            *existing = task;
        } else {
            g.tasks.insert(0, task);
            if g.tasks.len() > 25 {
                g.tasks.truncate(25);
            }
        }
    }

    pub fn record_local_model(&self, rec: LocalModelRecord) {
        let mut g = self.inner.lock().expect("state");
        if let Some(e) = g.local_models.iter_mut().find(|m| m.id.eq_ignore_ascii_case(&rec.id)) {
            *e = rec;
        } else {
            g.local_models.push(rec);
        }
    }

    pub fn to_status_json(&self) -> String {
        let cfg = self.config.read().expect("config").clone();
        let g = self.inner.lock().expect("state");
        let now = unix_now();
        let uptime_seconds = g.started_at.map(|s| now.saturating_sub(s)).unwrap_or(0);
        let idle_seconds = g.last_activity_at.map(|a| now.saturating_sub(a)).unwrap_or(0);
        let vram = evaluate_vram_fit(&cfg.gpu_type, cfg.model_vram_gb, cfg.context_length, cfg.enable_tts);

        let runtime_target = if cfg.execution_mode == "mac_local" {
            "Mac Local · Ollama".to_string()
        } else {
            format!(
                "Google Colab · GPU {}{}",
                g.gpu_active.as_deref().unwrap_or(&cfg.gpu_type),
                if cfg.high_mem { " (High-RAM)" } else { "" }
            )
        };
        let storage_path = if cfg.execution_mode == "mac_local" {
            format!("~/.ollama/models ({})", cfg.model_alias)
        } else {
            format!("/content/koino-labstudio/models/{}", cfg.model_file)
        };
        let storage_type = if cfg.execution_mode == "mac_local" {
            "Local Mac Storage"
        } else {
            "Colab Ephemeral VM"
        };

        let prereq_json = format!(
            concat!(
                "{{\"uv_installed\":{},\"colab_cli_installed\":{},\"colab_mcp_installed\":{},",
                "\"ssh_installed\":{},\"ollama_installed\":{},\"ollama_running\":{},",
                "\"claude_installed\":{},\"claude_mcp_ready\":{},\"google_authenticated\":{},\"hf_token_present\":{},",
                "\"ssh_key_ready\":{},\"secret_vault_ready\":{},\"colab_cli_version\":\"{}\"}}"
            ),
            g.prerequisites.uv_installed,
            g.prerequisites.colab_cli_installed,
            g.prerequisites.colab_mcp_installed,
            g.prerequisites.ssh_installed,
            g.prerequisites.ollama_installed,
            g.prerequisites.ollama_running,
            g.prerequisites.claude_installed,
            g.prerequisites.claude_mcp_ready,
            g.prerequisites.google_authenticated,
            g.prerequisites.hf_token_present,
            g.prerequisites.ssh_key_ready,
            g.prerequisites.secret_vault_ready,
            escape_json(&g.prerequisites.colab_cli_version),
        );

        let connectors_json = array_json(&g.connectors, |c| {
            format!(
                concat!(
                    "{{\"id\":\"{}\",\"name\":\"{}\",\"kind\":\"{}\",\"ready\":{},",
                    "\"status_label\":\"{}\",\"endpoint\":\"{}\",\"summary_en\":\"{}\",",
                    "\"summary_fr\":\"{}\",\"snippet\":\"{}\",\"can_auto_configure\":{}}}"
                ),
                escape_json(&c.id),
                escape_json(&c.name),
                escape_json(&c.kind),
                c.ready,
                escape_json(&c.status_label),
                escape_json(&c.endpoint),
                escape_json(&c.summary_en),
                escape_json(&c.summary_fr),
                escape_json(&c.snippet),
                c.can_auto_configure,
            )
        });

        let recent_json = array_json(&Vec::from_iter(g.telemetry.recent_requests.iter().cloned()), |r| {
            format!(
                "{{\"id\":{},\"ts\":\"{}\",\"channel\":\"{}\",\"client\":\"{}\",\"endpoint\":\"{}\",\"model\":\"{}\",\"gpu\":\"{}\",\"status_code\":{},\"prompt_tokens\":{},\"completion_tokens\":{},\"tokens_per_second\":{:.1},\"duration_ms\":{}}}",
                r.id,
                escape_json(&r.ts),
                escape_json(&r.channel),
                escape_json(&r.client),
                escape_json(&r.endpoint),
                escape_json(&r.model),
                escape_json(&r.gpu),
                r.status_code,
                r.prompt_tokens,
                r.completion_tokens,
                r.tokens_per_second,
                r.duration_ms,
            )
        });

        let telemetry_json = format!(
            concat!(
                "{{\"active_llm_requests\":{},\"active_tts_requests\":{},\"active_client\":{},",
                "\"active_channel\":{},\"active_endpoint\":{},\"active_started_at\":{},\"inflight_tokens\":{},",
                "\"session_prompt_tokens\":{},\"session_completion_tokens\":{},\"session_requests\":{},",
                "\"total_prompt_tokens\":{},\"total_completion_tokens\":{},\"total_requests\":{},",
                "\"last_tokens_per_second\":{:.1},\"last_request_duration_ms\":{},\"last_request_at\":{},",
                "\"recent_requests\":{}}}"
            ),
            g.telemetry.active_llm_requests,
            g.telemetry.active_tts_requests,
            opt_json_str(g.telemetry.active_client.as_deref()),
            opt_json_str(g.telemetry.active_channel.as_deref()),
            opt_json_str(g.telemetry.active_endpoint.as_deref()),
            opt_json_u64(g.telemetry.active_started_at),
            g.telemetry.inflight_tokens,
            g.telemetry.session_prompt_tokens,
            g.telemetry.session_completion_tokens,
            g.telemetry.session_requests,
            g.telemetry.total_prompt_tokens,
            g.telemetry.total_completion_tokens,
            g.telemetry.total_requests,
            g.telemetry.last_tokens_per_second,
            g.telemetry.last_request_duration_ms,
            opt_json_u64(g.telemetry.last_request_at),
            recent_json,
        );

        let tasks_json = array_json(&g.tasks, |t| {
            let steps = array_json(&t.steps, |s| {
                format!(
                    "{{\"id\":\"{}\",\"title\":\"{}\",\"status\":\"{}\",\"detail\":\"{}\",\"timestamp\":{}}}",
                    escape_json(&s.id),
                    escape_json(&s.title),
                    escape_json(&s.status),
                    escape_json(&s.detail),
                    opt_json_str(s.timestamp.as_deref()),
                )
            });
            format!(
                "{{\"id\":\"{}\",\"kind\":\"{}\",\"title\":\"{}\",\"target\":\"{}\",\"status\":\"{}\",\"steps\":{},\"bytes_done\":{},\"bytes_total\":{},\"indeterminate\":{},\"error_cause\":{}}}",
                escape_json(&t.id),
                escape_json(&t.kind),
                escape_json(&t.title),
                escape_json(&t.target),
                escape_json(&t.status),
                steps,
                opt_json_u64(t.bytes_done),
                opt_json_u64(t.bytes_total),
                t.indeterminate,
                opt_json_str(t.error_cause.as_deref()),
            )
        });

        let logs_json = array_json(&Vec::from_iter(g.logs.iter().cloned()), |l| {
            format!("{{\"ts\":\"{}\",\"message\":\"{}\"}}", escape_json(&l.ts), escape_json(&l.message))
        });

        let vram_json = format!(
            "{{\"status\":\"{}\",\"estimated_vram_gb\":{:.1},\"available_vram_gb\":{:.1},\"message_en\":\"{}\",\"message_fr\":\"{}\"}}",
            escape_json(&vram.status),
            vram.estimated_vram_gb,
            vram.available_vram_gb,
            escape_json(&vram.message_en),
            escape_json(&vram.message_fr),
        );

        let location_json = format!(
            "{{\"model_repo\":\"{}\",\"model_file\":\"{}\",\"model_alias\":\"{}\",\"runtime_target\":\"{}\",\"storage_path\":\"{}\",\"storage_type\":\"{}\",\"enable_tts\":{},\"tts_model\":\"{}\",\"mac_models_dir\":\"{}\"}}",
            escape_json(&cfg.model_repo),
            escape_json(&cfg.model_file),
            escape_json(&cfg.model_alias),
            escape_json(&runtime_target),
            escape_json(&storage_path),
            escape_json(storage_type),
            cfg.enable_tts,
            escape_json(&cfg.tts_model),
            escape_json(&self.data_dir.join("Models").display().to_string()),
        );

        let detected_sessions_json = array_json(&g.detected_sessions, |s| {
            format!(
                "{{\"name\":\"{}\",\"endpoint\":\"{}\",\"gpu\":\"{}\",\"shape\":\"{}\",\"variant\":\"{}\",\"tracked\":{}}}",
                escape_json(&s.name),
                escape_json(&s.endpoint),
                escape_json(&s.gpu),
                escape_json(&s.shape),
                escape_json(&s.variant),
                s.tracked,
            )
        });

        format!(
            concat!(
                "{{",
                "\"version\":\"{}\",\"pid\":{},\"state\":\"{}\",\"llm_online\":{},\"tts_online\":{},",
                "\"active_sessions\":{},\"session_name\":{},\"balance\":{},\"usage_rate\":{},\"cost_status\":\"{}\",",
                "\"gpu_active\":{},\"vram_total_mb\":{},\"vram_free_mb\":{},\"uptime_seconds\":{},\"idle_seconds\":{},",
                "\"last_error\":{},\"last_message\":{},\"launchd_autostart\":{},",
                "\"gateway_url\":\"http://127.0.0.1:{}/v1\",\"tts_url\":\"http://127.0.0.1:{}/v1\",\"gateway_key_preview\":\"{}\",",
                "\"config\":{},\"vram_fit\":{},\"gpus\":{},\"presets\":{},",
                "\"prerequisites\":{},\"connectors\":{},\"model_location\":{},\"telemetry\":{},\"detected_sessions\":{},\"tasks\":{},\"logs\":{}",
                "}}"
            ),
            escape_json(DAEMON_VERSION),
            std::process::id(),
            g.state.as_str(),
            g.llm_online,
            g.tts_online,
            g.active_sessions,
            opt_json_str(g.session_name.as_deref()),
            opt_json_f64(g.balance),
            opt_json_f64(g.usage_rate),
            escape_json(&g.cost_status),
            opt_json_str(g.gpu_active.as_deref()),
            opt_json_u64(g.vram_total_mb),
            opt_json_u64(g.vram_free_mb),
            uptime_seconds,
            idle_seconds,
            opt_json_str(g.last_error.as_deref()),
            opt_json_str(g.last_message.as_deref()),
            g.launchd_autostart,
            cfg.llm_listen_port,
            cfg.tts_listen_port,
            escape_json(&mask_key_preview(&self.gateway_key)),
            cfg.to_json(),
            vram_json,
            gpus_json(),
            presets_json(),
            prereq_json,
            connectors_json,
            location_json,
            telemetry_json,
            detected_sessions_json,
            tasks_json,
            logs_json,
        )
    }
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn format_hms(unix_secs: u64) -> String {
    let secs_of_day = unix_secs % 86400;
    let h = secs_of_day / 3600;
    let m = (secs_of_day % 3600) / 60;
    let s = secs_of_day % 60;
    format!("{h:02}:{m:02}:{s:02}Z")
}

pub fn sanitize_text(input: &str) -> String {
    let mut s = input.to_string();
    if let Some(idx) = s.find("-----BEGIN ") {
        s.replace_range(idx.., "[REDACTED_PRIVATE_KEY]");
    }
    for prefix in ["Authorization: Bearer ", "Bearer "] {
        let mut cursor = 0usize;
        while cursor < s.len()
            && let Some(rel) = s[cursor..].find(prefix)
        {
            let pos = cursor + rel;
            let start = pos + prefix.len();
            let end = s[start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | '}'))
                .map(|o| start + o)
                .unwrap_or(s.len());
            if !s[start..end].starts_with("[REDACTED") {
                s.replace_range(start..end, "[REDACTED]");
                cursor = start + "[REDACTED]".len();
            } else {
                cursor = end;
            }
        }
    }
    for token_prefix in ["hf_", "sk-proj-", "sk-ant-", "sk-koino-", "sk-", "ghp_", "gho_", "github_pat_", "AIza", "ya29."] {
        let mut cursor = 0usize;
        while cursor < s.len()
            && let Some(rel) = s[cursor..].find(token_prefix)
        {
            let pos = cursor + rel;
            let end = s[pos..]
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ')' | '}'))
                .map(|o| pos + o)
                .unwrap_or(s.len());
            s.replace_range(pos..end, "[REDACTED_TOKEN]");
            cursor = pos + "[REDACTED_TOKEN]".len();
        }
    }
    let mut cursor = 0usize;
    let colab_prefix = "https://colab.research.google.com/";
    while cursor < s.len()
        && let Some(rel) = s[cursor..].find(colab_prefix)
    {
        let pos = cursor + rel;
        let end = s[pos..]
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ')'))
            .map(|o| pos + o)
            .unwrap_or(s.len());
        if !s[pos..end].contains("[REDACTED_SESSION]") {
            s.replace_range(pos..end, "https://colab.research.google.com/[REDACTED_SESSION]");
            cursor = pos + "https://colab.research.google.com/[REDACTED_SESSION]".len();
        } else {
            cursor = end;
        }
    }
    s
}

pub fn opt_json_str(v: Option<&str>) -> String {
    match v {
        Some(s) => format!("\"{}\"", escape_json(s)),
        None => "null".to_string(),
    }
}

pub fn opt_json_u64(v: Option<u64>) -> String {
    match v {
        Some(n) => n.to_string(),
        None => "null".to_string(),
    }
}

pub fn opt_json_f64(v: Option<f64>) -> String {
    match v {
        Some(n) => format!("{n:.2}"),
        None => "null".to_string(),
    }
}

pub fn array_json<T, F: Fn(&T) -> String>(items: &[T], render: F) -> String {
    let mut out = String::from("[");
    for (idx, it) in items.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&render(it));
    }
    out.push(']');
    out
}
