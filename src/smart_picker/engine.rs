use std::fs;
use std::path::Path;
use std::time::Duration;

use chrono::Utc;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

use crate::diagnostics::tspu::{
    probe_discord_voice, probe_endpoint_deep, run_dpi_16kb_suite, ProbeTargetSpec,
};
use crate::models::{
    BaselineMap, DiscordVoiceProbe, EndpointProbeResult, FakeTuneCandidate, ProbeVerdict,
    SmartPickerConfigScore, SmartPickerPreset, SmartPickerRequest, SmartPickerResult,
    StrategyInfo, SubsystemScores, WsEvent,
};
use crate::zapret::bat_parser::list_strategies;
use crate::zapret::service::{
    start_standalone_strategy, stop_winws_only, TestSessionGuard,
};
use crate::zapret::settings::{
    get_active_fakes, read_game_filter, read_youtube_ws, replace_active_fake,
};

fn screening_targets() -> Vec<ProbeTargetSpec> {
    vec![
        ProbeTargetSpec { name: "Discord Web", category: "discord_web", url: "https://discord.com" },
        ProbeTargetSpec { name: "Discord Gateway", category: "discord_web", url: "https://gateway.discord.gg" },
        ProbeTargetSpec { name: "DBD Live API", category: "dbd_aws", url: "https://latest.live.dbd.bhvronline.com" },
        ProbeTargetSpec { name: "AWS GameLift EU-Central", category: "dbd_aws", url: "https://gamelift.eu-central-1.amazonaws.com" },
        ProbeTargetSpec { name: "YouTube Web", category: "youtube", url: "https://www.youtube.com" },
        ProbeTargetSpec { name: "Cloudflare Web", category: "cloudflare", url: "https://www.cloudflare.com" },
    ]
}

fn deep_targets() -> Vec<ProbeTargetSpec> {
    vec![
        ProbeTargetSpec { name: "Discord Web", category: "discord_web", url: "https://discord.com" },
        ProbeTargetSpec { name: "Discord Gateway", category: "discord_web", url: "https://gateway.discord.gg" },
        ProbeTargetSpec { name: "Discord CDN", category: "discord_web", url: "https://cdn.discordapp.com" },
        ProbeTargetSpec { name: "Discord Media", category: "discord_voice", url: "https://discord.media" },
        ProbeTargetSpec { name: "DBD Live API", category: "dbd_aws", url: "https://latest.live.dbd.bhvronline.com" },
        ProbeTargetSpec { name: "DBD Steam Auth", category: "dbd_aws", url: "https://steam.live.bhvrdbd.com" },
        ProbeTargetSpec { name: "DBD CDN", category: "dbd_aws", url: "https://cdn.live.bhvrdbd.com" },
        ProbeTargetSpec { name: "AWS GameLift EU-Central", category: "dbd_aws", url: "https://gamelift.eu-central-1.amazonaws.com" },
        ProbeTargetSpec { name: "AWS GameLift Ping EU", category: "dbd_aws", url: "https://gamelift-ping.eu-central-1.api.aws" },
        ProbeTargetSpec { name: "AWS CloudFront", category: "dbd_aws", url: "https://d1.awsstatic.com" },
        ProbeTargetSpec { name: "YouTube Web", category: "youtube", url: "https://www.youtube.com" },
        ProbeTargetSpec { name: "YouTube Media (ytimg)", category: "youtube", url: "https://i.ytimg.com" },
        ProbeTargetSpec { name: "YouTube Redirector", category: "youtube", url: "https://redirector.googlevideo.com" },
        ProbeTargetSpec { name: "Cloudflare Web", category: "cloudflare", url: "https://www.cloudflare.com" },
    ]
}

pub fn preset_weights(preset: SmartPickerPreset) -> (f64, f64, f64, f64, f64, f64) {
    // (discord_web, discord_voice, dbd_aws, youtube, anti_tspu, cloudflare)
    match preset {
        SmartPickerPreset::DiscordDbdAws => (0.20, 0.25, 0.30, 0.05, 0.15, 0.05),
        SmartPickerPreset::Balanced => (0.20, 0.20, 0.20, 0.20, 0.15, 0.05),
        SmartPickerPreset::Discord => (0.30, 0.45, 0.05, 0.05, 0.10, 0.05),
        SmartPickerPreset::Youtube => (0.10, 0.05, 0.05, 0.55, 0.20, 0.05),
    }
}

