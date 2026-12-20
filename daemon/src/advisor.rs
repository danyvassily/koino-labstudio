use crate::bench;
use crate::presets::{evaluate_vram_fit, model_presets};
use crate::state::SharedState;
use serde_json::{Value, json};

#[derive(Clone, Debug)]
struct MeasuredStats {
    samples: usize,
    avg_tps: Option<f64>,
    p50_ms: Option<f64>,
    pass_rate: f64,
    peak_vram_mib: Option<u64>,
}

fn normalize_use_case(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "coding" | "code" | "dev" | "development" | "developpement" => "coding",
        "assistant" | "chat" | "personal" | "personnel" => "assistant",
        "reasoning" | "reason" | "raisonnement" | "math" => "reasoning",
        "content" | "writing" | "contenu" | "generation" => "content",
        "agents" | "agent" | "autonomous" | "autonomes" | "hermes" | "tools" => "agents",
        "multimodal" | "vision" | "image" | "vl" => "multimodal",
        _ => "assistant",
    }
}

fn normalize_gpu(raw: &str) -> &'static str {
    match raw.trim().to_ascii_uppercase().as_str() {
        "T4" => "T4",
        "L4" => "L4",
        "G4" => "G4",
        "A100" => "A100",
        "H100" => "H100",
        "CPU" => "CPU",
        "MAC_LOCAL" | "MAC" | "LOCAL" | "OLLAMA" | "APPLE" => "MAC_LOCAL",
        _ => "T4",
    }
}

fn normalize_budget_tier(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "eco" | "cheap" | "low" => "eco",
        "performance" | "perf" | "max" | "quality" => "performance",
        _ => "balanced",
    }
}

