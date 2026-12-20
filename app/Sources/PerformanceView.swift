import AppKit
import Charts
import SwiftUI
import UniformTypeIdentifiers

typealias LabFields = [String: Any]

extension Dictionary where Key == String, Value == Any {
    func group(_ key: String) -> LabFields { self[key] as? LabFields ?? [:] }
    func rows(_ key: String) -> [LabFields] { self[key] as? [LabFields] ?? [] }
    func field(_ key: String) -> String { self[key] as? String ?? "—" }
    func number(_ key: String) -> Double? { (self[key] as? NSNumber)?.doubleValue }
    func formatted(_ key: String, _ unit: String = "", digits: Int = 0) -> String {
        guard let n = number(key) else { return "—" }
        return n.formatted(.number.precision(.fractionLength(0...digits))) + unit
    }
}

enum LabExport {
    static func csv(_ rows: [LabFields]) -> String {
        let keys = Set(rows.flatMap(\.keys)).sorted()
        func quote(_ value: Any?) -> String {
            guard let value, !(value is NSNull) else { return "" }
            var text = String(describing: value)
            if JSONSerialization.isValidJSONObject(value),
               let data = try? JSONSerialization.data(withJSONObject: value, options: .sortedKeys) {
                text = String(decoding: data, as: UTF8.self)
            }
            if value is String, let first = text.trimmingCharacters(in: .whitespacesAndNewlines).first,
               "=+-@".contains(first) { text.insert("'", at: text.startIndex) }
            return "\"" + text.replacingOccurrences(of: "\"", with: "\"\"") + "\""
        }
        let lines = rows.map { row in keys.map { quote(row[$0]) }.joined(separator: ",") }
        return ([keys.map { quote($0) }.joined(separator: ",")] + lines).joined(separator: "\r\n")
    }
}

struct PerformanceView: View {
    let controller: StudioController
    @Environment(\.colorScheme) private var scheme
    @State private var section = 0
    @State private var lab: LabFields = [:]
    @State private var bench: LabFields = [:]
    @State private var draft: LabFields = [:]
    @State private var error: String?
    @State private var applying = false
    @State private var confirm = false
    @State private var units = 0.1
    @State private var duration = 180
    @State private var repeats = 3
    @State private var target = 0
    @State private var concurrency = 1
    @State private var sweep = false
    private var hw: LabFields { lab.group("hardware") }
    private var plan: LabFields { hw.group("plan") }
    private var cost: LabFields { lab.group("cost") }
    private var rows: [LabFields] { bench.rows("rows") }
    private var local: Bool { controller.status?.config.executionMode == "mac_local" }
    private func tr(_ fr: String, _ en: String) -> String { controller.lang == "fr" ? fr : en }
    private var contexts: [Int] {
        let limit = Int(plan.number("context_per_slot") ?? Double(controller.status?.config.contextLength ?? 0))
        return [0,2048,4096,8192,16384,32768,65536,131072].filter { $0 <= limit }
    }
    private var clients: [Int] {
        let cap = min(plan.number("slots") ?? 1, lab.group("policy").number("per_client") ?? 1)
        return [1, 2, 4, 8].filter { $0 <= Int(cap) }
    }

