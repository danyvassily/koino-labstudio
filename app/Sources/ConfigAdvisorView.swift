import SwiftUI

struct ConfigAdvisorView: View {
    @Environment(\.colorScheme) private var scheme
    @Environment(\.dismiss) private var dismiss
    let controller: StudioController

    @State private var selectedGpu: String = "T4"
    @State private var selectedUseCase: String = "coding"
    @State private var budgetTier: String = "balanced"
    @State private var preferUncensored: Bool = false
    @State private var enableTts: Bool = false
    @State private var loading: Bool = false
    @State private var result: LabFields = [:]
    @State private var error: String?

    private var lang: String { controller.lang }
    private func tr(_ fr: String, _ en: String) -> String { lang == "fr" ? fr : en }

    private let gpuOptions: [(String, String)] = [
        ("T4", "T4 · 16 GB"),
        ("L4", "L4 · 24 GB"),
        ("G4", "G4 · 24 GB"),
        ("A100", "A100 · 40 GB"),
        ("H100", "H100 · 80 GB"),
        ("CPU", "CPU"),
        ("MAC_LOCAL", "Mac Local"),
    ]

    private var useCases: [(String, String, String)] {
        [
            ("coding", "chevron.left.forwardslash.chevron.right", tr("Développement", "Coding")),
            ("assistant", "bubble.left.and.bubble.right.fill", tr("Assistant personnel", "Personal assistant")),
            ("reasoning", "brain.head.profile", tr("Raisonnement", "Reasoning")),
            ("content", "doc.text.fill", tr("Génération de contenu", "Content writing")),
            ("agents", "cpu.fill", tr("Agents autonomes", "Autonomous agents")),
            ("multimodal", "photo.on.rectangle.angled", tr("Multimodal", "Multimodal")),
        ]
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                VStack(alignment: .leading, spacing: 3) {
                    Text(L10n.t("advisor.title", lang)).font(.system(size: 20, weight: .bold))
                    Text(L10n.t("advisor.subtitle", lang))
                        .font(.system(size: 12))
                        .foregroundStyle(StudioPalette.inkSecondary(scheme))
                }
                Spacer()
                Button(tr("Fermer", "Close")) { dismiss() }
                    .buttonStyle(StudioPrimaryButtonStyle())
            }

