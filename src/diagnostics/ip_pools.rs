use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use rand::seq::SliceRandom;
use regex::Regex;
use tokio::net::TcpStream;
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use crate::diagnostics::tspu::{probe_endpoint_deep, probe_raw_tls_sni};
use crate::models::{IpPoolProbeResult, IpPoolSummary, IpPoolsReport, PoolDiagnosis, ProbeVerdict};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone)]
struct PoolSpec {
    provider: String,
    target: String,
    host_header: Option<String>,
    sensitive_sni: String,
}

fn builtin_pool_specs() -> Vec<PoolSpec> {
    vec![
        // Cloudflare
        PoolSpec {
            provider: "Cloudflare Edge (1.1.1.1)".into(),
            target: "1.1.1.1".into(),
            host_header: Some("cloudflare.com".into()),
            sensitive_sni: "discord.com".into(),
        },
        PoolSpec {
            provider: "Cloudflare CDN (104.16.x)".into(),
            target: "104.16.132.229".into(),
            host_header: Some("www.cloudflare.com".into()),
            sensitive_sni: "discord.com".into(),
        },
        PoolSpec {
            provider: "Cloudflare Discord Edge (162.159.x)".into(),
            target: "162.159.135.42".into(),
            host_header: Some("discord.com".into()),
            sensitive_sni: "discord.com".into(),
        },
        // AWS / CloudFront / GameLift
        PoolSpec {
            provider: "AWS GameLift EU-Central".into(),
            target: "gamelift.eu-central-1.amazonaws.com".into(),
            host_header: None,
            sensitive_sni: "gamelift.eu-central-1.amazonaws.com".into(),
        },
        PoolSpec {
            provider: "AWS GameLift Ping EU-West".into(),
            target: "gamelift-ping.eu-west-1.api.aws".into(),
            host_header: None,
            sensitive_sni: "gamelift-ping.eu-west-1.api.aws".into(),
        },
        PoolSpec {
            provider: "AWS CloudFront".into(),
            target: "d1.awsstatic.com".into(),
            host_header: None,
            sensitive_sni: "d1.awsstatic.com".into(),
        },
        PoolSpec {
            provider: "AWS S3".into(),
            target: "s3.amazonaws.com".into(),
            host_header: None,
            sensitive_sni: "s3.amazonaws.com".into(),
        },
        // Dead by Daylight (BHVR)
        PoolSpec {
            provider: "DBD Live API (BHVR)".into(),
            target: "latest.live.dbd.bhvronline.com".into(),
            host_header: None,
            sensitive_sni: "latest.live.dbd.bhvronline.com".into(),
        },
        PoolSpec {
            provider: "DBD Steam Auth".into(),
            target: "steam.live.bhvrdbd.com".into(),
            host_header: None,
            sensitive_sni: "steam.live.bhvrdbd.com".into(),
        },
        PoolSpec {
            provider: "DBD CDN".into(),
            target: "cdn.live.bhvrdbd.com".into(),
            host_header: None,
            sensitive_sni: "cdn.live.bhvrdbd.com".into(),
        },
        // Discord & Google
        PoolSpec {
            provider: "Discord Main".into(),
            target: "discord.com".into(),
            host_header: None,
            sensitive_sni: "discord.com".into(),
        },
        PoolSpec {
            provider: "Google / YouTube GGC".into(),
            target: "redirector.googlevideo.com".into(),
            host_header: None,
            sensitive_sni: "redirector.googlevideo.com".into(),
        },
        // Hosters often checked in RU TSPU tests
        PoolSpec {
            provider: "Hetzner (DE)".into(),
            target: "fsn1-speed.hetzner.com".into(),
            host_header: None,
            sensitive_sni: "fsn1-speed.hetzner.com".into(),
        },
        PoolSpec {
            provider: "OVH (FR)".into(),
            target: "proof.ovh.net".into(),
            host_header: None,
            sensitive_sni: "proof.ovh.net".into(),
        },
    ]
}

fn sample_ips_from_ipset(path: &Path, provider_label: &str, count: usize) -> Vec<PoolSpec> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut candidates = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let base_ip = trimmed.split('/').next().unwrap_or("");
        if let Ok(ip4) = base_ip.parse::<Ipv4Addr>() {
            let oct = ip4.octets();
            if oct[0] != 0 && oct[0] != 10 && oct[0] != 127 && oct[0] != 203 {
                // Convert network .0 to .1 or .2 so it's a reachable host candidate
                let host_ip = if oct[3] == 0 {
                    Ipv4Addr::new(oct[0], oct[1], oct[2], 1)
                } else {
                    ip4
                };
                candidates.push(host_ip.to_string());
            }
        }
    }
    let mut rng = rand::thread_rng();
    candidates.shuffle(&mut rng);
    candidates
        .into_iter()
        .take(count)
        .map(|ip| PoolSpec {
            provider: provider_label.to_string(),
            target: ip,
            host_header: None,
            sensitive_sni: "example.com".to_string(),
        })
        .collect()
}

