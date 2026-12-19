use crate::config::{escape_json, has_local_secret, home_dir, random_hex_token, read_local_secret};
use crate::models_hub::inspect_ollama_runtime;
use crate::state::{
    DetectedColabSession, PrerequisiteStatus, ServerState, SharedState, TaskRecord, TaskStep,
    format_hms, unix_now,
};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

const COLAB_SERVER_PY: &str = include_str!("bootstrap/koino_colab_server.py");
const COLAB_TTS_PY: &str = include_str!("bootstrap/koino_tts_server.py");
const KOINO_KEYRING_PY: &str = include_str!("bootstrap/koino_keyring.py");
pub const LAUNCHD_AGENT_LABEL: &str = "io.koino.labstudio.daemon";

pub fn find_binary(name: &str) -> Option<PathBuf> {
    let home = home_dir();
    let candidates = [
        home.join(".local/bin").join(name),
        PathBuf::from("/opt/homebrew/bin").join(name),
        PathBuf::from("/usr/local/bin").join(name),
        PathBuf::from("/usr/bin").join(name),
    ];
    for c in candidates {
        if c.exists() {
            return Some(c);
        }
    }
    Command::new("/usr/bin/which")
        .arg(name)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
}

pub fn augmented_path() -> String {
    let home = home_dir();
    format!(
        "{}:{}:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
        home.join(".local/bin").display(),
        home.join(".cargo/bin").display()
    )
}

/// Stages KOINO's private chmod-0600 keyring module & returns `(PYTHONPATH, KOINO_KEYRING_FILE)`
/// so `google-colab-cli` never reads/writes macOS Keychain (`python3.13` password prompts).
pub fn ensure_colab_keyring_env(data_dir: &Path) -> (String, String) {
    let py_dir = data_dir.join("py-keyring");
    let _ = fs::create_dir_all(&py_dir);
    let _ = fs::set_permissions(&py_dir, fs::Permissions::from_mode(0o700));
    let module_path = py_dir.join("koino_keyring.py");
    let needs_write = fs::read_to_string(&module_path)
        .map(|existing| existing != KOINO_KEYRING_PY)
        .unwrap_or(true);
    if needs_write {
        let _ = fs::write(&module_path, KOINO_KEYRING_PY);
        let _ = fs::set_permissions(&module_path, fs::Permissions::from_mode(0o600));
    }

    let secrets_dir = data_dir.join("secrets");
    let _ = fs::create_dir_all(&secrets_dir);
    let _ = fs::set_permissions(&secrets_dir, fs::Permissions::from_mode(0o700));
    let keyring_file = secrets_dir.join("colab_oauth.json");

    let mut pythonpath = py_dir.display().to_string();
    if let Ok(existing) = std::env::var("PYTHONPATH")
        && !existing.trim().is_empty()
    {
        pythonpath.push(':');
        pythonpath.push_str(existing.trim());
    }
    (pythonpath, keyring_file.display().to_string())
}

pub fn colab_command(colab_bin: &Path, data_dir: &Path) -> Command {
    let (pythonpath, keyring_file) = ensure_colab_keyring_env(data_dir);
    let mut cmd = Command::new(colab_bin);
    cmd.env("PATH", augmented_path())
        .env("PYTHON_KEYRING_BACKEND", "koino_keyring.PrivateFileKeyring")
        .env("PYTHONPATH", pythonpath)
        .env("KOINO_KEYRING_FILE", keyring_file);
    cmd
}

pub fn colab_python_interpreter(colab_bin: &Path) -> Option<PathBuf> {
    if let Ok(raw) = fs::read_to_string(colab_bin)
        && let Some(first_line) = raw.lines().next()
        && let Some(shebang) = first_line.strip_prefix("#!")
        && let Some(interp) = shebang.split_whitespace().next()
    {
        let p = PathBuf::from(interp);
        if p.exists() {
            return Some(p);
        }
    }
    if let Ok(canon) = fs::canonicalize(colab_bin)
        && let Some(parent) = canon.parent()
    {
        for name in ["python", "python3"] {
            let candidate = parent.join(name);
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    find_binary("python3")
}

/// Checks if Google Colab OAuth credentials exist in KOINO's private 0600 keyring file (never macOS Keychain).
pub fn has_colab_oauth_token(data_dir: &Path) -> bool {
    let keyring_file = data_dir.join("secrets/colab_oauth.json");
    if let Ok(raw) = fs::read_to_string(&keyring_file)
        && let Ok(val) = crate::json_util::parse_json(&raw)
        && let Some(svc) = val.get("google-colab-cli")
    {
        if svc
            .get("oauth_token")
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.trim().is_empty())
        {
            return true;
        }
        if let crate::json_util::JsonValue::Obj(entries) = svc
            && entries.iter().any(|(_, v)| v.as_str().is_some_and(|s| !s.trim().is_empty()))
        {
            return true;
        }
    }
    home_dir().join(".config/colab-cli/token.json").exists()
}

pub fn parse_colab_sessions_output(output: &str) -> Vec<DetectedColabSession> {
    let mut sessions = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        let Some(close_idx) = trimmed.find(']') else {
            continue;
        };
        let raw_name = trimmed[1..close_idx].trim();
        let rest = trimmed[close_idx + 1..].trim();
        if rest.is_empty() || raw_name.eq_ignore_ascii_case("colab") || !rest.contains("Hardware:") {
            continue;
        }
        let mut parts = rest.split('|').map(|s| s.trim());
        let endpoint = parts.next().unwrap_or("").to_string();
        if endpoint.is_empty() {
            continue;
        }
        let mut gpu = "CPU".to_string();
        let mut shape = "STANDARD".to_string();
        let mut variant = "DEFAULT".to_string();
        for seg in parts {
            if let Some(v) = seg.strip_prefix("Hardware:") {
                let g = v.trim();
                if !g.is_empty() {
                    gpu = g.to_string();
                }
            } else if let Some(v) = seg.strip_prefix("Shape:") {
                let sh = v.trim();
                if !sh.is_empty() {
                    shape = sh.to_string();
                }
            } else if let Some(v) = seg.strip_prefix("Variant:") {
                let var = v.trim();
                if !var.is_empty() {
                    variant = var.to_string();
                }
            }
        }
        let tracked = raw_name != "?" && !raw_name.is_empty();
        sessions.push(DetectedColabSession {
            name: raw_name.to_string(),
            endpoint,
            gpu,
            shape,
            variant,
            tracked,
        });
    }
    sessions
}

