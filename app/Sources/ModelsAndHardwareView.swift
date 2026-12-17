import SwiftUI

struct ModelsAndHardwareView: View {
    @Environment(\.colorScheme) private var scheme
    let controller: StudioController

    @State private var searchQuery: String = ""
    @State private var sourceFilter: String = "all"
    @State private var sortOrder: String = "trending"
    @State private var ggufOnly: Bool = true
    @State private var customRepoInput: String = ""
    @State private var customOllamaInput: String = ""

    private var lang: String { controller.lang }
    private var cfg: DaemonConfig? { controller.status?.config }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                gpuAndMemorySection
                unrestrictedHubSection
            }
        }
        .onAppear {
            if controller.catalogItems.isEmpty {
                Task { await controller.searchCatalog(query: searchQuery, source: sourceFilter, ggufOnly: ggufOnly, sort: sortOrder) }
            }
        }
        .onChange(of: sourceFilter) { _, newSource in
            Task { await controller.searchCatalog(query: searchQuery, source: newSource, ggufOnly: ggufOnly, sort: sortOrder) }
        }
        .onChange(of: ggufOnly) { _, newGguf in
            Task { await controller.searchCatalog(query: searchQuery, source: sourceFilter, ggufOnly: newGguf, sort: sortOrder) }
        }
        .onChange(of: sortOrder) { _, newSort in
            Task { await controller.searchCatalog(query: searchQuery, source: sourceFilter, ggufOnly: ggufOnly, sort: newSort) }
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

    private func compatColor(_ status: String) -> Color {
        switch status {
        case "gguf_ready": return StudioPalette.successInk(scheme)
        case "ollama_ready": return StudioPalette.accent(scheme)
        case "safetensors_needs_gguf": return StudioPalette.warningInk(scheme)
        default: return StudioPalette.failureInk(scheme)
        }
    }

    private func triggerFindGguf(_ hint: String) {
        searchQuery = hint
        sourceFilter = "Hugging Face"
        ggufOnly = true
        Task { await controller.searchCatalog(query: hint, source: "Hugging Face", ggufOnly: true, sort: sortOrder) }
    }

    private var unrestrictedHubSection: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                VStack(alignment: .leading, spacing: 3) {
                    Text(lang == "fr" ? "Catalogue libre Hugging Face & Ollama (100 % ouvert)" : "Open Hugging Face & Ollama Model Hub (Unrestricted)")
                        .font(.system(size: 18, weight: .bold))
                    Text(L10n.t("models.unrestricted", lang))
                        .font(.system(size: 12))
                        .foregroundStyle(StudioPalette.inkSecondary(scheme))
                }
                Spacer()
                StudioStatusPill(
                    text: "\(controller.catalogItems.count) " + (lang == "fr" ? "modèles" : "models"),
                    color: StudioPalette.accent(scheme)
                )
            }

            HStack(spacing: 8) {
                TextField(L10n.t("models.search.ph", lang), text: $searchQuery)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit {
                        Task { await controller.searchCatalog(query: searchQuery, source: sourceFilter, ggufOnly: ggufOnly, sort: sortOrder) }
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
                .frame(width: 120)

                Toggle(L10n.t("models.gguf.only", lang), isOn: $ggufOnly)
                    .font(.system(size: 12))

                Button(L10n.t("models.search.btn", lang)) {
                    Task { await controller.searchCatalog(query: searchQuery, source: sourceFilter, ggufOnly: ggufOnly, sort: sortOrder) }
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
            }

            HStack(spacing: 6) {
                ForEach(["abliterated", "uncensored", "dolphin", "qwen3", "deepseek", "llama", "mistral"], id: \.self) { tag in
                    Button(tag) {
                        searchQuery = tag
                        Task { await controller.searchCatalog(query: tag, source: sourceFilter, ggufOnly: ggufOnly, sort: sortOrder) }
                    }
                    .buttonStyle(.plain)
                    .font(.system(size: 11.5, weight: .semibold))
                    .padding(.horizontal, 9)
                    .padding(.vertical, 4)
                    .background(StudioPalette.elevated(scheme), in: Capsule())
                }
                Spacer()
            }

            HStack(spacing: 8) {
                TextField(lang == "fr" ? "Importer dépôt ou URL HF (ex: huihui-ai/Qwen3-14B-abliterated)" : "Paste ANY HF repo or URL (e.g. huihui-ai/Qwen3-14B-abliterated)", text: $customRepoInput)
                    .textFieldStyle(.roundedBorder)
                Button(L10n.t("models.inspect", lang)) {
                    Task { await controller.inspectHfRepo(customRepoInput) }
                }
                .buttonStyle(StudioPrimaryButtonStyle())

                TextField("Ollama tag (e.g. huihui_ai/qwen3-abliterated:14b)", text: $customOllamaInput)
                    .textFieldStyle(.roundedBorder)
                Button(L10n.t("models.pull.ollama", lang)) {
                    Task { await controller.pullOllamaModel(customOllamaInput) }
                }
                .buttonStyle(StudioPrimaryButtonStyle())
            }

            if let repo = controller.inspectedRepo {
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text("\(repo.id) — \(repo.files.count) files").font(.system(size: 13, weight: .bold))
                        if let label = repo.compatLabel(lang) {
                            StudioStatusPill(text: label, color: compatColor(repo.compatStatus ?? "gguf_ready"))
                        }
                        if repo.gated {
                            StudioStatusPill(text: "Gated (HF Token)", color: StudioPalette.warningInk(scheme))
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
                                    triggerFindGguf(hint)
                                }
                                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                            }
                        }
                        .padding(9)
                        .background(StudioPalette.warningInk(scheme).opacity(0.11), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                    }
                    ForEach(repo.files) { f in
                        HStack {
                            Text(f.filename).font(.system(size: 11.5, design: .monospaced)).lineLimit(1)
                            Text(f.quant).font(.system(size: 10.5, weight: .bold)).padding(.horizontal, 6).padding(.vertical, 2).background(StudioPalette.elevated(scheme), in: Capsule())
                            Spacer()
                            Text(String(format: "%.2f GB", Double(f.size) / 1_073_741_824.0)).font(.system(size: 11.5)).foregroundStyle(StudioPalette.inkSecondary(scheme))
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
                                Button(L10n.t("models.dl.mac", lang)) {
                                    Task { await controller.downloadHfToMac(repo: repo.id, filename: f.filename, sha256: f.sha256) }
                                }
                                .buttonStyle(StudioPrimaryButtonStyle())
                            } else {
                                Text("Safetensors")
                                    .font(.system(size: 11))
                                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
                            }
                        }
                    }
                }
                .padding(12)
                .studioPlate(StudioPalette.elevated(scheme).opacity(0.45), radius: 10)
            }

            if let dlTask = controller.status?.tasks.first(where: { $0.kind == "model_download" && $0.status == "running" }) {
                HStack(spacing: 10) {
                    ProgressView().controlSize(.small)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(dlTask.title).font(.system(size: 12.5, weight: .bold))
                        if let done = dlTask.bytesDone {
                            let mb = Double(done) / 1_048_576.0
                            Text(String(format: "%.1f MB downloaded", mb))
                                .font(.system(size: 11))
                                .foregroundStyle(StudioPalette.inkSecondary(scheme))
                        }
                    }
                    Spacer()
                }
                .padding(10)
                .studioPlate(StudioPalette.accent(scheme).opacity(0.08), radius: 9)
            }

            if controller.catalogLoading {
                ProgressView().padding(.vertical, 12)
            } else {
                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 10) {
                    ForEach(controller.catalogItems) { item in
                        let compat = item.effectiveCompatStatus
                        VStack(alignment: .leading, spacing: 6) {
                            HStack {
                                Text(item.id).font(.system(size: 12.5, weight: .bold)).lineLimit(1)
                                Spacer()
                                StudioStatusPill(text: item.compatLabel(lang), color: compatColor(compat))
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
                            HStack {
                                if item.source == "Ollama" {
                                    Button(L10n.t("models.pull.ollama", lang)) {
                                        Task { await controller.pullOllamaModel(item.defaultFile) }
                                    }
                                    .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                                    Button("Mac Ollama") {
                                        Task {
                                            await controller.updateConfig([
                                                "execution_mode": "mac_local",
                                                "model_source": "ollama",
                                                "model_repo": item.id,
                                                "model_file": item.defaultFile,
                                                "model_alias": item.defaultFile
                                            ])
                                        }
                                    }
                                    .buttonStyle(StudioPrimaryButtonStyle())
                                } else if compat == "gguf_ready" {
                                    Button(L10n.t("models.inspect", lang)) {
                                        Task { await controller.inspectHfRepo(item.id) }
                                    }
                                    .buttonStyle(StudioPrimaryButtonStyle())
                                    Button(L10n.t("models.use.colab", lang)) {
                                        let gb = max(2.5, Double(item.estimatedBytes) / 1_000_000_000.0)
                                        Task {
                                            await controller.updateConfig([
                                                "model_source": "huggingface",
                                                "model_repo": item.id,
                                                "model_file": item.defaultFile,
                                                "model_alias": item.displayName,
                                                "model_vram_gb": gb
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
                                        triggerFindGguf(item.ggufSearchHint ?? item.displayName)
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
                        .padding(11)
                        .studioPlate(radius: 10)
                    }
                }

                if controller.catalogHasMore {
                    HStack {
                        Spacer()
                        Button {
                            Task { await controller.searchCatalog(query: searchQuery, source: sourceFilter, ggufOnly: ggufOnly, sort: sortOrder, append: true) }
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
                    .padding(.top, 6)
                }
            }
        }
        .padding(14)
        .studioPlate(radius: 13)
    }
}
