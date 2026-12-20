import Charts
import SwiftUI

struct ModelComparatorView: View {
    @Environment(\.colorScheme) private var scheme
    let controller: StudioController

    @State private var useCase: String = "coding"
    @State private var matrixData: LabFields = [:]
    @State private var prompt: String = "Explique en 3 points pourquoi le KV cache accélère un LLM."
    @State private var selectedTargetIds: Set<String> = []
    @State private var liveResults: [LabFields] = []
    @State private var liveWinner: LabFields = [:]
    @State private var running: Bool = false
    @State private var error: String?

    private var lang: String { controller.lang }
    private func tr(_ fr: String, _ en: String) -> String { lang == "fr" ? fr : en }

    private var entries: [LabFields] { matrixData.rows("entries") }
    private var availableTargets: [LabFields] { matrixData.rows("available_targets") }
    private var winner: LabFields {
        !liveWinner.isEmpty ? liveWinner : matrixData.group("winner")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(L10n.t("comp.title", lang)).font(.headline)
                Spacer()
                Picker(tr("Usage", "Use case"), selection: $useCase) {
                    Text(tr("Code", "Coding")).tag("coding")
                    Text(tr("Assistant", "Assistant")).tag("assistant")
                    Text(tr("Raisonnement", "Reasoning")).tag("reasoning")
                    Text(tr("Contenu", "Content")).tag("content")
                    Text(tr("Agents", "Agents")).tag("agents")
                    Text(tr("Multimodal", "Multimodal")).tag("multimodal")
                }
                .frame(width: 190)
                Button {
                    Task { await reload() }
                } label: {
                    Image(systemName: "arrow.clockwise")
                }
                .buttonStyle(StudioPrimaryButtonStyle())
            }

            if !winner.isEmpty {
                HStack(spacing: 10) {
                    Image(systemName: "trophy.fill").foregroundStyle(StudioPalette.successInk(scheme))
                    VStack(alignment: .leading, spacing: 2) {
                        Text("\(L10n.t("comp.winner", lang)) : \(winner.field("model")) (\(winner.field("gpu")))")
                            .font(.system(size: 13, weight: .bold))
                        Text(lang == "fr" ? winner.field("reason_fr") : winner.field("reason_en"))
                            .font(.system(size: 11.5))
                            .foregroundStyle(StudioPalette.inkSecondary(scheme))
                    }
                    Spacer()
                    Text(winner.formatted("score", "/100", digits: 0))
                        .font(.system(size: 14, weight: .bold).monospacedDigit())
                        .foregroundStyle(StudioPalette.successInk(scheme))
                }
                .padding(12)
                .studioPlate(StudioPalette.successInk(scheme).opacity(0.1), radius: 11)
            }

            // Historical Matrix
            VStack(alignment: .leading, spacing: 8) {
                Text(tr("Tableau comparatif (données mesurées locales)", "Comparison Matrix (local measured data)"))
                    .font(.subheadline.bold())

                if entries.isEmpty {
                    Text(tr("Aucune mesure enregistrée pour le moment. Lance un benchmark ou une comparaison directe ci-dessous.",
                            "No measurements yet. Run a benchmark or a live comparison below."))
                        .font(.system(size: 12))
                        .foregroundStyle(.secondary)
                        .padding(.vertical, 8)
                } else {
                    HStack {
                        Text(tr("Modèle", "Model")).frame(maxWidth: .infinity, alignment: .leading)
                        Text("GPU").frame(width: 86, alignment: .leading)
                        Text("tok/s").frame(width: 68, alignment: .trailing)
                        Text("P50").frame(width: 72, alignment: .trailing)
                        Text("VRAM").frame(width: 76, alignment: .trailing)
                        Text(tr("Coût/1M", "Cost/1M")).frame(width: 72, alignment: .trailing)
                        Text(tr("Qualité", "Quality")).frame(width: 66, alignment: .trailing)
                    }
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(StudioPalette.inkSecondary(scheme))

                    ForEach(Array(entries.enumerated()), id: \.offset) { _, row in
                        HStack {
                            Text(row.field("model")).font(.system(size: 12, weight: .semibold)).lineLimit(1)
                                .frame(maxWidth: .infinity, alignment: .leading)
                            Text(row.field("gpu")).font(.system(size: 11)).frame(width: 86, alignment: .leading)
                            Text(row.formatted("avg_tps", "", digits: 1) + ((row["tps_estimated"] as? Bool == true) ? "*" : ""))
                                .font(.system(size: 11.5).monospacedDigit()).frame(width: 68, alignment: .trailing)
                            Text(row.formatted("p50_ms", "ms")).font(.system(size: 11.5).monospacedDigit()).frame(width: 72, alignment: .trailing)
                            Text(row.formatted("peak_vram_mib", "M")).font(.system(size: 11.5).monospacedDigit()).frame(width: 76, alignment: .trailing)
                            Text(row.formatted("estimated_cu_per_million", "u", digits: 2)).font(.system(size: 11.5).monospacedDigit()).frame(width: 72, alignment: .trailing)
                            Text(row.formatted("quality_score", "%", digits: 0)).font(.system(size: 11.5, weight: .bold).monospacedDigit()).frame(width: 66, alignment: .trailing)
                        }
                        .padding(.vertical, 3)
                    }

                    if entries.contains(where: { $0.number("avg_tps") != nil }) {
                        Chart {
                            ForEach(Array(entries.prefix(6).enumerated()), id: \.offset) { _, row in
                                if let tps = row.number("avg_tps") {
                                    BarMark(
                                        x: .value(tr("Modèle", "Model"), row.field("model")),
                                        y: .value("tok/s", tps)
                                    )
                                    .foregroundStyle(StudioPalette.accent(scheme))
                                }
                            }
                        }
                        .frame(height: 130)
                        .padding(.top, 6)
                    }
                }
            }
            .padding(14)
            .studioPlate(radius: 12)