pub fn refresh_detected_sessions(state: &Arc<SharedState>) -> Vec<DetectedColabSession> {
    if state.no_colab.load(Ordering::Relaxed) {
        return state.inner.lock().expect("state").detected_sessions.clone();
    }
    let Some(colab) = find_binary("colab") else {
        let mut g = state.inner.lock().expect("state");
        g.detected_sessions.clear();
        return Vec::new();
    };
    if !has_colab_oauth_token(&state.data_dir) {
        let mut g = state.inner.lock().expect("state");
        g.detected_sessions.clear();
        return Vec::new();
    }
    let out = colab_command(&colab, &state.data_dir).arg("sessions").output();
    if let Ok(o) = out {
        let txt = format!(
            "{}\n{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        let parsed = parse_colab_sessions_output(&txt);
        let mut g = state.inner.lock().expect("state");
        g.detected_sessions = parsed.clone();
        if parsed.len() as u32 > g.active_sessions {
            g.active_sessions = parsed.len() as u32;
        }
        return parsed;
    }
    state.inner.lock().expect("state").detected_sessions.clone()
}

pub fn is_launchd_autostart_installed() -> bool {
    home_dir()
        .join("Library/LaunchAgents")
        .join(format!("{LAUNCHD_AGENT_LABEL}.plist"))
        .exists()
}

pub fn inspect_prerequisites(state: &Arc<SharedState>, fetch_live_usage: bool) -> PrerequisiteStatus {
    let uv = find_binary("uv").is_some();
    let colab_bin = find_binary("colab");
    let colab_mcp = find_binary("colab-mcp").is_some();
    let ssh = find_binary("ssh").is_some();
    let ollama = inspect_ollama_runtime();
    let claude_bin = find_binary("claude");
    let hf_tok = has_local_secret(&state.data_dir, "hf_token");
    let ssh_key_ready = ensure_koino_ssh_key(&state.data_dir).is_ok();
    let launchd_installed = is_launchd_autostart_installed();

    let claude_mcp_ready = claude_bin.as_ref().is_some_and(|bin| {
        Command::new(bin)
            .env("PATH", augmented_path())
            .args(["mcp", "list"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains("colab-mcp"))
            .unwrap_or(false)
    });

    let mut colab_cli_version = String::new();
    let mut google_authenticated = has_colab_oauth_token(&state.data_dir);
    let no_colab = state.no_colab.load(Ordering::Relaxed);

    if let Some(ref bin) = colab_bin {
        if let Ok(ver) = colab_command(bin, &state.data_dir)
            .arg("version")
            .output()
            && ver.status.success()
        {
            colab_cli_version = String::from_utf8_lossy(&ver.stdout).trim().to_string();
        }

        // Only query `colab usage` & `colab sessions` when explicitly requested and private file OAuth exists.
        if fetch_live_usage && !no_colab && google_authenticated {
            if let Ok(usage) = colab_command(bin, &state.data_dir)
                .arg("usage")
                .output()
            {
                let txt = format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&usage.stdout),
                    String::from_utf8_lossy(&usage.stderr)
                );
                if usage.status.success() && txt.contains("Current balance") {
                    google_authenticated = true;
                    parse_colab_usage(&txt, state);
                } else if txt.to_ascii_lowercase().contains("login") || txt.to_ascii_lowercase().contains("unauthorized") {
                    google_authenticated = false;
                }
            }
            if google_authenticated {
                let _ = refresh_detected_sessions(state);
            }
        }
    }

    let status = PrerequisiteStatus {
        uv_installed: uv,
        colab_cli_installed: colab_bin.is_some(),
        colab_mcp_installed: colab_mcp,
        ssh_installed: ssh,
        ollama_installed: ollama.installed,
        ollama_running: ollama.running,
        claude_installed: claude_bin.is_some(),
        claude_mcp_ready,
        google_authenticated,
        hf_token_present: hf_tok,
        ssh_key_ready,
        secret_vault_ready: true,
        colab_cli_version,
    };

    let mut g = state.inner.lock().expect("state");
    g.prerequisites = status.clone();
    g.launchd_autostart = launchd_installed;
    status
}

pub fn parse_colab_usage(output: &str, state: &Arc<SharedState>) {
    let mut g = state.inner.lock().expect("state");
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Current balance:") {
            if let Some(tok) = rest.split_whitespace().next()
                && let Ok(val) = tok.parse::<f64>()
            {
                g.balance = Some(val);
            }
        } else if let Some(rest) = trimmed.strip_prefix("Usage rate:") {
            let num_str = rest.trim().split('/').next().unwrap_or("").trim();
            if let Ok(val) = num_str.parse::<f64>() {
                g.usage_rate = Some(val);
                g.cost_status = if val > 0.0 { format!("{val:.2}/hr") } else { "0.00".into() };
            }
        } else if let Some(rest) = trimmed.strip_prefix("Active assignments:") {
            if let Ok(n) = rest.trim().parse::<u32>() {
                g.active_sessions = n;
                if n == 0 && g.state == ServerState::Stopped {
                    g.cost_status = "0.00".to_string();
                    g.gpu_active = None;
                }
            }
        }
    }
}

