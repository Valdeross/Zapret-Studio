use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use rand::RngCore;
use regex::Regex;
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio_native_tls::TlsConnector;
use tokio_util::sync::CancellationToken;

use crate::models::{
    DiscordVoiceProbe, Dpi16KbProtoLine, Dpi16KbTargetResult, EndpointProbeResult, ProbeVerdict,
    QuicProbeResult, StunProbeResult, TracertHop, TspuLabReport, TtlEstimate,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct ProbeTargetSpec {
    pub name: &'static str,
    pub category: &'static str,
    pub url: &'static str,
}

pub fn default_tspu_endpoints() -> Vec<ProbeTargetSpec> {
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
        ProbeTargetSpec { name: "Cloudflare CDN", category: "cloudflare", url: "https://cdnjs.cloudflare.com" },
    ]
}

pub fn build_tls_client_hello(sni: &str) -> Vec<u8> {
    let mut random = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut random);

    let sni_bytes = sni.as_bytes();
    let sni_entry_len = 3 + sni_bytes.len();
    let sni_list_len = sni_entry_len;
    let sni_ext_len = 2 + sni_list_len;

    // Extensions: server_name + supported_versions(TLS 1.3, 1.2) + ec_point_formats + supported_groups + signature_algs
    let mut extensions = Vec::new();
    // server_name (0x0000)
    extensions.extend_from_slice(&0x0000u16.to_be_bytes());
    extensions.extend_from_slice(&(sni_ext_len as u16).to_be_bytes());
    extensions.extend_from_slice(&(sni_list_len as u16).to_be_bytes());
    extensions.push(0x00); // host_name
    extensions.extend_from_slice(&(sni_bytes.len() as u16).to_be_bytes());
    extensions.extend_from_slice(sni_bytes);

    // supported_groups (0x000a)
    extensions.extend_from_slice(&[0x00, 0x0a, 0x00, 0x08, 0x00, 0x06, 0x00, 0x1d, 0x00, 0x17, 0x00, 0x18]);
    // signature_algorithms (0x000d)
    extensions.extend_from_slice(&[0x00, 0x0d, 0x00, 0x08, 0x00, 0x06, 0x04, 0x03, 0x08, 0x04, 0x04, 0x01]);
    // supported_versions (0x002b)
    extensions.extend_from_slice(&[0x00, 0x2b, 0x00, 0x05, 0x04, 0x03, 0x04, 0x03, 0x03]);

    let cipher_suites: [u8; 10] = [
        0x13, 0x01, // TLS_AES_128_GCM_SHA256
        0x13, 0x02, // TLS_AES_256_GCM_SHA384
        0xc0, 0x2f, // ECDHE_RSA_WITH_AES_128_GCM_SHA256
        0xc0, 0x2b, // ECDHE_ECDSA_WITH_AES_128_GCM_SHA256
        0x00, 0x9c, // RSA_WITH_AES_128_GCM_SHA256
    ];

    let mut body = Vec::new();
    body.extend_from_slice(&[0x03, 0x03]); // TLS 1.2 legacy version
    body.extend_from_slice(&random);
    body.push(0x00); // session_id_len = 0
    body.extend_from_slice(&(cipher_suites.len() as u16).to_be_bytes());
    body.extend_from_slice(&cipher_suites);
    body.push(0x01); // compression methods len
    body.push(0x00); // null compression
    body.extend_from_slice(&(extensions.len() as u16).to_be_bytes());
    body.extend_from_slice(&extensions);

    let mut handshake = Vec::new();
    handshake.push(0x01); // ClientHello
    let hs_len = body.len() as u32;
    handshake.push(((hs_len >> 16) & 0xff) as u8);
    handshake.push(((hs_len >> 8) & 0xff) as u8);
    handshake.push((hs_len & 0xff) as u8);
    handshake.extend_from_slice(&body);

    let mut record = Vec::new();
    record.push(0x16); // Handshake
    record.extend_from_slice(&[0x03, 0x01]); // TLS 1.0 record layer
    record.extend_from_slice(&(handshake.len() as u16).to_be_bytes());
    record.extend_from_slice(&handshake);
    record
}

pub async fn probe_raw_tls_sni(addr: SocketAddr, sni: &str, timeout: Duration) -> (bool, String) {
    let Ok(Ok(mut stream)) = tokio::time::timeout(timeout, TcpStream::connect(addr)).await else {
        return (false, "TCP connect failed".to_string());
    };
    let ch = build_tls_client_hello(sni);
    if let Err(e) = stream.write_all(&ch).await {
        return (false, format!("write error: {e}"));
    }
    let mut buf = [0u8; 64];
    match tokio::time::timeout(timeout, stream.read(&mut buf)).await {
        Ok(Ok(n)) if n > 0 => {
            if buf[0] == 0x16 || buf[0] == 0x15 {
                (true, format!("TLS response ({n} bytes)"))
            } else {
                (false, format!("Unexpected byte 0x{:02x}", buf[0]))
            }
        }
        Ok(Ok(_)) => (false, "EOF immediately after ClientHello".to_string()),
        Ok(Err(e)) => (false, format!("Reset/error: {e}")),
        Err(_) => (false, "Timeout waiting ServerHello (SNI drop)".to_string()),
    }
}