fn preset_score(preset_id: &str, use_case: &str, prefer_uncensored: bool) -> (f64, &'static str, &'static str) {
    let is_uncensored = matches!(preset_id, "qwen3-14b-abliterated" | "qwen35-9b-q8" | "qwen4-35b-a3b-uncensored");
    let mut score = match (use_case, preset_id) {
        ("coding", "qwen3-coder-30b-a3b") => 96.0,
        ("coding", "qwen25-coder-14b") => 91.0,
        ("coding", "qwen4-35b-a3b-iq4") => 90.0,
        ("coding", "qwen3-32b-q4") => 89.0,
        ("coding", "qwen35-9b-q8") => 84.0,
        ("coding", "qwen3-14b-iq4") => 82.0,
        ("coding", "qwen4-35b-a3b-q3") => 78.0,
        ("coding", "qwen3-8b-q4") => 74.0,
        ("coding", "qwen3-4b-q4") => 60.0,

        ("agents", "qwen35-9b-q8") => 93.0,
        ("agents", "qwen3-14b-iq4") => 91.0,
        ("agents", "qwen3-coder-30b-a3b") => 90.0,
        ("agents", "qwen4-35b-a3b-iq4") => 88.0,
        ("agents", "qwen3-8b-q4") => 86.0,
        ("agents", "qwen3-32b-q4") => 85.0,
        ("agents", "qwen25-coder-14b") => 80.0,
        ("agents", "qwen3-4b-q4") => 66.0,

        ("reasoning", "qwen4-35b-a3b-iq4") => 95.0,
        ("reasoning", "qwen3-32b-q4") => 94.0,
        ("reasoning", "qwen4-35b-a3b-uncensored") => 90.0,
        ("reasoning", "qwen3-14b-iq4") => 87.0,
        ("reasoning", "qwen35-9b-q8") => 83.0,
        ("reasoning", "qwen4-35b-a3b-q3") => 81.0,
        ("reasoning", "qwen3-8b-q4") => 72.0,
        ("reasoning", "qwen3-4b-q4") => 58.0,

        ("content", "qwen3-32b-q4") => 93.0,
        ("content", "qwen35-9b-q8") => 91.0,
        ("content", "qwen3-14b-iq4") => 89.0,
        ("content", "qwen4-35b-a3b-uncensored") => 88.0,
        ("content", "qwen4-35b-a3b-iq4") => 87.0,
        ("content", "qwen3-14b-abliterated") => 85.0,
        ("content", "qwen3-8b-q4") => 80.0,
        ("content", "qwen3-4b-q4") => 64.0,

        ("multimodal", "gemma4-26b-a4b-it") => 100.0,
        ("multimodal", "gemma4-12b-it") => 99.0,
        ("multimodal", "gemma4-e4b-it") => 95.0,
        ("multimodal", "qwen25-vl-7b") => 92.0,
        ("multimodal", "qwen35-9b-q8") => 60.0,
        ("multimodal", "qwen3-8b-q4") => 55.0,
        ("multimodal", _) => 35.0,

        // "assistant" default
        (_, "qwen3-14b-iq4") => 92.0,
        (_, "qwen35-9b-q8") => 90.0,
        (_, "qwen3-8b-q4") => 88.0,
        (_, "qwen3-32b-q4") => 86.0,
        (_, "qwen4-35b-a3b-iq4") => 84.0,
        (_, "qwen3-4b-q4") => 74.0,
        (_, "qwen3-14b-abliterated") => 82.0,
        _ => 70.0,
    };
    if prefer_uncensored && is_uncensored {
        score += 12.0;
    } else if !prefer_uncensored && is_uncensored && preset_id == "qwen35-9b-q8" {
        // Keep validated Qwen3.5-9B competitive without overshadowing standard presets unnecessarily
        score -= 2.0;
    }
    let (reason_fr, reason_en) = match (use_case, preset_id) {
        ("coding", "qwen3-coder-30b-a3b") => (
            "MoE spécialisé code avec excellente vitesse par token actif sur L4/A100.",
            "Coding MoE specialist with strong speed per active parameter on L4/A100.",
        ),
        ("coding", "qwen25-coder-14b") => (
            "Spécialiste code éprouvé pour Cursor, Hermès et éditions multi-fichiers.",
            "Proven coding specialist for Cursor, Hermes, and multi-file edits.",
        ),
        ("agents", "qwen35-9b-q8") => (
            "Contexte natif 262K, Q8_0 précis et appels d'outils Hermès validés sur T4 High-RAM.",
            "Native 262K context, crisp Q8_0 weights, and Hermes tool calling validated on T4 High-RAM.",
        ),
        ("multimodal", "gemma4-12b-it") | ("multimodal", "gemma4-e4b-it") | ("multimodal", "gemma4-26b-a4b-it") => (
            "Gemma 4 multimodal natif avec chargement automatique du projecteur vision mmproj (idéal pour Freefall).",
            "Native multimodal Gemma 4 with automatic mmproj vision projector loading (ideal for Freefall).",
        ),
        ("multimodal", "qwen25-vl-7b") => (
            "Seul preset vision-langage dédié (projecteur mmproj requis pour analyser les images).",
            "Dedicated vision-language preset (requires compatible mmproj projector for images).",
        ),
        ("reasoning", "qwen4-35b-a3b-iq4") | ("reasoning", "qwen4-35b-a3b-q3") => (
            "Candidat MoE Qwen4 à fort raisonnement avec déport Engram CPU — à valider par benchmark.",
            "High-reasoning Qwen4 MoE candidate with Engram CPU offload — verify via Benchmark Lab.",
        ),
        (_, "qwen3-14b-iq4") => (
            "Équilibre solide FR/EN, raisonnement et appels d'outils dans le budget d'une T4.",
            "Strong FR/EN balance, reasoning, and tool calling inside a T4 memory budget.",
        ),
        (_, "qwen3-8b-q4") => (
            "Très réactif avec large marge VRAM pour long contexte et synthèse vocale.",
            "Fast responses with generous VRAM headroom for long context and TTS.",
        ),
        (_, "qwen3-4b-q4") => (
            "Format ultra-léger adapté au CPU ou à un Mac local 8 Go.",
            "Ultra-light footprint suited for CPU or an 8 GB local Mac.",
        ),
        (_, "qwen3-32b-q4") => (
            "Haute capacité en synthèse, code complexe et raisonnement sur L4/A100.",
            "High capacity for synthesis, complex coding, and reasoning on L4/A100.",
        ),
        _ => (
            "Compatible avec la cible matérielle sélectionnée et la marge VRAM estimée.",
            "Compatible with the selected hardware target and estimated VRAM headroom.",
        ),
    };
    (score, reason_fr, reason_en)
}