pub fn install_colab_tools_async(state: Arc<SharedState>) -> String {
    let task_id = format!("install-tools-{}", unix_now());
    let now = unix_now();
    state.upsert_task(TaskRecord {
        id: task_id.clone(),
        kind: "onboarding_install".to_string(),
        title: "Install Google Colab CLI & MCP".to_string(),
        target: "github.com/googlecolab".to_string(),
        status: "running".to_string(),
        steps: vec![
            TaskStep {
                id: "cli".to_string(),
                title: "googlecolab/google-colab-cli".to_string(),
                status: "active".to_string(),
                detail: "Installing via uv / pip".to_string(),
                timestamp: Some(format_hms(now)),
            },
            TaskStep {
                id: "mcp".to_string(),
                title: "googlecolab/colab-mcp".to_string(),
                status: "pending".to_string(),
                detail: "Waiting".to_string(),
                timestamp: None,
            },
        ],
        bytes_done: None,
        bytes_total: None,
        indeterminate: true,
        started_at: now,
        updated_at: now,
        error_cause: None,
    });
    let tid = task_id.clone();

    thread::spawn(move || {
        let env_path = augmented_path();
        if let Some(uv) = find_binary("uv") {
            let cli_out = Command::new(&uv)
                .env("PATH", &env_path)
                .args(["tool", "install", "--upgrade", "google-colab-cli"])
                .output();
            match cli_out {
                Ok(o) if o.status.success() => update_step(&state, &tid, "cli", "done", "Installed"),
                Ok(o) => {
                    fail_task(&state, &tid, "cli", &String::from_utf8_lossy(&o.stderr).trim());
                    return;
                }
                Err(e) => {
                    fail_task(&state, &tid, "cli", &e.to_string());
                    return;
                }
            }

            update_step(&state, &tid, "mcp", "active", "Installing colab-mcp");
            let mcp_out = Command::new(&uv)
                .env("PATH", &env_path)
                .args(["tool", "install", "--upgrade", "--from", "git+https://github.com/googlecolab/colab-mcp", "colab-mcp"])
                .output();
            match mcp_out {
                Ok(o) if o.status.success() => update_step(&state, &tid, "mcp", "done", "Installed"),
                Ok(o) => {
                    fail_task(&state, &tid, "mcp", &String::from_utf8_lossy(&o.stderr).trim());
                    return;
                }
                Err(e) => {
                    fail_task(&state, &tid, "mcp", &e.to_string());
                    return;
                }
            }
        } else if let Some(pip) = find_binary("pip3").or_else(|| find_binary("python3")) {
            let out = if pip.ends_with("python3") {
                Command::new(&pip)
                    .args(["-m", "pip", "install", "--user", "--upgrade", "google-colab-cli", "git+https://github.com/googlecolab/colab-mcp"])
                    .output()
            } else {
                Command::new(&pip)
                    .args(["install", "--user", "--upgrade", "google-colab-cli", "git+https://github.com/googlecolab/colab-mcp"])
                    .output()
            };
            match out {
                Ok(o) if o.status.success() => {
                    update_step(&state, &tid, "cli", "done", "Installed via pip");
                    update_step(&state, &tid, "mcp", "done", "Installed via pip");
                }
                Ok(o) => {
                    fail_task(&state, &tid, "cli", &String::from_utf8_lossy(&o.stderr));
                    return;
                }
                Err(e) => {
                    fail_task(&state, &tid, "cli", &e.to_string());
                    return;
                }
            }
        } else {
            fail_task(&state, &tid, "cli", "Neither uv nor pip3/python3 was found on this Mac.");
            return;
        }

        let mut g = state.inner.lock().expect("state");
        if let Some(t) = g.tasks.iter_mut().find(|t| t.id == tid) {
            t.status = "done".to_string();
            t.updated_at = unix_now();
        }
        drop(g);
        inspect_prerequisites(&state, false);
        state.push_log("Official google-colab-cli & colab-mcp tools installed.");
    });

    format!("{{\"ok\":true,\"task_id\":\"{}\"}}", escape_json(&task_id))
}

pub fn trigger_google_auth_async(state: Arc<SharedState>) -> Result<String, String> {
    let Some(colab) = find_binary("colab") else {
        return Err("google-colab-cli is not installed yet. Click 'Install CLI & MCP' first.".to_string());
    };
    state.push_log("Opening Google OAuth authentication in default browser (zero GPU allocated)...");
    let st = Arc::clone(&state);
    thread::spawn(move || {
        let out = colab_command(&colab, &st.data_dir)
            .args(["--auth", "oauth2", "usage"])
            .output();
        match out {
            Ok(o) if o.status.success() => {
                let txt = String::from_utf8_lossy(&o.stdout).to_string();
                parse_colab_usage(&txt, &st);
                inspect_prerequisites(&st, true);
                let found = st.inner.lock().expect("state").detected_sessions.len();
                if found > 0 {
                    st.push_log(&format!(
                        "Google Colab authentication verified cleanly ({found} existing notebook(s) detected)."
                    ));
                } else {
                    st.push_log("Google Colab authentication verified cleanly (stored in KOINO 0600 private vault).");
                }
            }
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                st.inner.lock().expect("state").last_error = Some(err.clone());
                st.push_log(&format!("Google Auth did not complete: {err}"));
            }
            Err(e) => {
                st.push_log(&format!("Failed launching colab auth: {e}"));
            }
        }
    });
    Ok("{\"ok\":true,\"message\":\"Browser Google Auth started\"}".to_string())
}

pub fn google_logout(state: &Arc<SharedState>) -> Result<String, String> {
    let Some(colab) = find_binary("colab") else {
        return Err("google-colab-cli not installed".to_string());
    };
    let out = colab_command(&colab, &state.data_dir)
        .arg("logout")
        .output()
        .map_err(|e| e.to_string())?;
    let _ = fs::remove_file(state.data_dir.join("secrets/colab_oauth.json"));
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    {
        let mut g = state.inner.lock().expect("state");
        g.balance = None;
        g.usage_rate = None;
        g.detected_sessions.clear();
        g.active_sessions = 0;
    }
    inspect_prerequisites(state, false);
    state.push_log("Signed out of Google Colab OAuth session.");
    Ok(state.to_status_json())
}

pub fn open_colab_billing() {
    let _ = Command::new("/usr/bin/open")
        .arg("https://colab.research.google.com/signup")
        .spawn();
}

