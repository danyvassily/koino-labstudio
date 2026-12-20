<p align="center">
  <img src="dist/brand/KOINO-labstudio-logo.png" alt="KOINO labstudio" width="420" />
</p>

<h1 align="center">KOINO labstudio</h1>

<p align="center">
  <strong>Native macOS workspace for local agents and private Colab inference</strong>
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT" /></a>
  <img src="https://img.shields.io/badge/Version-2.2.0-8b7cff" alt="Version 2.2.0" />
  <img src="https://img.shields.io/badge/Platform-macOS%2014%2B%20(SwiftUI%20%2B%20Rust)-black" alt="macOS 14+" />
  <a href="README.fr.md"><strong>🇫🇷 Lire la documentation en Français (README.fr.md)</strong></a>
</p>

## Run a model from your Mac

KOINO connects a native SwiftUI client to a Rust service on your Mac. Use a GGUF on a Colab GPU through llama.cpp and SSH, or a model available through Ollama on the Mac. The service exposes a local OpenAI-compatible endpoint for Hermès Agent, Claude Code, Cursor, Codex and other clients. [See the architecture](docs/ARCHITECTURE.md).

### Build or upgrade

Use Apple Silicon, macOS 14 or newer, Swift 6, a Rust toolchain supporting edition 2024, Python 3 and the Xcode command line tools. The Rust service uses serde and serde_json. The optional voice runtime is installed in Colab.

```sh
git clone --branch feature/koino-performance-engine https://github.com/danyvassily/koino-labstudio.git
cd koino-labstudio
./scripts/build.sh
./scripts/run_tests.sh
./scripts/package_dmg.sh
```

The build produces `dist/staging/KOINO labstudio.app`. The disk image is `dist/KOINO-labstudio-v2.2.0-arm64.dmg`. The build signs locally with the configured identity or an ad hoc signature. It does not notarize the application.

When upgrading, finish any active generation and verify your Colab sessions before stopping an older daemon. Two versions cannot listen on the same ports. Preserve the existing Application Support directory. To test independently, supply a separate KOINO_DATA_DIR and configure distinct control, gateway and forwarding ports.

### First connection

1. Open Gateway and complete Google sign-in locally. Check existing sessions before allocating a GPU. An idle gateway can coexist with a running Colab session.
2. Select a model in GPU & Models. Use a Hugging Face owner/repository or URL, inspect the GGUF files and choose the exact quantization. Use System for optional gated access. The Ollama catalog lists models for local execution.
3. Set a session limit in Lab. Starting a GPU requires confirmation. Select an existing notebook only if you intend to deploy the selected runtime there. KOINO automatically releases only machines it can verify it created.
4. Open Connectors to configure your client. The text endpoint is `http://127.0.0.1:18080/v1`. Optional speech uses `http://127.0.0.1:18081/v1/audio/speech`. Keep the gateway key private. The control API uses a different key.
5. Check the actual GPU, context and metrics in Lab. Release the GPU after use. Verify the assignment list and account usage in Colab. The idle timeout defaults to 20 minutes. Automatic wake requires an explicit policy and a positive session budget.

### Performance and agents

Lab includes performance charts, controlled benchmarks, cache inventory, budgets and advanced settings. Hardware readings, model metadata and estimated memory appear separately. Test the current model before extrapolating from a hardware label. The [test report](docs/TEST_REPORT.md) lists measured results and [limitations](docs/LIMITATIONS.md).

Connectors can install the `koino` command. The same daemon exposes 26 MCP tools over stdio through `koino --mcp`. New in `v2.2.0`: **Gemma 4 Vision (`--mmproj` auto-loader)** and **Per-App API Key Manager** (`GET/POST /keys`, `koino keys`, `koino_keys`, SHA-256 hash-only storage, `X-API-Key` + `Authorization: Bearer`, per-key scopes & RPM rate limiting). New in `v2.1.0`: **Find My Best Setup** (`koino advisor` / `koino_advisor`), **Model Comparator** (`koino compare` / `koino_compare`, prompt-free metrics persistence), and **Multi-Backend Auto-Failover Smart Router** (Colab → Mac local → Personal GPU server → Opt-in HTTPS external API). Read-only examples include `koino diagnostics`, `koino profiles`, `koino engines`, `koino latency` and `koino budget`. See `koino help` for the other commands. Protect access to these tools as you would the service itself.

### Guides and support

[Google Colab](docs/GOOGLE_COLAB.md) · [Hermès](docs/HERMES.md) · [Benchmarks](docs/BENCHMARKS.md) · [Optimization](docs/OPTIMIZATIONS.md) · [Changes](CHANGELOG.md)

The screenshots below illustrate the earlier interface. KOINO is an independent project under the [MIT license](LICENSE). Check the [Colab FAQ](https://research.google.com/colaboratory/faq.html) before use.

## Screenshots

| Guided Setup · Google Auth | GPU, Memory & Automated Python | Open HF & Ollama Model Hub |
| :---: | :---: | :---: |
| ![Google Auth](dist/screenshots/01-onboarding-google-auth.png) | ![GPU & Memory](dist/screenshots/02-onboarding-gpu-memory.png) | ![Models Hub](dist/screenshots/03-onboarding-models-hub.png) |

| AI Gateway & Live Telemetry | AI Agent Connectors |
| :---: | :---: |
| ![Gateway](dist/screenshots/04-gateway-dark-en.png) | ![Connectors](dist/screenshots/05-connectors-fr.png) |