pub fn extract_host_port(url: &str) -> (String, u16, String) {
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let default_port = if url.starts_with("http://") { 80 } else { 443 };
    let (host_port, path) = match without_scheme.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (without_scheme, "/".to_string()),
    };
    let (host, port) = match host_port.split_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().unwrap_or(default_port)),
        None => (host_port.to_string(), default_port),
    };
    (host, port, path)
}

pub async fn probe_endpoint_deep(
    name: &str,
    category: &str,
    url: &str,
    timeout: Duration,
) -> EndpointProbeResult {
    let total_start = Instant::now();
    let (host, port, path) = extract_host_port(url);
    let is_https = !url.starts_with("http://");

    // 1. DNS
    let dns_start = Instant::now();
    let lookup_target = (host.clone(), port);
    let lookup_res = tokio::time::timeout(
        Duration::from_secs(3),
        tokio::net::lookup_host(lookup_target),
    )
    .await;

    let addrs: Vec<SocketAddr> = match lookup_res {
        Ok(Ok(iter)) => iter.filter(|a| a.is_ipv4()).collect(),
        _ => {
            return EndpointProbeResult {
                name: name.to_string(),
                category: category.to_string(),
                url: url.to_string(),
                host,
                resolved_ip: None,
                verdict: ProbeVerdict::DnsHijackOrMitm,
                http_status: None,
                dns_ms: Some(dns_start.elapsed().as_secs_f64() * 1000.0),
                tcp_ms: None,
                tls_ms: None,
                ttfb_ms: None,
                total_ms: Some(total_start.elapsed().as_secs_f64() * 1000.0),
                bytes_read: 0,
                detail: "Ошибка DNS-резолва (хост не найден)".to_string(),
            };
        }
    };

    let dns_ms = dns_start.elapsed().as_secs_f64() * 1000.0;
    let Some(target_addr) = addrs.first().copied() else {
        return EndpointProbeResult {
            name: name.to_string(),
            category: category.to_string(),
            url: url.to_string(),
            host,
            resolved_ip: None,
            verdict: ProbeVerdict::Error,
            http_status: None,
            dns_ms: Some(dns_ms),
            tcp_ms: None,
            tls_ms: None,
            ttfb_ms: None,
            total_ms: Some(total_start.elapsed().as_secs_f64() * 1000.0),
            bytes_read: 0,
            detail: "Нет IPv4 адреса".to_string(),
        };
    };

    let resolved_ip = Some(target_addr.ip().to_string());
    if let IpAddr::V4(ip4) = target_addr.ip() {
        if ip4.is_private() || ip4.is_loopback() || ip4.is_unspecified() {
            return EndpointProbeResult {
                name: name.to_string(),
                category: category.to_string(),
                url: url.to_string(),
                host,
                resolved_ip,
                verdict: ProbeVerdict::DnsHijackOrMitm,
                http_status: None,
                dns_ms: Some(dns_ms),
                tcp_ms: None,
                tls_ms: None,
                ttfb_ms: None,
                total_ms: Some(total_start.elapsed().as_secs_f64() * 1000.0),
                bytes_read: 0,
                detail: format!("DNS вернул локальный/заглушечный IP {ip4}"),
            };
        }
    }

    // 2. TCP Connect
    let tcp_start = Instant::now();
    let tcp_stream = match tokio::time::timeout(timeout, TcpStream::connect(target_addr)).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            let msg = e.to_string();
            let verdict = if msg.to_ascii_lowercase().contains("refused") || msg.contains("10061") {
                ProbeVerdict::IpRst
            } else {
                ProbeVerdict::IpBlackhole
            };
            return EndpointProbeResult {
                name: name.to_string(),
                category: category.to_string(),
                url: url.to_string(),
                host,
                resolved_ip,
                verdict,
                http_status: None,
                dns_ms: Some(dns_ms),
                tcp_ms: Some(tcp_start.elapsed().as_secs_f64() * 1000.0),
                tls_ms: None,
                ttfb_ms: None,
                total_ms: Some(total_start.elapsed().as_secs_f64() * 1000.0),
                bytes_read: 0,
                detail: format!("TCP connect error: {msg}"),
            };
        }
        Err(_) => {
            return EndpointProbeResult {
                name: name.to_string(),
                category: category.to_string(),
                url: url.to_string(),
                host,
                resolved_ip,
                verdict: ProbeVerdict::IpBlackhole,
                http_status: None,
                dns_ms: Some(dns_ms),
                tcp_ms: Some(tcp_start.elapsed().as_secs_f64() * 1000.0),
                tls_ms: None,
                ttfb_ms: None,
                total_ms: Some(total_start.elapsed().as_secs_f64() * 1000.0),
                bytes_read: 0,
                detail: "TCP SYN timeout (IP-пул не отвечает)".to_string(),
            };
        }
    };
    let tcp_ms = tcp_start.elapsed().as_secs_f64() * 1000.0;

    // 3. TLS + HTTP
    let mut tls_ms = None;
    let ttfb_start = Instant::now();
    let mut bytes_read = 0usize;
    let mut header_buf = Vec::new();
    let mut froze_mid_stream = false;
    let mut stream_err: Option<String> = None;

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Mozilla/5.0 ZapretStudio\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );

    if is_https {
        let Ok(native_conn) = native_tls::TlsConnector::builder().build() else {
            return EndpointProbeResult {
                name: name.to_string(),
                category: category.to_string(),
                url: url.to_string(),
                host,
                resolved_ip,
                verdict: ProbeVerdict::Error,
                http_status: None,
                dns_ms: Some(dns_ms),
                tcp_ms: Some(tcp_ms),
                tls_ms: None,
                ttfb_ms: None,
                total_ms: None,
                bytes_read: 0,
                detail: "TLS builder error".to_string(),
            };
        };
        let tls_conn = TlsConnector::from(native_conn);
        let tls_start = Instant::now();
        let mut tls_stream = match tokio::time::timeout(timeout, tls_conn.connect(&host, tcp_stream)).await {
            Ok(Ok(s)) => {
                tls_ms = Some(tls_start.elapsed().as_secs_f64() * 1000.0);
                s
            }
            Ok(Err(e)) => {
                let msg = e.to_string();
                let lower = msg.to_ascii_lowercase();
                let verdict = if lower.contains("certificate") || lower.contains("trust") || lower.contains("name") {
                    ProbeVerdict::DnsHijackOrMitm
                } else if lower.contains("reset") || lower.contains("10054") || lower.contains("eof") {
                    ProbeVerdict::DpiSniRst
                } else {
                    ProbeVerdict::DpiSniDrop
                };
                return EndpointProbeResult {
                    name: name.to_string(),
                    category: category.to_string(),
                    url: url.to_string(),
                    host,
                    resolved_ip,
                    verdict,
                    http_status: None,
                    dns_ms: Some(dns_ms),
                    tcp_ms: Some(tcp_ms),
                    tls_ms: Some(tls_start.elapsed().as_secs_f64() * 1000.0),
                    ttfb_ms: None,
                    total_ms: Some(total_start.elapsed().as_secs_f64() * 1000.0),
                    bytes_read: 0,
                    detail: format!("TLS ClientHello прерван: {msg}"),
                };
            }
            Err(_) => {
                return EndpointProbeResult {
                    name: name.to_string(),
                    category: category.to_string(),
                    url: url.to_string(),
                    host,
                    resolved_ip,
                    verdict: ProbeVerdict::DpiSniDrop,
                    http_status: None,
                    dns_ms: Some(dns_ms),
                    tcp_ms: Some(tcp_ms),
                    tls_ms: Some(tls_start.elapsed().as_secs_f64() * 1000.0),
                    ttfb_ms: None,
                    total_ms: Some(total_start.elapsed().as_secs_f64() * 1000.0),
                    bytes_read: 0,
                    detail: "TLS handshake timeout после ClientHello (DPI drop по SNI)".to_string(),
                };
            }
        };

        if let Err(e) = tls_stream.write_all(req.as_bytes()).await {
            stream_err = Some(e.to_string());
        } else {
            let mut chunk = [0u8; 8192];
            while bytes_read < 65536 {
                match tokio::time::timeout(Duration::from_millis(2500), tls_stream.read(&mut chunk)).await {
                    Ok(Ok(0)) => break,
                    Ok(Ok(n)) => {
                        bytes_read += n;
                        if header_buf.len() < 1024 {
                            let take = n.min(1024 - header_buf.len());
                            header_buf.extend_from_slice(&chunk[..take]);
                        }
                    }
                    Ok(Err(e)) => {
                        stream_err = Some(e.to_string());
                        break;
                    }
                    Err(_) => {
                        froze_mid_stream = true;
                        break;
                    }
                }
            }
        }
    } else {
        let mut plain = tcp_stream;
        if let Err(e) = plain.write_all(req.as_bytes()).await {
            stream_err = Some(e.to_string());
        } else {
            let mut chunk = [0u8; 8192];
            while bytes_read < 65536 {
                match tokio::time::timeout(Duration::from_millis(2500), plain.read(&mut chunk)).await {
                    Ok(Ok(0)) => break,
                    Ok(Ok(n)) => {
                        bytes_read += n;
                        if header_buf.len() < 1024 {
                            let take = n.min(1024 - header_buf.len());
                            header_buf.extend_from_slice(&chunk[..take]);
                        }
                    }
                    Ok(Err(e)) => {
                        stream_err = Some(e.to_string());
                        break;
                    }
                    Err(_) => {
                        froze_mid_stream = true;
                        break;
                    }
                }
            }
        }
    }

    let ttfb_ms = if bytes_read > 0 {
        Some(ttfb_start.elapsed().as_secs_f64() * 1000.0)
    } else {
        None
    };

    let http_status = parse_http_status(&header_buf);
    let total_ms = Some(total_start.elapsed().as_secs_f64() * 1000.0);

    let (verdict, detail) = classify_http_result(http_status, bytes_read, froze_mid_stream, stream_err.as_deref());

    EndpointProbeResult {
        name: name.to_string(),
        category: category.to_string(),
        url: url.to_string(),
        host,
        resolved_ip,
        verdict,
        http_status,
        dns_ms: Some(dns_ms),
        tcp_ms: Some(tcp_ms),
        tls_ms,
        ttfb_ms,
        total_ms,
        bytes_read,
        detail,
    }
}