fn measured_lookup(rows: &[Value], alias: &str, repo: &str, gpu: &str) -> Option<MeasuredStats> {
    let mut matching: Vec<&Value> = rows
        .iter()
        .filter(|r| {
            let rm = r["model"].as_str().unwrap_or("");
            let rg = r["gpu"].as_str().unwrap_or("");
            let model_match = rm.eq_ignore_ascii_case(alias)
                || repo.to_ascii_lowercase().contains(&rm.to_ascii_lowercase()) && !rm.is_empty();
            let gpu_match = if gpu == "MAC_LOCAL" {
                rg.is_empty() || rg.to_ascii_lowercase().contains("mac") || rg.to_ascii_lowercase().contains("ollama")
            } else {
                rg.to_ascii_uppercase().contains(gpu)
            };
            model_match && gpu_match
        })
        .collect();
    if matching.is_empty() {
        return None;
    }
    matching.reverse();
    let samples = matching.len();
    let passed = matching.iter().filter(|r| r["ok"] == true).count();
    let tps_vals: Vec<f64> = matching.iter().filter_map(|r| r["tps"].as_f64()).filter(|x| *x > 0.0).collect();
    let mut lat_vals: Vec<f64> = matching
        .iter()
        .filter(|r| r["error"].is_null())
        .filter_map(|r| r["total_ms"].as_f64())
        .collect();
    lat_vals.sort_by(f64::total_cmp);
    let avg_tps = if tps_vals.is_empty() {
        None
    } else {
        Some((tps_vals.iter().sum::<f64>() / tps_vals.len() as f64 * 10.0).round() / 10.0)
    };
    let p50_ms = if lat_vals.is_empty() {
        None
    } else {
        Some(lat_vals[(lat_vals.len().saturating_sub(1)) / 2])
    };
    let peak_vram_mib = matching.iter().filter_map(|r| r["peak_used_mib"].as_u64()).max();
    Some(MeasuredStats {
        samples,
        avg_tps,
        p50_ms,
        pass_rate: ((passed as f64 / samples as f64) * 1000.0).round() / 10.0,
        peak_vram_mib,
    })
}

fn target_context(gpu: &str, preset_id: &str, budget_tier: &str, enable_tts: bool) -> u32 {
    if gpu == "MAC_LOCAL" {
        return 8192;
    }
    let mut ctx: u32 = match (gpu, preset_id, budget_tier) {
        ("CPU", _, _) => 4096,
        ("T4", "qwen4-35b-a3b-q3", _) => 8192,
        ("T4", "qwen35-9b-q8", "performance") => 65536,
        ("T4", "qwen35-9b-q8", _) => 32768,
        ("T4", "qwen3-8b-q4", _) | ("T4", "qwen3-4b-q4", _) => 32768,
        ("T4", _, "eco") => 16384,
        ("T4", _, _) => 32768,
        ("L4" | "G4", "qwen4-35b-a3b-iq4" | "qwen4-35b-a3b-uncensored", _) => 16384,
        ("L4" | "G4", _, "eco") => 16384,
        ("L4" | "G4", _, _) => 32768,
        ("A100", _, "eco") => 32768,
        ("A100", _, _) => 65536,
        ("H100", _, _) => 131072,
        _ => 16384,
    };
    if enable_tts && gpu == "T4" && ctx > 32768 {
        ctx = 32768;
    }
    ctx
}

fn recommended_profile(use_case: &str, budget_tier: &str) -> &'static str {
    match (budget_tier, use_case) {
        ("eco", _) => "ECO",
        ("performance", "reasoning" | "coding" | "content") => "QUALITY",
        ("performance", _) => "FAST",
        (_, "agents" | "assistant") => "AUTO",
        (_, "coding" | "reasoning") => "QUALITY",
        _ => "AUTO",
    }
}

