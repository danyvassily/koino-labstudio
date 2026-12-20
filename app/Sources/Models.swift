import Foundation

enum CockpitTab: String, CaseIterable, Identifiable {
    case gateway
    case hardware
    case lab
    case connectors
    case system

    var id: String { rawValue }

    var symbol: String {
        switch self {
        case .gateway: return "point.3.connected.trianglepath.dotted"
        case .lab: return "chart.xyaxis.line"
        case .hardware: return "cpu"
        case .connectors: return "cable.connector"
        case .system: return "slider.horizontal.3"
        }
    }

    func title(_ lang: String) -> String {
        switch self {
        case .gateway: return L10n.t("tab.gateway", lang)
        case .lab: return "Lab"
        case .hardware: return L10n.t("tab.hardware", lang)
        case .connectors: return L10n.t("tab.connectors", lang)
        case .system: return L10n.t("tab.system", lang)
        }
    }
}

struct DaemonConfig: Codable, Equatable {
    var language: String
    var appearanceMode: String
    var onboardingCompleted: Bool
    var executionMode: String
    var gpuType: String
    var highMem: Bool
    var contextLength: Int
    var modelPresetId: String
    var modelSource: String
    var modelRepo: String
    var modelFile: String
    var modelAlias: String
    var modelVramGb: Double
    var enableTts: Bool
    var ttsModel: String
    var useDriveCache: Bool
    var idleTimeoutSeconds: Int
    var autoWake: Bool
    var llmListenPort: Int
    var ttsListenPort: Int
    var controlPort: Int
    var remoteMcpUrl: String?

    enum CodingKeys: String, CodingKey {
        case language
        case appearanceMode = "appearance_mode"
        case onboardingCompleted = "onboarding_completed"
        case executionMode = "execution_mode"
        case gpuType = "gpu_type"
        case highMem = "high_mem"
        case contextLength = "context_length"
        case modelPresetId = "model_preset_id"
        case modelSource = "model_source"
        case modelRepo = "model_repo"
        case modelFile = "model_file"
        case modelAlias = "model_alias"
        case modelVramGb = "model_vram_gb"
        case enableTts = "enable_tts"
        case ttsModel = "tts_model"
        case useDriveCache = "use_drive_cache"
        case idleTimeoutSeconds = "idle_timeout_seconds"
        case autoWake = "auto_wake"
        case llmListenPort = "llm_listen_port"
        case ttsListenPort = "tts_listen_port"
        case controlPort = "control_port"
        case remoteMcpUrl = "remote_mcp_url"
    }
}

struct VramFitInfo: Codable, Equatable {
    var status: String
    var estimatedVramGb: Double
    var availableVramGb: Double
    var messageEn: String
    var messageFr: String

    enum CodingKeys: String, CodingKey {
        case status
        case estimatedVramGb = "estimated_vram_gb"
        case availableVramGb = "available_vram_gb"
        case messageEn = "message_en"
        case messageFr = "message_fr"
    }

    func message(_ lang: String) -> String { lang == "fr" ? messageFr : messageEn }
}

struct GpuSpecInfo: Codable, Identifiable, Equatable {
    var id: String
    var label: String
    var vramGb: Double
    var supportsHighMem: Bool
    var tier: String
    var descriptionEn: String
    var descriptionFr: String

    enum CodingKeys: String, CodingKey {
        case id, label, tier
        case vramGb = "vram_gb"
        case supportsHighMem = "supports_high_mem"
        case descriptionEn = "description_en"
        case descriptionFr = "description_fr"
    }

    func description(_ lang: String) -> String { lang == "fr" ? descriptionFr : descriptionEn }
}

struct ModelPresetInfo: Codable, Identifiable, Equatable {
    var id: String
    var displayName: String
    var source: String
    var repo: String
    var filename: String
    var alias: String
    var weightGb: Double
    var category: String
    var minVramGb: Double
    var descriptionEn: String
    var descriptionFr: String

    enum CodingKeys: String, CodingKey {
        case id, source, repo, filename, alias, category
        case displayName = "display_name"
        case weightGb = "weight_gb"
        case minVramGb = "min_vram_gb"
        case descriptionEn = "description_en"
        case descriptionFr = "description_fr"
    }

    func description(_ lang: String) -> String { lang == "fr" ? descriptionFr : descriptionEn }
}

struct PrerequisiteStatusInfo: Codable, Equatable {
    var uvInstalled: Bool
    var colabCliInstalled: Bool
    var colabMcpInstalled: Bool
    var sshInstalled: Bool
    var ollamaInstalled: Bool
    var ollamaRunning: Bool
    var claudeInstalled: Bool
    var claudeMcpReady: Bool
    var googleAuthenticated: Bool
    var hfTokenPresent: Bool
    var sshKeyReady: Bool
    var secretVaultReady: Bool
    var colabCliVersion: String

