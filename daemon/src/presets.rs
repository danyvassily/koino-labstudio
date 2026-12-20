use crate::config::escape_json;
use crate::state::array_json;

#[derive(Clone, Debug)]
pub struct GpuSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub vram_gb: f64,
    pub supports_high_mem: bool,
    pub tier: &'static str,
    pub description_en: &'static str,
    pub description_fr: &'static str,
}

#[derive(Clone, Debug)]
pub struct ModelPreset {
    pub id: &'static str,
    pub display_name: &'static str,
    pub source: &'static str,
    pub repo: &'static str,
    pub filename: &'static str,
    pub alias: &'static str,
    pub weight_gb: f64,
    pub category: &'static str,
    pub min_vram_gb: f64,
    pub description_en: &'static str,
    pub description_fr: &'static str,
}

#[derive(Clone, Debug)]
pub struct VramFitResult {
    pub status: String,
    pub estimated_vram_gb: f64,
    pub available_vram_gb: f64,
    pub message_en: String,
    pub message_fr: String,
}

pub fn gpu_specs() -> &'static [GpuSpec] {
    &[
        GpuSpec {
            id: "CPU",
            label: "CPU Standard",
            vram_gb: 0.0,
            supports_high_mem: true,
            tier: "Free / Low Cost",
            description_en: "Zero GPU cost — suitable for 1B–4B quantized models or Python automation scripts.",
            description_fr: "Aucun coût GPU — adapté aux petits modèles 1B–4B ou scripts Python.",
        },
        GpuSpec {
            id: "T4",
            label: "NVIDIA T4 · 16 GB",
            vram_gb: 15.0,
            supports_high_mem: true,
            tier: "Economical",
            description_en: "Best compute-unit value (~1.3 u/h). Ideal for 7B–14B quantized GGUF models.",
            description_fr: "Meilleur rapport unités/perf (~1,3 u/h). Idéal pour modèles 7B–14B GGUF.",
        },
        GpuSpec {
            id: "L4",
            label: "NVIDIA L4 · 24 GB",
            vram_gb: 22.5,
            supports_high_mem: false,
            tier: "Balanced",
            description_en: "Fast Ada Lovelace architecture. Smooth 14B Q6_K or 24B–32B Q4 with large context.",
            description_fr: "Architecture rapide 24 Go. Parfait pour 14B Q6_K ou 24B–32B Q4 long contexte.",
        },
        GpuSpec {
            id: "G4",
            label: "NVIDIA G4 · 24 GB",
            vram_gb: 22.5,
            supports_high_mem: false,
            tier: "Balanced",
            description_en: "24 GB Colab Pro compute GPU for mid-to-large quantized models.",
            description_fr: "GPU 24 Go Colab Pro adapté aux modèles quantifiés intermédiaires.",
        },
        GpuSpec {
            id: "A100",
            label: "NVIDIA A100 · 40 GB",
            vram_gb: 39.0,
            supports_high_mem: true,
            tier: "High Performance",
            description_en: "40 GB HBM2 VRAM. Runs 32B–70B quantized models and 128K context effortlessly.",
            description_fr: "40 Go HBM2 ultra rapide. Fait tourner 32B–70B et contexte 128K sans compromis.",
        },
        GpuSpec {
            id: "H100",
            label: "NVIDIA H100 · 80 GB",
            vram_gb: 78.0,
            supports_high_mem: true,
            tier: "Maximum",
            description_en: "Flagship 80 GB Hopper GPU for massive 70B+ Q6/Q8 models and concurrent voice+text.",
            description_fr: "GPU 80 Go maximal pour grands modèles 70B+ haute précision et voix+texte.",
        },
    ]
}

