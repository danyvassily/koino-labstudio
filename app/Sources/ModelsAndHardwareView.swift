import SwiftUI

struct ModelsAndHardwareView: View {
    @Environment(\.colorScheme) private var scheme
    let controller: StudioController
    @State private var showAdvisor: Bool = false

    private var lang: String { controller.lang }
    private var cfg: DaemonConfig? { controller.status?.config }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                gpuAndMemorySection
                ModelHubBrowserView(controller: controller, isOnboarding: false)
            }
        }
        .sheet(isPresented: $showAdvisor) {
            ConfigAdvisorView(controller: controller)
        }
    }

    private var gpuAndMemorySection: some View {
        let gpus = controller.status?.gpus ?? []
        let fit = controller.status?.vramFit
        return VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text(lang == "fr" ? "Carte graphique & Mémoire Colab" : "GPU, RAM & Runtime Parameters")
                    .font(.system(size: 20, weight: .bold))
                Spacer()
                Button {
                    showAdvisor = true
                } label: {
                    Label(L10n.t("advisor.cta", lang), systemImage: "sparkles")
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                Picker("Mode", selection: Binding(
                    get: { cfg?.executionMode ?? "colab" },
                    set: { m in Task { await controller.updateConfig(["execution_mode": m]) } }
                )) {
                    Text(L10n.t("hw.mode.colab", lang)).tag("colab")
                    Text(L10n.t("hw.mode.mac", lang)).tag("mac_local")
                }
                .labelsHidden()
                .frame(width: 240)
            }

            if cfg?.executionMode != "mac_local" {
                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible())], spacing: 10) {
                    ForEach(gpus) { gpu in
                        let selected = cfg?.gpuType.caseInsensitiveCompare(gpu.id) == .orderedSame
                        Button {
                            Task { await controller.updateConfig(["gpu_type": gpu.id]) }
                        } label: {
                            VStack(alignment: .leading, spacing: 4) {
                                HStack {
                                    Text(gpu.label).font(.system(size: 13, weight: .bold))
                                    Spacer()
                                    Text(gpu.tier).font(.system(size: 10.5, weight: .semibold)).foregroundStyle(StudioPalette.accent(scheme))
                                }
                                Text(gpu.description(lang))
                                    .font(.system(size: 11))
                                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
                                    .lineLimit(2)
                            }
                            .padding(10)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(selected ? StudioPalette.accent(scheme).opacity(0.14) : StudioPalette.surface(scheme), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                            .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(selected ? StudioPalette.accent(scheme) : StudioPalette.border(scheme), lineWidth: selected ? 1.5 : 1))
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            HStack(spacing: 16) {
                HStack(spacing: 8) {
                    Text(L10n.t("loc.ctx", lang)).font(.system(size: 12.5, weight: .semibold))
                    Picker("Ctx", selection: Binding(
                        get: { cfg?.contextLength ?? 32768 },
                        set: { v in Task { await controller.updateConfig(["context_length": v]) } }
                    )) {
                        Text("8K").tag(8192)
                        Text("16K").tag(16384)
                        Text("32K").tag(32768)
                        Text("64K").tag(65536)
                        Text("128K").tag(131072)
                    }
                    .labelsHidden()
                    .frame(width: 95)
                }

                Toggle(L10n.t("hw.highram", lang), isOn: Binding(
                    get: { cfg?.highMem ?? false },
                    set: { v in Task { await controller.updateConfig(["high_mem": v]) } }
                ))
                .toggleStyle(.switch)
                .font(.system(size: 12.5))

                Toggle(L10n.t("hw.tts", lang), isOn: Binding(
                    get: { cfg?.enableTts ?? false },
                    set: { v in Task { await controller.updateConfig(["enable_tts": v]) } }
                ))
                .toggleStyle(.switch)
                .font(.system(size: 12.5))

                Spacer()
            }
            .padding(12)
            .studioPlate(radius: 11)

            if cfg?.executionMode != "mac_local" {
                Toggle(L10n.t("hw.drivecache", lang), isOn: Binding(
                    get: { cfg?.useDriveCache ?? false },
                    set: { v in Task { await controller.updateConfig(["use_drive_cache": v]) } }
                ))
                .toggleStyle(.switch)
                .font(.system(size: 12.5))
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .frame(maxWidth: .infinity, alignment: .leading)
                .studioPlate(radius: 10)
            }

            if let fit {
                let col: Color = fit.status == "ok" ? StudioPalette.successInk(scheme) : (fit.status == "tight" ? StudioPalette.warningInk(scheme) : StudioPalette.failureInk(scheme))
                HStack(spacing: 8) {
                    Circle().fill(col).frame(width: 8, height: 8)
                    Text(fit.message(lang)).font(.system(size: 12, weight: .semibold)).foregroundStyle(col)
                    Spacer()
                }
                .padding(10)
                .background(col.opacity(0.11), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
            }
        }
        .padding(14)
        .studioPlate(radius: 13)
    }
}