fn parse_http_status(header_bytes: &[u8]) -> Option<u16> {
    let text = String::from_utf8_lossy(header_bytes);
    let first_line = text.lines().next()?;
    let parts: Vec<&str> = first_line.split_whitespace().collect();
    if parts.len() >= 2 && parts[0].starts_with("HTTP/") {
        return parts[1].parse::<u16>().ok();
    }
    None
}

pub fn classify_http_result(
    http_status: Option<u16>,
    bytes_read: usize,
    froze_mid_stream: bool,
    stream_err: Option<&str>,
) -> (ProbeVerdict, String) {
    if froze_mid_stream && bytes_read > 0 && bytes_read < 32768 {
        return (
            ProbeVerdict::Tspu16KbFreeze,
            format!("Поток завис после {bytes_read} байт (паттерн ТСПУ 16–20 КБ)"),
        );
    }

    if let Some(code) = http_status {
        if code == 451 || code == 403 {
            // Note: some APIs return 403/404 for bare root GET; treat 451 always as GEO_BLOCK, 403 on web as GEO_BLOCK/CF
            if code == 451 {
                return (ProbeVerdict::GeoBlock, "HTTP 451 (Геоблокировка по региону)".to_string());
            }
            if bytes_read > 0 {
                return (ProbeVerdict::Ok, format!("HTTP {code} (соединение установлено, {bytes_read} B)"));
            }
            return (ProbeVerdict::GeoBlock, "HTTP 403 Forbidden".to_string());
        }
        return (ProbeVerdict::Ok, format!("HTTP {code}, прочитано {bytes_read} B"));
    }

    if bytes_read > 0 {
        return (ProbeVerdict::Ok, format!("Получено {bytes_read} B"));
    }

    if let Some(err) = stream_err {
        return (ProbeVerdict::DpiSniRst, format!("Обрыв потока: {err}"));
    }

    (ProbeVerdict::Timeout, "Нет HTTP-ответа".to_string())
}

