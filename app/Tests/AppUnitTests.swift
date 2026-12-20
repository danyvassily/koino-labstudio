import Foundation

@main
struct AppUnitTests {
    static func main() async {
        do {
            try testLocalization()
            try testLab()
            try testKeychainHelper()
            try testVramFitLocalization()
            try testStudioStatusFullJsonDecoding()
            try testCatalogAndHfInspectDecoding()
            try await testControllerStateAndMenuBarSymbols()
            try await testAiConnectPromptBuilder()
            print("SWIFT_UNIT_TESTS_OK (8/8)")
        } catch {
            fputs("SWIFT_UNIT_TESTS_FAILED: \(error)\n", stderr)
            exit(1)
        }
    }

    private static func testLab() throws {
        let row: LabFields = ["ttft_ms": NSNull(), "tps": 8, "model": "=1+1", "note": "a,\"b\""]
        let csv = LabExport.csv([row])
        guard CockpitTab.allCases.contains(.lab), row.formatted("ttft_ms") == "—",
              row.formatted("tps") == "8", csv.contains("'=1+1"), csv.contains("\"a,\"\"b\"\"\"")
        else { throw TestErr("Lab export or missing measurement") }
        print("OK testLab")
    }

    private static func testLocalization() throws {
        guard L10n.t("tab.gateway", "en") == "Gateway",
              L10n.t("tab.gateway", "fr") == "Passerelle",
              L10n.t("gateway.test", "fr") == "Tester le modèle",
              L10n.t("gateway.open.notebook", "fr") == "Ouvrir mon notebook Colab",
              L10n.t("gateway.help.title", "en") == "Need help configuring?",
              L10n.t("models.loadmore", "fr") == "Charger plus de modèles",
              L10n.t("models.find.gguf", "en") == "Find GGUF Version",
              L10n.t("models.back.results", "fr") == "Retour aux résultats",
              L10n.t("models.back.search", "fr") == "Précédent",
              L10n.t("models.active.label", "fr") == "Modèle actif",
              L10n.t("models.go.gateway", "en") == "Open Gateway",
              L10n.t("sys.idle", "en") == "Idle Auto-Stop Timeout",
              L10n.t("models.unrestricted", "en").contains("abliterated") else {
            throw TestErr("Localization assertion failed")
        }
        print("OK testLocalization")
    }

    private static func testKeychainHelper() throws {
        let acct = "koino_unit_\(ProcessInfo.processInfo.processIdentifier)"
        defer { _ = KeychainHelper.deleteSecret(account: acct) }
        guard KeychainHelper.saveSecret(account: acct, value: "hf_dummy_unit_test_value_1234") else {
            throw TestErr("Keychain save failed")
        }
        guard KeychainHelper.hasSecret(account: acct) else {
            throw TestErr("Keychain lookup failed")
        }
        guard KeychainHelper.deleteSecret(account: acct), !KeychainHelper.hasSecret(account: acct) else {
            throw TestErr("Keychain delete failed")
        }
        print("OK testKeychainHelper")
    }

    private static func testVramFitLocalization() throws {
        let fit = VramFitInfo(
            status: "ok",
            estimatedVramGb: 10.3,
            availableVramGb: 15.0,
            messageEn: "Optimal fit",
            messageFr: "Compatibilité optimale"
        )
        guard fit.message("en") == "Optimal fit", fit.message("fr") == "Compatibilité optimale" else {
            throw TestErr("VramFit localization mismatch")
        }
        print("OK testVramFitLocalization")
    }

