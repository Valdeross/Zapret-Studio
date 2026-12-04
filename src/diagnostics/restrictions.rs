use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::Deserialize;
use tokio::net::{TcpStream, UdpSocket};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::diagnostics::tspu::probe_quic_udp443;
use crate::diagnostics::tspu::probe_stun_server;
use crate::models::{
    DnsProtocolsStatus, DnsSpoofResult, ExternalIpInfo, MtuStatus, NetworkRestrictionsReport,
    PortMatrixItem, SpeedProbeResult,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Deserialize)]
struct DohJsonResp {
    #[serde(rename = "Answer", default)]
    answer: Vec<DohAnswer>,
}

#[derive(Debug, Deserialize)]
struct DohAnswer {
    #[serde(rename = "type")]
    rtype: u16,
    data: String,
}

#[derive(Debug, Deserialize)]
struct IpWhoIsResp {
    ip: Option<String>,
    country: Option<String>,
    city: Option<String>,
    connection: Option<IpWhoConn>,
}

#[derive(Debug, Deserialize)]
struct IpWhoConn {
    asn: Option<u64>,
    isp: Option<String>,
}

async fn fetch_external_ip() -> ExternalIpInfo {
    let Ok(client) = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(4)).build() else {
        return ExternalIpInfo::default();
    };
    if let Ok(r) = client.get("https://ipwho.is/").send().await {
        if let Ok(info) = r.json::<IpWhoIsResp>().await {
            if info.ip.is_some() {
                return ExternalIpInfo {
                    ip: info.ip,
                    isp: info.connection.as_ref().and_then(|c| c.isp.clone()),
                    asn: info
                        .connection
                        .as_ref()
                        .and_then(|c| c.asn.map(|a| format!("AS{a}"))),
                    country: info.country,
                    city: info.city,
                };
            }
        }
    }
    if let Ok(r) = client.get("https://ifconfig.me/ip").send().await {
        if let Ok(ip) = r.text().await {
            return ExternalIpInfo {
                ip: Some(ip.trim().to_string()),
                ..Default::default()
            };
        }
    }
    ExternalIpInfo::default()
}

async fn query_doh_a(client: &reqwest::Client, url: &str) -> Vec<String> {
    let Ok(resp) = client
        .get(url)
        .header("Accept", "application/dns-json")
        .send()
        .await
    else {
        return Vec::new();
    };
    let Ok(parsed) = resp.json::<DohJsonResp>().await else {
        return Vec::new();
    };
    parsed
        .answer
        .into_iter()
        .filter(|a| a.rtype == 1)
        .map(|a| a.data)
        .collect()
}

fn is_stub_or_private_ip(ip_str: &str) -> bool {
    let Ok(IpAddr::V4(ip)) = ip_str.parse::<IpAddr>() else {
        return false;
    };
    let o = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_unspecified()
        || (o[0] == 100 && (64..=127).contains(&o[1]))
}

async fn check_dns_spoof_domain(client: &reqwest::Client, domain: &str) -> DnsSpoofResult {
    let sys_fut = tokio::time::timeout(
        Duration::from_secs(3),
        tokio::net::lookup_host((domain, 443)),
    );
    let cf_url = format!("https://cloudflare-dns.com/dns-query?name={domain}&type=A");
    let gg_url = format!("https://dns.google/resolve?name={domain}&type=A");

    let (sys_res, doh_cf_ips, doh_google_ips) = tokio::join!(
        sys_fut,
        query_doh_a(client, &cf_url),
        query_doh_a(client, &gg_url)
    );

    let system_ips: Vec<String> = match sys_res {
        Ok(Ok(iter)) => iter
            .filter(|a| a.is_ipv4())
            .map(|a| a.ip().to_string())
            .collect(),
        _ => Vec::new(),
    };

    let reference = if !doh_cf_ips.is_empty() {
        &doh_cf_ips
    } else {
        &doh_google_ips
    };

    let (spoofed, reason) = if system_ips.iter().any(|ip| is_stub_or_private_ip(ip)) {
        (true, "Системный DNS вернул локальный или заглушечный IP".to_string())
    } else if system_ips.is_empty() && !reference.is_empty() {
        (true, "Системный DNS не резолвит домен, хотя DoH видит IP (DNS-блокировка)".to_string())
    } else if system_ips.is_empty() && reference.is_empty() {
        (false, "Не удалось опросить ни системный DNS, ни DoH".to_string())
    } else if reference.is_empty() {
        (false, "Системный DNS ответил (DoH недоступен для сверки)".to_string())
    } else {
        // Compare /16 prefix overlap (CDNs use Anycast/regional IPs, so exact IP match isn't required)
        let same_subnet = system_ips.iter().any(|sip| {
            let s_pref: Vec<&str> = sip.split('.').take(2).collect();
            reference.iter().any(|rip| rip.split('.').take(2).collect::<Vec<_>>() == s_pref)
        });
        if same_subnet || system_ips.iter().any(|s| reference.contains(s)) {
            (false, "Совпадает с эталонным DoH".to_string())
        } else {
            (
                false,
                "Отличаются Anycast IP (проверьте вручную при проблемах входа)".to_string(),
            )
        }
    };

    DnsSpoofResult {
        domain: domain.to_string(),
        system_ips,
        doh_cf_ips,
        doh_google_ips,
        spoofed,
        reason,
    }
}

