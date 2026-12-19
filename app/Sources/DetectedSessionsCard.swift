import SwiftUI

/// Lists Google Colab notebooks/runtimes already active on the user's account so they can be
/// reused in one click (no duplicate allocation → no "Allocation refused") or released.
struct DetectedSessionsCard: View {
    @Environment(\.colorScheme) private var scheme
    let controller: StudioController
    var showWhenEmpty: Bool = true

    private var lang: String { controller.lang }
    private var sessions: [DetectedColabSessionInfo] { controller.status?.detectedSessions ?? [] }
    private var activeName: String? { controller.status?.sessionName }
    private var runtimeBusy: Bool {
        let s = controller.status?.state
        return s == "running" || s == "starting"
    }

    var body: some View {
        if sessions.isEmpty && !showWhenEmpty {
            EmptyView()
        } else {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 10) {
                    Image(systemName: "rectangle.stack.badge.person.crop")
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundStyle(StudioPalette.accent(scheme))
                    Text(L10n.t("colab.detected.title", lang))
                        .font(.system(size: 13.5, weight: .bold))
                    if !sessions.isEmpty {
                        Text("\(sessions.count)")
                            .font(.system(size: 11, weight: .bold).monospacedDigit())
                            .padding(.horizontal, 7)
                            .padding(.vertical, 2)
                            .background(StudioPalette.accent(scheme).opacity(0.18), in: Capsule())
                    }
                    Spacer()
                    Button {
                        Task { await controller.refreshColabSessions() }
                    } label: {
                        Label(L10n.t("colab.detected.check", lang), systemImage: "arrow.triangle.2.circlepath")
                    }
                    .buttonStyle(StudioPrimaryButtonStyle())
                }

                Text(sessions.isEmpty ? L10n.t("colab.detected.none", lang) : L10n.t("colab.detected.body", lang))
                    .font(.system(size: 11.5))
                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
                    .fixedSize(horizontal: false, vertical: true)

                ForEach(sessions) { s in
                    row(s)
                }
            }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .studioPlate(radius: 12)
        }
    }

    private func row(_ s: DetectedColabSessionInfo) -> some View {
        let isActive = activeName != nil && (activeName == s.name)
        return HStack(spacing: 10) {
            Text(s.gpu)
                .font(.system(size: 12, weight: .heavy, design: .rounded))
                .frame(width: 52, height: 30)
                .background(StudioPalette.successInk(scheme).opacity(0.16), in: RoundedRectangle(cornerRadius: 7, style: .continuous))
                .foregroundStyle(StudioPalette.successInk(scheme))
            VStack(alignment: .leading, spacing: 2) {
                Text(s.tracked ? s.name : L10n.t("colab.detected.orphan", lang))
                    .font(.system(size: 12.5, weight: .semibold))
                Text("\(s.endpoint) · \(s.shape)")
                    .font(.system(size: 10.5, design: .monospaced))
                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .textSelection(.enabled)
            }
            Spacer()
            if isActive {
                Label(lang == "fr" ? "Connecté" : "Connected", systemImage: "checkmark.circle.fill")
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundStyle(StudioPalette.successInk(scheme))
            } else {
                Button {
                    Task { await controller.attachColabSession(s.endpoint) }
                } label: {
                    Label(L10n.t("colab.detected.attach", lang), systemImage: "link")
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                .disabled(runtimeBusy)
            }
            Button {
                Task { await controller.releaseColabSession(s.endpoint) }
            } label: {
                Label(L10n.t("colab.detected.release", lang), systemImage: "power")
            }
            .buttonStyle(StudioDangerButtonStyle())
        }
        .padding(9)
        .studioPlate(StudioPalette.elevated(scheme).opacity(0.45), radius: 10)
    }
}