    private static func testStudioStatusFullJsonDecoding() throws {
        let json = #"""
        {
          "version": "2.1.0",
          "pid": 1234,
          "state": "running",
          "llm_online": true,
          "tts_online": false,
          "active_sessions": 1,
          "session_name": "koino-abc123",
          "balance": 557.6,
          "usage_rate": 1.32,
          "cost_status": "1.32/hr",
          "gpu_active": "T4",
          "uptime_seconds": 120,
          "idle_seconds": 45,
          "last_error": null,
          "launchd_autostart": true,
          "gateway_url": "http://127.0.0.1:18080/v1",
          "tts_url": "http://127.0.0.1:18081/v1",
          "gateway_key_preview": "sk-koino-••••abcd",
          "config": {
            "language": "fr",
            "appearance_mode": "dark",
            "onboarding_completed": true,
            "execution_mode": "colab",
            "gpu_type": "T4",
            "high_mem": false,
            "context_length": 32768,
            "model_preset_id": "qwen3-14b-iq4",
            "model_source": "huggingface",
            "model_repo": "unsloth/Qwen3-14B-GGUF",
            "model_file": "Qwen3-14B-IQ4_XS.gguf",
            "model_alias": "qwen3-14b",
            "model_vram_gb": 8.2,
            "enable_tts": false,
            "tts_model": "Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice",
            "use_drive_cache": true,
            "idle_timeout_seconds": 1200,
            "auto_wake": true,
            "llm_listen_port": 18080,
            "tts_listen_port": 18081,
            "control_port": 18089,
            "remote_mcp_url": null
          },
          "vram_fit": {
            "status": "ok",
            "estimated_vram_gb": 10.3,
            "available_vram_gb": 15.0,
            "message_en": "Optimal",
            "message_fr": "Optimale"
          },
          "gpus": [],
          "presets": [],
          "prerequisites": {
            "uv_installed": true,
            "colab_cli_installed": true,
            "colab_mcp_installed": true,
            "ssh_installed": true,
            "ollama_installed": true,
            "ollama_running": false,
            "claude_installed": true,
            "claude_mcp_ready": true,
            "google_authenticated": true,
            "hf_token_present": false,
            "ssh_key_ready": true,
            "secret_vault_ready": true,
            "colab_cli_version": "0.8.1"
          },
          "connectors": [],
          "model_location": {
            "model_repo": "unsloth/Qwen3-14B-GGUF",
            "model_file": "Qwen3-14B-IQ4_XS.gguf",
            "model_alias": "qwen3-14b",
            "runtime_target": "Google Colab · GPU T4",
            "storage_path": "/content/koino-labstudio/models/Qwen3-14B-IQ4_XS.gguf",
            "storage_type": "Colab Ephemeral VM",
            "enable_tts": false,
            "tts_model": "Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice",
            "mac_models_dir": "/tmp/Models"
          },
          "telemetry": {
            "active_llm_requests": 1,
            "active_tts_requests": 0,
            "active_client": "Hermes Agent",
            "active_channel": "text",
            "active_endpoint": "/v1/chat/completions",
            "inflight_tokens": 12,
            "session_prompt_tokens": 20,
            "session_completion_tokens": 35,
            "session_requests": 2,
            "total_prompt_tokens": 100,
            "total_completion_tokens": 250,
            "total_requests": 5,
            "last_tokens_per_second": 24.5,
            "last_request_duration_ms": 800,
            "recent_requests": []
          },
          "tasks": [],
          "detected_sessions": [{"name": "?", "endpoint": "gpu-t4-s-abc", "gpu": "T4", "shape": "HIGHMEM", "variant": "GPU", "tracked": false}],
          "logs": []
        }
        """#
        let decoded = try JSONDecoder().decode(StudioStatus.self, from: Data(json.utf8))
        guard decoded.version == "2.1.0",
              decoded.detectedSessions?.first?.endpoint == "gpu-t4-s-abc",
              decoded.detectedSessions?.first?.tracked == false,
              L10n.t("colab.detected.attach", "fr") == "Utiliser ce notebook",
              !L10n.t("auth.macos.body", "en").contains("Always Allow"),
              decoded.config.useDriveCache,
              decoded.prerequisites.sshKeyReady,
              decoded.prerequisites.secretVaultReady,
              decoded.prerequisites.claudeMcpReady,
              decoded.telemetry.activeLlmRequests == 1,
              decoded.launchdAutostart else {
            throw TestErr("StudioStatus decoded with unexpected values")
        }
        print("OK testStudioStatusFullJsonDecoding")
    }

    private static func testCatalogAndHfInspectDecoding() throws {
        let catJson = #"""
        {
          "next_cursor": "abc123next",
          "has_more": true,
          "total_returned": 1,
          "sort": "trendingScore",
          "items": [
            {
              "id": "huihui_ai/Qwen4-abliterated",
              "display_name": "huihui_ai/Qwen4-abliterated",
              "author": "huihui_ai",
              "source": "Ollama",
              "usage": "text",
              "formats": ["Ollama Registry"],
              "license": "registry",
              "downloads": 0,
              "likes": 0,
              "gated": false,
              "estimated_bytes": 0,
              "default_file": "huihui_ai/Qwen4-abliterated:latest",
              "local_state": "not_installed",
              "description": "Uncensored",
              "compat_status": "ollama_ready",
              "compat_label_en": "Ollama Ready · Mac",
              "compat_label_fr": "Prêt Ollama · Mac",
              "gguf_search_hint": null
            }
          ]
        }
        """#
        let cat = try JSONDecoder().decode(CatalogResponse.self, from: Data(catJson.utf8))
        guard cat.items.first?.id == "huihui_ai/Qwen4-abliterated",
              cat.hasMore == true,
              cat.nextCursor == "abc123next",
              cat.items.first?.effectiveCompatStatus == "ollama_ready" else {
            throw TestErr("Catalog decoding failed")
        }

        let hfJson = #"""
        {
          "id": "bartowski/Model-GGUF",
          "author": "bartowski",
          "revision": "main",
          "gated": false,
          "has_gguf": true,
          "compat_status": "gguf_ready",
          "compat_label_en": "GGUF Ready · Colab",
          "compat_label_fr": "Prêt GGUF · Colab",
          "gguf_search_hint": null,
          "files": [
            {"filename": "Model-IQ4_XS-00001-of-00002.gguf", "size": 8000000000, "sha256": "abc", "quant": "IQ4_XS (2 parts)", "runnable_on_colab": true, "shard_count": 2}
          ]
        }
        """#
        let hf = try JSONDecoder().decode(HfRepoInspectResponse.self, from: Data(hfJson.utf8))
        guard hf.files.first?.quant == "IQ4_XS (2 parts)",
              hf.hasGguf == true,
              hf.files.first?.shardCount == 2 else {
            throw TestErr("HfRepoInspectResponse decoding failed")
        }
        print("OK testCatalogAndHfInspectDecoding")
    }

    @MainActor
    private static func testControllerStateAndMenuBarSymbols() async throws {
        let ctrl = StudioController(controlPort: 59996, autoPoll: false, autoStartDaemon: false)
        ctrl.taskError = "Persistent test error"
        await ctrl.refresh()
        guard ctrl.taskError == "Persistent test error", !ctrl.daemonReachable else {
            throw TestErr("refresh() cleared taskError or misreported daemonReachable")
        }
        guard ctrl.menuBarSymbol == "cube.transparent" else {
            throw TestErr("Unexpected idle symbol")
        }
        ctrl.taskError = nil
        await ctrl.navigateSearch(query: "qwen3", source: "all", ggufOnly: true, sort: "trending")
        guard ctrl.currentSearch.query == "qwen3", ctrl.searchHistory.count == 1 else {
            throw TestErr("Search history was not recorded")
        }
        await ctrl.goBackSearch()
        guard ctrl.currentSearch.query == "", ctrl.searchHistory.isEmpty else {
            throw TestErr("goBackSearch did not restore previous query")
        }
        ctrl.closeInspectedRepo()
        ctrl.taskError = nil
        print("OK testControllerStateAndMenuBarSymbols")
    }

    @MainActor
    private static func testAiConnectPromptBuilder() async throws {
        let ctrl = StudioController(controlPort: 59996, autoPoll: false, autoStartDaemon: false)
        let hermes = ctrl.buildAiConnectPrompt(target: "hermes")
        let claude = ctrl.buildAiConnectPrompt(target: "claude")
        let codex = ctrl.buildAiConnectPrompt(target: "codex")
        guard hermes.contains("koino-colab"),
              hermes.contains("koino"),
              claude.contains("koino-labstudio"),
              claude.contains("colab-mcp"),
              codex.contains("koino"),
              codex.contains("gateway.key") else {
            throw TestErr("AI connect prompts missing required endpoints")
        }
        print("OK testAiConnectPromptBuilder")
    }
}

struct TestErr: Error, CustomStringConvertible {
    let description: String
    init(_ msg: String) { self.description = msg }
}