#[derive(Debug, Deserialize)]
struct SuiteEntry {
    id: String,
    provider: String,
    country: String,
    host: String,
}

fn fallback_dpi_16kb_targets() -> Vec<(String, String, String, String)> {
    vec![
        ("CF-Workers".into(), "Cloudflare".into(), "US/EU".into(), "speed.cloudflare.com/__down?bytes=65536".into()),
        ("Hetzner-FSN".into(), "Hetzner".into(), "DE".into(), "fsn1-speed.hetzner.com/100MB.bin".into()),
        ("OVH-GRA".into(), "OVH".into(), "FR".into(), "proof.ovh.net/files/1Mb.dat".into()),
        ("Discord-CDN".into(), "Discord/CF".into(), "Global".into(), "cdn.discordapp.com".into()),
        ("AWS-Static".into(), "AWS CloudFront".into(), "Global".into(), "d1.awsstatic.com".into()),
        ("DBD-CDN".into(), "BHVR/AWS".into(), "Global".into(), "cdn.live.bhvrdbd.com".into()),
    ]
}

pub async fn run_dpi_16kb_suite(
    custom_host: Option<&str>,
    max_targets: usize,
    cancel: CancellationToken,
) -> Vec<Dpi16KbTargetResult> {
    let mut targets: Vec<(String, String, String, String)> = Vec::new();
    if let Some(h) = custom_host.filter(|s| !s.trim().is_empty()) {
        let clean = h.trim().trim_start_matches("https://").trim_start_matches("http://").to_string();
        targets.push(("CUSTOM".into(), "Custom".into(), "USR".into(), clean));
    } else {
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(4))
            .build();
        let fetched = if let Ok(c) = client {
            match c.get("https://hyperion-cs.github.io/dpi-checkers/ru/tcp-16-20/suite.v2.json").send().await {
                Ok(r) if r.status().is_success() => r.json::<Vec<SuiteEntry>>().await.ok(),
                _ => None,
            }
        } else {
            None
        };

        if let Some(list) = fetched {
            for e in list.into_iter().take(max_targets) {
                targets.push((e.id, e.provider, e.country, e.host));
            }
        } else {
            targets = fallback_dpi_16kb_targets().into_iter().take(max_targets).collect();
        }
    }

    let payload_file = std::env::temp_dir().join(format!("zapret_studio_64k_{}.bin", uuid::Uuid::new_v4()));
    let mut payload = vec![0u8; 65536];
    rand::thread_rng().fill_bytes(&mut payload);
    let _ = std::fs::write(&payload_file, &payload);

    let sem = Arc::new(Semaphore::new(6));
    let mut handles = Vec::new();

    for (id, provider, country, host) in targets {
        let sem = sem.clone();
        let cancel = cancel.clone();
        let payload_path = payload_file.to_string_lossy().into_owned();
        handles.push(tokio::spawn(async move {
            let _permit = sem.acquire().await.ok();
            if cancel.is_cancelled() {
                return None;
            }
            let protos = [
                ("HTTP", vec!["--http1.1"]),
                ("TLS1.2", vec!["--tlsv1.2", "--tls-max", "1.2"]),
                ("TLS1.3", vec!["--tlsv1.3", "--tls-max", "1.3"]),
            ];

            let mut lines = Vec::new();
            let mut warned = false;
            let url = format!("https://{host}");
            let data_arg = format!("@{payload_path}");

            for (label, extra) in protos {
                if cancel.is_cancelled() {
                    break;
                }
                let mut args = vec![
                    "-q",
                    "--noproxy",
                    "*",
                    "--range",
                    "0-65535",
                    "-m",
                    "5",
                    "--connect-timeout",
                    "3",
                    "-w",
                    "%{http_code} %{size_upload} %{size_download} %{time_total}",
                    "-o",
                    "NUL",
                    "-X",
                    "POST",
                    "--data-binary",
                    &data_arg,
                    "-s",
                ];
                args.extend(extra);
                args.push(&url);

                let out = Command::new("curl.exe")
                    .args(&args)
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                    .await;

                let (code, up_bytes, down_bytes, time_sec, status) = match out {
                    Ok(o) => {
                        let txt = String::from_utf8_lossy(&o.stdout).trim().to_string();
                        let exit_ok = o.status.success();
                        let parts: Vec<&str> = txt.split_whitespace().collect();
                        if parts.len() == 4 {
                            let code = parts[0].to_string();
                            let up = parts[1].parse::<u64>().unwrap_or(0);
                            let down = parts[2].parse::<u64>().unwrap_or(0);
                            let tm = parts[3].parse::<f64>().unwrap_or(0.0);

                            let st = if !exit_ok && up > 0 && down == 0 && tm >= 4.5 {
                                warned = true;
                                "LIKELY_BLOCKED"
                            } else if !exit_ok {
                                if o.status.code() == Some(35) {
                                    "UNSUPPORTED"
                                } else {
                                    "FAIL"
                                }
                            } else {
                                "OK"
                            };
                            (code, up, down, tm, st.to_string())
                        } else {
                            let st = if o.status.code() == Some(35) { "UNSUPPORTED" } else { "FAIL" };
                            ("ERR".to_string(), 0, 0, 0.0, st.to_string())
                        }
                    }
                    Err(_) => ("ERR".to_string(), 0, 0, 0.0, "FAIL".to_string()),
                };

                lines.push(Dpi16KbProtoLine {
                    protocol: label.to_string(),
                    code,
                    up_bytes,
                    down_bytes,
                    time_sec,
                    status,
                });
            }

            Some(Dpi16KbTargetResult {
                id,
                provider,
                country,
                host,
                lines,
                warned,
            })
        }));
    }

    let mut results = Vec::new();
    for h in handles {
        if let Ok(Some(item)) = h.await {
            results.push(item);
        }
    }
    let _ = std::fs::remove_file(&payload_file);
    results
}

