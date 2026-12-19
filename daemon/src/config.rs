use crate::json_util::parse_json;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct AppConfig {
    pub language: String,
    pub appearance_mode: String,
    pub onboarding_completed: bool,
    pub execution_mode: String,
    pub gpu_type: String,
    pub high_mem: bool,
    pub context_length: u32,
    pub model_preset_id: String,
    pub model_source: String,
    pub model_repo: String,
    pub model_file: String,
    pub model_alias: String,
    pub model_vram_gb: f64,
    pub enable_tts: bool,
    pub tts_model: String,
    pub use_drive_cache: bool,
    pub idle_timeout_seconds: u64,
    pub auto_wake: bool,
    pub llm_listen_port: u16,
    pub tts_listen_port: u16,
    pub control_port: u16,
    pub llm_upstream_port: u16,
    pub tts_upstream_port: u16,
    pub remote_mcp_url: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: "en".to_string(),
            appearance_mode: "system".to_string(),
            onboarding_completed: false,
            execution_mode: "colab".to_string(),
            gpu_type: "T4".to_string(),
            high_mem: false,
            context_length: 32768,
            model_preset_id: "qwen3-14b-iq4".to_string(),
            model_source: "huggingface".to_string(),
            model_repo: "unsloth/Qwen3-14B-GGUF".to_string(),
            model_file: "Qwen3-14B-IQ4_XS.gguf".to_string(),
            model_alias: "koino-llm".to_string(),
            model_vram_gb: 8.2,
            enable_tts: false,
            tts_model: "Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice".to_string(),
            use_drive_cache: false,
            idle_timeout_seconds: 1200,
            auto_wake: true,
            llm_listen_port: 18080,
            tts_listen_port: 18081,
            control_port: 18089,
            llm_upstream_port: 18180,
            tts_upstream_port: 18181,
            remote_mcp_url: None,
        }
    }
}

pub fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn data_dir() -> PathBuf {
    if let Some(over) = env::var_os("KOINO_DATA_DIR") {
        let p = PathBuf::from(over);
        if !p.as_os_str().is_empty() {
            return p;
        }
    }
    home_dir().join("Library/Application Support/KOINO labstudio")
}

pub fn default_config_path() -> PathBuf {
    data_dir().join("config.json")
}

pub fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn random_hex_token(bytes_len: usize) -> String {
    let mut buf = vec![0u8; bytes_len];
    if let Ok(mut f) = fs::File::open("/dev/urandom")
        && f.read_exact(&mut buf).is_ok()
    {
        return buf.iter().map(|b| format!("{b:02x}")).collect();
    }
    format!("koino{:016x}", std::process::id() as u64 ^ 0x9e37_79b9_7f4a_7c15)
}

pub fn load_or_create_gateway_key(dir: &Path) -> String {
    let _ = fs::create_dir_all(dir);
    let key_path = dir.join("gateway.key");
    if let Ok(raw) = fs::read_to_string(&key_path) {
        let trimmed = raw.trim().to_string();
        if trimmed.len() >= 16 {
            return trimmed;
        }
    }
    let key = format!("sk-koino-{}", random_hex_token(16));
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&key_path)
    {
        let _ = f.write_all(key.as_bytes());
        let _ = fs::set_permissions(&key_path, fs::Permissions::from_mode(0o600));
    }
    key
}

pub fn mask_key_preview(key: &str) -> String {
    if key.len() <= 8 {
        return "••••••••".to_string();
    }
    let tail = &key[key.len().saturating_sub(4)..];
    format!("sk-koino-••••{tail}")
}

pub fn secrets_dir(dir: &Path) -> PathBuf {
    dir.join("secrets")
}

pub fn save_local_secret(dir: &Path, account: &str, value: &str) -> std::io::Result<()> {
    let trimmed = value.trim();
    if trimmed.is_empty() || account.contains("..") || account.contains('/') {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "Invalid secret input"));
    }
    let sdir = secrets_dir(dir);
    fs::create_dir_all(&sdir)?;
    fs::set_permissions(&sdir, fs::Permissions::from_mode(0o700))?;
    let target = sdir.join(account);
    let tmp = sdir.join(format!("{account}.tmp"));
    {
        let mut f = OpenOptions::new().create(true).write(true).truncate(true).open(&tmp)?;
        f.write_all(trimmed.as_bytes())?;
        f.sync_all()?;
    }
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    fs::rename(&tmp, &target)?;
    Ok(())
}

pub fn read_local_secret(dir: &Path, account: &str) -> Option<String> {
    if account.contains("..") || account.contains('/') {
        return None;
    }
    let raw = fs::read_to_string(secrets_dir(dir).join(account)).ok()?;
    let trimmed = raw.trim().to_string();
    if trimmed.is_empty() { None } else { Some(trimmed) }
}

