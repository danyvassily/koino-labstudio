import SwiftUI

struct ApiKeysView: View {
    @Environment(\.colorScheme) private var scheme
    let controller: StudioController

    @State private var keys: [[String: Any]] = []
    @State private var newName: String = ""
    @State private var allowLlm: Bool = true
    @State private var allowTts: Bool = false
    @State private var allowWake: Bool = false
    @State private var allowExternal: Bool = false
    @State private var rpmLimit: Int = 60
    @State private var revealedKey: String?
    @State private var revealedName: String = ""
    @State private var error: String?
    @State private var busy: Bool = false

    private var lang: String { controller.lang }
    private func tr(_ fr: String, _ en: String) -> String { lang == "fr" ? fr : en }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                VStack(alignment: .leading, spacing: 3) {
                    Label(L10n.t("keys.title", lang), systemImage: "key.fill")
                        .font(.system(size: 15, weight: .bold))
                    Text(L10n.t("keys.subtitle", lang))
                        .font(.system(size: 11.5))
                        .foregroundStyle(StudioPalette.inkSecondary(scheme))
                }
                Spacer()
                Button {
                    Task { await reload() }
                } label: {
                    Image(systemName: "arrow.clockwise")
                }
                .buttonStyle(StudioPrimaryButtonStyle())
            }

            HStack(spacing: 10) {
                TextField(tr("Nom du logiciel (ex. Freefall, Cursor, n8n)", "App name (e.g. Freefall, Cursor, n8n)"), text: $newName)
                    .textFieldStyle(.roundedBorder)
                Toggle("LLM", isOn: $allowLlm).toggleStyle(.checkbox)
                Toggle("TTS", isOn: $allowTts).toggleStyle(.checkbox)
                Toggle(tr("Réveil", "Wake"), isOn: $allowWake).toggleStyle(.checkbox)
                Toggle(tr("Externe", "External"), isOn: $allowExternal).toggleStyle(.checkbox)
                Stepper("\(rpmLimit)/min", value: $rpmLimit, in: 0...600, step: 10)
                    .frame(width: 112)
                    .help(tr("0 = illimité", "0 = unlimited"))
                Button(L10n.t("keys.create", lang)) {
                    Task { await create() }
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                .disabled(busy || newName.trimmingCharacters(in: .whitespaces).isEmpty || (!allowLlm && !allowTts))
            }

            if let raw = revealedKey {
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        Image(systemName: "exclamationmark.shield.fill")
                            .foregroundStyle(StudioPalette.successInk(scheme))
                        Text("\(revealedName) — \(L10n.t("keys.once", lang))")
                            .font(.system(size: 12, weight: .bold))
                            .foregroundStyle(StudioPalette.successInk(scheme))
                        Spacer()
                        Button(tr("Copier clé", "Copy key")) {
                            controller.copyText(raw)
                        }
                        .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                        Button(L10n.t("keys.copy.config", lang)) {
                            let url = controller.status?.gatewayUrl ?? "http://127.0.0.1:18080/v1"
                            let model = controller.status?.config.modelAlias ?? "koino-llm"
                            controller.copyText("Base URL: \(url)\nAPI Key: \(raw)\nModel: \(model)")
                        }
                        .buttonStyle(StudioPrimaryButtonStyle())
                        Button { revealedKey = nil } label: { Image(systemName: "xmark") }
                            .buttonStyle(.plain)
                    }
                    Text(raw)
                        .font(.system(size: 11.5, design: .monospaced))
                        .textSelection(.enabled)
                        .padding(8)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(StudioPalette.controlField(scheme), in: RoundedRectangle(cornerRadius: 7))
                }
                .padding(10)
                .studioPlate(StudioPalette.successInk(scheme).opacity(0.1), border: StudioPalette.successInk(scheme).opacity(0.35), radius: 10)
            }

            if let error {
                Text(error).font(.system(size: 11.5)).foregroundStyle(StudioPalette.failureInk(scheme))
            }

            if keys.isEmpty {
                Text(tr("Aucune clé dédiée créée pour l’instant. Ta clé principale Hermès reste active.",
                        "No per-app keys created yet. Your primary Hermes gateway key stays active."))
                    .font(.system(size: 11.5))
                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
            } else {
                ForEach(Array(keys.enumerated()), id: \.offset) { _, k in
                    keyRow(k)
                }
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .studioPlate(radius: 12)
        .task { await reload() }
    }

    private func keyRow(_ k: [String: Any]) -> some View {
        let id = k["id"] as? String ?? ""
        let name = k["name"] as? String ?? "?"
        let prefix = k["prefix"] as? String ?? "sk-koino-••••"
        let enabled = k["enabled"] as? Bool ?? true
        let reqs = (k["request_count"] as? NSNumber)?.intValue ?? 0
        let outTok = (k["completion_tokens"] as? NSNumber)?.intValue ?? 0
        let rpm = (k["rate_limit_rpm"] as? NSNumber)?.intValue ?? 0
        let llm = k["allow_llm"] as? Bool ?? true
        let tts = k["allow_tts"] as? Bool ?? false
        let wake = k["allow_wake"] as? Bool ?? false
        let ext = k["allow_external_failover"] as? Bool ?? false
        let scope = [llm ? "LLM" : nil, tts ? "TTS" : nil, wake ? "Wake" : nil, ext ? "Ext" : "Local"]
            .compactMap { $0 }.joined(separator: " · ")

        return HStack(spacing: 10) {
            Circle()
                .fill(enabled ? StudioPalette.successInk(scheme) : StudioPalette.warningInk(scheme))
                .frame(width: 8, height: 8)
            VStack(alignment: .leading, spacing: 2) {
                Text(name).font(.system(size: 12.5, weight: .bold))
                Text("\(prefix)  ·  \(scope)\(rpm > 0 ? "  ·  \(rpm)/min" : "")")
                    .font(.system(size: 10.5, design: .monospaced))
                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
            }
            Spacer()
            Text("\(reqs) req · \(outTok) tok")
                .font(.system(size: 11, design: .monospaced))
                .foregroundStyle(StudioPalette.inkSecondary(scheme))
            Button(enabled ? tr("Pause", "Pause") : tr("Activer", "Enable")) {
                Task { await toggle(id: id, enabled: !enabled) }
            }
            .buttonStyle(StudioPrimaryButtonStyle())
            Button(L10n.t("keys.revoke", lang)) {
                Task { await revoke(id: id) }
            }
            .buttonStyle(StudioDangerButtonStyle())
        }
        .padding(9)
        .studioPlate(StudioPalette.elevated(scheme).opacity(0.45), radius: 9)
    }

    private func reload() async {
        do {
            keys = try await controller.fetchApiKeys()
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func create() async {
        busy = true
        defer { busy = false }
        let name = newName.trimmingCharacters(in: .whitespacesAndNewlines)
        do {
            let res = try await controller.createApiKey(
                name: name,
                allowLlm: allowLlm,
                allowTts: allowTts,
                allowWake: allowWake,
                allowExternalFailover: allowExternal,
                rateLimitRpm: rpmLimit
            )
            revealedKey = res["api_key"] as? String
            revealedName = name
            newName = ""
            error = nil
            await reload()
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func toggle(id: String, enabled: Bool) async {
        do {
            keys = try await controller.updateApiKey(id: id, fields: ["enabled": enabled])
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func revoke(id: String) async {
        do {
            keys = try await controller.revokeApiKey(id: id)
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
    }
}