    enum CodingKeys: String, CodingKey {
        case uvInstalled = "uv_installed"
        case colabCliInstalled = "colab_cli_installed"
        case colabMcpInstalled = "colab_mcp_installed"
        case sshInstalled = "ssh_installed"
        case ollamaInstalled = "ollama_installed"
        case ollamaRunning = "ollama_running"
        case claudeInstalled = "claude_installed"
        case claudeMcpReady = "claude_mcp_ready"
        case googleAuthenticated = "google_authenticated"
        case hfTokenPresent = "hf_token_present"
        case sshKeyReady = "ssh_key_ready"
        case secretVaultReady = "secret_vault_ready"
        case colabCliVersion = "colab_cli_version"
    }
}

struct ConnectorInfo: Codable, Identifiable, Equatable {
    var id: String
    var name: String
    var kind: String
    var ready: Bool
    var statusLabel: String
    var endpoint: String
    var summaryEn: String
    var summaryFr: String
    var snippet: String
    var canAutoConfigure: Bool

    enum CodingKeys: String, CodingKey {
        case id, name, kind, ready, endpoint, snippet
        case statusLabel = "status_label"
        case summaryEn = "summary_en"
        case summaryFr = "summary_fr"
        case canAutoConfigure = "can_auto_configure"
    }

    func summary(_ lang: String) -> String { lang == "fr" ? summaryFr : summaryEn }
}

struct ModelLocationInfo: Codable, Equatable {
    var modelRepo: String
    var modelFile: String
    var modelAlias: String
    var runtimeTarget: String
    var storagePath: String
    var storageType: String
    var enableTts: Bool
    var ttsModel: String
    var macModelsDir: String

    enum CodingKeys: String, CodingKey {
        case modelRepo = "model_repo"
        case modelFile = "model_file"
        case modelAlias = "model_alias"
        case runtimeTarget = "runtime_target"
        case storagePath = "storage_path"
        case storageType = "storage_type"
        case enableTts = "enable_tts"
        case ttsModel = "tts_model"
        case macModelsDir = "mac_models_dir"
    }
}

struct RequestActivity: Codable, Identifiable, Equatable {
    var id: Int
    var ts: String
    var channel: String
    var client: String
    var endpoint: String
    var model: String
    var gpu: String
    var statusCode: Int
    var promptTokens: Int
    var completionTokens: Int
    var tokensPerSecond: Double
    var durationMs: Int

    enum CodingKeys: String, CodingKey {
        case id, ts, channel, client, endpoint, model, gpu
        case statusCode = "status_code"
        case promptTokens = "prompt_tokens"
        case completionTokens = "completion_tokens"
        case tokensPerSecond = "tokens_per_second"
        case durationMs = "duration_ms"
    }
}

struct InferenceTelemetry: Codable, Equatable {
    var activeLlmRequests: Int
    var activeTtsRequests: Int
    var activeClient: String?
    var activeChannel: String?
    var activeEndpoint: String?
    var inflightTokens: Int
    var sessionPromptTokens: Int
    var sessionCompletionTokens: Int
    var sessionRequests: Int
    var totalPromptTokens: Int
    var totalCompletionTokens: Int
    var totalRequests: Int
    var lastTokensPerSecond: Double
    var lastRequestDurationMs: Int
    var recentRequests: [RequestActivity]

    enum CodingKeys: String, CodingKey {
        case activeLlmRequests = "active_llm_requests"
        case activeTtsRequests = "active_tts_requests"
        case activeClient = "active_client"
        case activeChannel = "active_channel"
        case activeEndpoint = "active_endpoint"
        case inflightTokens = "inflight_tokens"
        case sessionPromptTokens = "session_prompt_tokens"
        case sessionCompletionTokens = "session_completion_tokens"
        case sessionRequests = "session_requests"
        case totalPromptTokens = "total_prompt_tokens"
        case totalCompletionTokens = "total_completion_tokens"
        case totalRequests = "total_requests"
        case lastTokensPerSecond = "last_tokens_per_second"
        case lastRequestDurationMs = "last_request_duration_ms"
        case recentRequests = "recent_requests"
    }
}

struct TaskStepInfo: Codable, Identifiable, Equatable {
    var id: String
    var title: String
    var status: String
    var detail: String
    var timestamp: String?
}

struct TaskRecordInfo: Codable, Identifiable, Equatable {
    var id: String
    var kind: String
    var title: String
    var target: String
    var status: String
    var steps: [TaskStepInfo]
    var bytesDone: Int64?
    var bytesTotal: Int64?
    var indeterminate: Bool
    var errorCause: String?

    enum CodingKeys: String, CodingKey {
        case id, kind, title, target, status, steps, indeterminate
        case bytesDone = "bytes_done"
        case bytesTotal = "bytes_total"
        case errorCause = "error_cause"
    }
}

struct LogEntry: Codable, Identifiable, Equatable {
    var id: String { "\(ts)-\(message)" }
    var ts: String
    var message: String
}

struct DetectedColabSessionInfo: Codable, Identifiable, Equatable {
    var id: String { endpoint }
    var name: String
    var endpoint: String
    var gpu: String
    var shape: String
    var variant: String
    var tracked: Bool
}