pub fn model_presets() -> &'static [ModelPreset] {
    &[
        ModelPreset {
            id: "qwen3-14b-iq4",
            display_name: "Qwen3-14B (IQ4_XS)",
            source: "huggingface",
            repo: "unsloth/Qwen3-14B-GGUF",
            filename: "Qwen3-14B-IQ4_XS.gguf",
            alias: "qwen3-14b",
            weight_gb: 8.2,
            category: "General · FR/EN",
            min_vram_gb: 12.0,
            description_en: "Strong multilingual reasoning & tool calling for 16 GB T4.",
            description_fr: "Raisonnement multilingue FR/EN et appels d'outils optimal sur T4 16 Go.",
        },
        ModelPreset {
            id: "qwen3-8b-q4",
            display_name: "Qwen3-8B (UD-Q4_K_XL)",
            source: "huggingface",
            repo: "unsloth/Qwen3-8B-GGUF",
            filename: "Qwen3-8B-UD-Q4_K_XL.gguf",
            alias: "qwen3-8b",
            weight_gb: 5.1,
            category: "Fast · Agent",
            min_vram_gb: 8.0,
            description_en: "Very fast responses on T4 with plenty of headroom for 64K context + TTS.",
            description_fr: "Réponses rapides sur T4 avec large marge pour contexte 64K et voix TTS.",
        },
        ModelPreset {
            id: "qwen3-4b-q4",
            display_name: "Qwen3-4B (Q4_K_M)",
            source: "huggingface",
            repo: "Qwen/Qwen3-4B-GGUF",
            filename: "Qwen3-4B-Q4_K_M.gguf",
            alias: "qwen3-4b",
            weight_gb: 2.6,
            category: "Light · CPU/T4",
            min_vram_gb: 4.0,
            description_en: "Ultra-lightweight model that also runs comfortably on CPU or modest laptops.",
            description_fr: "Modèle très léger compatible T4, CPU Colab et Mac 8–16 Go.",
        },
        ModelPreset {
            id: "qwen3-14b-abliterated",
            display_name: "Qwen3-14B Abliterated (Q4_K_M)",
            source: "huggingface",
            repo: "huihui-ai/Qwen3-14B-abliterated",
            filename: "auto",
            alias: "qwen3-14b-abliterated",
            weight_gb: 8.9,
            category: "Uncensored · Open",
            min_vram_gb: 13.0,
            description_en: "Orthogonalized open-weight research variant; auto-selects GGUF or search any repo.",
            description_fr: "Variante ouverte abliterated/non censurée (recherche libre Hugging Face incluse).",
        },
        ModelPreset {
            id: "qwen3-32b-q4",
            display_name: "Qwen3-32B (IQ4_XS)",
            source: "huggingface",
            repo: "unsloth/Qwen3-32B-GGUF",
            filename: "Qwen3-32B-IQ4_XS.gguf",
            alias: "qwen3-32b",
            weight_gb: 17.8,
            category: "Flagship · L4/A100",
            min_vram_gb: 22.0,
            description_en: "Desktop-class frontier coding and synthesis model for L4 (24 GB) or A100.",
            description_fr: "Modèle massif pour code complexe et synthèse avancée sur L4 24 Go ou A100.",
        },
        ModelPreset {
            id: "qwen25-coder-14b",
            display_name: "Qwen2.5-Coder-14B (Q4_K_M)",
            source: "huggingface",
            repo: "Qwen/Qwen2.5-Coder-14B-Instruct-GGUF",
            filename: "qwen2.5-coder-14b-instruct-q4_k_m.gguf",
            alias: "qwen25-coder-14b",
            weight_gb: 9.0,
            category: "Coding · T4/L4",
            min_vram_gb: 12.0,
            description_en: "Dedicated code generation specialist for Claude Code / Cursor / Hermes.",
            description_fr: "Spécialisé développement logiciel pour Cursor, Hermès ou agents de code.",
        },
        ModelPreset {
            id: "qwen35-9b-q8",
            display_name: "Qwen3.5-9B Uncensored (Q8_0)",
            source: "huggingface",
            repo: "HauhauCS/Qwen3.5-9B-Uncensored-HauhauCS-Aggressive",
            filename: "Qwen3.5-9B-Uncensored-HauhauCS-Aggressive-Q8_0.gguf",
            alias: "Qwen3.5-9B-Uncensored-HauhauCS-Aggressive",
            weight_gb: 9.5,
            category: "Uncensored · Agent · T4/L4",
            min_vram_gb: 12.0,
            description_en: "Native 262K context, validated at 65K+ on T4 High-RAM with Hermes tool calling.",
            description_fr: "Contexte natif 262K, validé à 65K+ sur T4 High-RAM avec appels d'outils Hermès.",
        },
        ModelPreset {
            id: "qwen4-35b-a3b-q3",
            display_name: "Qwen4-35B-A3B MoE (UD-Q3_K_XL)",
            source: "huggingface",
            repo: "unsloth/Qwen4-35B-A3B-GGUF",
            filename: "UD-Q3_K_XL",
            alias: "qwen4-35b-a3b-q3",
            weight_gb: 15.5,
            category: "MoE · Benchmark · T4/L4",
            min_vram_gb: 15.0,
            description_en: "MoE benchmark candidate using Engram CPU offloading; verify real VRAM headroom before daily use.",
            description_fr: "Candidat benchmark MoE avec déport Engram CPU ; vérifier la VRAM réelle avant usage quotidien.",
        },
        ModelPreset {
            id: "qwen4-35b-a3b-iq4",
            display_name: "Qwen4-35B-A3B MoE (UD-IQ4_XS)",
            source: "huggingface",
            repo: "unsloth/Qwen4-35B-A3B-GGUF",
            filename: "UD-IQ4_XS",
            alias: "qwen4-35b-a3b-iq4",
            weight_gb: 19.2,
            category: "MoE · Reasoning · L4/A100",
            min_vram_gb: 22.0,
            description_en: "High-efficiency MoE reasoning & coding variant with Engram offloading on L4/A100.",
            description_fr: "Variante MoE raisonnement & code haute efficacité avec déport Engram sur L4/A100.",
        },
        ModelPreset {
            id: "qwen4-35b-a3b-uncensored",
            display_name: "Qwen4-35B-A3B Uncensored MoE",
            source: "huggingface",
            repo: "AtomicChat/Qwen4-35B-A3B-Uncensored-GGUF",
            filename: "auto",
            alias: "qwen4-35b-a3b-uncensored",
            weight_gb: 19.2,
            category: "Uncensored · MoE · L4/A100",
            min_vram_gb: 22.0,
            description_en: "Community uncensored MoE GGUF candidate for L4 (24 GB) or A100 (40 GB).",
            description_fr: "Variante communautaire MoE non censurée pour L4 (24 Go) ou A100 (40 Go).",
        },
        ModelPreset {
            id: "qwen3-coder-30b-a3b",
            display_name: "Qwen3-Coder-30B-A3B (UD-Q4_K_XL)",
            source: "huggingface",
            repo: "unsloth/Qwen3-Coder-30B-A3B-Instruct-GGUF",
            filename: "UD-Q4_K_XL",
            alias: "qwen3-coder-30b-a3b",
            weight_gb: 17.5,
            category: "Coding · MoE · L4/A100",
            min_vram_gb: 22.0,
            description_en: "Fast MoE coding specialist designed for agentic refactoring and multi-file edits.",
            description_fr: "Spécialiste code MoE rapide pour refactoring agentique et éditions multi-fichiers.",
        },
        ModelPreset {
            id: "qwen25-vl-7b",
            display_name: "Qwen2.5-VL-7B-Instruct (Q4_K_M)",
            source: "huggingface",
            repo: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF",
            filename: "Q4_K_M",
            alias: "qwen25-vl-7b",
            weight_gb: 5.0,
            category: "Multimodal · Vision · T4/L4",
            min_vram_gb: 8.0,
            description_en: "Compact vision-language GGUF candidate (auto-loads companion mmproj projector).",
            description_fr: "Modèle vision-langage compact (charge automatiquement le projecteur mmproj).",
        },
        ModelPreset {
            id: "gemma4-12b-it",
            display_name: "Gemma 4 12B Vision (UD-Q4_K_XL)",
            source: "huggingface",
            repo: "unsloth/gemma-4-12b-it-GGUF",
            filename: "gemma-4-12b-it-UD-Q4_K_XL.gguf",
            alias: "gemma4-12b-it",
            weight_gb: 7.6,
            category: "Multimodal · Vision · T4/L4",
            min_vram_gb: 11.0,
            description_en: "Native vision-language Gemma 4 model with compact 180 MB mmproj — ideal for Freefall on T4.",
            description_fr: "Modèle vision Gemma 4 natif avec mmproj 180 Mo — idéal pour Freefall sur T4.",
        },
        ModelPreset {
            id: "gemma4-e4b-it",
            display_name: "Gemma 4 E4B Vision (UD-Q4_K_XL)",
            source: "huggingface",
            repo: "unsloth/gemma-4-E4B-it-GGUF",
            filename: "gemma-4-E4B-it-UD-Q4_K_XL.gguf",
            alias: "gemma4-e4b-it",
            weight_gb: 6.1,
            category: "Multimodal · Fast · T4",
            min_vram_gb: 8.0,
            description_en: "Fast edge Gemma 4 vision model with mmproj — lower latency and extra VRAM headroom on T4.",
            description_fr: "Modèle vision Gemma 4 rapide avec mmproj — latence réduite et large marge VRAM sur T4.",
        },
        ModelPreset {
            id: "gemma4-26b-a4b-it",
            display_name: "Gemma 4 26B-A4B MoE Vision (UD-Q4_K_XL)",
            source: "huggingface",
            repo: "unsloth/gemma-4-26B-A4B-it-GGUF",
            filename: "gemma-4-26B-A4B-it-UD-Q4_K_XL.gguf",
            alias: "gemma4-26b-a4b-it",
            weight_gb: 18.2,
            category: "MoE · Vision · L4/A100",
            min_vram_gb: 22.0,
            description_en: "Flagship MoE multimodal Gemma 4 model (4B active params) with mmproj for L4/A100.",
            description_fr: "Gemma 4 MoE multimodal phare (4B actifs) avec mmproj pour L4/A100.",
        },
    ]
}