pub fn resolve_colab_notebook_url(state: &Arc<SharedState>) -> String {
    let (st, sess) = {
        let g = state.inner.lock().expect("state");
        (g.state, g.session_name.clone())
    };
    if !state.no_colab.load(Ordering::Relaxed)
        && st == ServerState::Running
        && let Some(sess_name) = sess
        && let Some(colab) = find_binary("colab")
        && let Ok(mut child) = colab_command(&colab, &state.data_dir)
            .args(["url", "--session", &sess_name])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
    {
        for _ in 0..50 {
            if let Ok(Some(exit)) = child.try_wait() {
                if exit.success()
                    && let Some(mut so) = child.stdout.take()
                {
                    let mut txt = String::new();
                    let _ = std::io::Read::read_to_string(&mut so, &mut txt);
                    if let Some(found) = txt
                        .split_whitespace()
                        .find(|tok| tok.starts_with("https://"))
                    {
                        return found.to_string();
                    }
                }
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
    "https://colab.research.google.com/".to_string()
}

pub fn open_colab_notebook(state: &Arc<SharedState>) -> Result<String, String> {
    let url = resolve_colab_notebook_url(state);
    Command::new("/usr/bin/open")
        .arg(&url)
        .spawn()
        .map_err(|e| format!("Failed to open browser: {e}"))?;
    state.push_log(&format!("Opened Google Colab notebook in browser: {url}"));
    Ok(url)
}

/// Ensures a dedicated 0600 Ed25519 SSH key pair exists inside KOINO's data directory so users on fresh Macs
/// without `~/.ssh/id_ed25519` can still bridge WebSocket SSH tunnels into Colab without setup.
fn ensure_koino_ssh_key(data_dir: &Path) -> Result<(PathBuf, PathBuf), String> {
    let ssh_dir = data_dir.join("ssh");
    fs::create_dir_all(&ssh_dir).map_err(|e| e.to_string())?;
    let _ = fs::set_permissions(&ssh_dir, fs::Permissions::from_mode(0o700));
    let priv_key = ssh_dir.join("koino_ed25519");
    let pub_key = ssh_dir.join("koino_ed25519.pub");

    if priv_key.exists() && pub_key.exists() {
        let _ = fs::set_permissions(&priv_key, fs::Permissions::from_mode(0o600));
        return Ok((priv_key, pub_key));
    }
    let _ = fs::remove_file(&priv_key);
    let _ = fs::remove_file(&pub_key);
    let out = Command::new("/usr/bin/ssh-keygen")
        .args([
            "-t", "ed25519",
            "-N", "",
            "-C", "koino-labstudio",
            "-f", priv_key.to_str().unwrap_or(""),
        ])
        .output()
        .map_err(|e| format!("ssh-keygen failed: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "Failed generating KOINO SSH key: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let _ = fs::set_permissions(&priv_key, fs::Permissions::from_mode(0o600));
    Ok((priv_key, pub_key))
}

fn rollback_colab_session_on_failure(
    colab_bin: &Path,
    session_name: &str,
    state: &Arc<SharedState>,
    failed_step: &str,
    err: &str,
    created_by_koino: bool,
) {
    if created_by_koino {
        let _ = colab_command(colab_bin, &state.data_dir)
            .args(["stop", "-s", session_name])
            .output();
    }
    fail_task(state, &format!("boot-{session_name}"), failed_step, err);
    let mut g = state.inner.lock().expect("state");
    g.state = ServerState::Error;
    g.active_sessions = if created_by_koino { 0 } else { g.detected_sessions.len() as u32 };
    g.gpu_active = None;
    g.cost_status = "0.00".to_string();
    g.session_name = None;
    g.last_error = Some(err.to_string());
    drop(g);
    if created_by_koino {
        state.push_log(&format!("Boot failed ({err}) — released session {session_name} back to 0.00 u/h."));
    } else {
        state.push_log(&format!(
            "Boot failed ({err}) — left existing user notebook {session_name} untouched."
        ));
    }
}

fn sync_and_register_untracked_session(
    colab_bin: &Path,
    data_dir: &Path,
    target_endpoint: &str,
    preferred_name: &str,
) -> Result<String, String> {
    let py = colab_python_interpreter(colab_bin)
        .ok_or_else(|| "Python interpreter for google-colab-cli not found".to_string())?;
    let (pythonpath, keyring_file) = ensure_colab_keyring_env(data_dir);
    let script = concat!(
        "import os, sys\n",
        "from colab_cli.common import state\n",
        "from colab_cli.state import SessionState\n",
        "target = os.environ['KOINO_TARGET_ENDPOINT']\n",
        "name = os.environ['KOINO_ATTACH_NAME']\n",
        "sessions, assignments = state.sync_sessions()\n",
        "for s in sessions.values():\n",
        "    if s.endpoint == target or s.name == target:\n",
        "        print(s.name)\n",
        "        sys.exit(0)\n",
        "for a in assignments:\n",
        "    if a.endpoint == target:\n",
        "        rpi = a.runtime_proxy_info\n",
        "        acc = getattr(a.accelerator, 'value', str(a.accelerator))\n",
        "        var = getattr(a.variant, 'value', getattr(a.variant, 'name', str(a.variant)))\n",
        "        shp = getattr(a.machine_shape, 'name', str(a.machine_shape))\n",
        "        sess = SessionState(\n",
        "            name=name,\n",
        "            token=rpi.token,\n",
        "            url=rpi.url,\n",
        "            endpoint=a.endpoint,\n",
        "            token_expires_at=rpi.expires_at(),\n",
        "            variant=var,\n",
        "            accelerator=acc,\n",
        "            machine_shape=shp,\n",
        "        )\n",
        "        state.store.add(sess)\n",
        "        print(name)\n",
        "        sys.exit(0)\n",
        "sys.stderr.write(f'Colab assignment {target} not found on server')\n",
        "sys.exit(1)\n",
    );
    let out = Command::new(&py)
        .env("PATH", augmented_path())
        .env("PYTHON_KEYRING_BACKEND", "koino_keyring.PrivateFileKeyring")
        .env("PYTHONPATH", pythonpath)
        .env("KOINO_KEYRING_FILE", keyring_file)
        .env("KOINO_TARGET_ENDPOINT", target_endpoint)
        .env("KOINO_ATTACH_NAME", preferred_name)
        .args(["-c", script])
        .output()
        .map_err(|e| format!("Failed running colab Python helper: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Failed registering existing Colab notebook".to_string()
        } else {
            err
        });
    }
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if name.is_empty() {
        return Err("Colab helper returned empty session name".to_string());
    }
    Ok(name)
}

fn canonical_gpu_for_hardware(hw: &str) -> Option<&'static str> {
    let up = hw.trim().to_ascii_uppercase();
    match up.as_str() {
        "T4" => Some("T4"),
        "L4" => Some("L4"),
        "G4" => Some("G4"),
        "A100" => Some("A100"),
        "H100" => Some("H100"),
        "V100" => Some("V100"),
        "CPU" | "NONE" => Some("CPU"),
        _ => None,
    }
}

pub fn attach_existing_colab_session(state: &Arc<SharedState>, target: &str) -> Result<String, String> {
    let cur = state.current_state();
    if matches!(cur, ServerState::Starting | ServerState::Running) {
        return Err("Runtime is already active. Stop the current gateway session before attaching another notebook.".to_string());
    }
    let Some(colab) = find_binary("colab") else {
        return Err("google-colab-cli is not installed yet.".to_string());
    };
    let sessions = refresh_detected_sessions(state);
    if sessions.is_empty() {
        return Err("No active Google Colab notebooks detected on your account.".to_string());
    }
    let desired_gpu = state.config.read().expect("config").gpu_type.clone();
    let trimmed = target.trim();
    let chosen = if trimmed.is_empty() {
        sessions
            .iter()
            .find(|s| canonical_gpu_for_hardware(&s.gpu).is_some_and(|g| g.eq_ignore_ascii_case(&desired_gpu)))
            .or_else(|| sessions.first())
    } else {
        sessions
            .iter()
            .find(|s| s.endpoint == trimmed || s.name == trimmed)
    };
    let Some(sess) = chosen.cloned() else {
        return Err(format!("No active Colab notebook matching '{trimmed}' was found."));
    };

    let sess_name = if sess.tracked {
        sess.name.clone()
    } else {
        let short = sess
            .endpoint
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .rev()
            .take(6)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>();
        let preferred = format!("koino-{}", if short.is_empty() { random_hex_token(3) } else { short });
        sync_and_register_untracked_session(&colab, &state.data_dir, &sess.endpoint, &preferred)?
    };

    if let Some(gpu_norm) = canonical_gpu_for_hardware(&sess.gpu) {
        let mut updated = false;
        {
            let mut cfg = state.config.write().expect("config");
            cfg.execution_mode = "colab".to_string();
            if cfg.gpu_type != gpu_norm {
                cfg.gpu_type = gpu_norm.to_string();
                updated = true;
            }
            if sess.shape.eq_ignore_ascii_case("HIGHMEM") {
                cfg.high_mem = true;
                updated = true;
            }
        }
        if updated {
            let cfg_snap = state.config.read().expect("config").clone();
            let _ = cfg_snap.save(&state.config_path);
        }
    }

    state.push_log(&format!(
        "Attaching KOINO gateway to existing Colab notebook {} ({}, endpoint {})...",
        sess_name, sess.gpu, sess.endpoint
    ));
    let st = Arc::clone(state);
    let sn = sess_name.clone();
    thread::spawn(move || start_runtime_with_target(st, Some(sn), false));
    Ok(format!(
        "{{\"ok\":true,\"attached_session\":\"{}\",\"endpoint\":\"{}\",\"gpu\":\"{}\"}}",
        escape_json(&sess_name),
        escape_json(&sess.endpoint),
        escape_json(&sess.gpu)
    ))
}

pub fn stop_colab_session(state: &Arc<SharedState>, target: &str) -> Result<String, String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err("Session name or endpoint (or 'all') is required.".to_string());
    }
    let Some(colab) = find_binary("colab") else {
        return Err("google-colab-cli is not installed yet.".to_string());
    };
    let active_sess = state.inner.lock().expect("state").session_name.clone();

    if trimmed.eq_ignore_ascii_case("all") {
        if let Some(pid) = state.tunnel_child_pid.lock().expect("pid").take() {
            let _ = Command::new("/bin/kill").args(["-TERM", &pid.to_string()]).output();
        }
        let detected = refresh_detected_sessions(state);
        for s in &detected {
            let _ = colab_command(&colab, &state.data_dir)
                .args(["stop", "-s", &s.endpoint])
                .output();
        }
        let _ = colab_command(&colab, &state.data_dir)
            .args(["stop", "--all"])
            .output();
        let mut g = state.inner.lock().expect("state");
        g.state = ServerState::Stopped;
        g.llm_online = false;
        g.tts_online = false;
        g.active_sessions = 0;
        g.gpu_active = None;
        g.cost_status = "0.00".to_string();
        g.session_name = None;
        g.started_at = None;
        g.detected_sessions.clear();
        drop(g);
        inspect_prerequisites(state, true);
        state.push_log("Released all active Google Colab sessions (0.00 u/h).");
        return Ok(state.to_status_json());
    }

    let matching_tracked = state
        .inner
        .lock()
        .expect("state")
        .detected_sessions
        .iter()
        .find(|s| s.endpoint == trimmed || s.name == trimmed)
        .cloned();
    if active_sess.as_deref() == Some(trimmed)
        || matching_tracked
            .as_ref()
            .is_some_and(|s| active_sess.as_deref() == Some(s.name.as_str()))
    {
        stop_runtime(Arc::clone(state));
        inspect_prerequisites(state, true);
        return Ok(state.to_status_json());
    }

    let out = colab_command(&colab, &state.data_dir)
        .args(["stop", "-s", trimmed])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("Failed stopping Colab session '{trimmed}'")
        } else {
            err
        });
    }
    inspect_prerequisites(state, true);
    state.push_log(&format!("Released Colab session '{trimmed}'."));
    Ok(state.to_status_json())
}

