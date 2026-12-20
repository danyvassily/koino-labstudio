import SwiftUI

struct SmartRouterView: View {
    @Environment(\.colorScheme) private var scheme
    let controller: StudioController
    @Binding var draft: LabFields
    var labSecrets: LabFields

    @State private var failover: LabFields = [:]
    @State private var pgKeyInput: String = ""
    @State private var extKeyInput: String = ""
    @State private var savingKey: Bool = false
    @State private var statusMsg: String?
    @State private var errorMsg: String?

    private var lang: String { controller.lang }
    private func tr(_ fr: String, _ en: String) -> String { lang == "fr" ? fr : en }

    private func boolBinding(_ key: String) -> Binding<Bool> {
        Binding(get: { draft[key] as? Bool ?? false }, set: { draft[key] = $0 })
    }

    private func strBinding(_ key: String) -> Binding<String> {
        Binding(get: { draft[key] as? String ?? "" }, set: { draft[key] = $0 })
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(L10n.t("failover.title", lang)).font(.headline)
                Spacer()
                Button {
                    Task { await reloadStatus() }
                } label: {
                    Label(tr("Tester les backends", "Probe Backends"), systemImage: "antenna.radiowaves.left.and.right")
                }
                .buttonStyle(StudioPrimaryButtonStyle())
            }

