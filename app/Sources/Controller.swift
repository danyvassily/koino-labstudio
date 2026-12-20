import AppKit
import Foundation
import Observation
import SwiftUI

struct CatalogSearchQuery: Equatable {
    var query: String
    var source: String
    var ggufOnly: Bool
    var sort: String
}

@MainActor
@Observable
final class StudioController {
    var activeTab: CockpitTab = .gateway
    var showOnboarding: Bool = false
    var onboardingStep: Int = 1

    var status: StudioStatus?
    var daemonReachable: Bool = false
    var taskError: String?
    var toastMessage: String?

    var catalogItems: [CatalogItem] = []
    var catalogLoading: Bool = false
    var catalogLoadingMore: Bool = false
    var catalogNextCursor: String?
    var catalogHasMore: Bool = false
    var currentSearch: CatalogSearchQuery = CatalogSearchQuery(query: "", source: "all", ggufOnly: true, sort: "trending")
    var searchHistory: [CatalogSearchQuery] = []
    var inspectedRepo: HfRepoInspectResponse?
    var inspectingRepo: Bool = false
    var isTestingModel: Bool = false

    private let controlPort: Int
    private var pollTask: Task<Void, Never>?
    private let session: URLSession
    private let searchSession: URLSession
    private var hasAppliedInitialOnboardingCheck: Bool = false
    private var inspectSeq: Int = 0

    init(controlPort: Int? = nil, autoPoll: Bool = true, autoStartDaemon: Bool = true) {
        let envPort = ProcessInfo.processInfo.environment["KOINO_CONTROL_PORT"].flatMap { Int($0) }
        self.controlPort = controlPort ?? envPort ?? 18089
        let cfg = URLSessionConfiguration.ephemeral
        cfg.connectionProxyDictionary = [:]
        cfg.timeoutIntervalForRequest = 6
        self.session = URLSession(configuration: cfg)

        let scfg = URLSessionConfiguration.ephemeral
        scfg.connectionProxyDictionary = [:]
        scfg.timeoutIntervalForRequest = 25
        self.searchSession = URLSession(configuration: scfg)

        if autoPoll {
            pollTask = Task { [weak self] in
                await self?.runPollLoop(autoStart: autoStartDaemon)
            }
        }
    }

    var lang: String {
        status?.config.language ?? "en"
    }

    var preferredColorScheme: ColorScheme? {
        switch status?.config.appearanceMode {
        case "light": return .light
        case "dark": return .dark
        default: return nil
        }
    }

    var isInferenceActive: Bool {
        guard let tel = status?.telemetry else { return false }
        return tel.activeLlmRequests > 0 || tel.activeTtsRequests > 0
    }

    var menuBarSymbol: String {
        if isInferenceActive { return "waveform.circle.fill" }
        switch status?.state {
        case "running": return "bolt.horizontal.circle.fill"
        case "starting": return "arrow.triangle.2.circlepath.circle"
        case "error": return "exclamationmark.triangle.fill"
        default: return "cube.transparent"
        }
    }

    func labRequest(_ path: String, _ body: [String: Any]? = nil) async throws -> [String: Any] {
        let url = URL(string: "http://127.0.0.1:\(controlPort)/lab" + path)!
        var request = signed(url)
        if let body {
            request.httpMethod = "POST"
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.httpBody = try JSONSerialization.data(withJSONObject: body)
        }
        let (data, response) = try await session.data(for: request)
        guard let value = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let http = response as? HTTPURLResponse else { throw URLError(.cannotParseResponse) }
        guard (200...299).contains(http.statusCode) else {
            throw NSError(domain: "KOINO", code: http.statusCode,
                          userInfo: [NSLocalizedDescriptionKey: value["error"] as? String ?? "HTTP \(http.statusCode)"])
        }
        return value
    }

    func signed(_ url: URL) -> URLRequest {
        var request = URLRequest(url: url)
        let root = ProcessInfo.processInfo.environment["KOINO_DATA_DIR"].map { URL(fileURLWithPath: $0) } ?? FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support/KOINO labstudio")
        if let key = try? String(contentsOf: root.appendingPathComponent("admin.key"), encoding: .utf8) {
            request.setValue("Bearer " + key.trimmingCharacters(in: .whitespacesAndNewlines), forHTTPHeaderField: "Authorization")
        }
        return request
    }

