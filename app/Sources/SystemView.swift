import SwiftUI

struct SystemView: View {
    @Environment(\.colorScheme) private var scheme
    let controller: StudioController
    @State private var hfTokenInput: String = ""

    private var lang: String { controller.lang }
    private var st: StudioStatus? { controller.status }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                Text(L10n.t("sys.title", lang))
                    .font(.system(size: 22, weight: .bold))

                VStack(spacing: 12) {
                    HStack {
                        VStack(alignment: .leading, spacing: 3) {
                            Text(L10n.t("sys.launchd", lang)).font(.system(size: 14, weight: .semibold))
                            Text(lang == "fr"
                                ? "Démarre le démon local sans allouer aucun GPU tant qu'aucune requête n'arrive."
                                : "Starts the local daemon quietly at login with 0.00/hr GPU usage until needed.")
                                .font(.system(size: 12))
                                .foregroundStyle(StudioPalette.inkSecondary(scheme))
                        }
                        Spacer()
                        Toggle("", isOn: Binding(
                            get: { st?.launchdAutostart ?? false },
                            set: { v in Task { await controller.setLaunchdAutostart(v) } }
                        ))
                        .labelsHidden()
                        .toggleStyle(.switch)
                    }

                    StudioRule()

                    HStack {
                        Text(L10n.t("sys.lang", lang)).font(.system(size: 13.5, weight: .semibold))
                        Spacer()
                        Picker("Language", selection: Binding(
                            get: { st?.config.language ?? "en" },
                            set: { l in Task { await controller.updateConfig(["language": l]) } }
                        )) {
                            Text("English").tag("en")
                            Text("Français").tag("fr")
                        }
                        .labelsHidden()
                        .frame(width: 140)
                    }

                    HStack {
                        Text(L10n.t("sys.theme", lang)).font(.system(size: 13.5, weight: .semibold))
                        Spacer()
                        Picker("Theme", selection: Binding(
                            get: { st?.config.appearanceMode ?? "system" },
                            set: { a in Task { await controller.updateConfig(["appearance_mode": a]) } }
                        )) {
                            Text(lang == "fr" ? "Système" : "System").tag("system")
                            Text(lang == "fr" ? "Sombre" : "Dark").tag("dark")
                            Text(lang == "fr" ? "Clair" : "Light").tag("light")
                        }
                        .labelsHidden()
                        .frame(width: 140)
                    }

                    StudioRule()

                    HStack {
                        Text(L10n.t("sys.idle", lang)).font(.system(size: 13.5, weight: .semibold))
                        Spacer()
                        Picker("Idle Timeout", selection: Binding(
                            get: { st?.config.idleTimeoutSeconds ?? 1200 },
                            set: { secs in Task { await controller.updateConfig(["idle_timeout_seconds": secs]) } }
                        )) {
                            Text("10 min").tag(600)
                            Text("20 min").tag(1200)
                            Text("30 min").tag(1800)
                            Text("60 min").tag(3600)
                        }
                        .labelsHidden()
                        .frame(width: 140)
                    }

                    HStack {
                        Text(L10n.t("sys.wake", lang)).font(.system(size: 13.5, weight: .semibold))
                        Spacer()
                        Toggle("", isOn: Binding(
                            get: { st?.config.autoWake ?? true },
                            set: { v in Task { await controller.updateConfig(["auto_wake": v]) } }
                        ))
                        .labelsHidden()
                        .toggleStyle(.switch)
                    }
                }
                .padding(14)
                .studioPlate(radius: 12)