fn pct_ok(items: &[&EndpointProbeResult]) -> f64 {
    if items.is_empty() {
        return 0.0;
    }
    let ok = items
        .iter()
        .filter(|e| e.verdict == ProbeVerdict::Ok)
        .count();
    (ok as f64 / items.len() as f64) * 100.0
}

pub fn compute_score(
    file_name: &str,
    stage: &str,
    preset: SmartPickerPreset,
    endpoints: &[EndpointProbeResult],
    voice_probe: Option<&DiscordVoiceProbe>,
    dpi_16kb_ok: usize,
    dpi_16kb_total: usize,
    baseline: Option<&BaselineMap>,
    strategy: Option<&StrategyInfo>,
) -> SmartPickerConfigScore {
    let warnings = strategy.map(|s| s.warnings.clone()).unwrap_or_default();
    if stage == "failed" || (endpoints.is_empty() && voice_probe.is_none() && dpi_16kb_total == 0) {
        let mut notes = vec!["Стратегия не запустилась (ошибка старта winws.exe)".to_string()];
        for w in &warnings {
            if w.severity == "error" {
                notes.push(format!("Дефект конфига: {}", w.message));
            } else if w.severity == "warning" {
                notes.push(format!("Предупреждение: {}", w.message));
            }
        }
        return SmartPickerConfigScore {
            file_name: file_name.to_string(),
            stage: stage.to_string(),
            total_score: 0.0,
            subsystems: SubsystemScores::default(),
            median_latency_ms: None,
            dpi_16kb_ok: 0,
            dpi_16kb_total,
            discord_voice_ok: false,
            dbd_aws_ok: 0,
            dbd_aws_total: 0,
            youtube_ok: 0,
            youtube_total: 0,
            notes,
            endpoints: Vec::new(),
            voice_probe: None,
            warnings,
        };
    }

    let dc_web: Vec<&EndpointProbeResult> = endpoints
        .iter()
        .filter(|e| e.category == "discord_web")
        .collect();
    let dbd_aws: Vec<&EndpointProbeResult> = endpoints
        .iter()
        .filter(|e| e.category == "dbd_aws")
        .collect();
    let yt: Vec<&EndpointProbeResult> = endpoints
        .iter()
        .filter(|e| e.category == "youtube")
        .collect();
    let cf: Vec<&EndpointProbeResult> = endpoints
        .iter()
        .filter(|e| e.category == "cloudflare")
        .collect();

    let discord_web_score = pct_ok(&dc_web);
    let dbd_aws_score = pct_ok(&dbd_aws);
    let youtube_score = pct_ok(&yt);
    let cloudflare_score = pct_ok(&cf);

    let discord_voice_score = if let Some(vp) = voice_probe {
        let tcp_ok = vp
            .tcp_endpoints
            .iter()
            .filter(|e| e.verdict == ProbeVerdict::Ok)
            .count() as f64
            / vp.tcp_endpoints.len().max(1) as f64;
        let stun_ok = vp.stun_probes.iter().filter(|s| s.ok).count() as f64
            / vp.stun_probes.len().max(1) as f64;
        let quic_ok = vp.quic_probes.iter().filter(|q| q.ok).count() as f64
            / vp.quic_probes.len().max(1) as f64;
        (tcp_ok * 0.40 + stun_ok * 0.45 + quic_ok * 0.15) * 100.0
    } else {
        // Estimate from Discord Gateway in screening
        discord_web_score
    };

    let anti_tspu_score = if dpi_16kb_total > 0 {
        (dpi_16kb_ok as f64 / dpi_16kb_total as f64) * 100.0
    } else {
        0.0
    };

    let (w_dcw, w_dcv, w_dbd, w_yt, w_tspu, w_cf) = preset_weights(preset);
    let mut total = discord_web_score * w_dcw
        + discord_voice_score * w_dcv
        + dbd_aws_score * w_dbd
        + youtube_score * w_yt
        + anti_tspu_score * w_tspu
        + cloudflare_score * w_cf;

    // Median latency calculation & small tie-breaker penalty for slow handshakes
    let mut latencies: Vec<f64> = endpoints
        .iter()
        .filter(|e| e.verdict == ProbeVerdict::Ok)
        .filter_map(|e| e.total_ms)
        .collect();
    latencies.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median_latency_ms = if latencies.is_empty() {
        None
    } else {
        Some(latencies[latencies.len() / 2])
    };
    if let Some(med) = median_latency_ms {
        // Subtract up to 3 points for high latency (>300ms)
        let penalty = ((med - 150.0).max(0.0) / 300.0).min(3.0);
        total = (total - penalty).max(0.0);
    }

    let mut notes = Vec::new();
    if let Some(base) = baseline {
        let fixed_count = endpoints
            .iter()
            .filter(|e| {
                e.verdict == ProbeVerdict::Ok
                    && base
                        .get(&e.name)
                        .map(|v| *v != ProbeVerdict::Ok)
                        .unwrap_or(false)
            })
            .count();
        if fixed_count > 0 {
            notes.push(format!("Исправлено заблокированных целей относительно Baseline: {fixed_count}"));
        }
    }

    for w in &warnings {
        if w.severity == "error" {
            total = (total - 8.0).max(0.0);
            notes.push(format!("Дефект конфига: {}", w.message));
        } else if w.severity == "warning" {
            notes.push(format!("Предупреждение: {}", w.message));
        }
    }

    let dbd_aws_ok = dbd_aws.iter().filter(|e| e.verdict == ProbeVerdict::Ok).count();
    let youtube_ok = yt.iter().filter(|e| e.verdict == ProbeVerdict::Ok).count();
    let discord_voice_ok = voice_probe.map(|v| v.voice_ready).unwrap_or(false);

    SmartPickerConfigScore {
        file_name: file_name.to_string(),
        stage: stage.to_string(),
        total_score: (total * 10.0).round() / 10.0,
        subsystems: SubsystemScores {
            discord_web: (discord_web_score * 10.0).round() / 10.0,
            discord_voice: (discord_voice_score * 10.0).round() / 10.0,
            dbd_aws: (dbd_aws_score * 10.0).round() / 10.0,
            youtube: (youtube_score * 10.0).round() / 10.0,
            anti_tspu: (anti_tspu_score * 10.0).round() / 10.0,
            cloudflare: (cloudflare_score * 10.0).round() / 10.0,
        },
        median_latency_ms,
        dpi_16kb_ok,
        dpi_16kb_total,
        discord_voice_ok,
        dbd_aws_ok,
        dbd_aws_total: dbd_aws.len(),
        youtube_ok,
        youtube_total: yt.len(),
        notes,
        endpoints: endpoints.to_vec(),
        voice_probe: voice_probe.cloned(),
        warnings,
    }
}

