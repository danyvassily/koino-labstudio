# Changelog

## 2.1.0 — 2026-12-20
### Added
- **Configuration Advisor (« Trouver ma meilleure configuration »)**: `GET/POST /lab/advisor`, `koino advisor`, MCP `koino_advisor`, and native `ConfigAdvisorView` sheet covering 6 use cases (`coding`, `assistant`, `reasoning`, `content`, `agents`, `multimodal`) across `T4`, `L4`, `G4`, `A100`, `H100`, `CPU`, and `MAC_LOCAL`. Clearly labels **Mesuré** vs **Estimé** and filters overflowing VRAM candidates.
- **Model Comparator**: `GET/POST /lab/compare`, `koino compare`, MCP `koino_compare`, and `ModelComparatorView` inside KOINO Lab with historical benchmark aggregation, Swift Charts throughput comparison, live side-by-side runner, use-case winner scoring, and prompt-free `comparisons.jsonl` persistence.
- **Multi-Backend Auto-Failover Smart Router**: `GET /lab/failover`, `POST /secrets/fallback-key` (`0600` vault), `SmartRouterView`, and pre-response failover inside `daemon/src/proxy.rs` across `colab → mac_local → personal_gpu → external_api`. Enforces opt-in HTTPS for external APIs and respects `X-Koino-Privacy: local`.
- **Expanded Qwen presets**: Added `Qwen3.5-9B Uncensored (Q8_0)`, `Qwen4-35B-A3B MoE (UD-Q3_K_XL / UD-IQ4_XS / AtomicChat)`, `Qwen3-Coder-30B-A3B (UD-Q4_K_XL)`, and `Qwen2.5-VL-7B-Instruct (Q4_K_M)`.

### Fixed
- `daemon/src/proxy.rs`: passed resolved `local` backend flag to `lab::admit` so direct `mac_local` requests are never gated by Colab unit budgets when `X-Koino-Route` is omitted.

## 2.0.0 — 2026-12-18 / 2026-12-20
- Authenticated gateway and control API (`admin.key`, `gateway.key`), Colab lease ownership tracking, SSH host-key verification.
- Real GPU & GGUF metadata inspection (`autotune.py`), conditional Engram/thinking/speculation gating, 3-tier `smart_cache.py`.
- Native latency/TTFT tracking, `benchmarks.jsonl`, Swift Charts `PerformanceView`, daily/monthly/session unit budgets (`cost.rs`), multi-engine capability catalog (`engines.rs`), 23 MCP tools & CLI.
- Live hardware validation checkpointed on T4 / T4 High-RAM (`Qwen3-14B` + French TTS + `Qwen3.5-9B-Uncensored-Q8_0` at 65K context).

## 1.5.0 — 2026-12-18
- Zero-Keychain private `0600` file keyring (`koino_keyring.py`) eliminating macOS `python3.13` password prompts.
- Auto-detection and 1-click reuse/attach of existing Google Colab notebooks (`DetectedSessionsCard`).

## 1.4.2 — 2026-12-17
- 3-zone color contrast in Model Hub browser, master-detail navigation, 10 MCP tools, paginated Hugging Face & Ollama catalog.

## 1.0.0 — 2026-12-17
- Initial public MIT release of KOINO labstudio (SwiftUI + Rust + Python Colab bootstrap).