pub fn start_runtime(state: Arc<SharedState>) {
    if state.no_colab.load(Ordering::Relaxed) {
        state.push_log("Offline test mode (--no-colab): skipping remote Colab GPU allocation.");
        return;
    }
    let cfg = state.config.read().expect("config").clone();
    if cfg.execution_mode == "colab" && find_binary("colab").is_some() {
        let existing = refresh_detected_sessions(&state);
        let matching = existing
            .iter()
            .find(|s| canonical_gpu_for_hardware(&s.gpu).is_some_and(|g| g.eq_ignore_ascii_case(&cfg.gpu_type)))
            .or_else(|| existing.iter().find(|s| s.name.starts_with("koino-")));
        if let Some(sess) = matching.cloned()
            && let Some(colab) = find_binary("colab")
        {
            {
                let target_name = if sess.tracked {
                    Ok(sess.name.clone())
                } else {
                    let short = sess
                        .endpoint
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric())
                        .rev()
                        .take(6)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect::<String>();
                    let preferred = format!("koino-{}", if short.is_empty() { random_hex_token(3) } else { short });
                    sync_and_register_untracked_session(&colab, &state.data_dir, &sess.endpoint, &preferred)
                };
                if let Ok(resolved_name) = target_name {
                    state.push_log(&format!(
                        "Detected existing Colab notebook {} ({}, {}) — reusing automatically.",
                        resolved_name, sess.gpu, sess.endpoint
                    ));
                    start_runtime_with_target(state, Some(resolved_name), false);
                    return;
                }
            }
        }
    }
    start_runtime_with_target(state, None, true);
}