                VStack(alignment: .leading, spacing: 10) {
                    Text(lang == "fr" ? "Compte Google Colab & Outils officiels" : "Google Colab Account & Official Tools")
                        .font(.system(size: 14, weight: .bold))
                    HStack(spacing: 10) {
                        Button(L10n.t("auth.signin", lang)) {
                            Task { await controller.triggerGoogleAuth() }
                        }
                        .buttonStyle(StudioPrimaryButtonStyle(prominent: true))

                        Button(L10n.t("auth.install", lang)) {
                            Task { await controller.installColabTools() }
                        }
                        .buttonStyle(StudioPrimaryButtonStyle())

                        Button(L10n.t("auth.billing", lang)) {
                            Task { await controller.openColabBilling() }
                        }
                        .buttonStyle(StudioPrimaryButtonStyle())

                        Button(L10n.t("auth.signout", lang)) {
                            Task { await controller.googleLogout() }
                        }
                        .buttonStyle(StudioPrimaryButtonStyle())

                        Spacer()

                        Button(L10n.t("sys.rerun", lang)) {
                            controller.onboardingStep = 1
                            controller.showOnboarding = true
                        }
                        .buttonStyle(StudioPrimaryButtonStyle())
                    }
                }
                .padding(14)
                .studioPlate(radius: 12)

                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text(L10n.t("sys.hf", lang)).font(.system(size: 14, weight: .bold))
                        Spacer()
                        StudioStatusPill(
                            text: (st?.prerequisites.hfTokenPresent ?? false) ? "Vault 0600 OK" : "Optional",
                            color: (st?.prerequisites.hfTokenPresent ?? false) ? StudioPalette.successInk(scheme) : StudioPalette.inkSecondary(scheme)
                        )
                    }
                    HStack(spacing: 8) {
                        SecureField("hf_...", text: $hfTokenInput)
                            .textFieldStyle(.roundedBorder)
                        Button(L10n.t("sys.save", lang)) {
                            let val = hfTokenInput
                            hfTokenInput = ""
                            Task { await controller.saveHfToken(val) }
                        }
                        .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                        if st?.prerequisites.hfTokenPresent == true {
                            Button(lang == "fr" ? "Effacer" : "Remove") {
                                Task { await controller.deleteHfToken() }
                            }
                            .buttonStyle(StudioDangerButtonStyle())
                        }
                    }
                }
                .padding(14)
                .studioPlate(radius: 12)

                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        Label(L10n.t("sys.perm.title", lang), systemImage: "checkmark.shield.fill")
                            .font(.system(size: 14, weight: .bold))
                            .foregroundStyle(StudioPalette.accent(scheme))
                        Spacer()
                    }
                    Text(L10n.t("sys.perm.body", lang))
                        .font(.system(size: 12))
                        .foregroundStyle(StudioPalette.inkSecondary(scheme))
                    HStack(spacing: 12) {
                        StudioStatusPill(
                            text: (st?.prerequisites.secretVaultReady ?? true) ? "Vault 0600" : "Vault",
                            color: StudioPalette.successInk(scheme)
                        )
                        StudioStatusPill(
                            text: (st?.prerequisites.sshKeyReady ?? false) ? "SSH Ed25519" : "SSH pending",
                            color: (st?.prerequisites.sshKeyReady ?? false) ? StudioPalette.successInk(scheme) : StudioPalette.warningInk(scheme)
                        )
                        StudioStatusPill(
                            text: (st?.prerequisites.googleAuthenticated ?? false) ? "Google OAuth OK" : "Google Auth pending",
                            color: (st?.prerequisites.googleAuthenticated ?? false) ? StudioPalette.successInk(scheme) : StudioPalette.warningInk(scheme)
                        )
                    }
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .studioPlate(radius: 12)

                VStack(alignment: .leading, spacing: 6) {
                    Text(lang == "fr" ? "Journal récent (secrets masqués)" : "Recent Sanitized Logs")
                        .font(.system(size: 13.5, weight: .bold))
                    ForEach((st?.logs ?? []).suffix(8).reversed()) { log in
                        HStack(alignment: .top, spacing: 8) {
                            Text(log.ts).font(.system(size: 11, design: .monospaced)).foregroundStyle(StudioPalette.inkSecondary(scheme))
                            Text(log.message).font(.system(size: 11.5)).lineLimit(2)
                        }
                    }
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .studioPlate(radius: 12)
            }
        }
    }
}