pub fn lookup_gpu(id: &str) -> &'static GpuSpec {
    gpu_specs()
        .iter()
        .find(|g| g.id.eq_ignore_ascii_case(id))
        .unwrap_or(&gpu_specs()[1])
}

pub fn evaluate_vram_fit(
    gpu_id: &str,
    model_vram_gb: f64,
    context_length: u32,
    enable_tts: bool,
) -> VramFitResult {
    let spec = lookup_gpu(gpu_id);
    // Estimate KV cache + CUDA workspace overhead (with q4_0 KV quantization above 32K)
    let kv_gb = if spec.vram_gb > 0.0 && context_length >= 32768 {
        (context_length as f64 / 32768.0) * 1.15
    } else {
        (context_length as f64 / 16384.0) * 0.85
    };
    let tts_gb = if enable_tts { 2.4 } else { 0.0 };
    let est = ((model_vram_gb.max(1.0) + kv_gb + tts_gb + 0.9) * 10.0).round() / 10.0;

    if spec.id == "CPU" {
        return VramFitResult {
            status: if model_vram_gb <= 4.5 { "ok".into() } else { "tight".into() },
            estimated_vram_gb: est,
            available_vram_gb: 0.0,
            message_en: if model_vram_gb <= 4.5 {
                "CPU runtime works cleanly for lightweight <=4B GGUF models (~3-8 tok/s).".into()
            } else {
                "Model >4.5 GB will be slow on CPU; select T4 (16 GB) for fast CUDA inference.".into()
            },
            message_fr: if model_vram_gb <= 4.5 {
                "Mode CPU compatible avec les modèles légers <=4 Go (~3–8 tok/s).".into()
            } else {
                "Modèle >4,5 Go très lent sur CPU ; choisis un GPU T4 (16 Go) pour l'accélération CUDA.".into()
            },
        };
    }

    let ratio = est / spec.vram_gb.max(1.0);
    if est > spec.vram_gb {
        VramFitResult {
            status: "overflow".into(),
            estimated_vram_gb: est,
            available_vram_gb: spec.vram_gb,
            message_en: format!(
                "Estimated {est:.1} GB exceeds {} VRAM ({:.1} GB). Upgrade GPU (L4/A100), reduce context, or disable TTS.",
                spec.id, spec.vram_gb
            ),
            message_fr: format!(
                "Estimation {est:.1} Go supérieure à la VRAM {} ({:.1} Go). Passe sur L4/A100, réduis le contexte ou coupe la voix.",
                spec.id, spec.vram_gb
            ),
        }
    } else if ratio >= 0.88 {
        VramFitResult {
            status: "tight".into(),
            estimated_vram_gb: est,
            available_vram_gb: spec.vram_gb,
            message_en: format!(
                "Tight VRAM margin ({est:.1} / {:.1} GB). KOINO enables Q4 KV-cache automatically to prevent OOM.",
                spec.vram_gb
            ),
            message_fr: format!(
                "Marge VRAM serrée ({est:.1} / {:.1} Go). KOINO active automatiquement le cache KV Q4.",
                spec.vram_gb
            ),
        }
    } else {
        VramFitResult {
            status: "ok".into(),
            estimated_vram_gb: est,
            available_vram_gb: spec.vram_gb,
            message_en: format!(
                "Optimal fit ({est:.1} / {:.1} GB VRAM on {}). Comfortable headroom.",
                spec.vram_gb, spec.id
            ),
            message_fr: format!(
                "Compatibilité optimale ({est:.1} / {:.1} Go VRAM sur {}). Marge confortable.",
                spec.vram_gb, spec.id
            ),
        }
    }
}