fn start_runtime_with_target(
    state: Arc<SharedState>,
    preselected_session: Option<String>,
    created_by_koino: bool,
) {
    if state.no_colab.load(Ordering::Relaxed) {
        state.push_log("Offline test mode (--no-colab): skipping remote Colab GPU allocation.");
        return;
    }
    let cfg = state.config.read().expect("config").clone();
    if cfg.execution_mode == "mac_local" {
        match crate::models_hub::start_ollama_service(&state) {
            Ok(_) => {
                let mut g = state.inner.lock().expect("state");
                g.state = ServerState::Running;
                g.llm_online = true;
                g.gpu_active = Some("Mac Local".to_string());
                g.cost_status = "0.00 (Local)".to_string();
                g.started_at = Some(unix_now());
                g.last_activity_at = Some(unix_now());
                g.last_error = None;
            }
            Err(e) => {
                let mut g = state.inner.lock().expect("state");
                g.state = ServerState::Error;
                g.last_error = Some(e);
            }
        }
        return;
    }

    {
        let mut g = state.inner.lock().expect("state");
        if matches!(g.state, ServerState::Starting | ServerState::Running) {
            return;
        }
        g.state = ServerState::Starting;
        g.last_error = None;
    }

    let Some(colab) = find_binary("colab") else {
        let mut g = state.inner.lock().expect("state");
        g.state = ServerState::Error;
        g.last_error = Some("google-colab-cli not installed. Complete Setup step first.".to_string());
        return;
    };

    let session_name = preselected_session.clone().unwrap_or_else(|| format!("koino-{}", random_hex_token(3)));
    let is_reused = preselected_session.is_some();
    let session_key = random_hex_token(24);
    let boot_task_id = format!("boot-{session_name}");
    let now = unix_now();
    {
        let mut g = state.inner.lock().expect("state");
        g.colab_session_key = Some(session_key.clone());
        g.session_name = Some(session_name.clone());
    }
    state.upsert_task(TaskRecord {
        id: boot_task_id.clone(),
        kind: "runtime_boot".to_string(),
        title: format!("Boot {} · {}", cfg.gpu_type, cfg.model_alias),
        target: session_name.clone(),
        status: "running".to_string(),
        steps: vec![
            TaskStep {
                id: "alloc".into(),
                title: if is_reused { "Attach existing Colab VM".into() } else { "Allocate Colab VM".into() },
                status: if is_reused { "done".into() } else { "active".into() },
                detail: if is_reused { format!("Reusing {session_name}") } else { cfg.gpu_type.clone() },
                timestamp: Some(format_hms(now)),
            },
            TaskStep { id: "upload".into(), title: "Upload Python bootstrap".into(), status: "pending".into(), detail: "Waiting".into(), timestamp: None },
            TaskStep { id: "model".into(), title: "Deploy CUDA & model".into(), status: "pending".into(), detail: "Waiting".into(), timestamp: None },
            TaskStep { id: "tunnel".into(), title: "Open SSH tunnel".into(), status: "pending".into(), detail: "Waiting".into(), timestamp: None },
        ],
        bytes_done: None,
        bytes_total: None,
        indeterminate: true,
        started_at: now,
        updated_at: now,
        error_cause: None,
    });

    if !is_reused {
        state.push_log(&format!(
            "Allocating Google Colab runtime ({}{}) -> session {}...",
            cfg.gpu_type,
            if cfg.high_mem { ", high-mem" } else { "" },
            session_name
        ));

        let mut new_args = vec!["new".to_string(), "-s".to_string(), session_name.clone()];
        if !cfg.gpu_type.eq_ignore_ascii_case("CPU") {
            new_args.push("--gpu".to_string());
            new_args.push(cfg.gpu_type.clone());
        }
        if cfg.high_mem && !matches!(cfg.gpu_type.as_str(), "L4" | "G4") {
            new_args.push("--high-mem".to_string());
        }

        match colab_command(&colab, &state.data_dir).args(&new_args).output() {
            Ok(o) if o.status.success() => update_step(&state, &boot_task_id, "alloc", "done", "Allocated"),
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                let msg = if err.is_empty() { "Failed creating Colab session".into() } else { err };
                fail_task(&state, &boot_task_id, "alloc", &msg);
                {
                    let mut g = state.inner.lock().expect("state");
                    g.state = ServerState::Error;
                    g.session_name = None;
                    g.last_error = Some(msg);
                }
                let _ = refresh_detected_sessions(&state);
                return;
            }
            Err(e) => {
                let msg = e.to_string();
                fail_task(&state, &boot_task_id, "alloc", &msg);
                {
                    let mut g = state.inner.lock().expect("state");
                    g.state = ServerState::Error;
                    g.session_name = None;
                    g.last_error = Some(msg);
                }
                let _ = refresh_detected_sessions(&state);
                return;
            }
        }
    }

    update_step(&state, &boot_task_id, "upload", "active", "Uploading scripts");
    let stage = state.data_dir.join("runtime-upload");
    let _ = fs::create_dir_all(&stage);
    let server_py = stage.join("koino_colab_server.py");
    let tts_py = stage.join("koino_tts_server.py");
    let key_file = stage.join("koino-session.key");

    let _ = fs::write(&server_py, COLAB_SERVER_PY);
    let _ = fs::write(&tts_py, COLAB_TTS_PY);
    if let Ok(mut kf) = OpenOptions::new().create(true).write(true).truncate(true).open(&key_file) {
        let _ = kf.write_all(session_key.as_bytes());
        let _ = fs::set_permissions(&key_file, fs::Permissions::from_mode(0o600));
    }

    let uploads = [
        (key_file.as_path(), "/content/koino-session.key"),
        (server_py.as_path(), "/content/koino_colab_server.py"),
        (tts_py.as_path(), "/content/koino_tts_server.py"),
    ];
    for (local, remote) in uploads {
        let up = colab_command(&colab, &state.data_dir)
            .args(["upload", "-s", &session_name, local.to_str().unwrap_or(""), remote])
            .output();
        if let Ok(o) = up
            && !o.status.success()
        {
            let _ = fs::remove_file(&key_file);
            let err = format!("Upload failed: {}", String::from_utf8_lossy(&o.stderr).trim());
            rollback_colab_session_on_failure(&colab, &session_name, &state, "upload", &err, created_by_koino);
            return;
        }
    }
    let _ = fs::remove_file(&key_file);
    update_step(&state, &boot_task_id, "upload", "done", "Uploaded");

    update_step(&state, &boot_task_id, "model", "active", "Installing CUDA & GGUF");
    if cfg.use_drive_cache {
        state.push_log("Mounting Google Drive cache at /content/drive for persistent model storage...");
        let _ = colab_command(&colab, &state.data_dir)
            .args(["drivemount", "-s", &session_name, "/content/drive"])
            .output();
    }
    state.push_log("Deploying llama-server + Python environment inside Colab VM...");

    let hf_tok = read_local_secret(&state.data_dir, "hf_token").unwrap_or_default();
    let base_dir_override = if cfg.use_drive_cache {
        "  'KOINO_BASE_DIR': '/content/drive/MyDrive/KOINO-labstudio',\n"
    } else {
        ""
    };
    let launch_script = format!(
        concat!(
            "import os, subprocess, sys\n",
            "env = {{**os.environ,\n",
            "{}",
            "  'KOINO_MODEL_REPO': {:?},\n",
            "  'KOINO_MODEL_FILE': {:?},\n",
            "  'KOINO_MODEL_ALIAS': {:?},\n",
            "  'KOINO_CTX_SIZE': '{}',\n",
            "  'KOINO_ENABLE_TTS': '{}',\n",
            "  'KOINO_TTS_MODEL': {:?},\n",
            "  'KOINO_SESSION_KEY_FILE': '/content/koino-session.key',\n",
            "{}",
            "}}\n",
            "subprocess.run([sys.executable, '-u', '/content/koino_colab_server.py'], env=env, check=True)\n"
        ),
        base_dir_override,
        cfg.model_repo,
        cfg.model_file,
        cfg.model_alias,
        cfg.context_length,
        if cfg.enable_tts { "1" } else { "0" },
        cfg.tts_model,
        if hf_tok.is_empty() {
            String::new()
        } else {
            format!("  'HF_TOKEN': {:?},\n", hf_tok)
        }
    );

    // Execute launcher strictly via stdin pipe (secrets never written to remote files)
    let mut cmd = colab_command(&colab, &state.data_dir);
    // --timeout 0: llama-server install/download can stay silent >30s (colab default would kill it)
    cmd.args(["exec", "--timeout", "0", "-s", &session_name])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let Ok(mut child) = cmd.spawn() else {
        rollback_colab_session_on_failure(&colab, &session_name, &state, "model", "Failed spawning colab exec", created_by_koino);
        return;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(launch_script.as_bytes());
    }
    let exec_out = match child.wait_with_output() {
        Ok(o) => o,
        Err(e) => {
            rollback_colab_session_on_failure(&colab, &session_name, &state, "model", &e.to_string(), created_by_koino);
            return;
        }
    };
    if !exec_out.status.success() {
        let stdout_tail = String::from_utf8_lossy(&exec_out.stdout);
        let stderr_tail = String::from_utf8_lossy(&exec_out.stderr);
        let combined = format!("{} {}", stderr_tail.trim(), stdout_tail.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | "));
        let msg = if combined.trim().is_empty() { "Remote Colab bootstrap failed".into() } else { combined.trim().to_string() };
        rollback_colab_session_on_failure(&colab, &session_name, &state, "model", &msg, created_by_koino);
        return;
    }
    update_step(&state, &boot_task_id, "model", "done", "Model ready");

    update_step(&state, &boot_task_id, "tunnel", "active", "Connecting SSH");
    if let Err(e) = spawn_ssh_tunnel(&state, &colab, &session_name, cfg.llm_upstream_port, cfg.tts_upstream_port, cfg.enable_tts) {
        rollback_colab_session_on_failure(&colab, &session_name, &state, "tunnel", &e, created_by_koino);
        return;
    }
    update_step(&state, &boot_task_id, "tunnel", "done", "Connected");

    let now = unix_now();
    {
        let mut g = state.inner.lock().expect("state");
        g.state = ServerState::Running;
        g.llm_online = probe_tcp(cfg.llm_upstream_port);
        g.tts_online = if cfg.enable_tts { probe_tcp(cfg.tts_upstream_port) } else { false };
        g.active_sessions = 1;
        g.gpu_active = Some(cfg.gpu_type);
        g.started_at = Some(now);
        g.last_activity_at = Some(now);
        g.last_error = None;
        if let Some(t) = g.tasks.iter_mut().find(|t| t.id == boot_task_id) {
            t.status = "done".to_string();
            t.updated_at = now;
        }
    }
    state.push_log(&format!("Colab runtime online on http://127.0.0.1:{}/v1", cfg.llm_listen_port));
}