    var body: some View {
        VStack(spacing: 16) {
            HStack {
                Text("KOINO Lab").font(.title2.bold())
                Spacer()
                Text(lab.field("phase").uppercased()).font(.caption.monospaced().bold())
                    .foregroundStyle(StudioPalette.accent(scheme))
                if applying || bench["running"] as? Bool == true { ProgressView().controlSize(.small) }
            }
            Picker("", selection: $section) {
                Text("Performance").tag(0)
                Text("Benchmark").tag(1)
                Text(tr("Comparateur", "Compare")).tag(5)
                Text(tr("Routeur", "Router")).tag(6)
                Text("Cache").tag(2)
                Text(tr("Budget", "Costs")).tag(3)
                Text(tr("Avancé", "Advanced")).tag(4)
            }.labelsHidden().pickerStyle(.segmented)
            if let error {
                HStack {
                    Text(error).foregroundStyle(StudioPalette.failureInk(scheme))
                    Spacer()
                    Button("OK") { self.error = nil }
                }
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    switch section {
                    case 1: benchmarks
                    case 2: cache
                    case 3: costs
                    case 4: settings
                    case 5: ModelComparatorView(controller: controller)
                    case 6: SmartRouterView(controller: controller, draft: $draft, labSecrets: lab.group("secrets"))
                    default: monitor
                    }
                    if section >= 2 && section != 5 {
                        HStack {
                            Button(tr("Enregistrer", "Save")) {
                                let original = lab.group("policy")
                                let delta = draft.filter { key, value in
                                    key != "spec_verdict" && (original[key] as? NSObject)?.isEqual(value) != true
                                }
                                submit("/policy", delta)
                            }.buttonStyle(StudioPrimaryButtonStyle()).disabled(draft.isEmpty || applying)
                            Button(tr("Annuler les modifications", "Discard edits")) { draft = lab.group("policy") }
                            Text(tr("Les réglages du modèle s’appliquent au prochain chargement.",
                                    "Model settings apply on the next load.")).foregroundStyle(.secondary)
                        }
                    }
                }.frame(maxWidth: .infinity, alignment: .leading).padding(2)
            }
        }
        .task(id: section) {
            while !Task.isCancelled {
                await refresh()
                do { try await Task.sleep(for: .seconds(section == 0 || section == 1 ? 3 : 10)) }
                catch { return }
            }
        }
    }

    private func refresh() async {
        do {
            lab = try await controller.labRequest("")
            if draft.isEmpty { draft = lab.group("policy") }
            if section == 1 { bench = try await controller.labRequest("/benchmark") }
        } catch { if !Task.isCancelled { self.error = error.localizedDescription } }
    }

    private func submit(_ path: String, _ data: LabFields) {
        applying = true
        Task {
            defer { applying = false }
            do {
                let response = try await controller.labRequest(path, data)
                if path == "/policy" {
                    draft = response
                    controller.toastMessage = tr("Réglages enregistrés", "Settings saved")
                }
                self.error = nil
                await refresh()
            } catch { self.error = error.localizedDescription }
        }
    }

    private func tile(_ title: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title).font(.caption.weight(.medium)).foregroundStyle(.secondary)
            Text(value).font(.system(size: 17, weight: .semibold)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.7)
        }.frame(maxWidth: .infinity, alignment: .leading).padding(14).studioPlate()
    }

    private func plot(_ items: [LabFields], key: String, title: String) -> some View {
        VStack(alignment: .leading) {
            Text(title).font(.headline)
            if items.contains(where: { $0.number(key) != nil }) {
                Chart {
                    ForEach(Array(items.enumerated()), id: \.offset) { index, item in
                        if let value = item.number(key) {
                            LineMark(x: .value("N", index + 1), y: .value(title, value))
                                .symbol(.circle).foregroundStyle(StudioPalette.accent(scheme))
                        }
                    }
                }.frame(height: 124).padding(.top, 6)
            } else {
                Text(tr("En attente de mesures", "Waiting for measurements")).foregroundStyle(.secondary).frame(height: 124)
            }
        }.frame(maxWidth: .infinity, alignment: .leading).padding(16).studioPlate()
    }

    private var monitor: some View {
        let gpu = hw.group("live").isEmpty ? hw.group("after") : hw.group("live")
        let ctx = lab.group("context")
        let recent = lab.rows("recent").filter { $0.field("channel") == "text" }
        let last = recent.first ?? [:]
        return VStack(alignment: .leading, spacing: 12) {
            HStack {
                tile("GPU", gpu.field("gpu"))
                tile(tr("VRAM libre", "Free VRAM"), gpu.formatted("free_mib"," MiB"))
                tile(tr("RAM libre", "Free RAM"), gpu.formatted("free_ram_mib"," MiB"))
                tile("GPU · °C", gpu.formatted("utilization"," %") + " · " + gpu.formatted("temperature","°"))
            }
            Text(hw.group("live").isEmpty ? tr("Matériel au chargement du modèle", "Hardware at model load") :
                    tr("Dernier relevé matériel", "Latest hardware sample")).font(.caption).foregroundStyle(.secondary)
            HStack {
                tile(tr("Génération", "Generation"), last.formatted("native_tps"," tok/s",digits: 1))
                tile("TTFT", last.formatted("ttft_ms"," ms"))
                tile(tr("Réponse visible", "First visible token"), last.formatted("visible_ms"," ms"))
                tile(tr("Actives · en attente", "Active · queued"), lab.formatted("active") + " · " + lab.formatted("waiting"))
            }
            HStack {
                tile(tr("Contexte", "Context"), ctx.formatted("used") + " / " + ctx.formatted("limit"))
                tile(tr("Réutilisation", "Cache reuse"), ctx.number("reuse")?.formatted(.percent.precision(.fractionLength(1))) ?? "—")
                tile(tr("Agents actifs", "Active clients"), "\(lab.group("clients").count)")
                tile(tr("Coût Colab", "Colab cost"), cost.formatted("rate"," u/h",digits: 2))
            }
            if ctx["saturated"] as? Bool == true { Text(tr("Contexte utilisé à plus de 90 %", "Context at 90% or more")).foregroundStyle(.orange) }
            HStack {
                plot(Array(recent.prefix(30).reversed()), key: "ttft_ms", title: "TTFT · ms")
                plot(Array(recent.prefix(30).reversed()), key: "native_tps", title: "Tokens/s")
            }
            ForEach(Array(recent.prefix(6).enumerated()), id: \.offset) { _, row in
                HStack {
                    Text(row.field("client")).fontWeight(.medium)
                    Spacer()
                    Text(tr("Attente", "Wait") + " " + row.formatted("wait_ms"," ms"))
                    Text("TCP " + row.formatted("upstream_connect_ms"," ms"))
                    Text("Prompt " + row.formatted("prompt_ms"," ms"))
                    Text("Total " + row.formatted("total_ms"," ms"))
                }.monospacedDigit()
            }
        }
    }