pub fn recommend_setup(state: &SharedState, req: &Value) -> Value {
    let cfg = state.config.read().unwrap().clone();
    let default_gpu = if cfg.execution_mode == "mac_local" {
        "MAC_LOCAL"
    } else {
        cfg.gpu_type.as_str()
    };
    let gpu = normalize_gpu(req.get("gpu").and_then(|v| v.as_str()).unwrap_or(default_gpu));
    let use_case = normalize_use_case(req.get("use_case").and_then(|v| v.as_str()).unwrap_or("assistant"));
    let prefer_uncensored = req.get("prefer_uncensored").and_then(|v| v.as_bool()).unwrap_or(false);
    let enable_tts = req.get("enable_tts").and_then(|v| v.as_bool()).unwrap_or(false);
    let budget_tier = normalize_budget_tier(req.get("budget_tier").and_then(|v| v.as_str()).unwrap_or("balanced"));

    let bench_summary = bench::summary(state);
    let rows = bench_summary["rows"].as_array().map(|v| v.as_slice()).unwrap_or(&[]);

    let mut ranked: Vec<(f64, Value)> = Vec::new();
    let mut skipped_overflow: Vec<Value> = Vec::new();

    for preset in model_presets() {
        let is_moe_qwen4 = preset.id.starts_with("qwen4-35b-a3b");
        // For local 8 GB Mac, keep only lightweight candidates <= 5.5 GB
        if gpu == "MAC_LOCAL" && preset.weight_gb > 5.5 {
            continue;
        }
        let ctx = target_context(gpu, preset.id, budget_tier, enable_tts);
        let eval_gpu = if gpu == "MAC_LOCAL" { "CPU" } else { gpu };
        // Account for Qwen4 Engram CPU offloading when estimating T4/L4 fit
        let effective_weight = if is_moe_qwen4 && matches!(gpu, "T4" | "L4" | "G4") {
            (preset.weight_gb * 0.72 * 10.0).round() / 10.0
        } else {
            preset.weight_gb
        };
        let fit = evaluate_vram_fit(eval_gpu, effective_weight, ctx, enable_tts && gpu != "MAC_LOCAL");
        if fit.status == "overflow" {
            skipped_overflow.push(json!({
                "preset_id": preset.id,
                "display_name": preset.display_name,
                "estimated_vram_gb": fit.estimated_vram_gb,
                "available_vram_gb": fit.available_vram_gb
            }));
            continue;
        }

        let (mut score, reason_fr, reason_en) = preset_score(preset.id, use_case, prefer_uncensored);
        if fit.status == "tight" {
            score -= 8.0;
        }
        if budget_tier == "eco" && preset.weight_gb <= 9.6 {
            score += 4.0;
        }
        if gpu == "CPU" && preset.weight_gb > 5.5 {
            score -= 25.0;
        }

        let measured = measured_lookup(rows, preset.alias, preset.repo, gpu);
        let evidence = if measured.is_some() { "measured" } else { "estimated" };
        if let Some(ref m) = measured {
            if m.pass_rate >= 90.0 {
                score += 6.0;
            } else if m.pass_rate < 60.0 {
                score -= 10.0;
            }
        }

        let high_mem = (gpu == "T4" && (preset.weight_gb >= 9.0 || is_moe_qwen4 || ctx >= 65536))
            || (gpu == "A100" && ctx >= 65536);
        let profile = recommended_profile(use_case, budget_tier);
        let thinking = if use_case == "reasoning" { "HIGH" } else { "AUTO" };
        let engram = if is_moe_qwen4 { "auto" } else { "off" };
        let slots: u64 = if use_case == "agents" && matches!(gpu, "L4" | "A100" | "H100") { 2 } else { 1 };
        let exec_mode = if gpu == "MAC_LOCAL" { "mac_local" } else { "colab" };
        let cfg_gpu = if gpu == "MAC_LOCAL" { "CPU" } else { gpu };
        let cfg_source = if gpu == "MAC_LOCAL" { "ollama" } else { preset.source };

        let measured_json = measured.map(|m| {
            json!({
                "samples": m.samples,
                "avg_tps": m.avg_tps,
                "p50_ms": m.p50_ms,
                "pass_rate": m.pass_rate,
                "peak_vram_mib": m.peak_vram_mib
            })
        });

        let item = json!({
            "preset_id": preset.id,
            "display_name": preset.display_name,
            "repo": preset.repo,
            "file": preset.filename,
            "alias": preset.alias,
            "gpu": gpu,
            "context_length": ctx,
            "high_mem": high_mem,
            "profile": profile,
            "thinking": thinking,
            "engram": engram,
            "slots": slots,
            "enable_tts": enable_tts && gpu != "MAC_LOCAL",
            "vram_fit": {
                "status": fit.status,
                "estimated_vram_gb": fit.estimated_vram_gb,
                "available_vram_gb": fit.available_vram_gb,
                "message_en": fit.message_en,
                "message_fr": fit.message_fr
            },
            "evidence": evidence,
            "measured_metrics": measured_json,
            "score": (score * 10.0).round() / 10.0,
            "reason_fr": reason_fr,
            "reason_en": reason_en,
            "apply_config": {
                "execution_mode": exec_mode,
                "gpu_type": cfg_gpu,
                "high_mem": high_mem,
                "context_length": ctx,
                "model_preset_id": preset.id,
                "model_source": cfg_source,
                "model_repo": preset.repo,
                "model_file": preset.filename,
                "model_alias": preset.alias,
                "model_vram_gb": preset.weight_gb,
                "enable_tts": enable_tts && gpu != "MAC_LOCAL"
            },
            "apply_policy": {
                "profile": profile,
                "slots": slots,
                "engram": engram
            }
        });
        ranked.push((score, item));
    }

    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let recommendations: Vec<Value> = ranked
        .into_iter()
        .take(3)
        .enumerate()
        .map(|(i, (_, mut obj))| {
            obj["rank"] = json!(i + 1);
            obj
        })
        .collect();

    json!({
        "gpu": gpu,
        "use_case": use_case,
        "prefer_uncensored": prefer_uncensored,
        "enable_tts": enable_tts,
        "budget_tier": budget_tier,
        "has_measured_data": recommendations.iter().any(|r| r["evidence"] == "measured"),
        "recommendations": recommendations,
        "skipped_overflow_count": skipped_overflow.len(),
        "skipped_overflow": skipped_overflow
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;

    fn test_state(tag: &str) -> (Arc<SharedState>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("koino-advisor-{tag}-{}", crate::config::random_hex_token(4)));
        let _ = fs::create_dir_all(&dir);
        let cfg_path = dir.join("config.json");
        let st = SharedState::new(AppConfig::default(), cfg_path, dir.clone(), "k".into(), true);
        (st, dir)
    }

    #[test]
    fn advisor_covers_all_use_cases_and_gpus() {
        let (st, dir) = test_state("cases");
        for use_case in ["coding", "assistant", "reasoning", "content", "agents", "multimodal"] {
            for gpu in ["T4", "L4", "A100", "MAC_LOCAL"] {
                let res = recommend_setup(&st, &json!({"gpu": gpu, "use_case": use_case}));
                let recs = res["recommendations"].as_array().expect("recommendations array");
                assert!(!recs.is_empty(), "empty recommendations for {use_case} on {gpu}");
                assert_eq!(recs[0]["rank"], 1);
                assert_eq!(recs[0]["evidence"], "estimated");
                assert_ne!(recs[0]["vram_fit"]["status"], "overflow");
            }
        }
        let vl = recommend_setup(&st, &json!({"gpu": "T4", "use_case": "multimodal"}));
        assert_eq!(vl["recommendations"][0]["preset_id"], "gemma4-12b-it");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn advisor_marks_benchmarked_models_as_measured_and_filters_overflow() {
        let (st, dir) = test_state("measured");
        let row = json!({
            "model": "Qwen3.5-9B-Uncensored-HauhauCS-Aggressive",
            "gpu": "Tesla T4",
            "ok": true,
            "tps": 31.4,
            "total_ms": 820.0,
            "peak_used_mib": 10800
        });
        fs::write(dir.join("benchmarks.jsonl"), format!("{row}\n")).unwrap();
        let res = recommend_setup(&st, &json!({"gpu": "T4", "use_case": "agents", "enable_tts": true}));
        let recs = res["recommendations"].as_array().unwrap();
        assert_eq!(res["has_measured_data"], true);
        let q35 = recs.iter().find(|r| r["preset_id"] == "qwen35-9b-q8").expect("qwen35 present");
        assert_eq!(q35["evidence"], "measured");
        assert_eq!(q35["measured_metrics"]["avg_tps"], 31.4);
        assert!(res["skipped_overflow_count"].as_u64().unwrap() > 0, "32B/large models should overflow on T4+TTS");
        let _ = fs::remove_dir_all(dir);
    }
}