fn spawn_ssh_tunnel(
    state: &Arc<SharedState>,
    colab_bin: &Path,
    session_name: &str,
    llm_upstream: u16,
    tts_upstream: u16,
    with_tts: bool,
) -> Result<(), String> {
    let ssh_bin = find_binary("ssh").ok_or("OpenSSH client not found")?;
    let (priv_key, pub_key) = ensure_koino_ssh_key(&state.data_dir)?;
    let (pythonpath, keyring_file) = ensure_colab_keyring_env(&state.data_dir);
    let proxy_cmd = format!(
        "env PYTHON_KEYRING_BACKEND=koino_keyring.PrivateFileKeyring PYTHONPATH=\"{}\" KOINO_KEYRING_FILE=\"{}\" \"{}\" ssh --proxy-mode --force -i \"{}\" -s {}",
        pythonpath,
        keyring_file,
        colab_bin.display(),
        pub_key.display(),
        session_name
    );
    let mut args = vec![
        "-N".to_string(),
        "-i".to_string(), priv_key.display().to_string(),
        "-o".to_string(), "IdentitiesOnly=yes".to_string(),
        "-o".to_string(), "ExitOnForwardFailure=yes".to_string(),
        "-o".to_string(), "ServerAliveInterval=30".to_string(),
        "-o".to_string(), "UserKnownHostsFile=/dev/null".to_string(),
        "-o".to_string(), "StrictHostKeyChecking=no".to_string(),
        "-o".to_string(), "LogLevel=ERROR".to_string(),
        "-o".to_string(), format!("ProxyCommand={proxy_cmd}"),
        "-L".to_string(), format!("127.0.0.1:{llm_upstream}:127.0.0.1:18080"),
    ];
    if with_tts {
        args.push("-L".to_string());
        args.push(format!("127.0.0.1:{tts_upstream}:127.0.0.1:18081"));
    }
    args.push("root@colab-koino".to_string());

    let child = Command::new(ssh_bin)
        .env("PATH", augmented_path())
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed starting SSH tunnel: {e}"))?;
    *state.tunnel_child_pid.lock().expect("pid") = Some(child.id());

    for _ in 0..40 {
        if probe_tcp(llm_upstream) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(250));
    }
    Err("SSH tunnel opened but local upstream port did not respond in time.".to_string())
}