async fn probe_plain_dns_udp53(dns_ip: Ipv4Addr) -> (bool, Option<f64>) {
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0").await else {
        return (false, None);
    };
    // Minimal DNS A query for "example.com"
    let pkt: [u8; 29] = [
        0x12, 0x34, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o', b'm', 0x00,
        0x00, 0x01, 0x00, 0x01,
    ];
    let addr = SocketAddr::new(IpAddr::V4(dns_ip), 53);
    let start = Instant::now();
    if sock.send_to(&pkt, addr).await.is_err() {
        return (false, None);
    }
    let mut buf = [0u8; 512];
    match tokio::time::timeout(Duration::from_millis(1800), sock.recv_from(&mut buf)).await {
        Ok(Ok((n, _))) if n > 12 => (true, Some(start.elapsed().as_secs_f64() * 1000.0)),
        _ => (false, None),
    }
}

async fn check_mtu_and_ipv6() -> MtuStatus {
    let mut max_payload: Option<u16> = None;
    for size in [1472u16, 1452, 1400, 1300] {
        let size_s = size.to_string();
        let out = Command::new("ping")
            .args(["-n", "1", "-f", "-l", &size_s, "-w", "900", "1.1.1.1"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .await;
        if let Ok(o) = out {
            let txt = String::from_utf8_lossy(&o.stdout);
            if o.status.success() && txt.to_ascii_uppercase().contains("TTL=") {
                max_payload = Some(size);
                break;
            }
        }
    }

    let ipv6_reachable = tokio::time::timeout(
        Duration::from_millis(1500),
        TcpStream::connect("[2606:4700:4700::1111]:443"),
    )
    .await
    .map(|r| r.is_ok())
    .unwrap_or(false);

    let estimated_mtu = max_payload.map(|p| p + 28);
    let warning = if ipv6_reachable {
        Some("IPv6 активен: если провайдер выдает IPv6, часть трафика Discord/YouTube может идти мимо IPv4-правил.".to_string())
    } else if estimated_mtu.map(|m| m < 1480).unwrap_or(false) {
        Some("Уменьшенный MTU линии (PPPoE/туннель): следите за размерами фейков и MSS.".to_string())
    } else {
        None
    };

    MtuStatus {
        max_payload_bytes: max_payload,
        estimated_mtu,
        ipv6_reachable,
        warning,
    }
}

async fn measure_download_speed(
    client: &reqwest::Client,
    label: &str,
    region: &str,
    url: &str,
) -> SpeedProbeResult {
    let start = Instant::now();
    match client
        .get(url)
        .header("Range", "bytes=0-1048575")
        .send()
        .await
    {
        Ok(resp) => {
            if !resp.status().is_success() {
                return SpeedProbeResult {
                    label: label.to_string(),
                    region: region.to_string(),
                    url: url.to_string(),
                    ok: false,
                    bytes: 0,
                    duration_ms: start.elapsed().as_secs_f64() * 1000.0,
                    mbps: 0.0,
                    detail: format!("HTTP {}", resp.status()),
                };
            }
            match resp.bytes().await {
                Ok(b) => {
                    let dur_s = start.elapsed().as_secs_f64().max(0.001);
                    let mbps = (b.len() as f64 * 8.0) / (dur_s * 1_000_000.0);
                    SpeedProbeResult {
                        label: label.to_string(),
                        region: region.to_string(),
                        url: url.to_string(),
                        ok: !b.is_empty(),
                        bytes: b.len(),
                        duration_ms: dur_s * 1000.0,
                        mbps,
                        detail: "OK".to_string(),
                    }
                }
                Err(e) => SpeedProbeResult {
                    label: label.to_string(),
                    region: region.to_string(),
                    url: url.to_string(),
                    ok: false,
                    bytes: 0,
                    duration_ms: start.elapsed().as_secs_f64() * 1000.0,
                    mbps: 0.0,
                    detail: e.to_string(),
                },
            }
        }
        Err(e) => SpeedProbeResult {
            label: label.to_string(),
            region: region.to_string(),
            url: url.to_string(),
            ok: false,
            bytes: 0,
            duration_ms: start.elapsed().as_secs_f64() * 1000.0,
            mbps: 0.0,
            detail: e.to_string(),
        },
    }
}

async fn check_tcp_port(target: &str, port: u16, label: &str) -> PortMatrixItem {
    let start = Instant::now();
    let res = tokio::time::timeout(Duration::from_millis(2200), TcpStream::connect((target, port))).await;
    match res {
        Ok(Ok(_)) => PortMatrixItem {
            protocol: "TCP".to_string(),
            port,
            label: label.to_string(),
            target: target.to_string(),
            ok: true,
            rtt_ms: Some(start.elapsed().as_secs_f64() * 1000.0),
            detail: "OK".to_string(),
        },
        _ => PortMatrixItem {
            protocol: "TCP".to_string(),
            port,
            label: label.to_string(),
            target: target.to_string(),
            ok: false,
            rtt_ms: None,
            detail: "Blocked / Timeout".to_string(),
        },
    }
}

pub async fn run_network_restrictions_report(cancel: CancellationToken) -> NetworkRestrictionsReport {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(7))
        .build()
        .unwrap_or_default();

    let domains = [
        "discord.com",
        "www.youtube.com",
        "deadbydaylight.com",
        "gamelift.eu-central-1.amazonaws.com",
        "www.cloudflare.com",
        "instagram.com",
    ];

    let work = async {
        let spoof_futs = domains.iter().map(|d| check_dns_spoof_domain(&client, d));

        tokio::join!(
            fetch_external_ip(),
            futures_util::future::join_all(spoof_futs),
            probe_plain_dns_udp53(Ipv4Addr::new(1, 1, 1, 1)),
            probe_plain_dns_udp53(Ipv4Addr::new(8, 8, 8, 8)),
            check_tcp_port("1.1.1.1", 853, "DoT"),
            client
                .get("https://cloudflare-dns.com/dns-query?name=example.com&type=A")
                .header("Accept", "application/dns-json")
                .send(),
            check_mtu_and_ipv6(),
            futures_util::future::join_all(vec![
                measure_download_speed(
                    &client,
                    "Yandex Mirror 1MB",
                    "RU",
                    "https://mirror.yandex.ru/ubuntu/ls-lR.gz"
                ),
                measure_download_speed(
                    &client,
                    "Cloudflare 1MB",
                    "Global CDN",
                    "https://speed.cloudflare.com/__down?bytes=1048576"
                ),
                measure_download_speed(
                    &client,
                    "AWS IP-Ranges 1MB",
                    "AWS CF",
                    "https://ip-ranges.amazonaws.com/ip-ranges.json"
                ),
                measure_download_speed(
                    &client,
                    "Google DL",
                    "Google/YT",
                    "https://dl.google.com/dl/cloudsdk/channels/rapid/components-2.json"
                ),
            ]),
            futures_util::future::join_all(vec![
                check_tcp_port("1.1.1.1", 80, "HTTP"),
                check_tcp_port("1.1.1.1", 443, "HTTPS"),
                check_tcp_port("discord.media", 2053, "Discord Media"),
                check_tcp_port("discord.media", 8443, "Discord Alt"),
            ]),
            probe_quic_udp443("cloudflare.com", Duration::from_millis(1800)),
            probe_stun_server("stun.l.google.com:19302", Duration::from_millis(2000)),
            probe_stun_server("stun1.l.google.com:19302", Duration::from_millis(2000)),
        )
    };

    let (
        external_ip,
        dns_spoof,
        (udp53_cf_ok, udp53_cf_rtt),
        (udp53_google_ok, _),
        dot853,
        doh_test,
        mtu,
        speed_tests,
        tcp_ports,
        quic_probe,
        stun_google,
        stun_google_alt,
    ) = tokio::select! {
        _ = cancel.cancelled() => {
            return NetworkRestrictionsReport {
                ran_at: Utc::now().to_rfc3339(),
                external_ip: ExternalIpInfo::default(),
                dns_spoof: Vec::new(),
                dns_protocols: DnsProtocolsStatus {
                    udp53_cf_ok: false,
                    udp53_google_ok: false,
                    dot853_ok: false,
                    doh443_ok: false,
                },
                mtu: MtuStatus {
                    max_payload_bytes: None,
                    estimated_mtu: None,
                    ipv6_reachable: false,
                    warning: None,
                },
                speed_tests: Vec::new(),
                throttling_detected: false,
                throttling_note: "Тест остановлен пользователем.".to_string(),
                port_matrix: Vec::new(),
            };
        }
        res = work => res,
    };

    let doh443_ok = doh_test.map(|r| r.status().is_success()).unwrap_or(false);
    let dns_protocols = DnsProtocolsStatus {
        udp53_cf_ok,
        udp53_google_ok,
        dot853_ok: dot853.ok,
        doh443_ok,
    };

    let ru_speed = speed_tests.iter().find(|s| s.label.contains("Yandex"));
    let cf_speed = speed_tests.iter().find(|s| s.label.contains("Cloudflare"));
    let yt_speed = speed_tests.iter().find(|s| s.region == "Google/YT");
    let ref_mbps = cf_speed
        .filter(|s| s.ok)
        .map(|s| s.mbps)
        .or_else(|| ru_speed.filter(|s| s.ok).map(|s| s.mbps))
        .unwrap_or(0.0);

    let (throttling_detected, throttling_note) = match (cf_speed, yt_speed) {
        (_, Some(yt)) if !yt.ok || (ref_mbps > 10.0 && yt.mbps < ref_mbps * 0.15 && yt.mbps < 3.0) => (
            true,
            "Обнаружено сильное замедление или обрыв Google/YouTube относительно эталонного CDN.".to_string(),
        ),
        (Some(cf), _) if !cf.ok => (
            true,
            "Зарубежный CDN Cloudflare не отдаёт 1 МБ payload (вероятно ТСПУ 16–20 КБ freeze или блокировка).".to_string(),
        ),
        _ => (
            false,
            "Явного шейпинга на тестовых 1 МБ файлах не выявлено.".to_string(),
        ),
    };

    let mut port_matrix = tcp_ports;
    port_matrix.push(dot853);
    port_matrix.push(PortMatrixItem {
        protocol: "UDP".to_string(),
        port: 53,
        label: "Plain DNS".to_string(),
        target: "1.1.1.1".to_string(),
        ok: udp53_cf_ok,
        rtt_ms: udp53_cf_rtt,
        detail: if udp53_cf_ok { "OK" } else { "Blocked" }.to_string(),
    });
    port_matrix.push(PortMatrixItem {
        protocol: "UDP".to_string(),
        port: 443,
        label: "QUIC/HTTP3".to_string(),
        target: "cloudflare.com".to_string(),
        ok: quic_probe.ok,
        rtt_ms: quic_probe.rtt_ms,
        detail: quic_probe.detail,
    });
    port_matrix.push(PortMatrixItem {
        protocol: "UDP".to_string(),
        port: 19302,
        label: "STUN Google".to_string(),
        target: "stun.l.google.com".to_string(),
        ok: stun_google.ok,
        rtt_ms: stun_google.rtt_ms,
        detail: stun_google.detail,
    });
    port_matrix.push(PortMatrixItem {
        protocol: "UDP".to_string(),
        port: 19302,
        label: "STUN Google Alt".to_string(),
        target: "stun1.l.google.com".to_string(),
        ok: stun_google_alt.ok,
        rtt_ms: stun_google_alt.rtt_ms,
        detail: stun_google_alt.detail,
    });

    NetworkRestrictionsReport {
        ran_at: Utc::now().to_rfc3339(),
        external_ip,
        dns_spoof,
        dns_protocols,
        mtu,
        speed_tests,
        throttling_detected,
        throttling_note,
        port_matrix,
    }
}