async fn ping_ipv4(target: &str) -> (bool, Option<f64>) {
    let start = Instant::now();
    let out = Command::new("ping")
        .args(["-n", "1", "-w", "1000", target])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .await;

    let ms_re = Regex::new(r"[=<]\s*(\d+)\s*(?:ms|мс)").unwrap();
    match out {
        Ok(o) => {
            let text = String::from_utf8_lossy(&o.stdout);
            let has_ttl = text.to_ascii_uppercase().contains("TTL=");
            if o.status.success() && has_ttl {
                let rtt = ms_re
                    .captures(&text)
                    .and_then(|c| c[1].parse::<f64>().ok())
                    .or_else(|| Some(start.elapsed().as_secs_f64() * 1000.0));
                (true, rtt)
            } else {
                (false, None)
            }
        }
        Err(_) => (false, None),
    }
}

async fn probe_single_pool(spec: PoolSpec) -> IpPoolProbeResult {
    // 1. Resolve IP if domain
    let resolved_ip = if spec.target.parse::<IpAddr>().is_ok() {
        Some(spec.target.clone())
    } else {
        match tokio::time::timeout(
            Duration::from_secs(3),
            tokio::net::lookup_host((spec.target.as_str(), 443)),
        )
        .await
        {
            Ok(Ok(mut iter)) => iter.find(|a| a.is_ipv4()).map(|a| a.ip().to_string()),
            _ => None,
        }
    };

    let Some(ip_str) = resolved_ip.clone() else {
        return IpPoolProbeResult {
            provider: spec.provider,
            target: spec.target,
            host_header: spec.host_header,
            resolved_ip: None,
            icmp_ok: false,
            icmp_ms: None,
            tcp443_ok: false,
            tcp443_ms: None,
            neutral_sni_ok: false,
            target_sni_ok: false,
            payload_64kb_ok: false,
            http_status: None,
            diagnosis: PoolDiagnosis::Error,
            explanation: "Не удалось разрешить DNS".to_string(),
        };
    };

    let Ok(ip_addr) = ip_str.parse::<IpAddr>() else {
        return IpPoolProbeResult {
            provider: spec.provider,
            target: spec.target,
            host_header: spec.host_header,
            resolved_ip,
            icmp_ok: false,
            icmp_ms: None,
            tcp443_ok: false,
            tcp443_ms: None,
            neutral_sni_ok: false,
            target_sni_ok: false,
            payload_64kb_ok: false,
            http_status: None,
            diagnosis: PoolDiagnosis::Error,
            explanation: "Некорректный IP".to_string(),
        };
    };

    let sock_addr = SocketAddr::new(ip_addr, 443);

    // 2. ICMP + TCP 443
    let (icmp_res, tcp_res) = tokio::join!(ping_ipv4(&ip_str), async {
        let st = Instant::now();
        match tokio::time::timeout(Duration::from_millis(2500), TcpStream::connect(sock_addr)).await {
            Ok(Ok(_)) => (true, Some(st.elapsed().as_secs_f64() * 1000.0)),
            _ => (false, None),
        }
    });

    let (icmp_ok, icmp_ms) = icmp_res;
    let (tcp443_ok, tcp443_ms) = tcp_res;

    if !tcp443_ok {
        return IpPoolProbeResult {
            provider: spec.provider,
            target: spec.target,
            host_header: spec.host_header,
            resolved_ip,
            icmp_ok,
            icmp_ms,
            tcp443_ok: false,
            tcp443_ms: None,
            neutral_sni_ok: false,
            target_sni_ok: false,
            payload_64kb_ok: false,
            http_status: None,
            diagnosis: PoolDiagnosis::IpBanned,
            explanation: if icmp_ok {
                "ICMP отвечает, но TCP 443 заблокирован / порт закрыт на пути — Zapret по L7 здесь бессилен.".to_string()
            } else {
                "Ни ICMP, ни TCP 443 не отвечают — жёсткий бан IP-пула / маршрутизации (нужен VPN/прокси).".to_string()
            },
        };
    }

    // 3. Neutral SNI vs Target SNI
    let ((neutral_ok, _), (target_ok, _)) = tokio::join!(
        probe_raw_tls_sni(sock_addr, "example.com", Duration::from_millis(2500)),
        probe_raw_tls_sni(sock_addr, &spec.sensitive_sni, Duration::from_millis(2500))
    );

    // 4. Deep HTTP/64KB check if domain target
    let mut payload_64kb_ok = target_ok;
    let mut http_status = None;
    let mut deep_verdict = ProbeVerdict::Ok;

    if spec.target.parse::<IpAddr>().is_err() {
        let url = format!("https://{}", spec.target);
        let deep = probe_endpoint_deep(&spec.provider, "ip_pool", &url, Duration::from_secs(4)).await;
        http_status = deep.http_status;
        deep_verdict = deep.verdict;
        payload_64kb_ok = deep.verdict == ProbeVerdict::Ok;
    }

    let (diagnosis, explanation) = if deep_verdict == ProbeVerdict::GeoBlock {
        (
            PoolDiagnosis::GeoBlocked,
            "TCP/TLS прошёл, но сервер вернул 451/403 (геоблокировка на стороне сервиса).".to_string(),
        )
    } else if !target_ok || deep_verdict == ProbeVerdict::DpiSniRst
        || deep_verdict == ProbeVerdict::DpiSniDrop
        || deep_verdict == ProbeVerdict::Tspu16KbFreeze
    {
        (
            PoolDiagnosis::TspuDpi,
            if neutral_ok && !target_ok {
                "IP и нейтральный SNI проходят, но целевой SNI режется ТСПУ — устраняется подбором Zapret".to_string()
            } else if deep_verdict == ProbeVerdict::Tspu16KbFreeze {
                "IP доступен, но поток зависает на 16–20 КБ — это ТСПУ, устраняется Zapret".to_string()
            } else {
                "TCP 443 открыт, но TLS/HTTP режется ТСПУ — устраняется подбором стратегии Zapret".to_string()
            },
        )
    } else if target_ok && payload_64kb_ok {
        (
            PoolDiagnosis::Ok,
            "Пул и TLS/данные полностью доступны.".to_string(),
        )
    } else {
        (
            PoolDiagnosis::TspuDpi,
            "TCP 443 открыт, но обмен данными прерван — вероятное вмешательство DPI/ТСПУ.".to_string(),
        )
    };

    IpPoolProbeResult {
        provider: spec.provider,
        target: spec.target,
        host_header: spec.host_header,
        resolved_ip,
        icmp_ok,
        icmp_ms,
        tcp443_ok,
        tcp443_ms,
        neutral_sni_ok: neutral_ok,
        target_sni_ok: target_ok,
        payload_64kb_ok,
        http_status,
        diagnosis,
        explanation,
    }
}