pub async fn probe_tspu_ttl(target_host: &str) -> TtlEstimate {
    let candidate = target_host
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or("discord.com");
    let valid_host = !candidate.is_empty()
        && !candidate.starts_with('-')
        && candidate
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-');
    let clean_host = if valid_host {
        candidate.to_string()
    } else {
        "discord.com".to_string()
    };

    let out = Command::new("tracert")
        .args(["-d", "-h", "14", "-w", "450", &clean_host])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .await;

    let mut hops = Vec::new();
    let hop_re = Regex::new(r"^\s*(\d+)\s+(.+)$").unwrap();
    let ip_re = Regex::new(r"(\d{1,3}(?:\.\d{1,3}){3})").unwrap();
    let ms_re = Regex::new(r"(\d+)\s*(?:ms|мс)").unwrap();

    if let Ok(o) = out {
        let text = String::from_utf8_lossy(&o.stdout);
        for line in text.lines() {
            if let Some(cap) = hop_re.captures(line) {
                let hop_num = cap[1].parse::<u8>().unwrap_or(0);
                if hop_num == 0 {
                    continue;
                }
                let rest = &cap[2];
                let ip = ip_re.captures(rest).map(|c| c[1].to_string());
                let rtt_ms = ms_re.captures(rest).and_then(|c| c[1].parse::<f64>().ok());
                let timed_out = ip.is_none();
                hops.push(TracertHop {
                    hop: hop_num,
                    rtt_ms,
                    ip,
                    timed_out,
                });
            }
        }
    }

    // Heuristic: ISP/regional gateway hops are typically 2..5, TSPU often sits around hop 4..8
    let last_responsive = hops.iter().rfind(|h| !h.timed_out).map(|h| h.hop);
    let est_hop = hops
        .iter()
        .find(|h| h.hop >= 3 && h.rtt_ms.map(|r| r >= 8.0).unwrap_or(false))
        .map(|h| h.hop)
        .or(last_responsive);

    let recommended_ttl_range = match est_hop {
        Some(h) if h <= 4 => "autottl=1:3-8 или ttl=4..6".to_string(),
        Some(h) if h <= 8 => format!("autottl=2 (или ttl={}..{})", h, h + 3),
        _ => "autottl=2 или fooling=ts (без жёсткого ttl)".to_string(),
    };

    let ttl6_assessment = match est_hop {
        Some(h) if h > 6 => format!(
            "Магистральный/ТСПУ узел просматривается на хопе ~{h}. Жёсткий --dpi-desync-ttl=6 (как в ALT11-DISCORD-FIX) может не долетать до ТСПУ"
        ),
        Some(h) => format!(
            "Ближайший транзитный узел на хопе ~{h}. Фиксированный ttl=6 рискован на голосовом UDP; надёжнее использовать fooling=ts/badseq или autottl"
        ),
        None => "Трассировка ограничена, но жёсткий --dpi-desync-ttl=6 часто ломает голосовые каналы при смене маршрута; лучше fooling или отсутствие ttl".to_string(),
    };

    TtlEstimate {
        target_host: clean_host,
        hops,
        estimated_tspu_hop: est_hop,
        recommended_ttl_range,
        ttl6_assessment,
    }
}