struct StudioStatus: Codable {
    var version: String
    var pid: Int
    var state: String
    var llmOnline: Bool
    var ttsOnline: Bool
    var activeSessions: Int
    var sessionName: String?
    var balance: Double?
    var usageRate: Double?
    var costStatus: String
    var gpuActive: String?
    var uptimeSeconds: Int
    var idleSeconds: Int
    var lastError: String?
    var launchdAutostart: Bool
    var gatewayUrl: String
    var ttsUrl: String
    var gatewayKeyPreview: String
    var config: DaemonConfig
    var vramFit: VramFitInfo
    var gpus: [GpuSpecInfo]
    var presets: [ModelPresetInfo]
    var prerequisites: PrerequisiteStatusInfo
    var connectors: [ConnectorInfo]
    var modelLocation: ModelLocationInfo
    var telemetry: InferenceTelemetry
    var tasks: [TaskRecordInfo]
    var logs: [LogEntry]
    var detectedSessions: [DetectedColabSessionInfo]?

    enum CodingKeys: String, CodingKey {
        case version, pid, state, balance, config, gpus, presets, prerequisites, connectors, telemetry, tasks, logs
        case detectedSessions = "detected_sessions"
        case llmOnline = "llm_online"
        case ttsOnline = "tts_online"
        case activeSessions = "active_sessions"
        case sessionName = "session_name"
        case usageRate = "usage_rate"
        case costStatus = "cost_status"
        case gpuActive = "gpu_active"
        case uptimeSeconds = "uptime_seconds"
        case idleSeconds = "idle_seconds"
        case lastError = "last_error"
        case launchdAutostart = "launchd_autostart"
        case gatewayUrl = "gateway_url"
        case ttsUrl = "tts_url"
        case gatewayKeyPreview = "gateway_key_preview"
        case vramFit = "vram_fit"
        case modelLocation = "model_location"
    }
}

struct CatalogItem: Codable, Identifiable, Equatable {
    var id: String
    var displayName: String
    var author: String
    var source: String
    var usage: String
    var formats: [String]
    var license: String
    var downloads: Int
    var likes: Int
    var gated: Bool
    var estimatedBytes: Int64
    var defaultFile: String
    var localState: String
    var description: String
    var compatStatus: String?
    var compatLabelEn: String?
    var compatLabelFr: String?
    var ggufSearchHint: String?

    enum CodingKeys: String, CodingKey {
        case id, author, source, usage, formats, license, downloads, likes, gated, description
        case displayName = "display_name"
        case estimatedBytes = "estimated_bytes"
        case defaultFile = "default_file"
        case localState = "local_state"
        case compatStatus = "compat_status"
        case compatLabelEn = "compat_label_en"
        case compatLabelFr = "compat_label_fr"
        case ggufSearchHint = "gguf_search_hint"
    }

    var effectiveCompatStatus: String {
        compatStatus ?? (source == "Ollama" ? "ollama_ready" : "gguf_ready")
    }

    func compatLabel(_ lang: String) -> String {
        if lang == "fr" {
            return compatLabelFr ?? (source == "Ollama" ? "Prêt Ollama · Mac" : "Prêt GGUF · Colab")
        }
        return compatLabelEn ?? (source == "Ollama" ? "Ollama Ready · Mac" : "GGUF Ready · Colab")
    }

    var formattedPopularity: String {
        func compact(_ n: Int) -> String {
            if n >= 1_000_000 { return String(format: "%.1fM", Double(n) / 1_000_000.0) }
            if n >= 1_000 { return String(format: "%.1fk", Double(n) / 1_000.0) }
            return "\(n)"
        }
        return "↓\(compact(downloads)) ♥\(compact(likes))"
    }
}

struct CatalogResponse: Codable {
    var items: [CatalogItem]
    var nextCursor: String?
    var hasMore: Bool?
    var totalReturned: Int?
    var sort: String?

    enum CodingKeys: String, CodingKey {
        case items, sort
        case nextCursor = "next_cursor"
        case hasMore = "has_more"
        case totalReturned = "total_returned"
    }
}

struct HfFileEntry: Codable, Identifiable, Equatable {
    var id: String { filename }
    var filename: String
    var size: Int64
    var sha256: String?
    var quant: String
    var runnableOnColab: Bool?
    var shardCount: Int?

    enum CodingKeys: String, CodingKey {
        case filename, size, sha256, quant
        case runnableOnColab = "runnable_on_colab"
        case shardCount = "shard_count"
    }
}

struct HfRepoInspectResponse: Codable {
    var id: String
    var author: String
    var revision: String
    var gated: Bool
    var hasGguf: Bool?
    var compatStatus: String?
    var compatLabelEn: String?
    var compatLabelFr: String?
    var ggufSearchHint: String?
    var files: [HfFileEntry]

    enum CodingKeys: String, CodingKey {
        case id, author, revision, gated, files
        case hasGguf = "has_gguf"
        case compatStatus = "compat_status"
        case compatLabelEn = "compat_label_en"
        case compatLabelFr = "compat_label_fr"
        case ggufSearchHint = "gguf_search_hint"
    }

    func compatLabel(_ lang: String) -> String? {
        lang == "fr" ? compatLabelFr : compatLabelEn
    }
}
