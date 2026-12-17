import SwiftUI

struct ModelHubBrowserView: View {
    @Environment(\.colorScheme) private var scheme
    let controller: StudioController
    let isOnboarding: Bool

    @State private var searchQuery: String = ""
    @State private var customRepoInput: String = ""
    @State private var customOllamaInput: String = ""

    private var lang: String { controller.lang }
    private var cfg: DaemonConfig? { controller.status?.config }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            activeSelectionStrip

            if controller.inspectingRepo {
                inspectingLoadingCard
            } else if let repo = controller.inspectedRepo {
                repoDetailView(repo)
            } else {
                catalogMasterView
            }
        }
        .padding(isOnboarding ? 0 : 14)
        .background(
            isOnboarding ? Color.clear : StudioPalette.surface(scheme),
            in: RoundedRectangle(cornerRadius: 13, style: .continuous)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 13, style: .continuous)
                .strokeBorder(isOnboarding ? Color.clear : StudioPalette.border(scheme), lineWidth: 1)
        )
        .onAppear {
            searchQuery = controller.currentSearch.query
            if controller.catalogItems.isEmpty && !controller.catalogLoading {
                let s = controller.currentSearch
                Task { await controller.searchCatalog(query: s.query, source: s.source, ggufOnly: s.ggufOnly, sort: s.sort) }
            }
        }
        .onChange(of: controller.currentSearch) { _, updated in
            if searchQuery != updated.query {
                searchQuery = updated.query
            }
        }
    }

    private var activeSelectionStrip: some View {
        let fit = controller.status?.vramFit
        let fitColor: Color = switch fit?.status {
        case "ok": StudioPalette.successInk(scheme)
        case "tight": StudioPalette.warningInk(scheme)
        default: StudioPalette.failureInk(scheme)
        }
        return HStack(spacing: 10) {
            Image(systemName: "checkmark.seal.fill")
                .font(.system(size: 16, weight: .semibold))
                .foregroundStyle(StudioPalette.successInk(scheme))
            VStack(alignment: .leading, spacing: 2) {
                Text("\(L10n.t("models.active.label", lang)) : \(cfg?.modelRepo ?? "—")")
                    .font(.system(size: 12.5, weight: .bold))
                    .lineLimit(1)
                Text("\(cfg?.modelFile ?? "") · \(cfg?.gpuType ?? "T4") · \(fit?.message(lang) ?? "")")
                    .font(.system(size: 11))
                    .foregroundStyle(fit != nil ? fitColor : StudioPalette.inkSecondary(scheme))
                    .lineLimit(1)
            }
            Spacer()
            if isOnboarding {
                Button {
                    controller.onboardingStep = 5
                } label: {
                    HStack(spacing: 4) {
                        Text(L10n.t("models.continue.conn", lang))
                        Image(systemName: "arrow.right")
                    }
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
            } else {
                Button {
                    controller.activeTab = .gateway
                } label: {
                    HStack(spacing: 4) {
                        Text(L10n.t("models.go.gateway", lang))
                        Image(systemName: "arrow.right")
                    }
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
            }
        }
        .padding(11)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            StudioPalette.successInk(scheme).opacity(0.08),
            in: RoundedRectangle(cornerRadius: 11, style: .continuous)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .strokeBorder(StudioPalette.successInk(scheme).opacity(0.35), lineWidth: 1)
        )
    }

    private var inspectingLoadingCard: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Button {
                    controller.closeInspectedRepo()
                } label: {
                    Label(L10n.t("models.back.results", lang), systemImage: "chevron.left")
                }
                .buttonStyle(StudioPrimaryButtonStyle())
                Spacer()
            }
            HStack(spacing: 10) {
                ProgressView().controlSize(.small)
                Text(L10n.t("models.loading.repo", lang))
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(StudioPalette.inkSecondary(scheme))
            }
            .padding(.vertical, 18)
        }
        .padding(14)
        .studioPlate(radius: 11)
    }

    private func repoDetailView(_ repo: HfRepoInspectResponse) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 10) {
                Button {
                    controller.closeInspectedRepo()
                } label: {
                    Label(L10n.t("models.back.results", lang), systemImage: "chevron.left")
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))

                Text("Catalogue › \(repo.id)")
                    .font(.system(size: 13, weight: .bold))
                    .lineLimit(1)
                    .truncationMode(.middle)

                Spacer()

                if let label = repo.compatLabel(lang) {
                    StudioStatusPill(text: label, color: compatColor(repo.compatStatus ?? "gguf_ready"))
                }
                if repo.gated {
                    StudioStatusPill(text: "Gated (HF Token)", color: StudioPalette.warningInk(scheme))
                }
            }

            Text(L10n.t("models.detail.hint", lang))
                .font(.system(size: 12))
                .foregroundStyle(StudioPalette.inkSecondary(scheme))

            if repo.hasGguf == false {
                HStack(spacing: 10) {
                    Text(L10n.t("models.noguf.banner", lang))
                        .font(.system(size: 12))
                        .foregroundStyle(StudioPalette.warningInk(scheme))
                    Spacer()
                    if let hint = repo.ggufSearchHint, !hint.isEmpty {
                        Button(L10n.t("models.find.gguf", lang)) {
                            Task { await controller.navigateSearch(query: hint, source: "Hugging Face", ggufOnly: true, sort: controller.currentSearch.sort) }
                        }
                        .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
                    }
                }
                .padding(10)
                .background(StudioPalette.warningInk(scheme).opacity(0.11), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
            }

            VStack(alignment: .leading, spacing: 6) {
                ForEach(repo.files) { f in
                    let isSelectedFile = cfg?.modelRepo.caseInsensitiveCompare(repo.id) == .orderedSame
                        && cfg?.modelFile == f.filename
                    HStack(spacing: 8) {
                        Text(f.filename)
                            .font(.system(size: 11.5, design: .monospaced))
                            .lineLimit(1)
                        Text(f.quant)
                            .font(.system(size: 10.5, weight: .bold))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(StudioPalette.elevated(scheme), in: Capsule())
                        if isSelectedFile {
                            StudioStatusPill(text: "✓ \(L10n.t("models.selected.badge", lang))", color: StudioPalette.successInk(scheme))
                        }
                        Spacer()
                        Text(String(format: "%.2f GB", Double(f.size) / 1_073_741_824.0))
                            .font(.system(size: 11.5))
                            .foregroundStyle(StudioPalette.inkSecondary(scheme))
                        if f.runnableOnColab != false {
                            Button(isSelectedFile ? "✓ \(L10n.t("models.selected.badge", lang))" : L10n.t("models.use.colab", lang)) {
                                let gb = max(1.5, Double(f.size) / 1_073_741_824.0)
                                let alias = repo.id.components(separatedBy: "/").last ?? "koino-llm"
                                Task { await controller.selectColabModel(repo: repo.id, file: f.filename, alias: alias, vramGb: gb) }
                            }
                            .buttonStyle(StudioPrimaryButtonStyle(prominent: !isSelectedFile))
                            if !isOnboarding {
                                Button(L10n.t("models.dl.mac", lang)) {
                                    Task { await controller.downloadHfToMac(repo: repo.id, filename: f.filename, sha256: f.sha256) }
                                }
                                .buttonStyle(StudioPrimaryButtonStyle())
                            }
                        } else {
                            Text("Safetensors")
                                .font(.system(size: 11))
                                .foregroundStyle(StudioPalette.inkSecondary(scheme))
                        }
                    }
                    .padding(8)
                    .background(
                        isSelectedFile ? StudioPalette.successInk(scheme).opacity(0.10) : StudioPalette.elevated(scheme).opacity(0.35),
                        in: RoundedRectangle(cornerRadius: 8, style: .continuous)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .strokeBorder(isSelectedFile ? StudioPalette.successInk(scheme).opacity(0.6) : StudioPalette.border(scheme), lineWidth: isSelectedFile ? 1.5 : 1)
                    )
                }
            }

            HStack {
                Button {
                    controller.closeInspectedRepo()
                } label: {
                    Label(L10n.t("models.back.results", lang), systemImage: "chevron.left")
                }
                .buttonStyle(StudioPrimaryButtonStyle())
                Spacer()
                Button {
                    if isOnboarding {
                        controller.onboardingStep = 5
                    } else {
                        controller.activeTab = .gateway
                    }
                } label: {
                    HStack(spacing: 4) {
                        Text(L10n.t(isOnboarding ? "models.continue.conn" : "models.go.gateway", lang))
                        Image(systemName: "arrow.right")
                    }
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
            }
            .padding(.top, 4)
        }
        .padding(14)
        .studioPlate(StudioPalette.elevated(scheme).opacity(0.42), radius: 11)
    }

    private var catalogMasterView: some View {
        let cur = controller.currentSearch
        let hasActiveFilters = !searchQuery.isEmpty || cur.source != "all" || !cur.ggufOnly || cur.sort != "trending"
        return VStack(alignment: .leading, spacing: 12) {
            HStack {
                VStack(alignment: .leading, spacing: 3) {
                    Text(lang == "fr" ? "Catalogue libre Hugging Face & Ollama (100 % ouvert)" : "Open Hugging Face & Ollama Model Hub (Unrestricted)")
                        .font(.system(size: isOnboarding ? 15.5 : 18, weight: .bold))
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
                if !controller.searchHistory.isEmpty {
                    Button {
                        Task { await controller.goBackSearch() }
                    } label: {
                        Label(L10n.t("models.back.search", lang), systemImage: "chevron.left")
                    }
                    .buttonStyle(StudioPrimaryButtonStyle())
                }

                TextField(L10n.t("models.search.ph", lang), text: $searchQuery)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit {
                        Task { await controller.navigateSearch(query: searchQuery, source: cur.source, ggufOnly: cur.ggufOnly, sort: cur.sort) }
                    }

                if hasActiveFilters {
                    Button {
                        Task { await controller.clearSearch() }
                    } label: {
                        Label(L10n.t("models.clear.search", lang), systemImage: "xmark.circle")
                    }
                    .buttonStyle(StudioPrimaryButtonStyle())
                }

                Picker("Source", selection: Binding(
                    get: { cur.source },
                    set: { val in Task { await controller.navigateSearch(query: searchQuery, source: val, ggufOnly: cur.ggufOnly, sort: cur.sort) } }
                )) {
                    Text("All").tag("all")
                    Text("Hugging Face").tag("Hugging Face")
                    Text("Ollama").tag("Ollama")
                }
                .labelsHidden()
                .frame(width: 112)

                Picker("Sort", selection: Binding(
                    get: { cur.sort },
                    set: { val in Task { await controller.navigateSearch(query: searchQuery, source: cur.source, ggufOnly: cur.ggufOnly, sort: val) } }
                )) {
                    Text(L10n.t("models.sort.trending", lang)).tag("trending")
                    Text(L10n.t("models.sort.downloads", lang)).tag("downloads")
                    Text(L10n.t("models.sort.likes", lang)).tag("likes")
                    Text(L10n.t("models.sort.recent", lang)).tag("recent")
                }
                .labelsHidden()
                .frame(width: 112)

                Toggle(L10n.t("models.gguf.only", lang), isOn: Binding(
                    get: { cur.ggufOnly },
                    set: { val in Task { await controller.navigateSearch(query: searchQuery, source: cur.source, ggufOnly: val, sort: cur.sort) } }
                ))
                .font(.system(size: 12))

                Button(L10n.t("models.search.btn", lang)) {
                    Task { await controller.navigateSearch(query: searchQuery, source: cur.source, ggufOnly: cur.ggufOnly, sort: cur.sort) }
                }
                .buttonStyle(StudioPrimaryButtonStyle(prominent: true))
            }

            HStack(spacing: 6) {
                ForEach(["abliterated", "uncensored", "dolphin", "qwen3", "deepseek", "llama", "mistral"], id: \.self) { tag in
                    let activeTag = cur.query.caseInsensitiveCompare(tag) == .orderedSame
                    Button(tag) {
                        Task { await controller.navigateSearch(query: tag, source: cur.source, ggufOnly: cur.ggufOnly, sort: cur.sort) }
                    }
                    .buttonStyle(.plain)
                    .font(.system(size: 11.5, weight: .semibold))
                    .padding(.horizontal, 9)
                    .padding(.vertical, 4)
                    .foregroundStyle(activeTag ? StudioPalette.accent(scheme) : StudioPalette.inkPrimary(scheme))
                    .background(activeTag ? StudioPalette.accent(scheme).opacity(0.18) : StudioPalette.elevated(scheme), in: Capsule())
                }
                Spacer()
            }

            HStack(spacing: 8) {
                TextField(lang == "fr" ? "Importer dépôt ou URL HF (ex: huihui-ai/Qwen3-14B-abliterated)" : "Paste ANY HF repo or URL (e.g. huihui-ai/Qwen3-14B-abliterated)", text: $customRepoInput)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit {
                        Task { await controller.inspectHfRepo(customRepoInput) }
                    }
                Button(L10n.t("models.inspect", lang)) {
                    Task { await controller.inspectHfRepo(customRepoInput) }
                }
                .buttonStyle(StudioPrimaryButtonStyle())

                if !isOnboarding {
                    TextField("Ollama tag (e.g. huihui_ai/qwen3-abliterated:14b)", text: $customOllamaInput)
                        .textFieldStyle(.roundedBorder)
                    Button(L10n.t("models.pull.ollama", lang)) {
                        Task { await controller.pullOllamaModel(customOllamaInput) }
                    }
                    .buttonStyle(StudioPrimaryButtonStyle())
                }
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
                        catalogCard(item, isSelected: cfg?.modelRepo.caseInsensitiveCompare(item.id) == .orderedSame)
                    }
                }

                if controller.catalogHasMore {
                    HStack {
                        Spacer()
                        Button {
                            Task {
                                await controller.searchCatalog(
                                    query: cur.query,
                                    source: cur.source,
                                    ggufOnly: cur.ggufOnly,
                                    sort: cur.sort,
                                    append: true
                                )
                            }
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
    }

    private func catalogCard(_ item: CatalogItem, isSelected: Bool) -> some View {
        let compat = item.effectiveCompatStatus
        return VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(item.id)
                    .font(.system(size: 12.5, weight: .bold))
                    .lineLimit(1)
                Spacer()
                if isSelected {
                    StudioStatusPill(text: "✓ \(L10n.t("models.selected.badge", lang))", color: StudioPalette.successInk(scheme))
                } else {
                    StudioStatusPill(text: item.compatLabel(lang), color: compatColor(compat))
                }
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
                    if !isOnboarding {
                        Button("Mac Ollama") {
                            Task { await controller.selectMacOllamaModel(repo: item.id, tag: item.defaultFile) }
                        }
                        .buttonStyle(StudioPrimaryButtonStyle())
                    }
                } else if compat == "gguf_ready" {
                    Button(L10n.t("models.inspect", lang)) {
                        Task { await controller.inspectHfRepo(item.id) }
                    }
                    .buttonStyle(StudioPrimaryButtonStyle())
                    Button(isSelected ? "✓ \(L10n.t("models.selected.badge", lang))" : L10n.t("models.use.colab", lang)) {
                        let gb = max(2.5, Double(item.estimatedBytes) / 1_000_000_000.0)
                        Task { await controller.selectColabModel(repo: item.id, file: item.defaultFile, alias: item.displayName, vramGb: gb) }
                    }
                    .buttonStyle(StudioPrimaryButtonStyle(prominent: !isSelected))
                } else if compat == "safetensors_needs_gguf" {
                    Button(L10n.t("models.inspect", lang)) {
                        Task { await controller.inspectHfRepo(item.id) }
                    }
                    .buttonStyle(StudioPrimaryButtonStyle())
                    Button(L10n.t("models.find.gguf", lang)) {
                        let hint = item.ggufSearchHint ?? item.displayName
                        Task { await controller.navigateSearch(query: hint, source: "Hugging Face", ggufOnly: true, sort: controller.currentSearch.sort) }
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
        .background(
            isSelected ? StudioPalette.successInk(scheme).opacity(0.08) : StudioPalette.surface(scheme),
            in: RoundedRectangle(cornerRadius: 10, style: .continuous)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .strokeBorder(isSelected ? StudioPalette.successInk(scheme).opacity(0.6) : StudioPalette.border(scheme), lineWidth: isSelected ? 1.5 : 1)
        )
    }

    private func compatColor(_ status: String) -> Color {
        switch status {
        case "gguf_ready": return StudioPalette.successInk(scheme)
        case "ollama_ready": return StudioPalette.accent(scheme)
        case "safetensors_needs_gguf": return StudioPalette.warningInk(scheme)
        default: return StudioPalette.failureInk(scheme)
        }
    }
}