fn emit_log(tx: &broadcast::Sender<WsEvent>, level: &str, message: impl Into<String>) {
    let _ = tx.send(WsEvent::Log {
        level: level.to_string(),
        message: message.into(),
        ts: Utc::now().format("%H:%M:%S").to_string(),
    });
}

fn emit_progress(
    tx: &broadcast::Sender<WsEvent>,
    stage: &str,
    current: usize,
    total: usize,
    config_name: Option<String>,
    message: impl Into<String>,
) {
    let _ = tx.send(WsEvent::SmartPickerProgress {
        stage: stage.to_string(),
        current,
        total,
        config_name,
        message: message.into(),
    });
}

async fn run_endpoint_batch(specs: Vec<ProbeTargetSpec>) -> Vec<EndpointProbeResult> {
    let futs = specs
        .into_iter()
        .map(|s| probe_endpoint_deep(s.name, s.category, s.url, Duration::from_secs(3)));
    futures_util::future::join_all(futs).await
}

pub async fn run_smart_picker(
    zapret_root: &Path,
    req: SmartPickerRequest,
    tx: broadcast::Sender<WsEvent>,
    cancel: CancellationToken,
) -> Result<SmartPickerResult, String> {
    let gf = read_game_filter(zapret_root);
    let ytws = read_youtube_ws(zapret_root);
    let all_strategies = list_strategies(zapret_root, &gf, &ytws);
    let has_v2 = zapret_root.join("bin").join("winws2.exe").exists();
    let selected: Vec<StrategyInfo> = if req.configs.is_empty() {
        if has_v2 {
            all_strategies
                .into_iter()
                .filter(|s| s.engine == "winws2")
                .collect()
        } else {
            all_strategies
        }
    } else {
        all_strategies
            .into_iter()
            .filter(|s| req.configs.iter().any(|c| c == &s.file_name))
            .collect()
    };

    if selected.is_empty() {
        return Err("Не выбрано ни одной стратегии (.bat)".to_string());
    }

    emit_log(
        &tx,
        "info",
        format!("Запуск Умного подбора: {} конфигов, профиль {:?}", selected.len(), req.preset),
    );

    let guard = TestSessionGuard::enter(zapret_root, req.switch_ipset_any)?;

    let mut baseline_score: Option<SmartPickerConfigScore> = None;
    let mut baseline_map: Option<BaselineMap> = None;

    // Stage 0: Baseline
    if req.run_baseline && !cancel.is_cancelled() {
        emit_progress(&tx, "Baseline (без Zapret)", 0, selected.len(), None, "Замер линии провайдера без Zapret...");
        emit_log(&tx, "info", "Этап 0: замер Baseline без Zapret");
        let eps = run_endpoint_batch(deep_targets()).await;
        let vp = probe_discord_voice().await;
        let dpi = run_dpi_16kb_suite(None, 3, cancel.clone()).await;
        let dpi_ok = dpi.iter().filter(|d| !d.warned && d.lines.iter().any(|l| l.status == "OK")).count();

        let mut map = BaselineMap::new();
        for e in &eps {
            map.insert(e.name.clone(), e.verdict);
        }
        baseline_map = Some(map);
        baseline_score = Some(compute_score(
            "BASELINE",
            "baseline",
            req.preset,
            &eps,
            Some(&vp),
            dpi_ok,
            dpi.len(),
            None,
            None,
        ));
    }

    // Stage 1: Fast Screening
    let mut screening_scores: Vec<SmartPickerConfigScore> = Vec::new();
    let total_configs = selected.len();

    for (idx, strat) in selected.iter().enumerate() {
        if cancel.is_cancelled() {
            break;
        }
        emit_progress(
            &tx,
            "Скрининг",
            idx + 1,
            total_configs,
            Some(strat.file_name.clone()),
            format!("Тестирование {}", strat.file_name),
        );

        if let Err(e) = start_standalone_strategy(zapret_root, &strat.file_name) {
            emit_log(&tx, "warn", format!("{} не запустился: {e}", strat.file_name));
            let failed = compute_score(
                &strat.file_name,
                "failed",
                req.preset,
                &[],
                None,
                0,
                0,
                baseline_map.as_ref(),
                Some(strat),
            );
            let _ = tx.send(WsEvent::SmartPickerPartial { item: failed.clone() });
            screening_scores.push(failed);
            continue;
        }

        tokio::time::sleep(Duration::from_millis(650)).await;

        let eps = run_endpoint_batch(screening_targets()).await;
        let dpi_quick = run_dpi_16kb_suite(None, 2, cancel.clone()).await;
        let dpi_ok = dpi_quick
            .iter()
            .filter(|d| !d.warned && d.lines.iter().any(|l| l.status == "OK"))
            .count();

        let item = compute_score(
            &strat.file_name,
            "screening",
            req.preset,
            &eps,
            None,
            dpi_ok,
            dpi_quick.len(),
            baseline_map.as_ref(),
            Some(strat),
        );
        emit_log(
            &tx,
            "info",
            format!("[Скрининг] {} => {:.1} баллов", strat.file_name, item.total_score),
        );
        let _ = tx.send(WsEvent::SmartPickerPartial { item: item.clone() });
        screening_scores.push(item);

        stop_winws_only();
    }

    // Sort screening and pick Top-N for Deep Benchmark
    screening_scores.sort_by(|a, b| {
        b.total_score
            .partial_cmp(&a.total_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let top_n = req.deep_top_n.clamp(1, 15).min(screening_scores.len());
    let top_names: Vec<String> = screening_scores
        .iter()
        .filter(|s| s.stage != "failed")
        .take(top_n)
        .map(|s| s.file_name.clone())
        .collect();

    let mut final_map: std::collections::HashMap<String, SmartPickerConfigScore> = screening_scores
        .into_iter()
        .map(|s| (s.file_name.clone(), s))
        .collect();

    // Stage 2: Deep Benchmark
    for (idx, file_name) in top_names.iter().enumerate() {
        if cancel.is_cancelled() {
            break;
        }
        let Some(strat) = selected.iter().find(|s| &s.file_name == file_name) else {
            continue;
        };
        emit_progress(
            &tx,
            "Глубокий бенчмарк",
            idx + 1,
            top_names.len(),
            Some(file_name.clone()),
            format!("Полный тест (Discord Voice + DBD/AWS + 16-20КБ): {file_name}"),
        );

        if start_standalone_strategy(zapret_root, file_name).is_err() {
            continue;
        }
        tokio::time::sleep(Duration::from_millis(750)).await;

        let (eps, vp, dpi) = tokio::join!(
            run_endpoint_batch(deep_targets()),
            probe_discord_voice(),
            run_dpi_16kb_suite(None, 4, cancel.clone())
        );

        let dpi_ok = dpi
            .iter()
            .filter(|d| !d.warned && d.lines.iter().any(|l| l.status == "OK"))
            .count();

        let deep_item = compute_score(
            file_name,
            "deep",
            req.preset,
            &eps,
            Some(&vp),
            dpi_ok,
            dpi.len(),
            baseline_map.as_ref(),
            Some(strat),
        );
        emit_log(
            &tx,
            "ok",
            format!(
                "[Глубокий тест] {} => {:.1} баллов (Voice: {}, DBD/AWS: {}/{}, 16KB: {}/{})",
                file_name,
                deep_item.total_score,
                if deep_item.discord_voice_ok { "OK" } else { "WARN" },
                deep_item.dbd_aws_ok,
                deep_item.dbd_aws_total,
                deep_item.dpi_16kb_ok,
                deep_item.dpi_16kb_total
            ),
        );
        let _ = tx.send(WsEvent::SmartPickerPartial {
            item: deep_item.clone(),
        });
        final_map.insert(file_name.clone(), deep_item);
        stop_winws_only();
    }

    let mut results: Vec<SmartPickerConfigScore> = final_map.into_values().collect();
    results.sort_by(|a, b| {
        b.total_score
            .partial_cmp(&a.total_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut winner = results.iter().find(|r| r.stage != "failed").cloned();
    let mut fake_tune_results = Vec::new();
    let mut recommended_discord_fake = None;

    // Stage 3: Optional Discord UDP Fake Tuner
    if req.auto_tune_udp_fake && !cancel.is_cancelled() {
        if let Some(ref w) = winner {
            let uses_active_fake = selected
                .iter()
                .find(|s| s.file_name == w.file_name)
                .map(|s| {
                    s.raw_args
                        .iter()
                        .any(|a| a.to_ascii_uppercase().contains("ACTIVE_DISCORD_UDP.BIN"))
                })
                .unwrap_or(false);

            if !w.discord_voice_ok && !uses_active_fake {
                emit_log(
                    &tx,
                    "info",
                    format!(
                        "Автоподбор ACTIVE_DISCORD_UDP.bin пропущен: {} использует встроенный UDP-фейк",
                        w.file_name
                    ),
                );
            } else if !w.discord_voice_ok && uses_active_fake {
                emit_progress(
                    &tx,
                    "Автоподбор UDP-фейка",
                    1,
                    1,
                    Some(w.file_name.clone()),
                    "Подбор оптимального .bin фейка для ACTIVE_DISCORD_UDP.bin...",
                );
                let active_dc_path = zapret_root.join("bin").join("ACTIVE_DISCORD_UDP.bin");
                let orig_dc_bytes = fs::read(&active_dc_path).ok();
                let orig_fake = get_active_fakes(zapret_root).current_discord_fake;
                let candidates = [
                    "quic_initial_www_google_com.bin",
                    "quic_initial_5ka_ru.bin",
                    "quic_initial_4pda_to.bin",
                    "quic_initial_rutube_ru.bin",
                    "stun.bin",
                    "stun2.bin",
                ];

                let mut best_fake_name: Option<String> = None;
                let mut best_fake_score = -1isize;

                for cand in candidates {
                    if cancel.is_cancelled() {
                        break;
                    }
                    if !zapret_root.join("bin").join(cand).exists() {
                        continue;
                    }
                    if replace_active_fake(zapret_root, "discord", cand).is_err() {
                        continue;
                    }
                    if start_standalone_strategy(zapret_root, &w.file_name).is_err() {
                        continue;
                    }
                    tokio::time::sleep(Duration::from_millis(600)).await;
                    let vp = probe_discord_voice().await;
                    stop_winws_only();

                    let stun_ok = vp.stun_probes.iter().filter(|s| s.ok).count();
                    let quic_ok = vp.quic_probes.iter().filter(|q| q.ok).count();
                    let rtts: Vec<f64> = vp.stun_probes.iter().filter_map(|s| s.rtt_ms).collect();
                    let avg_rtt = if rtts.is_empty() {
                        None
                    } else {
                        Some(rtts.iter().sum::<f64>() / rtts.len() as f64)
                    };
                    let rank = (stun_ok as isize) * 10 + (quic_ok as isize) * 3;
                    if rank > best_fake_score {
                        best_fake_score = rank;
                        best_fake_name = Some(cand.to_string());
                    }

                    fake_tune_results.push(FakeTuneCandidate {
                        bin_name: cand.to_string(),
                        stun_ok,
                        stun_total: vp.stun_probes.len(),
                        quic_ok,
                        quic_total: vp.quic_probes.len(),
                        avg_rtt_ms: avg_rtt,
                        selected: false,
                    });
                }

                if !cancel.is_cancelled() && best_fake_score > 0 {
                    if let Some(ref best) = best_fake_name {
                        for f in &mut fake_tune_results {
                            if &f.bin_name == best {
                                f.selected = true;
                            }
                        }
                        let _ = replace_active_fake(zapret_root, "discord", best);
                        recommended_discord_fake = Some(best.clone());
                    }
                } else if let Some(bytes) = orig_dc_bytes {
                    let _ = fs::write(&active_dc_path, bytes);
                } else if let Some(orig) = orig_fake {
                    let _ = replace_active_fake(zapret_root, "discord", &orig);
                }
            }
        }
    }

    // Restore original service and ipset cleanly
    guard.restore();

    let winner_reason = if let Some(ref w) = winner {
        format!(
            "Набрала {:.1}/100: Discord Web {:.0}%, Discord Voice {:.0}%, DBD/AWS {:.0}% ({}/{}), YouTube {:.0}% ({}/{}), 16-20КБ ТСПУ {}/{}.",
            w.total_score,
            w.subsystems.discord_web,
            w.subsystems.discord_voice,
            w.subsystems.dbd_aws,
            w.dbd_aws_ok,
            w.dbd_aws_total,
            w.subsystems.youtube,
            w.youtube_ok,
            w.youtube_total,
            w.dpi_16kb_ok,
            w.dpi_16kb_total
        )
    } else {
        "Ни одна стратегия не завершила проверку успешно.".to_string()
    };

    // Save report to utils/test results/
    let run_id = Utc::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    let results_dir = zapret_root.join("utils").join("test results");
    let _ = fs::create_dir_all(&results_dir);
    let json_path = results_dir.join(format!("zapret_studio_{run_id}.json"));
    let txt_path = results_dir.join(format!("zapret_studio_{run_id}.txt"));

    let final_result = SmartPickerResult {
        run_id: run_id.clone(),
        ran_at: Utc::now().to_rfc3339(),
        preset: req.preset,
        baseline: baseline_score,
        results,
        winner: winner.take(),
        winner_reason,
        fake_tune_results,
        recommended_discord_fake,
        saved_report_path: Some(json_path.to_string_lossy().into_owned()),
    };

    if let Ok(json_str) = serde_json::to_string_pretty(&final_result) {
        let _ = fs::write(&json_path, json_str);
    }

    let mut txt_lines = vec![
        format!("Zapret Studio Smart Picker Report ({})", final_result.ran_at),
        format!("Preset: {:?}", final_result.preset),
        format!(
            "Winner: {}",
            final_result
                .winner
                .as_ref()
                .map(|w| format!("{} ({:.1}/100)", w.file_name, w.total_score))
                .unwrap_or_else(|| "None".to_string())
        ),
        final_result.winner_reason.clone(),
        String::new(),
        "=== RANKING ===".to_string(),
    ];
    for r in &final_result.results {
        txt_lines.push(format!(
            "{:<32} | {:>5.1} | DC_Web {:>3.0}% | DC_Voice {:>3.0}% | DBD/AWS {:>3.0}% | YT {:>3.0}% | 16KB {}/{}",
            r.file_name,
            r.total_score,
            r.subsystems.discord_web,
            r.subsystems.discord_voice,
            r.subsystems.dbd_aws,
            r.subsystems.youtube,
            r.dpi_16kb_ok,
            r.dpi_16kb_total
        ));
    }
    let _ = fs::write(&txt_path, txt_lines.join("\r\n"));

    let _ = tx.send(WsEvent::SmartPickerDone {
        result: final_result.clone(),
    });
    Ok(final_result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_ep(name: &str, cat: &str, verdict: ProbeVerdict, ms: f64) -> EndpointProbeResult {
        EndpointProbeResult {
            name: name.to_string(),
            category: cat.to_string(),
            url: format!("https://{name}"),
            host: name.to_string(),
            resolved_ip: Some("1.1.1.1".to_string()),
            verdict,
            http_status: Some(200),
            dns_ms: Some(5.0),
            tcp_ms: Some(20.0),
            tls_ms: Some(30.0),
            ttfb_ms: Some(40.0),
            total_ms: Some(ms),
            bytes_read: 65536,
            detail: "OK".to_string(),
        }
    }

    #[test]
    fn scoring_ranks_across_presets() {
        let perfect_eps = vec![
            mk_ep("Discord Web", "discord_web", ProbeVerdict::Ok, 80.0),
            mk_ep("DBD Live API", "dbd_aws", ProbeVerdict::Ok, 90.0),
            mk_ep("YouTube Web", "youtube", ProbeVerdict::Ok, 70.0),
            mk_ep("Cloudflare Web", "cloudflare", ProbeVerdict::Ok, 50.0),
        ];
        let broken_dbd = vec![
            mk_ep("Discord Web", "discord_web", ProbeVerdict::Ok, 80.0),
            mk_ep("DBD Live API", "dbd_aws", ProbeVerdict::DpiSniRst, 90.0),
            mk_ep("YouTube Web", "youtube", ProbeVerdict::Ok, 70.0),
            mk_ep("Cloudflare Web", "cloudflare", ProbeVerdict::Ok, 50.0),
        ];

        for preset in [
            SmartPickerPreset::DiscordDbdAws,
            SmartPickerPreset::Balanced,
            SmartPickerPreset::Discord,
            SmartPickerPreset::Youtube,
        ] {
            let s1 = compute_score("good.bat", "deep", preset, &perfect_eps, None, 4, 4, None, None);
            let s2 = compute_score("bad_dbd.bat", "deep", preset, &broken_dbd, None, 4, 4, None, None);
            assert!(
                s1.total_score > s2.total_score,
                "preset {:?}: expected {} > {}",
                preset,
                s1.total_score,
                s2.total_score
            );
        }
    }

    #[test]
    fn failed_strategy_scores_zero() {
        let failed = compute_score(
            "broken.bat",
            "failed",
            SmartPickerPreset::DiscordDbdAws,
            &[],
            None,
            0,
            0,
            None,
            None,
        );
        assert_eq!(failed.total_score, 0.0);
        assert_eq!(failed.subsystems.discord_web, 0.0);
        assert_eq!(failed.subsystems.anti_tspu, 0.0);
    }
}