pub async fn run_ip_pools_report(
    zapret_root: &Path,
    mode_label: &str,
    custom_targets: Vec<String>,
    sample_amazon_ipset: bool,
    sample_cloudflare_ipset: bool,
    cancel: CancellationToken,
) -> IpPoolsReport {
    let mut specs = builtin_pool_specs();

    if sample_amazon_ipset {
        let p = zapret_root.join("lists").join("ipset-amazon.txt");
        specs.extend(sample_ips_from_ipset(&p, "AWS ipset-amazon.txt sample", 3));
    }
    if sample_cloudflare_ipset {
        let p = zapret_root.join("lists").join("ipset-cloudflare.txt");
        specs.extend(sample_ips_from_ipset(&p, "Cloudflare ipset sample", 2));
    }
    for t in custom_targets {
        let clean = t.trim().trim_start_matches("https://").trim_start_matches("http://");
        if clean.is_empty() {
            continue;
        }
        let target_ip_or_host = clean.split('/').next().unwrap_or(clean).to_string();
        specs.push(PoolSpec {
            provider: "Пользовательская цель".to_string(),
            target: target_ip_or_host.clone(),
            host_header: None,
            sensitive_sni: if target_ip_or_host.parse::<IpAddr>().is_ok() {
                "discord.com".to_string()
            } else {
                target_ip_or_host
            },
        });
    }

    let sem = Arc::new(Semaphore::new(8));
    let futs = specs.into_iter().map(|spec| {
        let sem = sem.clone();
        let cancel = cancel.clone();
        async move {
            let _permit = sem.acquire().await.ok()?;
            if cancel.is_cancelled() {
                return None;
            }
            tokio::select! {
                _ = cancel.cancelled() => None,
                r = probe_single_pool(spec) => Some(r),
            }
        }
    });

    let results: Vec<IpPoolProbeResult> = futures_util::future::join_all(futs)
        .await
        .into_iter()
        .flatten()
        .collect();
    let mut summary = IpPoolSummary::default();
    for r in &results {
        match r.diagnosis {
            PoolDiagnosis::Ok => summary.ok += 1,
            PoolDiagnosis::TspuDpi => summary.tspu_dpi += 1,
            PoolDiagnosis::IpBanned => summary.ip_banned += 1,
            PoolDiagnosis::GeoBlocked => summary.geo_blocked += 1,
            PoolDiagnosis::Error => summary.error += 1,
        }
    }

    IpPoolsReport {
        mode_label: mode_label.to_string(),
        ran_at: Utc::now().to_rfc3339(),
        results,
        summary,
    }
}