pub fn has_local_secret(dir: &Path, account: &str) -> bool {
    read_local_secret(dir, account).is_some()
}

pub fn delete_local_secret(dir: &Path, account: &str) {
    if account.contains("..") || account.contains('/') {
        return;
    }
    let _ = fs::remove_file(secrets_dir(dir).join(account));
}

impl AppConfig {
    pub fn load_or_create(path: &Path) -> Self {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(text) = fs::read_to_string(path)
            && let Some(cfg) = Self::from_json(&text)
        {
            return cfg;
        }
        let cfg = Self::default();
        let _ = cfg.save(path);
        cfg
    }

    pub fn from_json(text: &str) -> Option<Self> {
        let val = parse_json(text).ok()?;
        let mut cfg = Self::default();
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
            && !s.is_empty()
        {
            cfg.gpu_type = s.to_ascii_uppercase();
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
        if let Some(s) = val.get("model_repo").and_then(|v| v.as_str()) {
            cfg.model_repo = s.to_string();
        }
        if let Some(s) = val.get("model_file").and_then(|v| v.as_str()) {
            cfg.model_file = s.to_string();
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
        if let Some(n) = val.get("llm_listen_port").and_then(|v| v.as_u64())
            && (1024..=65535).contains(&n)
        {
            cfg.llm_listen_port = n as u16;
        }
        if let Some(n) = val.get("tts_listen_port").and_then(|v| v.as_u64())
            && (1024..=65535).contains(&n)
        {
            cfg.tts_listen_port = n as u16;
        }
        if let Some(n)=val.get("llm_upstream_port").and_then(|v|v.as_u64()).filter(|v|(1024..=65535).contains(v)){cfg.llm_upstream_port=n as u16;}
        if let Some(n)=val.get("tts_upstream_port").and_then(|v|v.as_u64()).filter(|v|(1024..=65535).contains(v)){cfg.tts_upstream_port=n as u16;}
        if let Some(n) = val.get("control_port").and_then(|v| v.as_u64())
            && (1024..=65535).contains(&n)
        {
            cfg.control_port = n as u16;
        }
        if let Some(s) = val.get("remote_mcp_url").and_then(|v| v.as_str())
            && s.starts_with("https://")
        {
            cfg.remote_mcp_url = Some(s.to_string());
        }
        Some(cfg)
    }

    pub fn to_json(&self) -> String {
        let mcp = match &self.remote_mcp_url {
            Some(u) => format!("\"{}\"", escape_json(u)),
            None => "null".to_string(),
        };
        format!(
            concat!(
                "{{\n",
                "  \"language\": \"{}\",\n",
                "  \"appearance_mode\": \"{}\",\n",
                "  \"onboarding_completed\": {},\n",
                "  \"execution_mode\": \"{}\",\n",
                "  \"gpu_type\": \"{}\",\n",
                "  \"high_mem\": {},\n",
                "  \"context_length\": {},\n",
                "  \"model_preset_id\": \"{}\",\n",
                "  \"model_source\": \"{}\",\n",
                "  \"model_repo\": \"{}\",\n",
                "  \"model_file\": \"{}\",\n",
                "  \"model_alias\": \"{}\",\n",
                "  \"model_vram_gb\": {:.2},\n",
                "  \"enable_tts\": {},\n",
                "  \"tts_model\": \"{}\",\n",
                "  \"use_drive_cache\": {},\n",
                "  \"idle_timeout_seconds\": {},\n",
                "  \"auto_wake\": {},\n",
                "  \"llm_listen_port\": {},\n",
                "  \"tts_listen_port\": {},\n",
                "  \"control_port\": {},\n",
                "  \"llm_upstream_port\": {},\n",
                "  \"tts_upstream_port\": {},\n",
                "  \"remote_mcp_url\": {}\n",
                "}}"
            ),
            escape_json(&self.language),
            escape_json(&self.appearance_mode),
            self.onboarding_completed,
            escape_json(&self.execution_mode),
            escape_json(&self.gpu_type),
            self.high_mem,
            self.context_length,
            escape_json(&self.model_preset_id),
            escape_json(&self.model_source),
            escape_json(&self.model_repo),
            escape_json(&self.model_file),
            escape_json(&self.model_alias),
            self.model_vram_gb,
            self.enable_tts,
            escape_json(&self.tts_model),
            self.use_drive_cache,
            self.idle_timeout_seconds,
            self.auto_wake,
            self.llm_listen_port,
            self.tts_listen_port,
            self.control_port,
            self.llm_upstream_port,
            self.tts_upstream_port,
            mcp
        )
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        {
            let mut f = OpenOptions::new().create(true).write(true).truncate(true).open(&tmp)?;
            f.write_all(self.to_json().as_bytes())?;
            f.sync_all()?;
        }
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
        fs::rename(&tmp, path)?;
        Ok(())
    }
}