    func launchDaemonIfNeeded() {
        let bundled = Bundle.main.bundleURL.appendingPathComponent("Contents/MacOS/koino-labstudio-daemon")
        let installed = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".local/bin/koino-labstudio-daemon")
        let exe = FileManager.default.fileExists(atPath: bundled.path) ? bundled : installed
        guard FileManager.default.isExecutableFile(atPath: exe.path) else { return }
        let p = Process()
        p.executableURL = exe
        p.standardInput = FileHandle.nullDevice
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        try? p.run()
    }

    private func runPollLoop(autoStart: Bool) async {
        await refresh()
        if !daemonReachable && autoStart {
            launchDaemonIfNeeded()
            for _ in 0..<8 {
                try? await Task.sleep(for: .milliseconds(350))
                await refresh()
                if daemonReachable { break }
            }
        }
        while !Task.isCancelled {
            let intervalMs: Int = if isInferenceActive || status?.state == "starting" || (status?.tasks.contains(where: { $0.status == "running" }) == true) {
                900
            } else if status?.state == "running" {
                2000
            } else {
                5000
            }
            try? await Task.sleep(for: .milliseconds(intervalMs))
            await refresh()
        }
    }

    func refresh() async {
        guard let url = URL(string: "http://127.0.0.1:\(controlPort)/status") else { return }
        do {
            let (data, resp) = try await session.data(for: signed(url))
            if let http = resp as? HTTPURLResponse, http.statusCode == 200 {
                let decoded = try JSONDecoder().decode(StudioStatus.self, from: data)
                self.status = decoded
                self.daemonReachable = true
                if decoded.version.hasPrefix("1.") && Bundle.main.bundleIdentifier == "io.koino.labstudio" {
                    self.taskError = lang == "fr" ? "Le service V1 est actif. Fermez-le après vos requêtes pour lancer la V2." : "The V1 service is running. Stop it after requests finish to use V2."
                    return
                }
                if !hasAppliedInitialOnboardingCheck {
                    hasAppliedInitialOnboardingCheck = true
                    if !decoded.config.onboardingCompleted {
                        self.showOnboarding = true
                    }
                }
            }
        } catch {
            self.daemonReachable = false
        }
    }

    @discardableResult
    private func postJSON(_ path: String, payload: [String: Any] = [:]) async -> Bool {
        guard let url = URL(string: "http://127.0.0.1:\(controlPort)\(path)") else { return false }
        var req = signed(url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try? JSONSerialization.data(withJSONObject: payload)
        do {
            let (data, resp) = try await session.data(for: req)
            let code = (resp as? HTTPURLResponse)?.statusCode ?? 500
            if (200...299).contains(code) {
                if let decoded = try? JSONDecoder().decode(StudioStatus.self, from: data) {
                    self.status = decoded
                } else {
                    await refresh()
                }
                return true
            } else {
                if let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                   let err = obj["error"] as? String {
                    self.taskError = err
                }
                return false
            }
        } catch {
            self.taskError = error.localizedDescription
            return false
        }
    }

    func updateConfig(_ fields: [String: Any]) async {
        _ = await postJSON("/config", payload: fields)
    }

    func installColabTools() async {
        _ = await postJSON("/onboarding/install-tools")
    }

    func triggerGoogleAuth() async {
        _ = await postJSON("/onboarding/google-auth")
    }

    func googleLogout() async {
        _ = await postJSON("/onboarding/logout")
    }

    func openColabBilling() async {
        _ = await postJSON("/onboarding/open-billing")
    }

    func openColabNotebook() async {
        guard let url = URL(string: "http://127.0.0.1:\(controlPort)/runtime/open-notebook") else { return }
        var req = signed(url)
        req.httpMethod = "POST"
        req.httpBody = Data("{}".utf8)
        do {
            let (data, resp) = try await session.data(for: req)
            let code = (resp as? HTTPURLResponse)?.statusCode ?? 500
            if (200...299).contains(code) {
                let opened = (try? JSONSerialization.jsonObject(with: data) as? [String: Any])?["url"] as? String ?? "https://colab.research.google.com/"
                toastMessage = lang == "fr"
                    ? "Notebook Colab ouvert (\(opened))."
                    : "Opened Colab notebook (\(opened))."
            } else if let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                      let err = obj["error"] as? String {
                taskError = err
            }
        } catch {
            taskError = error.localizedDescription
        }
    }

    func refreshPrerequisites() async {
        _ = await postJSON("/onboarding/refresh")
    }

    func startRuntime(confirmed: Bool) async {
        _ = await postJSON("/runtime/start", payload: ["confirmed": confirmed])
    }

    func stopRuntime() async {
        _ = await postJSON("/runtime/stop")
    }

    func refreshColabSessions() async {
        _ = await postJSON("/runtime/sessions/refresh")
    }

    func attachColabSession(_ target: String) async {
        if await postJSON("/runtime/attach", payload: ["target": target]) {
            toastMessage = lang == "fr"
                ? "Connexion au notebook Colab existant en cours…"
                : "Attaching to existing Colab notebook…"
        }
    }

    func releaseColabSession(_ target: String) async {
        if await postJSON("/runtime/stop-session", payload: ["target": target]) {
            toastMessage = lang == "fr" ? "Session Colab libérée." : "Colab session released."
        }
    }

    func runTestInference() async {
        isTestingModel = true
        defer { isTestingModel = false }
        guard let url = URL(string: "http://127.0.0.1:\(controlPort)/runtime/test-inference") else { return }
        var req = signed(url)
        req.httpMethod = "POST"
        req.httpBody = Data("{}".utf8)
        req.timeoutInterval = 30
        do {
            let (data, resp) = try await session.data(for: req)
            let code = (resp as? HTTPURLResponse)?.statusCode ?? 500
            if let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                if (200...299).contains(code) {
                    let ms = obj["latency_ms"] as? Int ?? 0
                    let reply = obj["reply"] as? String ?? "OK"
                    toastMessage = lang == "fr"
                        ? "Test réussi (\(ms) ms) : \"\(reply)\""
                        : "Inference OK (\(ms) ms): \"\(reply)\""
                    await refresh()
                } else if let err = obj["error"] as? String {
                    taskError = err
                }
            }
        } catch {
            taskError = error.localizedDescription
        }
    }

    func setLaunchdAutostart(_ enabled: Bool) async {
        _ = await postJSON("/system/launchd", payload: ["enabled": enabled])
    }

    func fetchAdvisor(
        gpu: String,
        useCase: String,
        preferUncensored: Bool,
        enableTts: Bool,
        budgetTier: String
    ) async throws -> [String: Any] {
        try await labRequest("/advisor", [
            "gpu": gpu,
            "use_case": useCase,
            "prefer_uncensored": preferUncensored,
            "enable_tts": enableTts,
            "budget_tier": budgetTier,
        ])
    }

    func fetchComparisonMatrix(useCase: String) async throws -> [String: Any] {
        let q = useCase.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? "assistant"
        return try await labRequest("/compare?use_case=\(q)")
    }

    func runModelComparison(
        prompt: String,
        useCase: String,
        targets: [[String: Any]],
        maxTokens: Int = 256
    ) async throws -> [String: Any] {
        guard let url = URL(string: "http://127.0.0.1:\(controlPort)/lab/compare") else {
            throw URLError(.badURL)
        }
        var req = signed(url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.timeoutInterval = 120
        req.httpBody = try JSONSerialization.data(withJSONObject: [
            "prompt": prompt,
            "use_case": useCase,
            "max_tokens": maxTokens,
            "targets": targets,
        ])
        let (data, resp) = try await searchSession.data(for: req)
        guard let value = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let http = resp as? HTTPURLResponse else { throw URLError(.cannotParseResponse) }
        guard (200...299).contains(http.statusCode) else {
            throw NSError(domain: "KOINO", code: http.statusCode,
                          userInfo: [NSLocalizedDescriptionKey: value["error"] as? String ?? "HTTP \(http.statusCode)"])
        }
        return value
    }

    func fetchFailoverStatus() async throws -> [String: Any] {
        try await labRequest("/failover")
    }

    func saveFallbackSecret(target: String, value: String) async throws -> [String: Any] {
        guard let url = URL(string: "http://127.0.0.1:\(controlPort)/secrets/fallback-key") else {
            throw URLError(.badURL)
        }
        var req = signed(url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try JSONSerialization.data(withJSONObject: ["target": target, "value": value])
        let (data, resp) = try await session.data(for: req)
        guard let obj = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let http = resp as? HTTPURLResponse else { throw URLError(.cannotParseResponse) }
        guard (200...299).contains(http.statusCode) else {
            throw NSError(domain: "KOINO", code: http.statusCode,
                          userInfo: [NSLocalizedDescriptionKey: obj["error"] as? String ?? "HTTP \(http.statusCode)"])
        }
        return obj
    }

    private func keysRequest(_ path: String, method: String = "GET", body: [String: Any]? = nil) async throws -> [String: Any] {
        guard let url = URL(string: "http://127.0.0.1:\(controlPort)\(path)") else {
            throw URLError(.badURL)
        }
        var req = signed(url)
        req.httpMethod = method
        if let body {
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
            req.httpBody = try JSONSerialization.data(withJSONObject: body)
        }
        let (data, resp) = try await session.data(for: req)
        guard let obj = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let http = resp as? HTTPURLResponse else { throw URLError(.cannotParseResponse) }
        guard (200...299).contains(http.statusCode) else {
            throw NSError(domain: "KOINO", code: http.statusCode,
                          userInfo: [NSLocalizedDescriptionKey: obj["error"] as? String ?? "HTTP \(http.statusCode)"])
        }
        return obj
    }

    func fetchApiKeys() async throws -> [[String: Any]] {
        let res = try await keysRequest("/keys")
        return res["keys"] as? [[String: Any]] ?? []
    }

    func createApiKey(
        name: String,
        allowLlm: Bool,
        allowTts: Bool,
        allowWake: Bool,
        allowExternalFailover: Bool,
        rateLimitRpm: Int
    ) async throws -> [String: Any] {
        try await keysRequest("/keys", method: "POST", body: [
            "name": name,
            "allow_llm": allowLlm,
            "allow_tts": allowTts,
            "allow_wake": allowWake,
            "allow_external_failover": allowExternalFailover,
            "rate_limit_rpm": rateLimitRpm,
        ])
    }

    func updateApiKey(id: String, fields: [String: Any]) async throws -> [[String: Any]] {
        var payload = fields
        payload["id"] = id
        let res = try await keysRequest("/keys/update", method: "POST", body: payload)
        return res["keys"] as? [[String: Any]] ?? []
    }

    func revokeApiKey(id: String) async throws -> [[String: Any]] {
        let res = try await keysRequest("/keys/revoke", method: "POST", body: ["id": id])
        return res["keys"] as? [[String: Any]] ?? []
    }

    func searchCatalog(
        query: String,
        source: String = "all",
        ggufOnly: Bool = true,
        sort: String = "trending",
        limit: Int = 40,
        append: Bool = false
    ) async {
        if append {
            guard !catalogLoadingMore, catalogHasMore, let cursor = catalogNextCursor, !cursor.isEmpty else { return }
            catalogLoadingMore = true
        } else {
            catalogLoading = true
            catalogNextCursor = nil
            catalogHasMore = false
        }
        defer {
            if append {
                catalogLoadingMore = false
            } else {
                catalogLoading = false
            }
        }
        let qEsc = query.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? ""
        let sEsc = source.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? "all"
        let sortEsc = sort.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? "trending"
        let gFlag = ggufOnly ? "1" : "0"
        var urlStr = "http://127.0.0.1:\(controlPort)/models/catalog?q=\(qEsc)&source=\(sEsc)&gguf=\(gFlag)&sort=\(sortEsc)&limit=\(limit)"
        if append, let cursor = catalogNextCursor,
           let cEsc = cursor.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) {
            urlStr += "&cursor=\(cEsc)"
        }
        guard let url = URL(string: urlStr) else { return }
        do {
            let (data, _) = try await searchSession.data(for: signed(url))
            let decoded = try JSONDecoder().decode(CatalogResponse.self, from: data)
            if append {
                let existing = Set(catalogItems.map { "\($0.source)::\($0.id.lowercased())" })
                let fresh = decoded.items.filter { !existing.contains("\($0.source)::\($0.id.lowercased())") }
                catalogItems.append(contentsOf: fresh)
            } else {
                catalogItems = decoded.items
            }
            catalogNextCursor = decoded.nextCursor
            catalogHasMore = (decoded.hasMore ?? false) && !(decoded.nextCursor ?? "").isEmpty
        } catch {
            self.taskError = error.localizedDescription
        }
    }

    func navigateSearch(
        query: String,
        source: String,
        ggufOnly: Bool,
        sort: String,
        recordHistory: Bool = true
    ) async {
        let next = CatalogSearchQuery(query: query, source: source, ggufOnly: ggufOnly, sort: sort)
        if recordHistory && next != currentSearch {
            searchHistory.append(currentSearch)
            if searchHistory.count > 15 {
                searchHistory.removeFirst(searchHistory.count - 15)
            }
        }
        currentSearch = next
        closeInspectedRepo()
        await searchCatalog(query: next.query, source: next.source, ggufOnly: next.ggufOnly, sort: next.sort, append: false)
    }

    func goBackSearch() async {
        guard let prev = searchHistory.popLast() else { return }
        currentSearch = prev
        closeInspectedRepo()
        await searchCatalog(query: prev.query, source: prev.source, ggufOnly: prev.ggufOnly, sort: prev.sort, append: false)
    }

    func clearSearch() async {
        await navigateSearch(query: "", source: "all", ggufOnly: true, sort: "trending", recordHistory: true)
    }

    func closeInspectedRepo() {
        inspectSeq += 1
        inspectingRepo = false
        inspectedRepo = nil
    }

    func selectColabModel(repo: String, file: String, alias: String, vramGb: Double) async {
        await updateConfig([
            "model_source": "huggingface",
            "model_repo": repo,
            "model_file": file,
            "model_alias": alias,
            "model_vram_gb": vramGb,
        ])
        toastMessage = lang == "fr"
            ? "Modèle actif : \(alias) (\(file))"
            : "Active model set: \(alias) (\(file))"
    }

    func selectMacOllamaModel(repo: String, tag: String) async {
        await updateConfig([
            "execution_mode": "mac_local",
            "model_source": "ollama",
            "model_repo": repo,
            "model_file": tag,
            "model_alias": tag,
        ])
        toastMessage = lang == "fr"
            ? "Modèle Ollama actif : \(tag)"
            : "Active Ollama model set: \(tag)"
    }

    func inspectHfRepo(_ repo: String) async {
        inspectSeq += 1
        let mySeq = inspectSeq
        inspectingRepo = true
        inspectedRepo = nil
        defer {
            if mySeq == inspectSeq {
                inspectingRepo = false
            }
        }
        let rEsc = repo.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? ""
        guard let url = URL(string: "http://127.0.0.1:\(controlPort)/models/hf/inspect?repo=\(rEsc)") else { return }
        do {
            let (data, resp) = try await searchSession.data(for: signed(url))
            guard mySeq == inspectSeq else { return }
            if let http = resp as? HTTPURLResponse, http.statusCode == 200 {
                self.inspectedRepo = try JSONDecoder().decode(HfRepoInspectResponse.self, from: data)
            } else if let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                      let err = obj["error"] as? String {
                self.taskError = err
            }
        } catch {
            if mySeq == inspectSeq {
                self.taskError = error.localizedDescription
            }
        }
    }

    func pullOllamaModel(_ model: String) async {
        _ = await postJSON("/models/ollama/pull", payload: ["model": model])
    }

    func downloadHfToMac(repo: String, filename: String, sha256: String?) async {
        var body: [String: Any] = ["repo": repo, "filename": filename]
        if let sha = sha256 { body["sha256"] = sha }
        _ = await postJSON("/models/hf/download", payload: body)
    }

    func applyConnector(_ id: String) async {
        let ok = await postJSON("/connectors/apply", payload: ["id": id])
        if ok {
            toastMessage = lang == "fr" ? "Connecteur \(id) configuré." : "Connector \(id) configured."
        }
    }

    func copyLocalGatewayKey() async {
        guard let url = URL(string: "http://127.0.0.1:\(controlPort)/connectors/reveal-key") else { return }
        var req = signed(url)
        req.httpMethod = "POST"
        req.httpBody = Data("{}".utf8)
        if let (data, _) = try? await session.data(for: req),
           let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
           let key = obj["api_key"] as? String {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(key, forType: .string)
            toastMessage = lang == "fr" ? "Clé API locale copiée dans le presse-papiers." : "Local API key copied to clipboard."
        }
    }

    func copyText(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        toastMessage = lang == "fr" ? "Copié dans le presse-papiers." : "Copied to clipboard."
    }

    func saveHfToken(_ token: String) async {
        let trimmed = token.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            taskError = lang == "fr" ? "Jeton vide ou invalide." : "Empty or invalid token."
            return
        }
        if await postJSON("/secrets/hf-token", payload: ["value": trimmed]) {
            toastMessage = lang == "fr" ? "Jeton Hugging Face enregistré dans le coffre privé (0600)." : "Hugging Face token saved in private 0600 vault."
        }
    }

    func deleteHfToken() async {
        _ = await postJSON("/secrets/hf-token", payload: ["value": ""])
    }

    func buildAiConnectPrompt(target: String) -> String {
        let gw = status?.gatewayUrl ?? "http://127.0.0.1:18080/v1"
        let tts = status?.ttsUrl ?? "http://127.0.0.1:18081/v1"
        let model = status?.config.modelAlias ?? "koino-llm"
        switch target {
        case "hermes":
            return lang == "fr"
                ? "Connecte mon Hermes Agent à mon instance locale KOINO labstudio : si la CLI `koino` est installée, exécute `koino status` et `koino connect hermes` (sinon configure le provider 'koino-colab' dans ~/.hermes/config.yaml avec base_url=\(gw), tts_url=\(tts) et model=\(model)), puis vérifie que Hermès répond via KOINO."
                : "Connect my Hermes Agent to my local KOINO labstudio gateway: if the `koino` CLI is available, run `koino status` and `koino connect hermes` (otherwise configure provider 'koino-colab' in ~/.hermes/config.yaml with base_url=\(gw), tts_url=\(tts), and model=\(model)), then verify with a quick test chat."
        case "claude":
            return lang == "fr"
                ? "Connecte mon agent (Claude Code / Antigravity) à KOINO labstudio et Google Colab : enregistre le serveur MCP intégré `koino-labstudio` (`koino --mcp`) et `colab-mcp` (`claude mcp add --scope user koino-labstudio -- ~/.local/bin/koino --mcp` ou `koino connect koino_mcp`), vérifie `koino status` / `colab usage` et teste l’API OpenAI locale \(gw) (modèle \(model))."
                : "Connect my agent (Claude Code / Antigravity) to KOINO labstudio and Google Colab: register both the built-in `koino-labstudio` MCP server (`koino --mcp`, e.g. `koino connect koino_mcp`) and `colab-mcp`, inspect `koino status`, and verify the local OpenAI endpoint \(gw) with model \(model)."
        default:
            return lang == "fr"
                ? "Utilise la CLI `koino` (`koino status`, `koino search`, `koino configure`, `koino vram`) ou le serveur MCP `koino --mcp` pour paramétrer KOINO labstudio selon mon GPU, puis configure mon outil IA (Codex, Cursor, Continue ou Open WebUI) sur base_url=\(gw), modèle=\(model). Si une clé API est demandée, lis-la dans \"~/Library/Application Support/KOINO labstudio/gateway.key\"."
                : "Use the built-in `koino` CLI (`koino status`, `koino search`, `koino configure`, `koino vram`) or `koino --mcp` MCP server to configure KOINO labstudio for my GPU, and configure my AI client (Codex, Cursor, Continue, or Open WebUI) to use base_url=\(gw), model=\(model). Read the local gateway API key from \"~/Library/Application Support/KOINO labstudio/gateway.key\" if required."
        }
    }
}
