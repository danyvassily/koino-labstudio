use crate::colab_runtime::{augmented_path, find_binary};
use crate::config::{AppConfig, home_dir, mask_key_preview};
use crate::state::{ConnectorInfo, PrerequisiteStatus, SharedState};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

pub fn refresh_connectors(state: &Arc<SharedState>) -> Vec<ConnectorInfo> {
    let cfg = state.config.read().expect("config").clone();
    let prereqs = state.inner.lock().expect("state").prerequisites.clone();
    let list = build_connectors(&cfg, &state.gateway_key, &prereqs);
    state.inner.lock().expect("state").connectors = list.clone();
    list
}

pub fn build_connectors(cfg: &AppConfig, gateway_key: &str, prereqs: &PrerequisiteStatus) -> Vec<ConnectorInfo> {
    let key_preview = mask_key_preview(gateway_key);
    let port_pattern = format!("127.0.0.1:{}", cfg.llm_listen_port);
    let hermes_cfg_path = home_dir().join(".hermes/config.yaml");
    let hermes_installed = hermes_cfg_path.exists() || find_binary("hermes").is_some();
    let hermes_configured = fs::read_to_string(&hermes_cfg_path)
        .map(|s| s.contains(&port_pattern) || s.contains("127.0.0.1:18080") || s.contains("koino-colab"))
        .unwrap_or(false);

    let claude_installed = prereqs.claude_installed;
    let claude_mcp_ready = prereqs.claude_mcp_ready;
    let koino_cli_installed = home_dir().join(".local/bin/koino").exists() || find_binary("koino").is_some();

    let mcp_url = cfg.remote_mcp_url.clone().unwrap_or_default();
    let chatgpt_ready = mcp_url.starts_with("https://");

    let hermes_snippet = format!(
        concat!(
            "model:\n",
            "  default: {}\n",
            "  provider: koino-colab\n",
            "  base_url: http://127.0.0.1:{}/v1\n",
            "  api_key: {}\n",
            "custom_providers:\n",
            "  - name: koino-colab\n",
            "    base_url: http://127.0.0.1:{}/v1\n",
            "    api_key: {}\n"
        ),
        cfg.model_alias,
        cfg.llm_listen_port,
        key_preview,
        cfg.llm_listen_port,
        key_preview,
    );

    let antigravity_mcp_json = concat!(
        "{\n",
        "  \"mcpServers\": {\n",
        "    \"koino-labstudio\": {\n",
        "      \"command\": \"koino\",\n",
        "      \"args\": [\"--mcp\"],\n",
        "      \"timeout\": 30000\n",
        "    },\n",
        "    \"colab-mcp\": {\n",
        "      \"command\": \"uvx\",\n",
        "      \"args\": [\"git+https://github.com/googlecolab/colab-mcp\"],\n",
        "      \"timeout\": 30000\n",
        "    }\n",
        "  }\n",
        "}"
    )
    .to_string();

    let koino_mcp_snippet = concat!(
        "# 1. MCP Server JSON (Claude Code / Antigravity / Cursor / Windsurf):\n",
        "{\n",
        "  \"mcpServers\": {\n",
        "    \"koino-labstudio\": {\n",
        "      \"command\": \"koino\",\n",
        "      \"args\": [\"--mcp\"]\n",
        "    }\n",
        "  }\n",
        "}\n",
        "# 2. CLI Commands (Codex / Terminal / Scripts):\n",
        "koino status\n",
        "koino search qwen3\n",
        "koino configure --gpu T4 --ctx 32768\n",
        "koino connect hermes"
    )
    .to_string();

    let universal_openai_snippet = format!(
        concat!(
            "# Any OpenAI-compatible app (Cursor, Open WebUI, Continue, Zed, Python SDK)\n",
            "BASE_URL = \"http://127.0.0.1:{}/v1\"\n",
            "MODEL    = \"{}\"\n",
            "API_KEY  = \"{}\"\n"
        ),
        cfg.llm_listen_port, cfg.model_alias, key_preview
    );

    vec![
        ConnectorInfo {
            id: "hermes".to_string(),
            name: "Hermes Agent".to_string(),
            kind: "openai_gateway".to_string(),
            ready: hermes_configured,
            status_label: if hermes_configured {
                "Connected".to_string()
            } else if hermes_installed {
                "Ready to link".to_string()
            } else {
                "Config ready".to_string()
            },
            endpoint: format!("http://127.0.0.1:{}/v1", cfg.llm_listen_port),
            summary_en: "Direct OpenAI-compatible local gateway routing Hermes text & voice through your Colab GPU with automatic idle wake.".to_string(),
            summary_fr: "Passerelle OpenAI locale dédiée routant Hermès (texte & voix) vers votre GPU Colab avec réveil automatique.".to_string(),
            snippet: hermes_snippet,
            can_auto_configure: true,
        },
        ConnectorInfo {
            id: "koino_mcp".to_string(),
            name: "KOINO Control MCP & CLI".to_string(),
            kind: "mcp_local".to_string(),
            ready: koino_cli_installed,
            status_label: if koino_cli_installed {
                "CLI & MCP Ready".to_string()
            } else {
                "Install CLI & MCP".to_string()
            },
            endpoint: "koino --mcp".to_string(),
            summary_en: "Built-in stdio MCP server & CLI so AI agents (Claude Code, Antigravity, Codex, Cursor, Hermes) can inspect VRAM, pick GGUF models, configure KOINO, and troubleshoot for you.".to_string(),
            summary_fr: "Serveur MCP stdio & CLI intégrés permettant aux agents IA (Claude Code, Antigravity, Codex, Cursor, Hermès) de régler KOINO, vérifier la VRAM et choisir les modèles pour vous.".to_string(),
            snippet: koino_mcp_snippet,
            can_auto_configure: true,
        },
        ConnectorInfo {
            id: "claude_code".to_string(),
            name: "Claude Code".to_string(),
            kind: "mcp_local".to_string(),
            ready: claude_mcp_ready,
            status_label: if claude_mcp_ready {
                "MCP Connected".to_string()
            } else if claude_installed {
                "CLI detected".to_string()
            } else {
                "CLI not installed".to_string()
            },
            endpoint: "uvx git+https://github.com/googlecolab/colab-mcp".to_string(),
            summary_en: "Registers Google's official colab-mcp server in Claude Code so Claude can run notebooks & code directly on Colab.".to_string(),
            summary_fr: "Enregistre le serveur officiel googlecolab/colab-mcp dans Claude Code en 1 clic.".to_string(),
            snippet: format!(
                "claude mcp add colab-mcp -- uvx git+https://github.com/googlecolab/colab-mcp\n# Optional OpenAI endpoint: http://127.0.0.1:{}/v1",
                cfg.llm_listen_port
            ),
            can_auto_configure: claude_installed,
        },
        ConnectorInfo {
            id: "antigravity".to_string(),
            name: "Antigravity / Gemini CLI / Windsurf".to_string(),
            kind: "mcp_local".to_string(),
            ready: prereqs.colab_mcp_installed,
            status_label: if prereqs.colab_mcp_installed {
                "MCP Binary Ready".to_string()
            } else {
                "Install Tools".to_string()
            },
            endpoint: "colab-mcp (stdio)".to_string(),
            summary_en: "Standard mcpServers JSON block for Antigravity, Gemini CLI, Windsurf, or any MCP-compatible coding agent.".to_string(),
            summary_fr: "Bloc JSON mcpServers prêt à coller pour Antigravity, Gemini CLI, Windsurf ou tout agent MCP.".to_string(),
            snippet: antigravity_mcp_json,
            can_auto_configure: false,
        },
        ConnectorInfo {
            id: "openai_universal".to_string(),
            name: "Universal OpenAI API (Cursor / Open WebUI / SDK)".to_string(),
            kind: "openai_gateway".to_string(),
            ready: true,
            status_label: "Always Ready".to_string(),
            endpoint: format!("http://127.0.0.1:{}/v1", cfg.llm_listen_port),
            summary_en: "Works with Cursor, Open WebUI, Continue, Zed, LM Studio clients, and official OpenAI Python/JS SDKs.".to_string(),
            summary_fr: "Compatible Cursor, Open WebUI, Continue, Zed et SDK OpenAI Python/JS sans modification.".to_string(),
            snippet: universal_openai_snippet,
            can_auto_configure: false,
        },
        ConnectorInfo {
            id: "chatgpt".to_string(),
            name: "ChatGPT (Remote HTTPS MCP)".to_string(),
            kind: "mcp_remote".to_string(),
            ready: chatgpt_ready,
            status_label: if chatgpt_ready { "HTTPS Configured".to_string() } else { "Needs HTTPS URL".to_string() },
            endpoint: if chatgpt_ready { mcp_url } else { "https://<your-tunnel>/mcp".to_string() },
            summary_en: "ChatGPT cloud connectors require a public HTTPS MCP endpoint (such as Cloudflare Tunnel or ngrok) — never bare localhost.".to_string(),
            summary_fr: "ChatGPT cloud exige une URL MCP HTTPS distante (ex. tunnel sécurisé Cloudflare) — jamais 127.0.0.1 en direct.".to_string(),
            snippet: format!("cloudflared tunnel --url http://127.0.0.1:{}", cfg.llm_listen_port),
            can_auto_configure: false,
        },
    ]
}