            HStack(spacing: 12) {
                Picker("GPU", selection: $selectedGpu) {
                    ForEach(gpuOptions, id: \.0) { Text($0.1).tag($0.0) }
                }
                .frame(width: 190)

                Picker(tr("Priorité", "Priority"), selection: $budgetTier) {
                    Text("ECO").tag("eco")
                    Text(tr("Équilibré", "Balanced")).tag("balanced")
                    Text("Performance").tag("performance")
                }
                .pickerStyle(.segmented)
                .frame(width: 260)

                Toggle(tr("Non censuré", "Uncensored"), isOn: $preferUncensored)
                    .toggleStyle(.switch)
                Toggle(tr("Voix TTS", "Voice TTS"), isOn: $enableTts)
                    .toggleStyle(.switch)
            }
            .padding(10)
            .studioPlate(radius: 10)

            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                ForEach(useCases, id: \.0) { id, icon, title in
                    let active = selectedUseCase == id
                    Button {
                        selectedUseCase = id
                    } label: {
                        HStack(spacing: 8) {
                            Image(systemName: icon)
                                .foregroundStyle(active ? StudioPalette.accent(scheme) : StudioPalette.inkSecondary(scheme))
                            Text(title).font(.system(size: 12.5, weight: .semibold))
                            Spacer()
                        }
                        .padding(10)
                        .background(
                            active ? StudioPalette.accent(scheme).opacity(0.15) : StudioPalette.surface(scheme),
                            in: RoundedRectangle(cornerRadius: 9, style: .continuous)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 9, style: .continuous)
                                .strokeBorder(active ? StudioPalette.accent(scheme) : StudioPalette.border(scheme), lineWidth: active ? 1.5 : 1)
                        )
                    }
                    .buttonStyle(.plain)
                }
            }

            if let error {
                Text(error).font(.system(size: 12)).foregroundStyle(StudioPalette.failureInk(scheme))
            }

            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    let recs = result.rows("recommendations")
                    if loading {
                        HStack { ProgressView().controlSize(.small); Text(tr("Analyse des profils…", "Evaluating setups…")) }
                            .padding(16)
                    } else if recs.isEmpty {
                        Text(tr("Aucune configuration compatible trouvée pour ce couple GPU/options.", "No compatible setup found for this GPU and options."))
                            .foregroundStyle(.secondary)
                            .padding(16)
                    } else {
                        ForEach(Array(recs.enumerated()), id: \.offset) { _, rec in
                            recommendationCard(rec)
                        }
                    }

                    let skipped = result["skipped_overflow_count"] as? Int ?? 0
                    if skipped > 0 {
                        Text(tr("\(skipped) modèle(s) écarté(s) car ils dépassent la VRAM disponible.",
                                "\(skipped) model(s) filtered out because they exceed available VRAM."))
                            .font(.system(size: 11))
                            .foregroundStyle(StudioPalette.inkSecondary(scheme))
                            .padding(.top, 4)
                    }
                }
            }
        }
        .padding(20)
        .frame(width: 780, height: 590)
        .background(StudioPalette.canvas(scheme))
        .onAppear {
            if let cfg = controller.status?.config {
                selectedGpu = cfg.executionMode == "mac_local" ? "MAC_LOCAL" : cfg.gpuType
                enableTts = cfg.enableTts
            }
            Task { await load() }
        }
        .onChange(of: selectedGpu) { _, _ in Task { await load() } }
        .onChange(of: selectedUseCase) { _, _ in Task { await load() } }
        .onChange(of: budgetTier) { _, _ in Task { await load() } }
        .onChange(of: preferUncensored) { _, _ in Task { await load() } }
        .onChange(of: enableTts) { _, _ in Task { await load() } }
    }

    private func recommendationCard(_ rec: LabFields) -> some View {
        let rank = rec["rank"] as? Int ?? 1
        let isMeasured = (rec["evidence"] as? String) == "measured"
        let fit = rec.group("vram_fit")
        let fitColor: Color = fit.field("status") == "ok" ? StudioPalette.successInk(scheme) : StudioPalette.warningInk(scheme)
        let evColor: Color = isMeasured ? StudioPalette.successInk(scheme) : StudioPalette.accent(scheme)
        let measured = rec.group("measured_metrics")

        return VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Text("#\(rank)")
                    .font(.system(size: 12, weight: .heavy, design: .monospaced))
                    .padding(.horizontal, 7)
                    .padding(.vertical, 3)
                    .background(StudioPalette.accent(scheme).opacity(0.18), in: Capsule())
                Text(rec.field("display_name"))
                    .font(.system(size: 14, weight: .bold))
                Text(isMeasured ? L10n.t("advisor.measured", lang) : L10n.t("advisor.estimated", lang))
                    .font(.system(size: 10.5, weight: .bold))
                    .foregroundStyle(evColor)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2)
                    .background(evColor.opacity(0.15), in: Capsule())
                Spacer()
                Button(L10n.t("advisor.apply", lang)) {
                    apply(rec)
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: rank == 1))
            }

            Text(lang == "fr" ? rec.field("reason_fr") : rec.field("reason_en"))
                .font(.system(size: 12))
                .foregroundStyle(StudioPalette.inkSecondary(scheme))

            HStack(spacing: 14) {
                Label(rec.field("repo"), systemImage: "shippingbox")
                    .font(.system(size: 11, design: .monospaced))
                    .lineLimit(1)
                Label("\(rec["context_length"] as? Int ?? 0) ctx", systemImage: "text.alignleft")
                    .font(.system(size: 11, weight: .semibold))
                Label(rec.field("profile"), systemImage: "slider.horizontal.3")
                    .font(.system(size: 11, weight: .semibold))
                Text(lang == "fr" ? fit.field("message_fr") : fit.field("message_en"))
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundStyle(fitColor)
                    .lineLimit(1)
            }

            if isMeasured && !measured.isEmpty {
                HStack(spacing: 14) {
                    Text(tr("Benchmarks :", "Benchmarks:")).font(.system(size: 11, weight: .bold))
                    Text(measured.formatted("avg_tps", " tok/s", digits: 1)).font(.system(size: 11).monospacedDigit())
                    Text("P50 " + measured.formatted("p50_ms", " ms")).font(.system(size: 11).monospacedDigit())
                    Text(tr("Réussite ", "Pass ") + measured.formatted("pass_rate", "%", digits: 1)).font(.system(size: 11).monospacedDigit())
                }
                .foregroundStyle(StudioPalette.successInk(scheme))
            }
        }
        .padding(12)
        .studioPlate(rank == 1 ? StudioPalette.accent(scheme).opacity(0.08) : StudioPalette.surface(scheme), radius: 11)
    }

    private func load() async {
        loading = true
        defer { loading = false }
        do {
            result = try await controller.fetchAdvisor(
                gpu: selectedGpu,
                useCase: selectedUseCase,
                preferUncensored: preferUncensored,
                enableTts: enableTts,
                budgetTier: budgetTier
            )
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func apply(_ rec: LabFields) {
        let cfg = rec.group("apply_config")
        let pol = rec.group("apply_policy")
        Task {
            await controller.updateConfig(cfg)
            if !pol.isEmpty {
                _ = try? await controller.labRequest("/policy", pol)
            }
            controller.toastMessage = tr("Configuration recommandée appliquée : \(rec.field("display_name")).",
                                         "Recommended setup applied: \(rec.field("display_name")).")
            dismiss()
        }
    }
}
