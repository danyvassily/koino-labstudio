<p align="center">
  <img src="dist/brand/KOINO-labstudio-logo.png" alt="KOINO labstudio" width="420" />
</p>

<h1 align="center">KOINO labstudio</h1>

<p align="center">
  <strong>Open-source macOS AI workstation connecting Google Colab GPUs, Hugging Face, and Ollama to your coding & voice agents — with zero manual Python notebooks or terminal setup.</strong>
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT" /></a>
  <img src="https://img.shields.io/badge/Platform-macOS%2014%2B%20(SwiftUI%20%2B%20Rust)-black" alt="macOS 14+" />
  <a href="README.fr.md">Version française (FR)</a>
</p>

---

## Why KOINO labstudio?

1. **Zero Manual Notebook or Terminal Setup**: Sign in once with **Google Auth**, and KOINO installs [`googlecolab/google-colab-cli`](https://github.com/googlecolab/google-colab-cli) & [`googlecolab/colab-mcp`](https://github.com/googlecolab/colab-mcp), deploys CUDA `llama-server` + Python inside your Colab VM, downloads your chosen model, and forwards secure local SSH tunnels (`http://127.0.0.1:18080/v1`).
2. **GPU, Memory & VRAM Guardrails**: Pick `CPU`, `T4 (16 GB)`, `L4 (24 GB)`, `G4`, `A100 (40 GB)`, or `H100 (80 GB)`, toggle Colab Pro `High-RAM`, set context (`8K`–`128K`), and inspect live VRAM fit before spending compute units.
3. **Unrestricted Hugging Face & Ollama Hub**: Search and load **any** Hugging Face GGUF repository or Ollama model (including `abliterated`, `uncensored`, coding, and gated models via macOS Keychain HF token) — or run locally via Ollama on Mac.
4. **Universal Agent Connectors**: Ready-to-use local OpenAI gateway & MCP setup for **Hermes Agent**, **Claude Code**, **Antigravity / Gemini CLI / Windsurf**, **Cursor / Open WebUI / Continue**, and **ChatGPT (Remote HTTPS MCP)**.
5. **Compute-Unit Protection & Live Telemetry**: Real-time token counters (`session`, `all-time`, `tok/s`), model storage visibility, live request indicators, and automatic idle GPU shutoff (`0.00 u/h`).

---

## Screenshots

| Guided Setup · Google Auth | GPU, Memory & Automated Python | AI Gateway & Telemetry |
| :---: | :---: | :---: |
| ![Google Auth](dist/screenshots/01-onboarding-google-auth.png) | ![GPU & Memory](dist/screenshots/02-onboarding-gpu-memory.png) | ![Gateway](dist/screenshots/04-gateway-dark-en.png) |

---

## Quick Start (macOS 14+)

### Option A: Build from Source
```bash
git clone https://github.com/danyvassily/koino-labstudio.git
cd koino-labstudio
./scripts/build.sh
open "dist/staging/KOINO labstudio.app"
```

### Option B: Downloaded `.dmg` (Ad-Hoc Signed)
KOINO labstudio is distributed free under the MIT license without an Apple Developer notarization fee. If macOS Gatekeeper warns on first launch after dragging `KOINO labstudio.app` into `/Applications`:

```bash
xattr -cr "/Applications/KOINO labstudio.app"
open "/Applications/KOINO labstudio.app"
```

---

## Google Colab Account & Terms

- Google requires each user to sign in with **their own** Google account via official OAuth (`colab --auth oauth2 usage`).
- Creating a Google account and managing Colab Pro / compute units takes place on [Google Colab](https://colab.research.google.com/signup). KOINO automates provisioning only after you authorize your own account.
- KOINO labstudio is an independent MIT project built on top of [`googlecolab/google-colab-cli`](https://github.com/googlecolab/google-colab-cli) and [`googlecolab/colab-mcp`](https://github.com/googlecolab/colab-mcp) and is not affiliated with Google LLC. You are responsible for complying with Google Colab's Terms of Service.

---

## Architecture

```text
+-------------------------------------------------------------------------+
| AI Clients (127.0.0.1 OpenAI API / MCP)                                 |
| Hermes Agent · Cursor · Open WebUI · Claude Code · Antigravity · SDKs   |
+------------------------------------+------------------------------------+
                                     | http://127.0.0.1:18080/v1 (+18081)
                                     v
+-------------------------------------------------------------------------+
| KOINO labstudio (SwiftUI App + Zero-Dependency Rust Daemon)             |
| • Google OAuth & compute balance monitoring (zero GPU read-only polls)  |
| • Unrestricted HF & Ollama model search + VRAM guardrail calculator     |
| • Live SSE/JSON token telemetry & idle auto-stop watchdog (0.00 u/h)    |
+------------------------------------+------------------------------------+
                                     | colab-cli + WebSocket SSH Tunnel
                                     v
+-------------------------------------------------------------------------+
| User's Google Colab VM (/content/koino-labstudio)                       |
| • Automated CUDA llama.cpp server + optional Qwen3-TTS Python service   |
+-------------------------------------------------------------------------+
```

---

## Development & Tests

```bash
./scripts/run_tests.sh     # Rust unit tests + Swift 6 tests + hygiene scan
./scripts/package_dmg.sh   # Build release .dmg in dist/
```

Licensed under the [MIT License](LICENSE).