pub fn apply_hermes_connector(cfg: &AppConfig, gateway_key: &str) -> Result<PathBuf, String> {
    let dir = home_dir().join(".hermes");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let cfg_file = dir.join("config.yaml");
    let existing = if cfg_file.exists(){fs::read_to_string(&cfg_file).map_err(|e|e.to_string())?}else{String::new()};
    if cfg.model_alias.contains(['\n','\r']) || gateway_key.contains(['\n','\r']){return Err("Invalid YAML value".into())}
    if existing.contains("  koino-colab:") && !existing.contains("# KOINO managed begin") {return Err("Existing unmanaged provider. Review manually before replacing.".into())}
    if cfg_file.exists() {
        let bak = dir.join("config.yaml.koino.bak");
        crate::lab::save(&bak,existing.as_bytes()).map_err(|e|e.to_string())?;
    }

    let updated = merge_hermes_yaml(&existing, cfg, gateway_key);
    crate::lab::save(&cfg_file,updated.as_bytes()).map_err(|e| e.to_string())?;
    Ok(cfg_file)
}

pub fn merge_hermes_yaml(existing: &str, cfg: &AppConfig, gateway_key: &str) -> String {
    let base_url = format!("http://127.0.0.1:{}/v1", cfg.llm_listen_port);
    let quoted=serde_json::to_string(&cfg.model_alias).unwrap();
    let secret=serde_json::to_string(gateway_key).unwrap();
    let block=format!("  # KOINO managed begin\n  koino-colab:\n    api: {base_url}\n    api_key: {secret}\n    transport: openai_chat\n    model: {quoted}\n    models:\n      {quoted}:\n        context_length: {}\n  # KOINO managed end\n",cfg.context_length);
    if let Some((pre,rest))=existing.split_once("  # KOINO managed begin\n") && let Some((_,post))=rest.split_once("  # KOINO managed end\n"){return format!("{pre}{block}{post}")}
    if let Some(i)=existing.match_indices("providers:\n").find(|(i,_)|*i==0||existing[..*i].ends_with('\n')).map(|(i,_)|i+11){return format!("{}{block}{}",&existing[..i],&existing[i..])}
    if existing.trim().is_empty(){return format!("model:\n  default: {quoted}\n  provider: koino-colab\nproviders:\n{block}")}
    format!("{existing}\nproviders:\n{block}")
}