pub fn build_stun_binding_request(tx_id: [u8; 12]) -> [u8; 20] {
    let mut pkt = [0u8; 20];
    pkt[0..2].copy_from_slice(&0x0001u16.to_be_bytes()); // Binding Request
    pkt[2..4].copy_from_slice(&0x0000u16.to_be_bytes()); // Length
    pkt[4..8].copy_from_slice(&0x2112_A442u32.to_be_bytes()); // Magic Cookie
    pkt[8..20].copy_from_slice(&tx_id);
    pkt
}

pub fn parse_stun_mapped_addr(buf: &[u8], expected_tx: &[u8; 12]) -> Option<String> {
    if buf.len() < 20 {
        return None;
    }
    let msg_type = u16::from_be_bytes([buf[0], buf[1]]);
    if msg_type != 0x0101 {
        return None;
    }
    if &buf[8..20] != expected_tx {
        return None;
    }
    let mut offset = 20usize;
    while offset + 4 <= buf.len() {
        let attr_type = u16::from_be_bytes([buf[offset], buf[offset + 1]]);
        let attr_len = u16::from_be_bytes([buf[offset + 2], buf[offset + 3]]) as usize;
        offset += 4;
        if offset + attr_len > buf.len() {
            break;
        }
        // XOR-MAPPED-ADDRESS (0x0020)
        if attr_type == 0x0020 && attr_len >= 8 && buf[offset + 1] == 0x01 {
            let port = u16::from_be_bytes([buf[offset + 2], buf[offset + 3]]) ^ 0x2112;
            let ip = [
                buf[offset + 4] ^ 0x21,
                buf[offset + 5] ^ 0x12,
                buf[offset + 6] ^ 0xA4,
                buf[offset + 7] ^ 0x42,
            ];
            return Some(format!("{}.{}.{}.{}:{}", ip[0], ip[1], ip[2], ip[3], port));
        }
        // MAPPED-ADDRESS (0x0001)
        if attr_type == 0x0001 && attr_len >= 8 && buf[offset + 1] == 0x01 {
            let port = u16::from_be_bytes([buf[offset + 2], buf[offset + 3]]);
            return Some(format!(
                "{}.{}.{}.{}:{}",
                buf[offset + 4],
                buf[offset + 5],
                buf[offset + 6],
                buf[offset + 7],
                port
            ));
        }
        let padded = (attr_len + 3) & !3;
        offset += padded;
    }
    Some("STUN Binding OK".to_string())
}

