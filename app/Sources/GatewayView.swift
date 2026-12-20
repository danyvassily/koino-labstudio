import SwiftUI

struct GatewayView: View {
    @Environment(\.colorScheme) private var scheme
    let controller: StudioController
    @State private var showStartConfirm: Bool = false
    @State private var showAdvisor: Bool = false

    private var lang: String { controller.lang }
    private var st: StudioStatus? { controller.status }
    private var isLight: Bool { scheme == .light }
    private var isRunning: Bool { st?.state == "running" }
    private var isWorking: Bool { controller.isInferenceActive }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                headerRow
                if let err = st?.lastError, !err.isEmpty {
                    lastErrorBanner(err)
                }
                if st?.config.executionMode != "mac_local" {
                    DetectedSessionsCard(
                        controller: controller,
                        showWhenEmpty: (st?.lastError ?? "").localizedCaseInsensitiveContains("allocation")
                    )
                }
                if let bootTask = st?.tasks.first(where: { $0.kind == "runtime_boot" && $0.status == "running" }) {
                    bootProgressCard(bootTask)
                }
                heroPipelineCard
                HStack(alignment: .top, spacing: 14) {
                    modelLocationCard
                    telemetryCard
                }
                setupHelpCard
            }
        }
        .confirmationDialog(
            lang == "fr" ? "Démarrer la session GPU Colab ?" : "Start Google Colab GPU Session?",
            isPresented: $showStartConfirm,
            titleVisibility: .visible
        ) {
            Button(lang == "fr" ? "Confirmer et démarrer" : "Confirm & Start") {
                Task { await controller.startRuntime(confirmed: true) }
            }
            Button(L10n.t("onb.skip", lang), role: .cancel) {}
        } message: {
            let gpu = st?.config.gpuType ?? "T4"
            let model = st?.config.modelAlias ?? "koino-llm"
            let fit = st?.vramFit.message(lang) ?? ""
            Text("\(gpu) · \(model)\n\(fit)")
        }
        .sheet(isPresented: $showAdvisor) {
            ConfigAdvisorView(controller: controller)
        }
    }

    private var headerRow: some View {
        HStack(spacing: 12) {
            Text(L10n.t("gateway.title", lang))
                .font(.system(size: 24, weight: .bold))

            StudioStatusPill(text: pillText, color: pillColor)

            if isRunning, let cfg = st?.config {
                let remainingMin = max(0, (cfg.idleTimeoutSeconds - (st?.idleSeconds ?? 0) + 59) / 60)
                Text(lang == "fr" ? "Veille auto : \(remainingMin) min" : "Auto-stop: \(remainingMin)m")
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
            }

            Spacer()

            if isRunning {
                Button {
                    Task { await controller.runTestInference() }
                } label: {
                    if controller.isTestingModel {
                        ProgressView().controlSize(.small)
                    } else {
                        Label(L10n.t("gateway.test", lang), systemImage: "bolt.badge.checkmark")
                    }
                }
                .buttonStyle(StudioPrimaryButtonStyle())
                .disabled(controller.isTestingModel)
            }

            if st?.config.executionMode != "mac_local" {
                Button {
                    Task { await controller.openColabNotebook() }
                } label: {
                    Label("Notebook", systemImage: "safari")
                }
                .buttonStyle(StudioPrimaryButtonStyle())
                .help(L10n.t("gateway.open.notebook", lang))
            }

            Button {
                showAdvisor = true
            } label: {
                Label(lang == "fr" ? "Conseiller" : "Advisor", systemImage: "sparkles")
            }
            .buttonStyle(StudioPrimaryButtonStyle())
            .help(L10n.t("advisor.cta", lang))

            Button {
                controller.onboardingStep = 1
                controller.showOnboarding = true
            } label: {
                Label(L10n.t("gateway.wizard", lang), systemImage: "wand.and.stars")
            }
            .buttonStyle(StudioPrimaryButtonStyle())

            if isRunning || st?.state == "starting" {
                Button {
                    Task { await controller.stopRuntime() }
                } label: {
                    Label(L10n.t("gateway.stop", lang), systemImage: "stop.fill")
                }
                .buttonStyle(StudioDangerButtonStyle())
            } else {
                Button {
                    if st?.config.executionMode == "colab" && st?.config.gpuType != "CPU" {
                        showStartConfirm = true
                    } else {
                        Task { await controller.startRuntime(confirmed: true) }
                    }
                } label: {
                    Label(L10n.t("gateway.start", lang), systemImage: "play.fill")
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
            }
        }
    }

    private var pillText: String {
        if isWorking { return L10n.t("gateway.status.working", lang) }
        switch st?.state {
        case "running": return L10n.t("gateway.status.running", lang)
        case "starting": return L10n.t("gateway.status.starting", lang)
        case "error": return L10n.t("gateway.status.error", lang)
        case "stopping": return lang == "fr" ? "Arrêt en cours…" : "Stopping…"
        default:
            if let st, st.activeSessions > 0 || (st.usageRate ?? 0) > 0 {
                return lang == "fr" ? "Passerelle en veille · Colab actif" : "Gateway idle · Colab active"
            }
            return lang == "fr" ? "Passerelle en veille" : "Gateway idle"
        }
    }

    private var pillColor: Color {
        if isWorking || isRunning { return StudioPalette.successInk(scheme) }
        if st?.state == "starting" { return StudioPalette.warningInk(scheme) }
        if st?.state == "error" { return StudioPalette.failureInk(scheme) }
        return StudioPalette.inkSecondary(scheme)
    }

    private var heroPipelineCard: some View {
        VStack(spacing: 0) {
            ZStack {
                DotGridPattern(isLight: isLight)
                GatewayLinksArtwork(isLight: isLight, isActive: isRunning || isWorking, isWorking: isWorking)

                HStack {
                    nodeColumn(
                        icon: isWorking ? "paperplane.fill" : "point.3.connected.trianglepath.dotted",
                        title: isWorking ? (st?.telemetry.activeClient ?? "AI Client") : "AI Agents",
                        subtitle: isWorking
                            ? (lang == "fr" ? "Requête envoyée…" : "Request active…")
                            : "http://127.0.0.1:18080/v1",
                        highlighted: isWorking
                    )
                    Spacer()
                    VStack(spacing: 4) {
                        ProcessorArtwork(
                            gpuLabel: st?.gpuActive ?? (st?.config.executionMode == "mac_local" ? "MAC" : (st?.config.gpuType ?? "T4")),
                            isLight: isLight,
                            isActive: isRunning || isWorking,
                            isWorking: isWorking
                        )
                        .frame(width: 188, height: 118)
                        Text(st?.config.executionMode == "mac_local" ? "Ollama Local" : "Google Colab")
                            .font(.system(size: 14, weight: .bold))
                        Text(isWorking
                            ? (lang == "fr" ? "GPU travaille…" : "GPU computing…")
                            : "\(st?.config.gpuType ?? "T4") · \(st?.config.contextLength ?? 32768) ctx")
                            .font(.system(size: 11.5))
                            .foregroundStyle(isWorking ? StudioPalette.successInk(scheme) : StudioPalette.inkSecondary(scheme))
                    }
                    Spacer()
                    nodeColumn(
                        icon: "cpu.fill",
                        title: st?.config.modelAlias ?? "koino-llm",
                        subtitle: isWorking
                            ? "+\(st?.telemetry.inflightTokens ?? 0) tok…"
                            : (st?.config.modelFile ?? ""),
                        highlighted: isWorking
                    )
                }
                .padding(.horizontal, 28)
            }
            .frame(height: 192)

            StudioRule()

            HStack(spacing: 0) {
                metricCell(
                    label: L10n.t("metric.balance", lang),
                    value: st?.balance.map { String(format: "%.2f", $0) } ?? "—",
                    unit: L10n.t("metric.units", lang)
                )
                metricDivider
                metricCell(
                    label: L10n.t("metric.rate", lang),
                    value: st?.usageRate.map { String(format: "%.2f", $0) } ?? (st?.costStatus ?? "0.00"),
                    unit: "u/h"
                )
                metricDivider
                metricCell(
                    label: L10n.t("metric.uptime", lang),
                    value: formatDuration(st?.uptimeSeconds ?? 0),
                    unit: ""
                )
                metricDivider
                let sessionOut = (st?.telemetry.sessionCompletionTokens ?? 0) + (st?.telemetry.inflightTokens ?? 0)
                metricCell(
                    label: L10n.t("metric.tokens", lang),
                    value: "\(sessionOut)",
                    unit: isWorking ? L10n.t("metric.live", lang) : "tokens",
                    accentColor: isWorking ? StudioPalette.successInk(scheme) : nil
                )
            }
            .frame(height: 76)
        }
        .studioPlate(radius: 14)
    }

    private func nodeColumn(icon: String, title: String, subtitle: String, highlighted: Bool) -> some View {
        let accent = highlighted ? StudioPalette.successInk(scheme) : StudioPalette.accent(scheme)
        return VStack(spacing: 8) {
            Image(systemName: icon)
                .font(.system(size: 20, weight: .semibold))
                .foregroundStyle(accent)
                .frame(width: 50, height: 50)
                .studioPlate(highlighted ? accent.opacity(0.16) : StudioPalette.elevated(scheme), border: accent.opacity(highlighted ? 0.55 : 0.28), radius: 13)
            Text(title)
                .font(.system(size: 13.5, weight: .bold))
                .lineLimit(1)
            Text(subtitle)
                .font(.system(size: 11.5))
                .foregroundStyle(highlighted ? accent : StudioPalette.inkSecondary(scheme))
                .lineLimit(1)
                .frame(maxWidth: 185)
        }
    }

    private var metricDivider: some View {
        Rectangle().fill(StudioPalette.border(scheme)).frame(width: 1, height: 42)
    }

    private func metricCell(label: String, value: String, unit: String, accentColor: Color? = nil) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label)
                .font(.system(size: 11.5))
                .foregroundStyle(StudioPalette.inkSecondary(scheme))
            HStack(alignment: .firstTextBaseline, spacing: 5) {
                Text(value)
                    .font(.system(size: 22, weight: .bold).monospacedDigit())
                    .foregroundStyle(accentColor ?? StudioPalette.inkPrimary(scheme))
                if !unit.isEmpty {
                    Text(unit)
                        .font(.system(size: 12))
                        .foregroundStyle(accentColor ?? StudioPalette.inkSecondary(scheme))
                }
            }
        }
        .padding(.horizontal, 18)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var modelLocationCard: some View {
        let loc = st?.modelLocation
        return VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label(L10n.t("loc.title", lang), systemImage: "internaldrive.fill")
                    .font(.system(size: 14, weight: .bold))
                Spacer()
                Text(loc?.storageType ?? "Colab Ephemeral VM")
                    .font(.system(size: 11, weight: .semibold))
                    .padding(.horizontal, 8)
                    .padding(.vertical, 3)
                    .background(StudioPalette.accent(scheme).opacity(0.14), in: Capsule())
                    .foregroundStyle(StudioPalette.accent(scheme))
            }

            infoRow(L10n.t("loc.model", lang), "\(loc?.modelRepo ?? "unsloth/Qwen3-14B-GGUF")")
            infoRow(L10n.t("loc.runtime", lang), loc?.runtimeTarget ?? "Google Colab · GPU T4")
            infoRow(L10n.t("loc.path", lang), loc?.storagePath ?? "/content/koino-labstudio/models/...", mono: true)
            if loc?.enableTts == true {
                infoRow(L10n.t("loc.voice", lang), loc?.ttsModel ?? "Qwen3-TTS", mono: true)
            }
            HStack {
                Text("\(L10n.t("loc.ctx", lang)): \(st?.config.contextLength ?? 32768) tokens")
                    .font(.system(size: 11.5))
                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
                Spacer()
                Button(L10n.t("loc.change", lang)) {
                    controller.activeTab = .hardware
                }
                .buttonStyle(.plain)
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(StudioPalette.accent(scheme))
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .studioPlate(radius: 13)
    }

    private var telemetryCard: some View {
        let tel = st?.telemetry
        return VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label(L10n.t("tel.title", lang), systemImage: "waveform.path.ecg")
                    .font(.system(size: 14, weight: .bold))
                Spacer()
                StudioStatusPill(
                    text: isWorking ? L10n.t("tel.busy", lang) : L10n.t("tel.idle", lang),
                    color: isWorking ? StudioPalette.successInk(scheme) : StudioPalette.inkSecondary(scheme)
                )
            }

            if isWorking {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text("\(tel?.activeClient ?? "Agent") — +\(tel?.inflightTokens ?? 0) tokens")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(StudioPalette.successInk(scheme))
                }
                .padding(8)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(StudioPalette.successInk(scheme).opacity(0.12), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
            }

            HStack(spacing: 14) {
                statMini(L10n.t("tel.out", lang), "\(tel?.sessionCompletionTokens ?? 0)")
                statMini(L10n.t("tel.in", lang), "\(tel?.sessionPromptTokens ?? 0)")
                statMini(L10n.t("tel.total", lang), "\(tel?.totalCompletionTokens ?? 0)")
                statMini(L10n.t("tel.speed", lang), (tel?.lastTokensPerSecond ?? 0) > 0 ? String(format: "%.1f tok/s", tel?.lastTokensPerSecond ?? 0) : "—")
            }

            if let recent = tel?.recentRequests, !recent.isEmpty {
                ForEach(recent.prefix(3)) { req in
                    HStack(spacing: 8) {
                        Text(req.ts).font(.system(size: 11, design: .monospaced)).foregroundStyle(StudioPalette.inkSecondary(scheme))
                        Text(req.client).font(.system(size: 11.5, weight: .semibold)).lineLimit(1)
                        Spacer()
                        Text("+\(req.completionTokens) tok")
                            .font(.system(size: 11.5, weight: .semibold).monospacedDigit())
                            .foregroundStyle(StudioPalette.successInk(scheme))
                    }
                }
            } else {
                Text(L10n.t("tel.empty", lang))
                    .font(.system(size: 11.5))
                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .studioPlate(radius: 13)
    }

    private func infoRow(_ label: String, _ val: String, mono: Bool = false) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(label)
                .font(.system(size: 11.5))
                .foregroundStyle(StudioPalette.inkSecondary(scheme))
                .frame(width: 92, alignment: .leading)
            Text(val)
                .font(mono ? .system(size: 11.5, design: .monospaced) : .system(size: 12, weight: .semibold))
                .lineLimit(1)
                .truncationMode(.middle)
                .textSelection(.enabled)
        }
    }

    private func statMini(_ title: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.system(size: 10.5)).foregroundStyle(StudioPalette.inkSecondary(scheme))
            Text(value).font(.system(size: 15, weight: .bold).monospacedDigit())
        }
    }

    private var setupHelpCard: some View {
        HStack(alignment: .center, spacing: 12) {
            Image(systemName: "lifepreserver.fill")
                .font(.system(size: 18, weight: .semibold))
                .foregroundStyle(StudioPalette.accent(scheme))
                .frame(width: 36, height: 36)
                .background(StudioPalette.accent(scheme).opacity(0.14), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
            VStack(alignment: .leading, spacing: 3) {
                Text(L10n.t("gateway.help.title", lang))
                    .font(.system(size: 13, weight: .bold))
                Text(L10n.t("gateway.help.body", lang))
                    .font(.system(size: 11.5))
                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
            }
            Spacer()
            VStack(alignment: .trailing, spacing: 6) {
                if st?.config.executionMode != "mac_local" {
                    Button {
                        Task { await controller.openColabNotebook() }
                    } label: {
                        Label(L10n.t("gateway.open.notebook", lang), systemImage: "safari")
                    }
                    .buttonStyle(StudioPrimaryButtonStyle())
                }
                Button {
                    controller.activeTab = .connectors
                } label: {
                    Label(L10n.t("gateway.help.connectors", lang), systemImage: "sparkles")
                }
                .buttonStyle(StudioPrimaryButtonStyle())
            }
        }
        .padding(12)
        .studioPlate(radius: 12)
    }

    private func lastErrorBanner(_ err: String) -> some View {
        HStack(spacing: 10) {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(StudioPalette.failureInk(scheme))
            Text(err)
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(StudioPalette.failureInk(scheme))
                .lineLimit(2)
            Spacer()
            if st?.config.executionMode != "mac_local" {
                Button {
                    Task { await controller.openColabNotebook() }
                } label: {
                    Label(L10n.t("gateway.open.notebook", lang), systemImage: "safari")
                }
                .buttonStyle(StudioPrimaryButtonStyle())
            }
            Button {
                controller.activeTab = .connectors
            } label: {
                Label(L10n.t("gateway.help.connectors", lang), systemImage: "sparkles")
            }
            .buttonStyle(StudioPrimaryButtonStyle())
        }
        .padding(11)
        .background(StudioPalette.failureInk(scheme).opacity(0.11), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(StudioPalette.failureInk(scheme).opacity(0.35), lineWidth: 1))
    }

    private func bootProgressCard(_ task: TaskRecordInfo) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                ProgressView().controlSize(.small)
                Text(L10n.t("gateway.booting", lang))
                    .font(.system(size: 13.5, weight: .bold))
                Spacer()
                Text(task.target)
                    .font(.system(size: 11.5, design: .monospaced))
                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
            }
            HStack(spacing: 8) {
                ForEach(task.steps) { step in
                    let col: Color = step.status == "done" ? StudioPalette.successInk(scheme) : (step.status == "active" ? StudioPalette.accent(scheme) : StudioPalette.inkSecondary(scheme))
                    HStack(spacing: 5) {
                        Image(systemName: step.status == "done" ? "checkmark.circle.fill" : (step.status == "active" ? "circle.dotted.circle" : "circle"))
                            .foregroundStyle(col)
                        Text(step.title)
                            .font(.system(size: 11.5, weight: step.status == "active" ? .bold : .medium))
                            .foregroundStyle(col)
                            .lineLimit(1)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
        }
        .padding(12)
        .studioPlate(StudioPalette.accent(scheme).opacity(0.08), border: StudioPalette.accent(scheme).opacity(0.32), radius: 11)
    }

    private func formatDuration(_ secs: Int) -> String {
        let h = secs / 3600
        let m = (secs % 3600) / 60
        let s = secs % 60
        return String(format: "%02d:%02d:%02d", h, m, s)
    }
}
