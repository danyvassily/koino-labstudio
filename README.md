<p align="center">
  <img src="dist/brand/KOINO-labstudio-logo.png" alt="KOINO labstudio" width="420" />
</p>

<h1 align="center">KOINO labstudio</h1>

<p align="center">
  <strong>Open-source macOS AI workstation (MIT) connecting Google Colab GPUs, unrestricted Hugging Face &amp; Ollama models, and your coding &amp; voice agents — with zero manual Python notebooks, zero terminal setup, and one-time macOS permissions.</strong>
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT" /></a>
  <img src="https://img.shields.io/badge/Version-1.5.0-8b7cff" alt="Version 1.5.0" />
  <img src="https://img.shields.io/badge/Platform-macOS%2014%2B%20(SwiftUI%20%2B%20Rust)-black" alt="macOS 14+" />
  <a href="README.fr.md"><strong>🇫🇷 Lire la documentation en Français (README.fr.md)</strong></a>
</p>

---

## Table of Contents

1. [How It Works](#how-it-works)
2. [Installation & One-Time macOS Permissions](#installation--one-time-macos-permissions)
3. [How to Configure GPU, Memory, Models & Cache](#how-to-configure-gpu-memory-models--cache)
4. [Ask an AI Assistant to Connect Everything for You](#ask-an-ai-assistant-to-connect-everything-for-you)
5. [Manual Connector Reference (Hermes, Claude Code, Codex, Cursor, ChatGPT)](#manual-connector-reference)
6. [Testing, Security & Roadmap](#testing-security--roadmap)
7. [Google Colab Terms & MIT License](#google-colab-terms--mit-license)

---

## How It Works

**KOINO labstudio** pairs a native **macOS 14+ SwiftUI** control interface with a lightweight, zero-dependency **Rust daemon (`koino-labstudio-daemon`)**.

When you start a runtime, KOINO handles the entire remote cloud infrastructure automatically:

```text
+-----------------------------------------------------------------------------+
| AI Clients on your Mac (OpenAI API + MCP)                                   |
| Hermes Agent · Claude Code · Codex · Cursor · Open WebUI · Antigravity      |
+--------------------------------------+--------------------------------------+
                                       | http://127.0.0.1:18080/v1 (+18081 TTS)
                                       v
+-----------------------------------------------------------------------------+
| KOINO labstudio (SwiftUI App + Rust Daemon)                                 |
| • Guided 5-step onboarding (Google OAuth, GPU, RAM, Model, Connectors)      |
| • Private 0600 Secret Vault + dedicated Ed25519 SSH key (no Keychain nag)   |
| • Unrestricted Hugging Face & Ollama Hub (pagination, compat badges & sharded GGUF) |
| • Live SSE/JSON token counters, model storage path & idle shutoff (0.00/hr) |
+--------------------------------------+--------------------------------------+
                                       | google-colab-cli + WebSocket SSH
                                       v
+-----------------------------------------------------------------------------+
| Your Google Colab VM (/content/koino-labstudio or Google Drive cache)       |
| • Automated CUDA llama-server + optional Qwen3-TTS Python microservice      |
+-----------------------------------------------------------------------------+
```

- **Zero notebook copy-pasting**: KOINO uploads [`koino_colab_server.py`](daemon/src/bootstrap/koino_colab_server.py) and [`koino_tts_server.py`](daemon/src/bootstrap/koino_tts_server.py), verifies CUDA/VRAM, downloads the official `llama.cpp` server binary and GGUF weights, and starts an authenticated server bound only to `127.0.0.1` over an encrypted SSH tunnel.
- **Zero surprise billing**: Idle auto-stop (`10–60 min`, default `20 min`) calls `colab stop` automatically so your balance stays at **`0.00 u/h`** whenever you stop chatting. If **Auto-Wake** is enabled, the next API request from Hermes/Cursor wakes the GPU back up automatically.

---

## Screenshots

| Guided Setup · Google Auth | GPU, Memory & Automated Python | Open HF & Ollama Model Hub |
| :---: | :---: | :---: |
| ![Google Auth](dist/screenshots/01-onboarding-google-auth.png) | ![GPU & Memory](dist/screenshots/02-onboarding-gpu-memory.png) | ![Models Hub](dist/screenshots/03-onboarding-models-hub.png) |

| AI Gateway & Live Telemetry | AI Agent Connectors |
| :---: | :---: |
| ![Gateway](dist/screenshots/04-gateway-dark-en.png) | ![Connectors](dist/screenshots/05-connectors-fr.png) |

---

## Installation & One-Time macOS Permissions

### Option A: Build from Source
```bash
git clone https://github.com/danyvassily/koino-labstudio.git
cd koino-labstudio
./scripts/build.sh
open "dist/staging/KOINO labstudio.app"
```

### Option B: Downloaded `.dmg` (Free Open Source — No Apple Developer Tax)
After dragging `KOINO labstudio.app` into `/Applications`, run once to clear macOS quarantine on an ad-hoc signed open-source binary:
```bash
xattr -cr "/Applications/KOINO labstudio.app"
open "/Applications/KOINO labstudio.app"
```

### Why macOS Prompts for Permissions — and How KOINO Makes Them One-Time Only
Starting in `v1.5.0`, KOINO never touches macOS Keychain for Google Colab:
1. **Google Colab OAuth (`google-colab-cli`) — Zero Keychain**: KOINO runs every `colab` command with its own Python keyring backend (`koino_keyring.PrivateFileKeyring`), so the OAuth token is stored in `secrets/colab_oauth.json` (`0600`) instead of Keychain. The "python3.13 wants to use google-colab-cli" password dialog no longer appears. After updating, click **Sign in with Google Auth** once so the token is written to the private vault.
3. **Reuse existing Colab notebooks**: on Google sign-in and before every GPU start, KOINO lists sessions already active on your account (`colab sessions`, including notebooks opened in the browser). It reuses a matching one automatically — or lets you **Use this notebook** / **Release** it in one click — so you no longer hit `Allocation refused` after a reinstall. KOINO never stops a notebook it did not create when a boot fails.
2. **Private `0600` Secret Vault (Zero Keychain Nag)**: Optional Hugging Face tokens (`hf_...`) and local gateway keys (`gateway.key`) are stored inside `~/Library/Application Support/KOINO labstudio/secrets/` with strict `0700`/`0600` permissions — avoiding repeated macOS password prompts across app updates.
3. **Dedicated SSH Identity (`koino_ed25519`)**: Auto-generated once inside KOINO's data folder with `IdentitiesOnly=yes` and no passphrase prompt.
4. **Optional Stable Local Certificate for Developers**: If you rebuild KOINO from source frequently, run once:
   ```bash
   ./scripts/setup_local_cert.sh
   ./scripts/build.sh
   ```
   `build.sh` automatically detects `"KOINO Labstudio Local"` so macOS keeps your granted permissions across updates instead of treating each ad-hoc build as a brand-new binary.

---

## How to Configure GPU, Memory, Models & Cache

Inside the **Guided Setup Wizard** (or anytime in the **GPU & Models** and **System** tabs):

### 1. Execution Mode & GPU Hardware
| Hardware | VRAM | High-RAM | Best Models | Typical Use |
| :--- | :--- | :--- | :--- | :--- |
| **CPU** | System RAM | Optional | `1B–4B` Q4 | Free tier tests & lightweight tasks |
| **T4** | 16 GB | Yes | `7B–14B` (`IQ4_XS` / `Q4_K_M`) | Best value (~1.3 u/h) for daily agents |
| **L4 / G4** | 24 GB | Fixed | `14B Q6_K`, `24B–32B Q4` | Fast coding & long 64K contexts |
| **A100** | 40 GB | Yes | `32B Q6/Q8`, `70B Q3/IQ4` | Heavy multi-agent & 128K context |
| **H100** | 80 GB | Yes | `70B+ Q6/Q8` + TTS | Maximum precision & speed |

KOINO calculates **Weights + KV Cache (`8K–128K`) + Optional Voice TTS** in real time and automatically enables Q4/Q8 KV-cache quantization and YaRN RoPE scaling so sessions don't crash with Out-Of-Memory errors.

### 2. Unrestricted Model Selection (Hugging Face & Ollama)
- **Live Paginated Search & Sorting**: Browse **all** public Hugging Face models (`Trending / Downloads / Likes / Recent` + **Load More Models**, no artificial cap) and `ollama.com` (official `/library/...` + community namespaces like `huihui_ai/...`), including `abliterated`, `uncensored`, coding, and reasoning variants.
- **Honest Compatibility Badges**: Every card clearly indicates whether a model can run right away on Colab (`GGUF Ready · Colab`), needs its quantized equivalent (**1-click `Find GGUF Version`** for Safetensors repos), runs on Mac (`Ollama Ready · Mac`), or is not a chat LLM (`Non-LLM / MLX Only`).
- **Any Repo or URL + Multi-Part GGUF**: Paste any `owner/repo` or `https://huggingface.co/...` URL directly, inspect **all** quantizations & split shards (`-00001-of-00003.gguf` automatically summed and downloaded together), and click **Use on Colab** (or **Download to Mac**).
- **Gated Models & Google Drive Cache**: Add your optional `hf_...` token in **System → Hugging Face Token** (`0600` vault) for gated weights, and enable **Cache GGUF models on Google Drive** in **GPU & Models** to keep weights under `/content/drive/MyDrive/KOINO-labstudio`.

### 3. Troubleshooting Fallback, Beginner Help & Auto-Wake (**Gateway** & **System**)
- **Open Colab Notebook (Fallback Button)**: Available on the **Gateway** header, inside error banners, during **Google Auth**, and in the **Need help configuring?** card — opens your active Colab VM notebook URL (`colab url --session ...`) in your browser if manual intervention is needed.
- **Need Help Configuring?**: Guided card right on the **Gateway** explaining both zero-friction paths (open your Colab notebook directly, or copy a 1-click prompt in **Connectors** so Hermes, Claude Code, Codex, or Antigravity configures everything for you).
- **Idle Auto-Stop Timeout**: `10`, `20`, `30`, or `60 min` — stops Colab automatically at `0.00 u/h`.
- **Auto-Wake on API Request**: Toggle on/off depending on whether you want incoming API calls from Hermes/Cursor to boot a sleeping Colab GPU automatically.

---

## Ask an AI Assistant to Connect Everything for You

Instead of editing config files yourself, open **Hermes Agent**, **Claude Code**, **Codex**, **Cursor**, or **Antigravity** and paste one of the ready-made prompts below (also available via 1-click copy buttons inside **Connectors** in the app):

### Built-in KOINO Control MCP (`koino --mcp`) & CLI (`koino`)
In addition to Google's `colab-mcp`, `koino-labstudio-daemon` embeds a zero-dependency **JSON-RPC 2.0 MCP stdio server** and **CLI** so AI agents (**Claude Code, Antigravity, Codex, Cursor, Hermes**) can configure KOINO safely on your behalf:
- **1-Click Install**: Open **Connectors → KOINO Control MCP & CLI → Auto-Configure** (or run `koino-labstudio-daemon install-cli`) to link `~/.local/bin/koino` and register `koino-labstudio` in Claude Code.
- **12 MCP Tools (`koino --mcp`)**: `koino_status`, `koino_search_models`, `koino_inspect_repo`, `koino_check_vram`, `koino_configure`, `koino_apply_connector`, `koino_start_runtime` *(requires explicit `confirmed: true` for billable GPUs)*, `koino_stop_runtime`, `koino_test_inference`, `koino_open_notebook`, `koino_attach_session`, `koino_release_session`. CLI: `koino sessions`, `koino attach [session]`, `koino release <session|all>`.
- **CLI Subcommands**: `koino status [--json]`, `koino search <query>`, `koino inspect <owner/repo>`, `koino vram [--gpu T4]`, `koino configure --gpu T4 --ctx 32768`, `koino connect <hermes|claude_code|koino_mcp>`, `koino start --confirm`, `koino stop`, `koino test`, `koino notebook`.
- **Safety First**: MCP and CLI never return raw `gateway.key` or `hf_token` secrets.

### Connect Hermes Agent (Copy & Paste to Your AI)
> *"Connect my Hermes Agent to my local KOINO labstudio gateway: configure provider `koino-colab` in `~/.hermes/config.yaml` with `base_url=http://127.0.0.1:18080/v1`, `tts_url=http://127.0.0.1:18081/v1`, and `model=koino-llm` (use the API key from `~/Library/Application Support/KOINO labstudio/gateway.key` if needed), then run a quick test to verify Hermes responds through KOINO."*

### Connect Claude Code / Antigravity / Windsurf (Copy & Paste to Your AI)
> *"Connect my AI coding assistant to Google Colab through KOINO labstudio: register Google's official `colab-mcp` server (`claude mcp add --scope user colab-mcp -- uvx git+https://github.com/googlecolab/colab-mcp`, or add it to `mcpServers` JSON), check `colab usage`, and test the local OpenAI endpoint `http://127.0.0.1:18080/v1`."*

### Connect Codex / Cursor / Open WebUI / Python SDK (Copy & Paste to Your AI)
> *"Configure my AI tool (Codex, Cursor, Continue, or Open WebUI) to use my local KOINO labstudio OpenAI endpoint at `http://127.0.0.1:18080/v1` with the active model configured in `~/Library/Application Support/KOINO labstudio/config.json` and the local API key from `~/Library/Application Support/KOINO labstudio/gateway.key`."*

---

## Manual Connector Reference

| Client | Protocol | Endpoint / Setup |
| :--- | :--- | :--- |
| **Hermes Agent** | Local OpenAI API + TTS | Click **Auto-Configure** in **Connectors** (`~/.hermes/config.yaml`, backed up to `.koino.bak`) |
| **Claude Code** | MCP (`koino-labstudio` + `colab-mcp`) | Click **Auto-Configure** on **KOINO Control MCP & CLI** & **Claude Code** cards |
| **Antigravity / Gemini CLI / Windsurf** | MCP (`mcpServers` JSON) | Copy the `mcpServers` JSON block from **Connectors** |
| **Codex / Cursor / Open WebUI / Continue / SDK** | OpenAI REST API | Base URL: `http://127.0.0.1:18080/v1` · Click **Copy Local API Key** in **Connectors** |
| **ChatGPT (Cloud)** | Remote HTTPS MCP | Requires a public `https://` tunnel (e.g. Cloudflare Tunnel) pointing to your MCP endpoint — never bare `127.0.0.1` |

---

## Testing, Security & Roadmap

Run the full 5-stage local test suite (Rust daemon unit/integration tests, Python bootstrap tests, Swift 6 contract tests, isolated `--no-colab` daemon E2E smoke test, and zero-secret hygiene audit):

```bash
./scripts/run_tests.sh     # Rust + Python + Swift 6 + MCP/CLI E2E smoke + hygiene scan
./scripts/package_dmg.sh   # Build dist/KOINO-labstudio-v1.5.0-arm64.dmg
```

### Ideas to Improve KOINO labstudio Next (`v1.4+`)
- Optional `vLLM` / `Ollama` engine toggle on Colab for running native non-GGUF Safetensors weights directly on L4/A100/H100.
- Built-in one-click Cloudflare Tunnel lifecycle toggle for remote ChatGPT MCP access.
- Saved hardware/model switch profiles in the menu bar (`Fast T4`, `Heavy L4 Coder`, `Offline Mac`).
- Live streaming logs viewer inside the Dashboard during initial multi-gigabyte model downloads.

---

## Google Colab Terms & MIT License

- Each user signs into **their own** Google account via official OAuth (`google-colab-cli`) and uses their own Colab compute units.
- KOINO labstudio is an independent open-source project built on [`googlecolab/google-colab-cli`](https://github.com/googlecolab/google-colab-cli) and [`googlecolab/colab-mcp`](https://github.com/googlecolab/colab-mcp) and is not affiliated with Google LLC. Users remain responsible for complying with Google Colab's Terms of Service.
- Released under the [MIT License](LICENSE).