private func export(_ csv: Bool) {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "KOINO-benchmark." + (csv ? "csv" : "json")
        panel.allowedContentTypes = [csv ? .commaSeparatedText : .json]
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do {
            let data = csv ? Data(LabExport.csv(rows).utf8) :
                try JSONSerialization.data(withJSONObject: rows, options: [.prettyPrinted, .sortedKeys])
            try data.write(to: url, options: .atomic)
        } catch { self.error = error.localizedDescription }
    }

    private var benchmarks: some View {
        let active = bench["running"] as? Bool == true
        let latest = rows.filter { $0.field("series") == rows.last?.field("series") }
        return VStack(alignment: .leading, spacing: 16) {
            HStack {
                tile(tr("Tests réussis", "Passed"), bench.formatted("passed") + " / " + bench.formatted("n"))
                tile("P50", bench.formatted("p50_ms"," ms"))
                tile("P95", bench.formatted("p95_ms"," ms"))
                tile(tr("Chargement", "Model load"), hw.formatted("load_s", " s", digits: 1))
            }
            HStack {
                tile(tr("Unités estimées par succès", "Estimated units per success"), bench.formatted("estimated_cu_per_success", digits: 6))
                tile(tr("Unités estimées par million de tokens générés", "Est. units per million output tokens"),
                     bench.formatted("estimated_cu_per_million", digits: 3))
                tile(tr("Pic VRAM observé", "Sampled VRAM peak"), hw.group("live").formatted("peak_used_mib", " MiB"))
            }
            GroupBox {
                VStack(alignment: .leading, spacing: 14) {
                    Text(tr("Modèle chargé uniquement. Aucun changement de GPU.",
                            "Loaded model only. The GPU stays unchanged.")).font(.headline)
                    HStack {
                        Picker(tr("Cible", "Target"), selection: $target) {
                            ForEach(contexts, id: \.self) { n in
                                Text(n == 0 ? tr("Texte, JSON et outil", "Text, JSON and tool") : "\(n)").tag(n)
                            }
                        }
                        Picker("Clients", selection: $concurrency) {
                            ForEach(clients, id: \.self) { Text("\($0)").tag($0) }
                        }.frame(width: 124)
                        Stepper(tr("Répétitions ", "Repeats ") + "\(repeats)",value: $repeats,in: 1...20)
                    }
                    Toggle(tr("Tester tous les paliers jusqu’aux valeurs choisies",
                              "Sweep all steps up to the selected values"), isOn: $sweep)
                    HStack {
                        if !local {
                            Stepper(tr("Plafond ", "Limit ") + units.formatted() + " u", value: $units, in: 0.05...5, step: 0.05)
                        }
                        Stepper("\(duration) s", value: $duration, in: 30...1800, step: 30)
                        Spacer()
                        if active {
                            Button(tr("Interrompre", "Cancel run")) { submit("/cancel", [:]) }
                        } else {
                            Button(tr("Lancer les tests…", "Run benchmarks…")) { confirm = true }
                                .buttonStyle(StudioPrimaryButtonStyle())
                                .disabled(controller.status?.state != "running" || applying || !clients.contains(concurrency) || !contexts.contains(target))
                        }
                    }
                    if !local {
                        Text(tr("Le plafond du test limite sa durée au tarif connu. La session GPU reste active après le test.",
                                "The test limit bounds duration at the known rate. The GPU session stays active afterwards."))
                        .font(.caption).foregroundStyle(.secondary)
                    }
                }.padding(10)
            }
            HStack {
                plot(latest, key: "tps", title: tr("Génération · tokens/s", "Generation · tokens/s"))
                plot(latest, key: "total_ms", title: tr("Temps total · ms", "Total time · ms"))
            }
            HStack {
                Text(tr("Historique local", "Local history")).font(.headline)
                Spacer()
                Button("JSON") { export(false) }.disabled(rows.isEmpty)
                Button("CSV") { export(true) }.disabled(rows.isEmpty)
            }
            ForEach(Array(rows.suffix(50).reversed().enumerated()),id: \.offset) { _, row in
                HStack {
                    Image(systemName: row["ok"] as? Bool == true ? "checkmark.circle" : "exclamationmark.triangle")
                    Text(row.field("model")).lineLimit(1)
                    Text(row.field("task"))
                    Text(row.formatted("concurrency","×"))
                    Text(row.formatted("prompt"," tok"))
                    Spacer()
                    if let reason = row["error"] as? String { Text(reason).foregroundStyle(.orange) }
                    Text(row.formatted("tps"," tok/s",digits: 1))
                    Text(row.formatted("total_ms"," ms"))
                }.monospacedDigit()
            }
        }
        .confirmationDialog(local ? tr("Lancer en local ?", "Run locally?") :
            tr("Autoriser jusqu’à ", "Allow up to ") + units.formatted() + " u · \(duration) s ?",
            isPresented: $confirm, titleVisibility: .visible) {
                Button(tr("Confirmer", "Confirm")) {
                    submit("/benchmark", ["confirmed": true, "units": units, "seconds": duration, "repeats": repeats,
                        "contexts": sweep ? contexts.filter { $0 <= target } : [target],
                        "clients": sweep ? clients.filter { $0 <= concurrency } : [concurrency]])
                }
            }
    }

    private func setting<T>(_ key: String, _ fallback: T) -> Binding<T> {
        Binding(get: { draft[key] as? T ?? fallback }, set: { draft[key] = $0 })
    }

    private func limit(_ title: String, _ key: String) -> some View {
        HStack {
            Text(title)
            TextField("", value: setting(key, 0.0), format: .number)
                .frame(width: 80).accessibilityLabel(title)
        }
    }

    private var costs: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                tile(tr("Dernier solde", "Last balance"), cost.formatted("balance"," u",digits: 2))
                tile("Session", cost.formatted("session"," u",digits: 2))
                tile(tr("Tarif relevé", "Sampled rate"), cost.formatted("rate"," u/h",digits: 2))
                tile(tr("Autonomie estimée", "Estimated time left"), cost.formatted("remaining_h"," h",digits: 1))
            }
            if let fraction = cost.number("fraction") {
                ProgressView(value: min(1,max(0,fraction))) {
                    Text(tr("Plafond le plus proche", "Highest budget usage") + " · " + fraction.formatted(.percent))
                }
            }
            Text(tr("Plafonds en unités Colab · 0 désactive la limite", "Colab unit limits · 0 disables the limit")).font(.headline)
            HStack {
                limit("Session", "session_cu")
                limit(tr("Jour", "Day"), "daily_cu")
                limit(tr("Mois", "Month"), "monthly_cu")
                Stepper("\(Int(draft.number("max_minutes") ?? 120)) min",value: setting("max_minutes",120),in: 1...1440)
            }
            Toggle(tr("Libérer le GPU au plafond dès la fin des requêtes", "Release GPU at the limit once requests finish"),
                   isOn: setting("stop_at_limit",true))
            Toggle(tr("Autoriser le réveil si activé dans Système et si la session a un plafond",
                      "Allow wake if enabled in System and the session has a limit"),isOn: setting("allow_wake",false))
            ForEach(["days","months","models"],id: \.self) { key in
                let history = cost.group(key)
                if !history.isEmpty {
                    Text(key == "days" ? tr("Jours", "Days") : key == "months" ? tr("Mois","Months") : tr("Modèles","Models")).font(.headline)
                    ForEach(history.keys.sorted().suffix(12).reversed(), id: \.self) { item in
                        HStack { Text(item); Spacer(); Text(history.formatted(item," u",digits: 3)) }
                    }
                }
            }
        }
    }