            // Live Side-by-Side Comparison
            VStack(alignment: .leading, spacing: 10) {
                Text(tr("Comparaison directe côte à côte", "Live Side-by-Side Comparison"))
                    .font(.subheadline.bold())

                TextEditor(text: $prompt)
                    .font(.system(size: 12))
                    .frame(height: 58)
                    .padding(4)
                    .overlay(RoundedRectangle(cornerRadius: 8).stroke(StudioPalette.border(scheme), lineWidth: 1))

                if availableTargets.isEmpty {
                    Text(tr("Aucun modèle joignable pour un test direct. Démarre Colab, Ollama local ou configure un serveur GPU personnel.",
                            "No reachable model for a live test. Start Colab, local Ollama, or configure a personal GPU server."))
                        .font(.system(size: 11.5))
                        .foregroundStyle(.secondary)
                } else {
                    LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 6) {
                        ForEach(Array(availableTargets.enumerated()), id: \.offset) { _, t in
                            let tid = t.field("id")
                            Toggle(isOn: Binding(
                                get: { selectedTargetIds.contains(tid) },
                                set: { on in
                                    if on { selectedTargetIds.insert(tid) } else { selectedTargetIds.remove(tid) }
                                }
                            )) {
                                Text(t.field("label")).font(.system(size: 11.5)).lineLimit(1)
                            }
                            .toggleStyle(.checkbox)
                        }
                    }
                }

                HStack {
                    if let error {
                        Text(error).font(.system(size: 11.5)).foregroundStyle(StudioPalette.failureInk(scheme))
                    }
                    Spacer()
                    Button {
                        Task { await runLive() }
                    } label: {
                        if running {
                            ProgressView().controlSize(.small)
                        } else {
                            Label(L10n.t("comp.run", lang), systemImage: "rectangle.split.2x1.fill")
                        }
                    }
                    .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                    .disabled(running || selectedTargetIds.isEmpty || prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }

                if !liveResults.isEmpty {
                    LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 10) {
                        ForEach(Array(liveResults.enumerated()), id: \.offset) { _, r in
                            VStack(alignment: .leading, spacing: 6) {
                                HStack {
                                    Text(r.field("label")).font(.system(size: 12.5, weight: .bold)).lineLimit(1)
                                    Spacer()
                                    Text(r.formatted("tps", " tok/s", digits: 1) + ((r["tps_estimated"] as? Bool == true) ? "*" : ""))
                                        .font(.system(size: 11).monospacedDigit())
                                        .foregroundStyle(StudioPalette.accent(scheme))
                                }
                                Text("\(r.formatted("total_ms", " ms")) · \(tr("Qualité", "Quality")) \(r.formatted("quality_score", "%", digits: 0))")
                                    .font(.system(size: 10.5))
                                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
                                if let err = r["error"] as? String {
                                    Text(err).font(.system(size: 11)).foregroundStyle(StudioPalette.failureInk(scheme))
                                } else {
                                    Text(r.field("answer"))
                                        .font(.system(size: 11.5))
                                        .textSelection(.enabled)
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                }
                            }
                            .padding(10)
                            .studioPlate(StudioPalette.elevated(scheme).opacity(0.45), radius: 9)
                        }
                    }
                    Text(tr("* Débit estimé (le serveur n’a pas fourni de métriques natives timings).",
                            "* Estimated throughput (server omitted native timings metrics)."))
                        .font(.system(size: 10.5))
                        .foregroundStyle(StudioPalette.inkSecondary(scheme))
                }
            }
            .padding(14)
            .studioPlate(radius: 12)
        }
        .task(id: useCase) {
            await reload()
        }
    }

    private func reload() async {
        do {
            matrixData = try await controller.fetchComparisonMatrix(useCase: useCase)
            if selectedTargetIds.isEmpty {
                for t in availableTargets.prefix(2) {
                    selectedTargetIds.insert(t.field("id"))
                }
            }
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func runLive() async {
        running = true
        defer { running = false }
        let chosen = availableTargets.filter { selectedTargetIds.contains($0.field("id")) }
        do {
            let res = try await controller.runModelComparison(prompt: prompt, useCase: useCase, targets: chosen)
            liveResults = res.rows("results")
            liveWinner = res.group("winner")
            error = nil
            await reload()
        } catch {
            self.error = error.localizedDescription
        }
    }
}
