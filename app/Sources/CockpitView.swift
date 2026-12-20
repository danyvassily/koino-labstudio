import SwiftUI

struct CockpitView: View {
    @Environment(\.colorScheme) private var scheme
    let controller: StudioController

    private var lang: String { controller.lang }

    var body: some View {
        Group {
            if controller.showOnboarding {
                OnboardingWizardView(controller: controller)
            } else {
                VStack(spacing: 0) {
                    topNavigationBar
                    StudioRule()

                    if let err = controller.taskError {
                        banner(err, color: StudioPalette.failureInk(scheme)) {
                            controller.taskError = nil
                        }
                    } else if let toast = controller.toastMessage {
                        banner(toast, color: StudioPalette.successInk(scheme)) {
                            controller.toastMessage = nil
                        }
                    }

                    Group {
                        switch controller.activeTab {
                        case .gateway: GatewayView(controller: controller)
                        case .lab: PerformanceView(controller: controller)
                        case .hardware: ModelsAndHardwareView(controller: controller)
                        case .connectors: ConnectorsView(controller: controller)
                        case .system: SystemView(controller: controller)
                        }
                    }
                    .padding(.horizontal, 26)
                    .padding(.vertical, 18)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                }
            }
        }
        .frame(minWidth: 920, idealWidth: 980, minHeight: 620, idealHeight: 670)
        .background(StudioPalette.canvas(scheme))
        .foregroundStyle(StudioPalette.inkPrimary(scheme))
        .preferredColorScheme(controller.preferredColorScheme)
    }

    private var topNavigationBar: some View {
        HStack(spacing: 0) {
            HStack(spacing: 10) {
                StudioBrandIconView(size: 26)
                Text("KOINO labstudio")
                    .font(.system(size: 16.5, weight: .bold))
            }

            Spacer()

            HStack(spacing: 6) {
                ForEach(CockpitTab.allCases) { tab in
                    let isSelected = controller.activeTab == tab
                    Button {
                        controller.activeTab = tab
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: tab.symbol)
                            Text(tab.title(lang))
                        }
                        .font(.system(size: 13, weight: .semibold))
                        .padding(.horizontal, 9)
                        .frame(height: 33)
                        .foregroundStyle(isSelected ? StudioPalette.accent(scheme) : StudioPalette.inkSecondary(scheme))
                        .background(
                            isSelected ? StudioPalette.accent(scheme).opacity(0.14) : Color.clear,
                            in: RoundedRectangle(cornerRadius: 9, style: .continuous)
                        )
                    }
                    .buttonStyle(.plain)
                }
            }

            Spacer()

            HStack(spacing: 8) {
                Button(lang == "fr" ? "FR" : "EN") {
                    Task { await controller.updateConfig(["language": lang == "fr" ? "en" : "fr"]) }
                }
                .buttonStyle(StudioPrimaryButtonStyle())

                Button {
                    Task { await controller.refresh() }
                } label: {
                    Image(systemName: "arrow.clockwise")
                }
                .buttonStyle(StudioPrimaryButtonStyle())
            }
        }
        .padding(.horizontal, 24)
        .padding(.vertical, 12)
        .background(StudioPalette.surface(scheme))
    }

    private func banner(_ message: String, color: Color, dismiss: @escaping () -> Void) -> some View {
        HStack(spacing: 8) {
            Circle().fill(color).frame(width: 8, height: 8)
            Text(message).font(.system(size: 12.5, weight: .semibold)).foregroundStyle(color)
            Spacer()
            Button(action: dismiss) {
                Image(systemName: "xmark")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundStyle(color)
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 8)
        .background(color.opacity(0.12))
    }
}