            // Visual 4-tier architecture diagram
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Image(systemName: "arrow.triangle.branch")
                        .foregroundStyle(StudioPalette.accent(scheme))
                    Text("Hermes / Agents → KOINO Smart Router")
                        .font(.system(size: 13, weight: .bold))
                }
                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                    ForEach(Array(failover.rows("tiers").enumerated()), id: \.offset) { _, tier in
                        tierCard(tier)
                    }
                }
            }
            .padding(14)
            .studioPlate(radius: 12)

            // Main failover toggles
            VStack(alignment: .leading, spacing: 10) {
                Toggle(tr("Activer le secours automatique si Colab est indisponible",
                          "Enable automatic failover when Colab is unavailable"),
                       isOn: boolBinding("auto_failover"))
                    .toggleStyle(.switch)
                    .font(.system(size: 13, weight: .semibold))
                Text(tr("Les requêtes ne basculent qu’avant le début de la réponse (aucune double exécution). Ajoute l’en-tête X-Koino-Privacy: local pour interdire tout appel externe.",
                        "Requests fail over only before any response bytes are sent (zero double execution). Send X-Koino-Privacy: local to block external APIs."))
                    .font(.system(size: 11.5))
                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
            }
            .padding(14)
            .studioPlate(radius: 12)

            // Tier 2: Mac Local
            VStack(alignment: .leading, spacing: 8) {
                Text(tr("2. Mac local (Ollama / MLX)", "2. Mac local (Ollama / MLX)")).font(.subheadline.bold())
                HStack {
                    Text(tr("Modèle préféré (optionnel)", "Preferred model (optional)"))
                        .font(.system(size: 12))
                        .foregroundStyle(StudioPalette.inkSecondary(scheme))
                    TextField("qwen3:4b", text: strBinding("mac_local_model"))
                        .textFieldStyle(.roundedBorder)
                }
            }
            .padding(12)
            .studioPlate(radius: 11)

            // Tier 3: Personal GPU server
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Text(tr("3. Serveur GPU personnel (OpenAI-compatible)", "3. Personal GPU Server (OpenAI-compatible)"))
                        .font(.subheadline.bold())
                    Spacer()
                    if labSecrets["personal_gpu_key_present"] as? Bool == true {
                        Label(tr("Clé 0600 enregistrée", "0600 key stored"), systemImage: "lock.fill")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(StudioPalette.successInk(scheme))
                    }
                }
                HStack(spacing: 10) {
                    TextField("http://192.168.1.50:8000", text: strBinding("personal_gpu_url"))
                        .textFieldStyle(.roundedBorder)
                    TextField(tr("Modèle", "Model"), text: strBinding("personal_gpu_model"))
                        .textFieldStyle(.roundedBorder)
                        .frame(width: 210)
                }
                HStack(spacing: 8) {
                    SecureField(tr("Clé API optionnelle (coffre privé 0600)", "Optional API key (0600 vault)"), text: $pgKeyInput)
                        .textFieldStyle(.roundedBorder)
                    Button(tr("Enregistrer clé", "Save key")) {
                        Task { await saveKey("personal_gpu", value: pgKeyInput) }
                    }
                    .buttonStyle(StudioPrimaryButtonStyle())
                    .disabled(savingKey)
                }
            }
            .padding(12)
            .studioPlate(radius: 11)

            // Tier 4: External API (strict opt-in HTTPS)
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Text(tr("4. API externe autorisée (opt-in HTTPS strict)", "4. Authorized External API (strict HTTPS opt-in)"))
                        .font(.subheadline.bold())
                    Spacer()
                    if labSecrets["external_api_key_present"] as? Bool == true {
                        Label(tr("Clé 0600 enregistrée", "0600 key stored"), systemImage: "lock.fill")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(StudioPalette.successInk(scheme))
                    }
                }
                Toggle(tr("J’autorise explicitement l’envoi de requêtes vers cette API externe en secours",
                          "I explicitly authorize sending failover requests to this external HTTPS API"),
                       isOn: boolBinding("allow_external_fallback"))
                    .toggleStyle(.switch)
                    .font(.system(size: 12))
                HStack(spacing: 10) {
                    TextField("https://api.example.com", text: strBinding("external_api_url"))
                        .textFieldStyle(.roundedBorder)
                    TextField(tr("Modèle", "Model"), text: strBinding("external_api_model"))
                        .textFieldStyle(.roundedBorder)
                        .frame(width: 210)
                }
                HStack(spacing: 8) {
                    SecureField(tr("Clé API (coffre privé 0600, jamais dans les logs)", "API key (0600 vault, never logged)"), text: $extKeyInput)
                        .textFieldStyle(.roundedBorder)
                    Button(tr("Enregistrer clé", "Save key")) {
                        Task { await saveKey("external_api", value: extKeyInput) }
                    }
                    .buttonStyle(StudioPrimaryButtonStyle())
                    .disabled(savingKey)
                }
            }
            .padding(12)
            .studioPlate(radius: 11)

            if let statusMsg {
                Text(statusMsg).font(.system(size: 11.5, weight: .semibold)).foregroundStyle(StudioPalette.successInk(scheme))
            }
            if let errorMsg {
                Text(errorMsg).font(.system(size: 11.5, weight: .semibold)).foregroundStyle(StudioPalette.failureInk(scheme))
            }
        }
        .task {
            await reloadStatus()
        }
    }

    private func tierCard(_ tier: LabFields) -> some View {
        let ready = tier["ready"] as? Bool == true
        let col: Color = ready ? StudioPalette.successInk(scheme) : StudioPalette.inkSecondary(scheme)
        return VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 5) {
                Circle().fill(col).frame(width: 8, height: 8)
                Text(ready ? tr("Prêt", "Ready") : tr("Inactif", "Offline"))
                    .font(.system(size: 10, weight: .bold))
                    .foregroundStyle(col)
                Spacer()
            }
            Text(lang == "fr" ? tier.field("label_fr") : tier.field("label_en"))
                .font(.system(size: 11.5, weight: .bold))
                .lineLimit(2)
            Text(tier.field("detail"))
                .font(.system(size: 10, design: .monospaced))
                .foregroundStyle(StudioPalette.inkSecondary(scheme))
                .lineLimit(1)
                .truncationMode(.middle)
        }
        .padding(9)
        .frame(maxWidth: .infinity, alignment: .leading)
        .studioPlate(ready ? StudioPalette.successInk(scheme).opacity(0.08) : StudioPalette.elevated(scheme).opacity(0.35), radius: 9)
    }

    private func reloadStatus() async {
        do {
            failover = try await controller.fetchFailoverStatus()
            errorMsg = nil
        } catch {
            errorMsg = error.localizedDescription
        }
    }

    private func saveKey(_ target: String, value: String) async {
        savingKey = true
        defer { savingKey = false }
        do {
            failover = try await controller.saveFallbackSecret(target: target, value: value)
            if target == "personal_gpu" { pgKeyInput = "" } else { extKeyInput = "" }
            statusMsg = value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                ? tr("Clé supprimée du coffre privé.", "Key removed from private vault.")
                : tr("Clé enregistrée dans le coffre privé 0600.", "Key stored in private 0600 vault.")
            errorMsg = nil
        } catch {
            errorMsg = error.localizedDescription
        }
    }
}
