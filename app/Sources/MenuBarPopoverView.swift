import SwiftUI

struct MenuBarPopoverView: View {
    @Environment(\.openWindow) private var openWindow
    let controller: StudioController

    private var lang: String { controller.lang }
    private var st: StudioStatus? { controller.status }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                StudioBrandIconView(size: 22)
                Text("KOINO labstudio")
                    .font(.system(size: 14, weight: .bold))
                Spacer()
                Text(controller.isInferenceActive ? L10n.t("tel.busy", lang) : (st?.state.uppercased() ?? "OFFLINE"))
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(controller.isInferenceActive || st?.state == "running" ? .green : .secondary)
            }

            Divider()

            if let st {
                Text("\(st.modelLocation.modelAlias) · \(st.modelLocation.runtimeTarget)")
                    .font(.system(size: 12, weight: .semibold))
                    .lineLimit(1)
                Text(st.modelLocation.storagePath)
                    .font(.system(size: 10.5, design: .monospaced))
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Text("\(L10n.t("metric.tokens", lang)): \(st.telemetry.sessionCompletionTokens) (\(st.telemetry.totalCompletionTokens) total)")
                    .font(.system(size: 11.5))
            }

            HStack {
                Button {
                    openWindow(id: "cockpit")
                    NSApp.activate(ignoringOtherApps: true)
                } label: {
                    Label(lang == "fr" ? "Ouvrir KOINO labstudio" : "Open KOINO labstudio", systemImage: "macwindow")
                }
                .buttonStyle(.borderedProminent)

                Spacer()

                if st?.state == "running" {
                    Button(L10n.t("gateway.stop", lang)) {
                        Task { await controller.stopRuntime() }
                    }
                    .tint(.red)
                }
                Button(lang == "fr" ? "Quitter" : "Quit") {
                    NSApplication.shared.terminate(nil)
                }
                .font(.caption)
            }
        }
        .padding(14)
        .frame(width: 340)
    }
}