pub async fn probe_stun_server(server: &str, timeout: Duration) -> StunProbeResult {
    let start = Instant::now();
    let Ok(Ok(mut addrs)) = tokio::time::timeout(Duration::from_secs(2), tokio::net::lookup_host(server)).await else {
        return StunProbeResult {
            server: server.to_string(),
            ok: false,
            rtt_ms: None,
            mapped_addr: None,
            detail: "DNS error".to_string(),
        };
    };
    let Some(addr) = addrs.find(|a| a.is_ipv4()) else {
        return StunProbeResult {
            server: server.to_string(),
            ok: false,
            rtt_ms: None,
            mapped_addr: None,
            detail: "No IPv4 address".to_string(),
        };
    };

    let Ok(sock) = UdpSocket::bind("0.0.0.0:0").await else {
        return StunProbeResult {
            server: server.to_string(),
            ok: false,
            rtt_ms: None,
            mapped_addr: None,
            detail: "UDP bind failed".to_string(),
        };
    };

    let mut tx_id = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut tx_id);
    let req = build_stun_binding_request(tx_id);

    if let Err(e) = sock.send_to(&req, addr).await {
        return StunProbeResult {
            server: server.to_string(),
            ok: false,
            rtt_ms: None,
            mapped_addr: None,
            detail: format!("UDP send error: {e}"),
        };
    }

    let mut buf = [0u8; 512];
    match tokio::time::timeout(timeout, sock.recv_from(&mut buf)).await {
        Ok(Ok((n, _))) => {
            let rtt = start.elapsed().as_secs_f64() * 1000.0;
            if let Some(mapped) = parse_stun_mapped_addr(&buf[..n], &tx_id) {
                StunProbeResult {
                    server: server.to_string(),
                    ok: true,
                    rtt_ms: Some(rtt),
                    mapped_addr: Some(mapped),
                    detail: "UDP STUN OK".to_string(),
                }
            } else {
                StunProbeResult {
                    server: server.to_string(),
                    ok: false,
                    rtt_ms: Some(rtt),
                    mapped_addr: None,
                    detail: "Invalid STUN response".to_string(),
                }
            }
        }
        Ok(Err(e)) => StunProbeResult {
            server: server.to_string(),
            ok: false,
            rtt_ms: None,
            mapped_addr: None,
            detail: format!("UDP recv error: {e}"),
        },
        Err(_) => StunProbeResult {
            server: server.to_string(),
            ok: false,
            rtt_ms: None,
            mapped_addr: None,
            detail: "UDP STUN timeout (UDP блокируется)".to_string(),
        },
    }
}

pub async fn probe_quic_udp443(host: &str, timeout: Duration) -> QuicProbeResult {
    let start = Instant::now();
    let Ok(Ok(mut addrs)) = tokio::time::timeout(Duration::from_secs(2), tokio::net::lookup_host((host, 443))).await else {
        return QuicProbeResult {
            host: host.to_string(),
            ok: false,
            rtt_ms: None,
            detail: "DNS error".to_string(),
        };
    };
    let Some(addr) = addrs.find(|a| a.is_ipv4()) else {
        return QuicProbeResult {
            host: host.to_string(),
            ok: false,
            rtt_ms: None,
            detail: "No IPv4".to_string(),
        };
    };

    let Ok(sock) = UdpSocket::bind("0.0.0.0:0").await else {
        return QuicProbeResult {
            host: host.to_string(),
            ok: false,
            rtt_ms: None,
            detail: "UDP bind failed".to_string(),
        };
    };

    // Minimal QUIC v1 Version Negotiation trigger packet (1200 bytes padded with unrecognised version 0x0a0a0a0a)
    let mut pkt = vec![0u8; 1200];
    pkt[0] = 0xC0; // Long header
    pkt[1..5].copy_from_slice(&[0x0a, 0x0a, 0x0a, 0x0a]); // GREASE version -> forces Version Negotiation reply if UDP 443 passes!
    pkt[5] = 0x08; // DCID len
    rand::thread_rng().fill_bytes(&mut pkt[6..14]);
    pkt[14] = 0x08; // SCID len
    rand::thread_rng().fill_bytes(&mut pkt[15..23]);

    if let Err(e) = sock.send_to(&pkt, addr).await {
        return QuicProbeResult {
            host: host.to_string(),
            ok: false,
            rtt_ms: None,
            detail: format!("UDP send error: {e}"),
        };
    }

    let mut buf = [0u8; 1500];
    match tokio::time::timeout(timeout, sock.recv_from(&mut buf)).await {
        Ok(Ok((n, _))) if n > 0 => QuicProbeResult {
            host: host.to_string(),
            ok: true,
            rtt_ms: Some(start.elapsed().as_secs_f64() * 1000.0),
            detail: format!("QUIC UDP/443 прошёл ({n} B)"),
        },
        Ok(_) | Err(_) => QuicProbeResult {
            host: host.to_string(),
            ok: false,
            rtt_ms: None,
            detail: "QUIC UDP/443 timeout (ТСПУ режет UDP 443)".to_string(),
        },
    }
}

