import SwiftUI

struct ConnectorsView: View {
    @Environment(\.colorScheme) private var scheme
    let controller: StudioController
    @State private var mcpUrlDraft: String = ""

    private var lang: String { controller.lang }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                HStack {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(lang == "fr" ? "Connecteurs Agents IA & MCP" : "AI Agent Connectors & Local Gateways")
                            .font(.system(size: 22, weight: .bold))
                        Text(L10n.t("conn.explain", lang))
                            .font(.system(size: 12.5))
                            .foregroundStyle(StudioPalette.inkSecondary(scheme))
                    }
                    Spacer()
                    Button(L10n.t("conn.reveal", lang)) {
                        Task { await controller.copyLocalGatewayKey() }
                    }
                    .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                }

                HStack(spacing: 12) {
                    endpointPill("OpenAI LLM", controller.status?.gatewayUrl ?? "http://127.0.0.1:18080/v1")
                    endpointPill("TTS Audio", controller.status?.ttsUrl ?? "http://127.0.0.1:18081/v1")
                    endpointPill("Local Key", controller.status?.gatewayKeyPreview ?? "sk-koino-••••")
                }

                ApiKeysView(controller: controller)

                VStack(alignment: .leading, spacing: 10) {
                    HStack(spacing: 8) {
                        Image(systemName: "sparkles")
                            .foregroundStyle(StudioPalette.accent(scheme))
                        Text(L10n.t("conn.ai.title", lang))
                            .font(.system(size: 14, weight: .bold))
                    }
                    Text(L10n.t("conn.ai.body", lang))
                        .font(.system(size: 12))
                        .foregroundStyle(StudioPalette.inkSecondary(scheme))
                    HStack(spacing: 10) {
                        Button(L10n.t("conn.ai.hermes", lang)) {
                            controller.copyText(controller.buildAiConnectPrompt(target: "hermes"))
                        }
                        .buttonStyle(StudioPrimaryButtonStyle(prominent: true))

                        Button(L10n.t("conn.ai.claude", lang)) {
                            controller.copyText(controller.buildAiConnectPrompt(target: "claude"))
                        }
                        .buttonStyle(StudioPrimaryButtonStyle())

                        Button(L10n.t("conn.ai.universal", lang)) {
                            controller.copyText(controller.buildAiConnectPrompt(target: "codex"))
                        }
                        .buttonStyle(StudioPrimaryButtonStyle())
                    }
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .studioPlate(StudioPalette.accent(scheme).opacity(0.08), border: StudioPalette.accent(scheme).opacity(0.32), radius: 12)

                ForEach(controller.status?.connectors ?? []) { c in
                    VStack(alignment: .leading, spacing: 8) {
                        HStack {
                            Text(c.name).font(.system(size: 15, weight: .bold))
                            StudioStatusPill(text: c.statusLabel, color: c.ready ? StudioPalette.successInk(scheme) : StudioPalette.warningInk(scheme))
                            Spacer()
                            Text(c.endpoint)
                                .font(.system(size: 11.5, design: .monospaced))
                                .foregroundStyle(StudioPalette.inkSecondary(scheme))
                            Button(L10n.t("conn.copy", lang)) {
                                controller.copyText(c.snippet)
                            }
                            .buttonStyle(StudioPrimaryButtonStyle())
                            if c.canAutoConfigure {
                                Button(L10n.t("conn.apply", lang)) {
                                    Task { await controller.applyConnector(c.id) }
                                }
                                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                            }
                        }

                        Text(c.summary(lang))
                            .font(.system(size: 12))
                            .foregroundStyle(StudioPalette.inkSecondary(scheme))

                        Text(c.snippet)
                            .font(.system(size: 11, design: .monospaced))
                            .textSelection(.enabled)
                            .padding(10)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(StudioPalette.controlField(scheme), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                            .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(StudioPalette.border(scheme), lineWidth: 1))

                        if c.id == "chatgpt" {
                            HStack(spacing: 8) {
                                TextField("https://your-mcp-tunnel.example.com/mcp", text: $mcpUrlDraft)
                                    .textFieldStyle(.roundedBorder)
                                Button(L10n.t("sys.save", lang)) {
                                    Task { await controller.updateConfig(["remote_mcp_url": mcpUrlDraft]) }
                                }
                                .buttonStyle(StudioPrimaryButtonStyle())
                            }
                        }
                    }
                    .padding(14)
                    .studioPlate(radius: 12)
                }
            }
        }
        .onAppear {
            mcpUrlDraft = controller.status?.config.remoteMcpUrl ?? ""
        }
    }

    private func endpointPill(_ label: String, _ value: String) -> some View {
        HStack(spacing: 6) {
            Text(label).font(.system(size: 11, weight: .semibold)).foregroundStyle(StudioPalette.inkSecondary(scheme))
            Text(value).font(.system(size: 11.5, design: .monospaced)).textSelection(.enabled)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .studioPlate(radius: 9)
    }
}