private var cache: some View {
        let data = hw.group("cache")
        let progress = hw.group("progress")
        return VStack(alignment: .leading, spacing: 14) {
            if let pct = progress.number("percent") {
                ProgressView(value: max(0,min(100,pct)),total: 100)
                HStack {
                    tile(tr("Téléchargement","Download"), progress.formatted("percent"," %",digits: 1))
                    tile(tr("Débit","Throughput"),progress.formatted("MB_s"," MB/s",digits: 1))
                    tile(tr("Temps estimé","Estimated time"),progress.formatted("eta_s"," s"))
                }
            }
            HStack {
                tile("Google Drive", data["drive"] == nil ? "—" : data["drive"] as? Bool == true ? tr("Monté", "Mounted") : tr("Indisponible", "Unavailable"))
                tile(tr("SSD libre", "Free SSD"),hw.group("after").formatted("free_disk_mib"," MiB"))
                tile(tr("Démarrage à froid","Cold start"),hw.formatted("cold_s"," s",digits: 1))
            }
            Stepper(tr("Cache SSD", "SSD cache") + " · \(Int(draft.number("cache_gb") ?? 64)) GB",
                    value: setting("cache_gb",64),in: 1...8192)
            Text(tr("Transferts", "Transfers")).font(.headline)
            ForEach(Array(data.rows("transfers").enumerated()),id: \.offset) { _, item in
                HStack {
                    Text(item.field("name")).lineLimit(1)
                    Spacer()
                    Text(item.field("source"))
                    Text(item.formatted("seconds"," s",digits: 1))
                    if item["verified"] as? Bool == true { Label("SHA-256",systemImage: "checkmark.shield") }
                }
            }
            Text(tr("Inventaire de la VM", "VM inventory")).font(.headline)
            ForEach(Array(data.rows("files").enumerated()),id: \.offset) { _, item in
                HStack {
                    Text(item.field("name")).lineLimit(1).truncationMode(.middle)
                    Spacer()
                    Text(item.formatted("bytes"," B"))
                }
            }
        }
    }

    private func options(_ title: String, _ key: String, _ values: [String]) -> some View {
        Picker(title, selection: setting(key,values[0])) {
            ForEach(values,id: \.self) { Text($0).tag($0) }
        }
    }

    private var settings: some View {
        let thinking = plan["supported_thinking"] as? [String] ?? ["AUTO"]
        return VStack(alignment: .leading, spacing: 14) {
            options(tr("Profil","Profile"), "profile", ["AUTO","FAST","QUALITY","ECO","EXPERT"]).pickerStyle(.segmented)
            HStack {
                Picker(tr("Parallélisme","Parallelism"),selection: setting("slots",1)) {
                    Text("Auto").tag(0)
                    Text(tr("Utilisateur unique","Single user")).tag(1)
                    Text("Dual Agent").tag(2)
                    Text("Multi Agent · 4").tag(4)
                    Text("Multi Agent · 8").tag(8)
                }
                if thinking.count > 1 { options(tr("Raisonnement", "Thinking"),"thinking",thinking) }
            }
            if draft.field("profile") == "EXPERT" {
                HStack {
                    options("KV","kv",["auto","f16","q8_0","q4_0"])
                    options("Flash Attention","flash",["auto","on","off"])
                    options("Engram","engram",["auto","on","off"])
                }
            }
            Stepper(tr("File d’attente", "Queue") + " · \(Int(draft.number("queue") ?? 8))",value: setting("queue",8),in: 1...64)
            Stepper(tr("Limite par client", "Client limit") + " · \(Int(draft.number("per_client") ?? 2))",value: setting("per_client",2),in: 1...8)
            Stepper(tr("Attente maximale","Maximum wait") + " · \(Int(draft.number("wait_s") ?? 600)) s", value: setting("wait_s",600), in: 5...3600,step: 5)
            Toggle(tr("Compression SSH (-C) pour les longs prompts Hermès", "SSH compression (-C) for long Hermes prompts"),isOn: setting("ssh_compression",true))
            Toggle(tr("Décodage spéculatif expérimental","Experimental speculative decoding"),isOn: setting("speculative",false))
            Toggle(tr("Autoriser le routage sur demande","Allow routing by explicit request"),isOn: setting("router",false))
            Toggle(tr("Autoriser les aperçus de compression du contexte","Allow context compression previews"),isOn: setting("compression",false))
            HStack {
                tile(tr("Profil actif","Active profile"),plan.field("profile"))
                tile("KV",plan.field("kv"))
                tile(tr("Contexte par agent","Context per slot"),plan.formatted("context_per_slot"))
                tile("Slots",plan.formatted("slots"))
            }
        }
    }
}