pub async fn probe_discord_voice() -> DiscordVoiceProbe {
    let tcp_fut = futures_util::future::join_all(vec![
        probe_endpoint_deep("Discord Gateway", "discord_voice", "https://gateway.discord.gg", Duration::from_secs(4)),
        probe_endpoint_deep("Discord Media 443", "discord_voice", "https://discord.media", Duration::from_secs(4)),
        probe_endpoint_deep("Discord Media 2053", "discord_voice", "https://discord.media:2053", Duration::from_secs(4)),
    ]);

    let stun_fut = futures_util::future::join_all(vec![
        probe_stun_server("stun.l.google.com:19302", Duration::from_millis(2200)),
        probe_stun_server("stun1.l.google.com:19302", Duration::from_millis(2200)),
    ]);

    let quic_fut = futures_util::future::join_all(vec![
        probe_quic_udp443("www.google.com", Duration::from_millis(1800)),
        probe_quic_udp443("cloudflare.com", Duration::from_millis(1800)),
    ]);

    let (tcp_endpoints, stun_probes, quic_probes) = tokio::join!(tcp_fut, stun_fut, quic_fut);

    let gw_ok = tcp_endpoints.iter().any(|e| e.name == "Discord Gateway" && e.verdict == ProbeVerdict::Ok);
    let stun_ok = stun_probes.iter().any(|s| s.ok);
    let voice_ready = gw_ok && stun_ok;

    let summary = if voice_ready {
        "Gateway и UDP STUN отвечают — голосовой трафик Discord проходит.".to_string()
    } else if !gw_ok && !stun_ok {
        "И Gateway (TCP/TLS), и UDP STUN заблокированы — голос в Discord не подключится.".to_string()
    } else if !stun_ok {
        "Discord Gateway открыт, но UDP STUN не отвечает — возможен бесконечный RTC Connecting (проверьте UDP-фейк и TTL).".to_string()
    } else {
        "UDP STUN работает, но блокируется Discord Gateway/Media (TCP).".to_string()
    };

    DiscordVoiceProbe {
        tcp_endpoints,
        stun_probes,
        quic_probes,
        voice_ready,
        summary,
    }
}

pub async fn run_tspu_lab_report(
    mode_label: &str,
    custom_16kb_host: Option<&str>,
    ttl_target: Option<&str>,
    cancel: CancellationToken,
) -> TspuLabReport {
    let specs = default_tspu_endpoints();
    let endpoint_futs = specs
        .into_iter()
        .map(|s| probe_endpoint_deep(s.name, s.category, s.url, Duration::from_secs(4)));

    let cancel_inner = cancel.clone();
    let work = async move {
        tokio::join!(
            futures_util::future::join_all(endpoint_futs),
            run_dpi_16kb_suite(custom_16kb_host, 8, cancel_inner),
            probe_tspu_ttl(ttl_target.unwrap_or("discord.com")),
            probe_discord_voice()
        )
    };

    tokio::select! {
        _ = cancel.cancelled() => {
            TspuLabReport {
                mode_label: mode_label.to_string(),
                ran_at: Utc::now().to_rfc3339(),
                endpoints: Vec::new(),
                dpi_16kb: Vec::new(),
                dpi_16kb_blocked_count: 0,
                ttl_estimate: None,
                discord_voice: DiscordVoiceProbe {
                    tcp_endpoints: Vec::new(),
                    stun_probes: Vec::new(),
                    quic_probes: Vec::new(),
                    voice_ready: false,
                    summary: "Тест отменён".to_string(),
                },
            }
        }
        (endpoints, dpi_16kb, ttl_estimate, discord_voice) = work => {
            let dpi_16kb_blocked_count = dpi_16kb.iter().filter(|d| d.warned).count();
            TspuLabReport {
                mode_label: mode_label.to_string(),
                ran_at: Utc::now().to_rfc3339(),
                endpoints,
                dpi_16kb,
                dpi_16kb_blocked_count,
                ttl_estimate: Some(ttl_estimate),
                discord_voice,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tls_client_hello_and_stun_packet_validity() {
        let ch = build_tls_client_hello("discord.com");
        assert_eq!(ch[0], 0x16);
        assert_eq!(ch[5], 0x01);
        assert!(ch.windows(b"discord.com".len()).any(|w| w == b"discord.com"));

        let tx = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
        let stun_req = build_stun_binding_request(tx);
        assert_eq!(stun_req.len(), 20);
        assert_eq!(&stun_req[4..8], &[0x21, 0x12, 0xA4, 0x42]);

        // Synthetic STUN Binding Success Response with XOR-MAPPED-ADDRESS 1.2.3.4:12345
        let mut resp = vec![0x01, 0x01, 0x00, 0x0c, 0x21, 0x12, 0xA4, 0x42];
        resp.extend_from_slice(&tx);
        resp.extend_from_slice(&[0x00, 0x20, 0x00, 0x08, 0x00, 0x01]);
        let xport = 12345u16 ^ 0x2112;
        resp.extend_from_slice(&xport.to_be_bytes());
        resp.extend_from_slice(&[1 ^ 0x21, 2 ^ 0x12, 3 ^ 0xA4, 4 ^ 0x42]);
        assert_eq!(parse_stun_mapped_addr(&resp, &tx).as_deref(), Some("1.2.3.4:12345"));
    }

    #[test]
    fn classifier_covers_all_key_verdicts() {
        assert_eq!(
            classify_http_result(None, 18000, true, None).0,
            ProbeVerdict::Tspu16KbFreeze
        );
        assert_eq!(
            classify_http_result(Some(451), 200, false, None).0,
            ProbeVerdict::GeoBlock
        );
        assert_eq!(
            classify_http_result(Some(200), 4096, false, None).0,
            ProbeVerdict::Ok
        );
        assert_eq!(
            classify_http_result(None, 0, false, Some("connection reset")).0,
            ProbeVerdict::DpiSniRst
        );
    }
}