pub fn gpus_json() -> String {
    array_json(gpu_specs(), |g| {
        format!(
            "{{\"id\":\"{}\",\"label\":\"{}\",\"vram_gb\":{:.1},\"supports_high_mem\":{},\"tier\":\"{}\",\"description_en\":\"{}\",\"description_fr\":\"{}\"}}",
            escape_json(g.id),
            escape_json(g.label),
            g.vram_gb,
            g.supports_high_mem,
            escape_json(g.tier),
            escape_json(g.description_en),
            escape_json(g.description_fr),
        )
    })
}

pub fn presets_json() -> String {
    array_json(model_presets(), |m| {
        format!(
            "{{\"id\":\"{}\",\"display_name\":\"{}\",\"source\":\"{}\",\"repo\":\"{}\",\"filename\":\"{}\",\"alias\":\"{}\",\"weight_gb\":{:.1},\"category\":\"{}\",\"min_vram_gb\":{:.1},\"description_en\":\"{}\",\"description_fr\":\"{}\"}}",
            escape_json(m.id),
            escape_json(m.display_name),
            escape_json(m.source),
            escape_json(m.repo),
            escape_json(m.filename),
            escape_json(m.alias),
            m.weight_gb,
            escape_json(m.category),
            m.min_vram_gb,
            escape_json(m.description_en),
            escape_json(m.description_fr),
        )
    })
}