pub fn stop_runtime(state: Arc<SharedState>) {
    {
        let mut g = state.inner.lock().expect("state");
        g.state = ServerState::Stopping;
    }
    if let Some(pid) = state.tunnel_child_pid.lock().expect("pid").take() {
        let _ = Command::new("/bin/kill").args(["-TERM", &pid.to_string()]).output();
    }
    let session = state.inner.lock().expect("state").session_name.clone();
    if !state.no_colab.load(Ordering::Relaxed)
        && let Some(colab) = find_binary("colab")
    {
        let mut args = vec!["stop".to_string()];
        if let Some(s) = session {
            args.push("-s".to_string());
            args.push(s);
        }
        let _ = colab_command(&colab, &state.data_dir).args(&args).output();
    }
    let mut g = state.inner.lock().expect("state");
    g.state = ServerState::Stopped;
    g.llm_online = false;
    g.tts_online = false;
    g.active_sessions = 0;
    g.gpu_active = None;
    g.cost_status = "0.00".to_string();
    g.session_name = None;
    g.started_at = None;
    drop(g);
    let _ = refresh_detected_sessions(&state);
    state.push_log("Colab runtime stopped cleanly (0.00 u/h).");
}

pub fn set_launchd_autostart(state: &Arc<SharedState>, enabled: bool) -> Result<(), String> {
    let plist_dir = home_dir().join("Library/LaunchAgents");
    let _ = fs::create_dir_all(&plist_dir);
    let plist_path = plist_dir.join(format!("{LAUNCHD_AGENT_LABEL}.plist"));
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let log = state.data_dir.join("daemon.log");
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{LAUNCHD_AGENT_LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <dict><key>SuccessfulExit</key><false/></dict>
  <key>StandardOutPath</key>
  <string>{}</string>
  <key>StandardErrorPath</key>
  <string>{}</string>
</dict>
</plist>
"#,
            exe.display(),
            log.display(),
            log.display()
        );
        fs::write(&plist_path, xml).map_err(|e| e.to_string())?;
    } else if plist_path.exists() {
        let _ = fs::remove_file(&plist_path);
    }
    state.inner.lock().expect("state").launchd_autostart = enabled;
    Ok(())
}

pub fn spawn_background_monitor(state: Arc<SharedState>) {
    thread::spawn(move || {
        let mut tick: u64 = 0;
        loop {
            thread::sleep(Duration::from_secs(15));
            tick += 1;
            let cfg = state.config.read().expect("config").clone();
            let st = state.current_state();
            if st == ServerState::Running && cfg.execution_mode == "colab" {
                let last_act = state.inner.lock().expect("state").last_activity_at.unwrap_or(unix_now());
                if unix_now().saturating_sub(last_act) >= cfg.idle_timeout_seconds {
                    state.push_log("Idle timeout reached — auto-stopping Colab GPU to protect units (0.00 u/h).");
                    stop_runtime(Arc::clone(&state));
                }
            }
            if st == ServerState::Running || tick % 3 == 0 {
                inspect_prerequisites(&state, st == ServerState::Running);
            }
        }
    });
}

fn probe_tcp(port: u16) -> bool {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
}

fn update_step(state: &Arc<SharedState>, task_id: &str, step_id: &str, status: &str, detail: &str) {
    let mut g = state.inner.lock().expect("state");
    if let Some(t) = g.tasks.iter_mut().find(|t| t.id == task_id) {
        t.updated_at = unix_now();
        if let Some(st) = t.steps.iter_mut().find(|s| s.id == step_id) {
            st.status = status.to_string();
            st.detail = detail.to_string();
            st.timestamp = Some(format_hms(unix_now()));
        }
    }
}

fn fail_task(state: &Arc<SharedState>, task_id: &str, step_id: &str, err: &str) {
    update_step(state, task_id, step_id, "failed", err);
    let mut g = state.inner.lock().expect("state");
    if let Some(t) = g.tasks.iter_mut().find(|t| t.id == task_id) {
        t.status = "failed".to_string();
        t.error_cause = Some(err.to_string());
    }
}