pub fn apply_claude_mcp_connector() -> Result<String, String> {
    let Some(claude) = find_binary("claude") else {
        return Err("Claude Code CLI (`claude`) not found in PATH.".to_string());
    };
    let out = Command::new(claude)
        .env("PATH", augmented_path())
        .args([
            "mcp",
            "add",
            "--scope",
            "user",
            "colab-mcp",
            "--",
            "uvx",
            "git+https://github.com/googlecolab/colab-mcp",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        if stderr.contains("already exists") {
            return Ok("colab-mcp already registered in Claude Code.".to_string());
        }
        return Err(stderr.trim().to_string());
    }
    Ok("Registered colab-mcp in Claude Code cleanly.".to_string())
}

pub fn apply_koino_mcp_connector() -> Result<String, String> {
    let link_path = crate::mcp_cli::install_koino_cli_symlink()?;
    let mut note = format!("Installed `koino` CLI & MCP command at {}", link_path.display());

    if let Some(claude) = find_binary("claude") {
        let out = Command::new(claude)
            .env("PATH", augmented_path())
            .args([
                "mcp",
                "add",
                "--scope",
                "user",
                "koino-labstudio",
                "--",
                link_path.to_str().unwrap_or("koino"),
                "--mcp",
            ])
            .output();
        match out {
            Ok(o) if o.status.success() => {
                note.push_str(" and registered `koino-labstudio` MCP in Claude Code.");
            }
            Ok(o) => {
                let stderr = String::from_utf8_lossy(&o.stderr);
                if stderr.contains("already exists") {
                    note.push_str(" (`koino-labstudio` MCP already registered in Claude Code).");
                }
            }
            Err(_) => {}
        }
    }
    Ok(note)
}
