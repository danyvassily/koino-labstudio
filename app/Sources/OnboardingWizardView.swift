import SwiftUI

struct OnboardingWizardView: View {
    @Environment(\.colorScheme) private var scheme
    let controller: StudioController

    @State private var modelQuery: String = ""
    @State private var sourceFilter: String = "all"
    @State private var sortOrder: String = "trending"
    @State private var ggufOnly: Bool = true
    @State private var customOllamaTag: String = ""
    @State private var hfTokenDraft: String = ""
    @State private var remoteMcpDraft: String = ""

    private var lang: String { controller.lang }

    var body: some View {
        VStack(spacing: 0) {
            wizardHeader
            StudioRule()

            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    switch controller.onboardingStep {
                    case 1: step1Welcome
                    case 2: step2GoogleAuth
                    case 3: step3GpuMemoryPython
                    case 4: step4AllModels
                    default: step5Connectors
                    }
                }
                .padding(24)
            }

            StudioRule()
            wizardFooter
        }
        .background(StudioPalette.canvas(scheme))
        .onAppear {
            remoteMcpDraft = controller.status?.config.remoteMcpUrl ?? ""
            if controller.catalogItems.isEmpty {
                Task { await controller.searchCatalog(query: modelQuery, source: sourceFilter, ggufOnly: ggufOnly, sort: sortOrder) }
            }
        }
        .onChange(of: sourceFilter) { _, newSource in
            Task { await controller.searchCatalog(query: modelQuery, source: newSource, ggufOnly: ggufOnly, sort: sortOrder) }
        }
        .onChange(of: ggufOnly) { _, newGguf in
            Task { await controller.searchCatalog(query: modelQuery, source: sourceFilter, ggufOnly: newGguf, sort: sortOrder) }
        }
        .onChange(of: sortOrder) { _, newSort in
            Task { await controller.searchCatalog(query: modelQuery, source: sourceFilter, ggufOnly: ggufOnly, sort: newSort) }
        }
    }

    private var wizardHeader: some View {
        VStack(spacing: 12) {
            HStack(spacing: 12) {
                StudioBrandIconView(size: 30)
                VStack(alignment: .leading, spacing: 2) {
                    Text(L10n.t("onb.title", lang))
                        .font(.system(size: 16.5, weight: .bold))
                    Text("MIT Open Source · Google Colab + Hugging Face + Ollama + MCP")
                        .font(.system(size: 12))
                        .foregroundStyle(StudioPalette.inkSecondary(scheme))
                }
                Spacer()
                languageSegmentedPicker
            }

            HStack(spacing: 8) {
                stepChip(1, L10n.t("onb.step1", lang))
                stepChip(2, L10n.t("onb.step2", lang))
                stepChip(3, L10n.t("onb.step3", lang))
                stepChip(4, L10n.t("onb.step4", lang))
                stepChip(5, L10n.t("onb.step5", lang))
            }
        }
        .padding(.horizontal, 24)
        .padding(.vertical, 14)
        .background(StudioPalette.surface(scheme))
    }

    private var languageSegmentedPicker: some View {
        HStack(spacing: 4) {
            langButton("EN", code: "en")
            langButton("FR", code: "fr")
        }
        .padding(3)
        .background(StudioPalette.elevated(scheme), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
    }

    private func langButton(_ label: String, code: String) -> some View {
        let active = lang == code
        return Button(label) {
            Task { await controller.updateConfig(["language": code]) }
        }
        .buttonStyle(.plain)
        .font(.system(size: 12, weight: .bold))
        .padding(.horizontal, 10)
        .padding(.vertical, 5)
        .foregroundStyle(active ? (scheme == .light ? .white : StudioPalette.hex(0x101115)) : StudioPalette.inkSecondary(scheme))
        .background(active ? StudioPalette.accent(scheme) : Color.clear, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
    }

    private func stepChip(_ idx: Int, _ title: String) -> some View {
        let current = controller.onboardingStep == idx
        let done = controller.onboardingStep > idx
        return Button {
            controller.onboardingStep = idx
        } label: {
            HStack(spacing: 6) {
                if done {
                    Image(systemName: "checkmark.circle.fill")
                        .foregroundStyle(StudioPalette.successInk(scheme))
                }
                Text(title)
                    .lineLimit(1)
            }
            .font(.system(size: 12, weight: current ? .bold : .semibold))
            .frame(maxWidth: .infinity)
            .padding(.vertical, 7)
            .padding(.horizontal, 8)
            .foregroundStyle(current ? StudioPalette.accent(scheme) : StudioPalette.inkSecondary(scheme))
            .background(
                current ? StudioPalette.accent(scheme).opacity(0.15) : StudioPalette.elevated(scheme).opacity(0.55),
                in: RoundedRectangle(cornerRadius: 8, style: .continuous)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .strokeBorder(current ? StudioPalette.accent(scheme).opacity(0.5) : Color.clear, lineWidth: 1)
            )
        }
        .buttonStyle(.plain)
    }

    private var step1Welcome: some View {
        HStack(alignment: .top, spacing: 20) {
            StudioBrandLogoBanner()
                .frame(width: 280)

            VStack(alignment: .leading, spacing: 14) {
                Text("KOINO labstudio")
                    .font(.system(size: 26, weight: .bold))
                Text(L10n.t("onb.welcome.sub", lang))
                    .font(.system(size: 14))
                    .foregroundStyle(StudioPalette.inkSecondary(scheme))

                VStack(alignment: .leading, spacing: 8) {
                    Label(L10n.t("onb.how.title", lang), systemImage: "sparkles")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundStyle(StudioPalette.accent(scheme))
                    Text(L10n.t("onb.how.body", lang))
                        .font(.system(size: 12.5))
                        .lineSpacing(4)
                        .foregroundStyle(StudioPalette.inkPrimary(scheme))
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .studioPlate(StudioPalette.elevated(scheme).opacity(0.45), radius: 12)
            }
        }
    }

    private var step2GoogleAuth: some View {
        let p = controller.status?.prerequisites
        return VStack(alignment: .leading, spacing: 16) {
            explainCard(
                icon: "person.badge.key.fill",
                title: lang == "fr" ? "Connexion officielle Google Colab (zéro script manuel)" : "Official Google Colab OAuth (zero manual notebook code)",
                body: L10n.t("auth.explain", lang)
            )

            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 12) {
                prereqTile(
                    title: "googlecolab/google-colab-cli",
                    ok: p?.colabCliInstalled ?? false,
                    detail: (p?.colabCliVersion.isEmpty == false) ? (p?.colabCliVersion ?? "") : "Official Colab CLI"
                )
                prereqTile(
                    title: "googlecolab/colab-mcp",
                    ok: p?.colabMcpInstalled ?? false,
                    detail: "Official MCP Server"
                )
                prereqTile(
                    title: lang == "fr" ? "Compte Google Colab (OAuth)" : "Google Colab Account (OAuth)",
                    ok: p?.googleAuthenticated ?? false,
                    detail: controller.status?.balance.map { String(format: "%.2f %@", $0, L10n.t("metric.units", lang)) } ?? (lang == "fr" ? "Connexion requise" : "Sign-in needed")
                )
                prereqTile(
                    title: "OpenSSH & Local Runtime",
                    ok: p?.sshInstalled ?? true,
                    detail: p?.ollamaInstalled == true ? "Ollama detected too" : "Ready for Colab tunnels"
                )
            }

            HStack(spacing: 10) {
                Button {
                    Task { await controller.installColabTools() }
                } label: {
                    Label(L10n.t("auth.install", lang), systemImage: "arrow.down.circle.fill")
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: !(p?.colabCliInstalled ?? false)))

                Button {
                    Task { await controller.triggerGoogleAuth() }
                } label: {
                    Label(L10n.t("auth.signin", lang), systemImage: "person.crop.circle.badge.checkmark")
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: p?.colabCliInstalled == true && !(p?.googleAuthenticated ?? false)))

                Button {
                    Task { await controller.openColabBilling() }
                } label: {
                    Label(L10n.t("auth.billing", lang), systemImage: "creditcard")
                }
                .buttonStyle(StudioPrimaryButtonStyle())

                Button {
                    Task { await controller.openColabNotebook() }
                } label: {
                    Label(L10n.t("gateway.open.notebook", lang), systemImage: "safari")
                }
                .buttonStyle(StudioPrimaryButtonStyle())

                Spacer()

                Button {
                    Task { await controller.refreshPrerequisites() }
                } label: {
                    Image(systemName: "arrow.clockwise")
                }
                .buttonStyle(StudioPrimaryButtonStyle())
            }

            if let installTask = controller.status?.tasks.first(where: { $0.kind == "onboarding_install" }) {
                HStack(spacing: 10) {
                    if installTask.status == "running" {
                        ProgressView().controlSize(.small)
                    }
                    Text("\(installTask.title) — \(installTask.steps.map { "\($0.title): \($0.detail)" }.joined(separator: " · "))")
                        .font(.system(size: 12))
                        .foregroundStyle(StudioPalette.inkSecondary(scheme))
                }
                .padding(10)
                .studioPlate(radius: 10)
            }

            explainCard(
                icon: "checkmark.shield.fill",
                title: L10n.t("auth.macos.title", lang),
                body: L10n.t("auth.macos.body", lang)
            )
        }
    }

    private var step3GpuMemoryPython: some View {
        let cfg = controller.status?.config
        let gpus = controller.status?.gpus ?? []
        let fit = controller.status?.vramFit

        return VStack(alignment: .leading, spacing: 14) {
            explainCard(
                icon: "cpu.fill",
                title: lang == "fr" ? "Environnement Python & CUDA entièrement automatisé" : "100% Automated Python & CUDA Setup",
                body: L10n.t("hw.explain", lang)
            )

            HStack(spacing: 10) {
                modeCard(title: L10n.t("hw.mode.colab", lang), icon: "cloud.fill", selected: cfg?.executionMode != "mac_local") {
                    Task { await controller.updateConfig(["execution_mode": "colab"]) }
                }
                modeCard(title: L10n.t("hw.mode.mac", lang), icon: "laptopcomputer", selected: cfg?.executionMode == "mac_local") {
                    Task { await controller.updateConfig(["execution_mode": "mac_local"]) }
                }
            }

            if cfg?.executionMode != "mac_local" {
                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible())], spacing: 10) {
                    ForEach(gpus) { gpu in
                        let selected = cfg?.gpuType.caseInsensitiveCompare(gpu.id) == .orderedSame
                        Button {
                            Task { await controller.updateConfig(["gpu_type": gpu.id]) }
                        } label: {
                            VStack(alignment: .leading, spacing: 5) {
                                HStack {
                                    Text(gpu.label)
                                        .font(.system(size: 13, weight: .bold))
                                    Spacer()
                                    Text(gpu.tier)
                                        .font(.system(size: 10.5, weight: .semibold))
                                        .foregroundStyle(StudioPalette.accent(scheme))
                                }
                                Text(gpu.description(lang))
                                    .font(.system(size: 11.5))
                                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
                                    .lineLimit(2)
                                    .multilineTextAlignment(.leading)
                            }
                            .padding(11)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(
                                selected ? StudioPalette.accent(scheme).opacity(0.14) : StudioPalette.surface(scheme),
                                in: RoundedRectangle(cornerRadius: 11, style: .continuous)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: 11, style: .continuous)
                                    .strokeBorder(selected ? StudioPalette.accent(scheme) : StudioPalette.border(scheme), lineWidth: selected ? 1.5 : 1)
                            )
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            HStack(spacing: 14) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(lang == "fr" ? "Fenêtre de contexte" : "Context Window")
                        .font(.system(size: 12.5, weight: .semibold))
                    Picker("Context", selection: Binding(
                        get: { cfg?.contextLength ?? 32768 },
                        set: { val in Task { await controller.updateConfig(["context_length": val]) } }
                    )) {
                        Text("8K (8 192)").tag(8192)
                        Text("16K (16 384)").tag(16384)
                        Text("32K (32 768)").tag(32768)
                        Text("64K (65 536)").tag(65536)
                        Text("128K (131 072)").tag(131072)
                    }
                    .labelsHidden()
                    .frame(width: 150)
                }

                Toggle(L10n.t("hw.highram", lang), isOn: Binding(
                    get: { cfg?.highMem ?? false },
                    set: { val in Task { await controller.updateConfig(["high_mem": val]) } }
                ))
                .toggleStyle(.switch)
                .font(.system(size: 12.5))

                Toggle(L10n.t("hw.tts", lang), isOn: Binding(
                    get: { cfg?.enableTts ?? false },
                    set: { val in Task { await controller.updateConfig(["enable_tts": val]) } }
                ))
                .toggleStyle(.switch)
                .font(.system(size: 12.5))
            }
            .padding(12)
            .studioPlate(radius: 11)

            if cfg?.executionMode != "mac_local" {
                Toggle(L10n.t("hw.drivecache", lang), isOn: Binding(
                    get: { cfg?.useDriveCache ?? false },
                    set: { val in Task { await controller.updateConfig(["use_drive_cache": val]) } }
                ))
                .toggleStyle(.switch)
                .font(.system(size: 12.5))
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .frame(maxWidth: .infinity, alignment: .leading)
                .studioPlate(radius: 10)
            }

            if let fit {
                vramBanner(fit)
            }
        }
    }

    private func onbCompatColor(_ status: String) -> Color {
        switch status {
        case "gguf_ready": return StudioPalette.successInk(scheme)
        case "ollama_ready": return StudioPalette.accent(scheme)
        case "safetensors_needs_gguf": return StudioPalette.warningInk(scheme)
        default: return StudioPalette.failureInk(scheme)
        }
    }

    private func triggerOnbFindGguf(_ hint: String) {
        modelQuery = hint
        sourceFilter = "Hugging Face"
        ggufOnly = true
        Task { await controller.searchCatalog(query: hint, source: "Hugging Face", ggufOnly: true, sort: sortOrder) }
    }

    private var step4AllModels: some View {
        let cfg = controller.status?.config
        return VStack(alignment: .leading, spacing: 12) {
            explainCard(
                icon: "square.stack.3d.up.fill",
                title: lang == "fr" ? "Tous les modèles Hugging Face & Ollama (sans aucune limite)" : "ALL Hugging Face & Ollama Models (Unrestricted Access)",
                body: L10n.t("models.unrestricted", lang)
            )

            HStack(spacing: 8) {
                TextField(L10n.t("models.search.ph", lang), text: $modelQuery)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit {
                        Task { await controller.searchCatalog(query: modelQuery, source: sourceFilter, ggufOnly: ggufOnly, sort: sortOrder) }
                    }

                Picker("Source", selection: $sourceFilter) {
                    Text("All").tag("all")
                    Text("Hugging Face").tag("Hugging Face")
                    Text("Ollama").tag("Ollama")
                }
                .labelsHidden()
                .frame(width: 118)

                Picker("Sort", selection: $sortOrder) {
                    Text(L10n.t("models.sort.trending", lang)).tag("trending")
                    Text(L10n.t("models.sort.downloads", lang)).tag("downloads")
                    Text(L10n.t("models.sort.likes", lang)).tag("likes")
                    Text(L10n.t("models.sort.recent", lang)).tag("recent")
                }
                .labelsHidden()
                .frame(width: 118)

                Toggle(L10n.t("models.gguf.only", lang), isOn: $ggufOnly)
                    .font(.system(size: 12))

                Button(L10n.t("models.search.btn", lang)) {
                    Task { await controller.searchCatalog(query: modelQuery, source: sourceFilter, ggufOnly: ggufOnly, sort: sortOrder) }
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
            }

            HStack(spacing: 8) {
                TextField(lang == "fr" ? "Ou importer un repo/URL HF exact (ex: huihui-ai/Qwen3-14B-abliterated)" : "Or inspect ANY exact HF repo/URL", text: $customOllamaTag)
                    .textFieldStyle(.roundedBorder)
                Button(L10n.t("models.inspect", lang)) {
                    Task { await controller.inspectHfRepo(customOllamaTag) }
                }
                .buttonStyle(StudioPrimaryButtonStyle())
            }

            HStack(spacing: 6) {
                ForEach(["abliterated", "uncensored", "dolphin", "qwen3", "deepseek", "llama"], id: \.self) { tag in
                    Button(tag) {
                        modelQuery = tag
                        Task { await controller.searchCatalog(query: tag, source: sourceFilter, ggufOnly: ggufOnly, sort: sortOrder) }
                    }
                    .buttonStyle(.plain)
                    .font(.system(size: 11.5, weight: .semibold))
                    .padding(.horizontal, 9)
                    .padding(.vertical, 4)
                    .background(StudioPalette.elevated(scheme), in: Capsule())
                }
                Spacer()
                StudioStatusPill(
                    text: "\(controller.catalogItems.count) " + (lang == "fr" ? "modèles" : "models"),
                    color: StudioPalette.accent(scheme)
                )
                Text("\(lang == "fr" ? "Sélectionné" : "Selected"): \(cfg?.modelRepo ?? "—")")
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundStyle(StudioPalette.successInk(scheme))
                    .lineLimit(1)
            }

            if controller.catalogLoading {
                ProgressView().padding(.vertical, 8)
            } else {
                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 10) {
                    ForEach(controller.catalogItems) { item in
                        let compat = item.effectiveCompatStatus
                        VStack(alignment: .leading, spacing: 6) {
                            HStack {
                                Text(item.id)
                                    .font(.system(size: 12.5, weight: .bold))
                                    .lineLimit(1)
                                Spacer()
                                StudioStatusPill(text: item.compatLabel(lang), color: onbCompatColor(compat))
                            }
                            HStack(spacing: 8) {
                                Text(item.description)
                                    .font(.system(size: 11))
                                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
                                    .lineLimit(1)
                                Spacer()
                                if item.downloads > 0 || item.likes > 0 {
                                    Text(item.formattedPopularity)
                                        .font(.system(size: 10.5, design: .monospaced))
                                        .foregroundStyle(StudioPalette.inkSecondary(scheme))
                                        .fixedSize()
                                }
                            }
                            HStack(spacing: 8) {
                                if item.source == "Ollama" {
                                    Button(L10n.t("models.pull.ollama", lang)) {
                                        Task { await controller.pullOllamaModel(item.defaultFile) }
                                    }
                                    .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                                } else if compat == "gguf_ready" {
                                    Button(L10n.t("models.inspect", lang)) {
                                        Task { await controller.inspectHfRepo(item.id) }
                                    }
                                    .buttonStyle(StudioPrimaryButtonStyle())
                                    Button(L10n.t("models.use.colab", lang)) {
                                        let estGb = max(2.5, Double(item.estimatedBytes) / 1_000_000_000.0)
                                        Task {
                                            await controller.updateConfig([
                                                "model_source": "huggingface",
                                                "model_repo": item.id,
                                                "model_file": item.defaultFile,
                                                "model_alias": item.displayName,
                                                "model_vram_gb": estGb
                                            ])
                                        }
                                    }
                                    .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                                } else if compat == "safetensors_needs_gguf" {
                                    Button(L10n.t("models.inspect", lang)) {
                                        Task { await controller.inspectHfRepo(item.id) }
                                    }
                                    .buttonStyle(StudioPrimaryButtonStyle())
                                    Button(L10n.t("models.find.gguf", lang)) {
                                        triggerOnbFindGguf(item.ggufSearchHint ?? item.displayName)
                                    }
                                    .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                                } else {
                                    Text(L10n.t("models.incompatible.note", lang))
                                        .font(.system(size: 11))
                                        .foregroundStyle(StudioPalette.failureInk(scheme))
                                        .lineLimit(1)
                                }
                            }
                        }
                        .padding(10)
                        .studioPlate(radius: 10)
                    }
                }

                if controller.catalogHasMore {
                    HStack {
                        Spacer()
                        Button {
                            Task { await controller.searchCatalog(query: modelQuery, source: sourceFilter, ggufOnly: ggufOnly, sort: sortOrder, append: true) }
                        } label: {
                            if controller.catalogLoadingMore {
                                ProgressView().controlSize(.small)
                            } else {
                                Label(L10n.t("models.loadmore", lang), systemImage: "arrow.down.circle")
                            }
                        }
                        .buttonStyle(StudioPrimaryButtonStyle())
                        .disabled(controller.catalogLoadingMore)
                        Spacer()
                    }
                    .padding(.top, 4)
                }
            }

            if let repo = controller.inspectedRepo {
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text("\(repo.id) — \(repo.files.count) files")
                            .font(.system(size: 12.5, weight: .bold))
                        if let label = repo.compatLabel(lang) {
                            StudioStatusPill(text: label, color: onbCompatColor(repo.compatStatus ?? "gguf_ready"))
                        }
                        Spacer()
                    }
                    if repo.hasGguf == false {
                        HStack(spacing: 10) {
                            Text(L10n.t("models.noguf.banner", lang))
                                .font(.system(size: 12))
                                .foregroundStyle(StudioPalette.warningInk(scheme))
                            Spacer()
                            if let hint = repo.ggufSearchHint, !hint.isEmpty {
                                Button(L10n.t("models.find.gguf", lang)) {
                                    triggerOnbFindGguf(hint)
                                }
                                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                            }
                        }
                        .padding(8)
                        .background(StudioPalette.warningInk(scheme).opacity(0.11), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                    }
                    ForEach(repo.files) { f in
                        HStack {
                            Text(f.filename)
                                .font(.system(size: 11.5, design: .monospaced))
                                .lineLimit(1)
                            Text(f.quant)
                                .font(.system(size: 10.5, weight: .bold))
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(StudioPalette.elevated(scheme), in: Capsule())
                            Spacer()
                            Text(String(format: "%.2f GB", Double(f.size) / 1_073_741_824.0))
                                .font(.system(size: 11.5))
                                .foregroundStyle(StudioPalette.inkSecondary(scheme))
                            if f.runnableOnColab != false {
                                Button(L10n.t("models.use.colab", lang)) {
                                    let gb = max(1.5, Double(f.size) / 1_073_741_824.0)
                                    Task {
                                        await controller.updateConfig([
                                            "model_source": "huggingface",
                                            "model_repo": repo.id,
                                            "model_file": f.filename,
                                            "model_alias": repo.id.components(separatedBy: "/").last ?? "koino-llm",
                                            "model_vram_gb": gb
                                        ])
                                    }
                                }
                                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                            } else {
                                Text("Safetensors")
                                    .font(.system(size: 11))
                                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
                            }
                        }
                    }
                }
                .padding(12)
                .studioPlate(StudioPalette.elevated(scheme).opacity(0.5), radius: 10)
            }
        }
    }

    private var step5Connectors: some View {
        let connectors = controller.status?.connectors ?? []
        return VStack(alignment: .leading, spacing: 12) {
            explainCard(
                icon: "cable.connector",
                title: lang == "fr" ? "Connecter ChatGPT, Claude Code, Hermès Agent, Cursor & Antigravity" : "Connect ChatGPT, Claude Code, Hermes Agent, Cursor & Antigravity",
                body: L10n.t("conn.explain", lang)
            )

            HStack {
                Text("Gateway: \(controller.status?.gatewayUrl ?? "http://127.0.0.1:18080/v1") · Key: \(controller.status?.gatewayKeyPreview ?? "sk-koino-••••")")
                    .font(.system(size: 12, design: .monospaced))
                Spacer()
                Button(L10n.t("conn.reveal", lang)) {
                    Task { await controller.copyLocalGatewayKey() }
                }
                .buttonStyle(StudioPrimaryButtonStyle())
            }
            .padding(10)
            .studioPlate(radius: 10)

            ForEach(connectors) { c in
                HStack(alignment: .top, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        HStack(spacing: 8) {
                            Text(c.name)
                                .font(.system(size: 13.5, weight: .bold))
                            StudioStatusPill(text: c.statusLabel, color: c.ready ? StudioPalette.successInk(scheme) : StudioPalette.warningInk(scheme))
                        }
                        Text(c.summary(lang))
                            .font(.system(size: 11.5))
                            .foregroundStyle(StudioPalette.inkSecondary(scheme))
                    }
                    Spacer()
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
                .padding(12)
                .studioPlate(radius: 11)
            }
        }
    }

    private var wizardFooter: some View {
        HStack {
            if controller.onboardingStep > 1 {
                Button(L10n.t("onb.back", lang)) {
                    controller.onboardingStep -= 1
                }
                .buttonStyle(StudioPrimaryButtonStyle())
            } else {
                Button(L10n.t("onb.skip", lang)) {
                    Task {
                        await controller.updateConfig(["onboarding_completed": true])
                        controller.showOnboarding = false
                    }
                }
                .buttonStyle(StudioPrimaryButtonStyle())
            }

            Spacer()

            if controller.onboardingStep < 5 {
                Button(L10n.t("onb.next", lang)) {
                    controller.onboardingStep += 1
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
            } else {
                Button(L10n.t("onb.finish", lang)) {
                    Task {
                        await controller.updateConfig(["onboarding_completed": true])
                        controller.showOnboarding = false
                    }
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
            }
        }
        .padding(.horizontal, 24)
        .padding(.vertical, 14)
        .background(StudioPalette.surface(scheme))
    }

    private func explainCard(icon: String, title: String, body: String) -> some View {
        HStack(alignment: .top, spacing: 12) {
            Image(systemName: icon)
                .font(.system(size: 18, weight: .semibold))
                .foregroundStyle(StudioPalette.accent(scheme))
                .frame(width: 34, height: 34)
                .background(StudioPalette.accent(scheme).opacity(0.14), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
            VStack(alignment: .leading, spacing: 3) {
                Text(title).font(.system(size: 13.5, weight: .bold))
                Text(body).font(.system(size: 12)).foregroundStyle(StudioPalette.inkSecondary(scheme))
            }
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .studioPlate(radius: 12)
    }

    private func prereqTile(title: String, ok: Bool, detail: String) -> some View {
        HStack {
            Image(systemName: ok ? "checkmark.circle.fill" : "clock.badge.exclamationmark")
                .foregroundStyle(ok ? StudioPalette.successInk(scheme) : StudioPalette.warningInk(scheme))
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.system(size: 12.5, weight: .bold))
                Text(detail).font(.system(size: 11.5)).foregroundStyle(StudioPalette.inkSecondary(scheme))
            }
            Spacer()
        }
        .padding(11)
        .studioPlate(radius: 11)
    }

    private func modeCard(title: String, icon: String, selected: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: icon)
                Text(title).font(.system(size: 13, weight: .semibold))
                Spacer()
                if selected {
                    Image(systemName: "checkmark.circle.fill").foregroundStyle(StudioPalette.accent(scheme))
                }
            }
            .padding(12)
            .frame(maxWidth: .infinity)
            .background(selected ? StudioPalette.accent(scheme).opacity(0.14) : StudioPalette.surface(scheme), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(selected ? StudioPalette.accent(scheme) : StudioPalette.border(scheme), lineWidth: selected ? 1.5 : 1))
        }
        .buttonStyle(.plain)
    }

    private func vramBanner(_ fit: VramFitInfo) -> some View {
        let color: Color = switch fit.status {
        case "ok": StudioPalette.successInk(scheme)
        case "tight": StudioPalette.warningInk(scheme)
        default: StudioPalette.failureInk(scheme)
        }
        return HStack(spacing: 10) {
            Circle().fill(color).frame(width: 9, height: 9)
            Text(fit.message(lang))
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(color)
            Spacer()
        }
        .padding(11)
        .background(color.opacity(0.12), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(color.opacity(0.35), lineWidth: 1))
    }
}
