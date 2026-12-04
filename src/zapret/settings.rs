use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::Utc;
use sha2::{Digest, Sha256};
use windows_sys::Win32::Globalization::{MultiByteToWideChar, CP_OEMCP};

use crate::models::{
    ActiveFakesInfo, AllSettingsResponse, DiagnosticCheckItem, FakeBinInfo, GameFilterSettings,
    IpsetSettings, SystemDiagnosticsReport, YoutubeWsSettings,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn read_game_filter(zapret_root: &Path) -> GameFilterSettings {
    let flag_file = zapret_root.join("utils").join("game_filter.enabled");
    let mut settings = GameFilterSettings {
        mode: "disabled".to_string(),
        tcp_range: "1024-65535".to_string(),
        udp_range: "1024-65535".to_string(),
    };

    let Ok(raw) = fs::read_to_string(&flag_file) else {
        return settings;
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "mode" => settings.mode = val.to_ascii_lowercase(),
                "tcp" if validate_port_range(val) => settings.tcp_range = val.replace(' ', ""),
                "udp" if validate_port_range(val) => settings.udp_range = val.replace(' ', ""),
                _ => {}
            }
        } else {
            let lower = trimmed.to_ascii_lowercase();
            if matches!(lower.as_str(), "all" | "tcp" | "udp" | "disabled") {
                settings.mode = lower;
            }
        }
    }

    if !matches!(settings.mode.as_str(), "disabled" | "all" | "tcp" | "udp") {
        settings.mode = "disabled".to_string();
    }

    settings
}

pub fn validate_port_range(input: &str) -> bool {
    let clean = input.replace(' ', "");
    if clean.is_empty() {
        return false;
    }
    for part in clean.split(',') {
        if let Some((a, b)) = part.split_once('-') {
            let Ok(start) = a.parse::<u32>() else {
                return false;
            };
            let Ok(end) = b.parse::<u32>() else {
                return false;
            };
            if start < 1 || end > 65535 || start > end {
                return false;
            }
        } else {
            let Ok(port) = part.parse::<u32>() else {
                return false;
            };
            if port < 1 || port > 65535 {
                return false;
            }
        }
    }
    true
}

pub fn write_game_filter(
    zapret_root: &Path,
    mode: &str,
    tcp_range: &str,
    udp_range: &str,
) -> Result<GameFilterSettings, String> {
    let mode_norm = mode.trim().to_ascii_lowercase();
    if !matches!(mode_norm.as_str(), "disabled" | "all" | "tcp" | "udp") {
        return Err("Некорректный режим Game Filter".to_string());
    }
    let tcp_clean = tcp_range.replace(' ', "");
    let udp_clean = udp_range.replace(' ', "");
    if !validate_port_range(&tcp_clean) || !validate_port_range(&udp_clean) {
        return Err("Некорректный диапазон портов (допустимо 1-65535, например 1024-65535)".to_string());
    }

    let utils_dir = zapret_root.join("utils");
    fs::create_dir_all(&utils_dir).map_err(|e| e.to_string())?;
    let flag_file = utils_dir.join("game_filter.enabled");
    let content = format!("mode={mode_norm}\r\ntcp={tcp_clean}\r\nudp={udp_clean}\r\n");
    fs::write(&flag_file, content).map_err(|e| format!("Ошибка записи {}: {}", flag_file.display(), e))?;

    Ok(GameFilterSettings {
        mode: mode_norm,
        tcp_range: tcp_clean,
        udp_range: udp_clean,
    })
}

pub fn get_ipset_status(zapret_root: &Path) -> IpsetSettings {
    let lists_dir = zapret_root.join("lists");
    let list_file = lists_dir.join("ipset-all.txt");
    let backup_file = lists_dir.join("ipset-all.txt.backup");
    let has_backup = backup_file.exists();

    let Ok(raw) = fs::read_to_string(&list_file) else {
        return IpsetSettings {
            mode: "none".to_string(),
            line_count: 0,
            has_backup,
        };
    };

    let non_empty_lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    if non_empty_lines.is_empty() {
        return IpsetSettings {
            mode: "any".to_string(),
            line_count: 0,
            has_backup,
        };
    }
    if raw.contains("203.0.113.113/32") && non_empty_lines.len() <= 2 {
        return IpsetSettings {
            mode: "none".to_string(),
            line_count: non_empty_lines.len(),
            has_backup,
        };
    }

    IpsetSettings {
        mode: "loaded".to_string(),
        line_count: non_empty_lines.len(),
        has_backup,
    }
}

pub fn set_ipset_mode(zapret_root: &Path, target_mode: &str) -> Result<IpsetSettings, String> {
    let lists_dir = zapret_root.join("lists");
    fs::create_dir_all(&lists_dir).map_err(|e| e.to_string())?;
    let list_file = lists_dir.join("ipset-all.txt");
    let backup_file = lists_dir.join("ipset-all.txt.backup");

    let current = get_ipset_status(zapret_root);
    if current.mode == target_mode {
        return Ok(current);
    }

    // Preserve loaded list in ipset-all.txt.backup if leaving loaded mode
    if current.mode == "loaded" && list_file.exists() {
        fs::copy(&list_file, &backup_file)
            .map_err(|e| format!("Не удалось создать резервную копию ipset: {e}"))?;
    }

    match target_mode {
        "none" => {
            fs::write(&list_file, "203.0.113.113/32\r\n").map_err(|e| e.to_string())?;
        }
        "any" => {
            fs::write(&list_file, "").map_err(|e| e.to_string())?;
        }
        "loaded" => {
            if backup_file.exists() {
                fs::copy(&backup_file, &list_file)
                    .map_err(|e| format!("Не удалось восстановить ipset-all.txt.backup: {e}"))?;
            } else {
                return Err("Нет резервной копии ipset-all.txt.backup. Нажмите «Обновить с GitHub».".to_string());
            }
        }
        _ => return Err(format!("Неизвестный режим ipset: {target_mode}")),
    }

    Ok(get_ipset_status(zapret_root))
}

pub async fn update_ipset_from_github(zapret_root: &Path) -> Result<IpsetSettings, String> {
    let url = "https://raw.githubusercontent.com/Flowseal/zapret-discord-youtube/refs/heads/main/.service/ipset-service.txt";
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Ошибка загрузки ipset: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub вернул HTTP {}", resp.status()));
    }
    let body = resp.text().await.map_err(|e| e.to_string())?;
    if body.lines().count() < 10 {
        return Err("Получен подозрительно короткий ipset-файл".to_string());
    }

    let lists_dir = zapret_root.join("lists");
    fs::create_dir_all(&lists_dir).map_err(|e| e.to_string())?;
    let list_file = lists_dir.join("ipset-all.txt");
    let backup_file = lists_dir.join("ipset-all.txt.backup");
    fs::write(&list_file, &body).map_err(|e| e.to_string())?;
    let _ = fs::write(&backup_file, &body);

    Ok(get_ipset_status(zapret_root))
}

fn sha256_file(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Some(hex::encode(hasher.finalize()))
}

pub fn get_active_fakes(zapret_root: &Path) -> ActiveFakesInfo {
    let bin_dir = zapret_root.join("bin");
    let dc_hash = sha256_file(&bin_dir.join("ACTIVE_DISCORD_UDP.bin"));
    let game_hash = sha256_file(&bin_dir.join("ACTIVE_GAME_UDP.bin"));

    let mut available_bins = Vec::new();
    let mut current_discord_fake = None;
    let mut current_game_fake = None;

    if let Ok(entries) = fs::read_dir(&bin_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case("bin") {
                continue;
            }
            let file_name = p
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if file_name.starts_with("ACTIVE_") {
                continue;
            }
            let name = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let sha = sha256_file(&p).unwrap_or_default();

            if Some(&sha) == dc_hash.as_ref() {
                current_discord_fake = Some(file_name.clone());
            }
            if Some(&sha) == game_hash.as_ref() {
                current_game_fake = Some(file_name.clone());
            }

            available_bins.push(FakeBinInfo {
                name,
                file_name,
                size_bytes,
                sha256: sha,
            });
        }
    }

    available_bins.sort_by(|a, b| a.file_name.cmp(&b.file_name));

    ActiveFakesInfo {
        current_discord_fake,
        current_game_fake,
        available_bins,
    }
}

pub fn replace_active_fake(
    zapret_root: &Path,
    target: &str,
    source_file_name: &str,
) -> Result<ActiveFakesInfo, String> {
    if source_file_name.contains("..") || source_file_name.contains('\\') || source_file_name.contains('/') {
        return Err("Некорректное имя файла".to_string());
    }
    let bin_dir = zapret_root.join("bin");
    let src = bin_dir.join(source_file_name);
    if !src.is_file() {
        return Err(format!("Файл {} не найден в bin\\", source_file_name));
    }

    let dest_name = match target {
        "discord" => "ACTIVE_DISCORD_UDP.bin",
        "game" => "ACTIVE_GAME_UDP.bin",
        _ => return Err("Допустимые цели: discord или game".to_string()),
    };

    let dest = bin_dir.join(dest_name);
    fs::copy(&src, &dest).map_err(|e| format!("Ошибка копирования в {dest_name}: {e}"))?;
    Ok(get_active_fakes(zapret_root))
}

pub fn read_youtube_ws(zapret_root: &Path) -> YoutubeWsSettings {
    let flag_file = zapret_root.join("utils").join("youtube_ws.enabled");
    let mut mode = "ws-disorder".to_string();
    if let Ok(raw) = fs::read_to_string(&flag_file) {
        for line in raw.lines() {
            if let Some((k, v)) = line.trim().split_once('=') {
                if k.trim().eq_ignore_ascii_case("mode") {
                    let cand = v.trim().to_ascii_lowercase();
                    if matches!(
                        cand.as_str(),
                        "disabled" | "ws-disorder" | "ws-disorder2" | "ws-fake"
                    ) {
                        mode = cand;
                    }
                }
            }
        }
    }
    YoutubeWsSettings { mode }
}

pub fn write_youtube_ws(zapret_root: &Path, mode: &str) -> Result<YoutubeWsSettings, String> {
    let norm = mode.trim().to_ascii_lowercase();
    if !matches!(
        norm.as_str(),
        "disabled" | "ws-disorder" | "ws-disorder2" | "ws-fake"
    ) {
        return Err("Некорректный режим YouTube WS (допустимо: disabled, ws-disorder, ws-disorder2, ws-fake)".to_string());
    }
    let utils_dir = zapret_root.join("utils");
    fs::create_dir_all(&utils_dir).map_err(|e| e.to_string())?;
    let flag_file = utils_dir.join("youtube_ws.enabled");
    fs::write(&flag_file, format!("mode={norm}\r\n"))
        .map_err(|e| format!("Ошибка записи {}: {e}", flag_file.display()))?;
    Ok(YoutubeWsSettings { mode: norm })
}

pub fn expand_youtube_ws_vars(mode: &str) -> (String, String) {
    let (actions, extra) = match mode {
        "ws-fake" => (
            "--lua-desync=fake:blob=gz:tcp_seq=-10000:tcp_ack=-66000:ip_id=zero:repeats=5 --lua-desync=multidisorder:pos=1,midsld:ip_id=zero",
            "--blob=gz:0x00000000",
        ),
        "ws-disorder" => (
            "--lua-desync=multidisorder:pos=1,midsld-1:ip_id=zero",
            "",
        ),
        "ws-disorder2" => (
            "--lua-desync=multidisorder:pos=1,sld+2,midsld+2,endhost-3:ip_id=zero",
            "",
        ),
        _ => return (String::new(), String::new()),
    };

    let mut options = r#"--wf-tcp-empty=1 --ipcache-hostname=1 --lua-init=@"..\lua\wssize-compensate.lua" --lua-init=@"..\lua\wssize-retry.lua""#.to_string();
    if !extra.is_empty() {
        options.push(' ');
        options.push_str(extra);
    }
    let profile = format!(
        "--name=GooglevideoWS --filter-tcp=443 --hostlist-domains=googlevideo.com --payload=all --in-range=-s1 --lua-desync=wssize_first_retry --lua-desync=wssize_compensate --in-range=x --lua-desync=wssize:wsize=1:scale=1 --payload=tls_client_hello {actions} --new"
    );
    (options, profile)
}

pub fn get_all_settings(zapret_root: &Path) -> AllSettingsResponse {
    AllSettingsResponse {
        game_filter: read_game_filter(zapret_root),
        youtube_ws: read_youtube_ws(zapret_root),
        ipset: get_ipset_status(zapret_root),
        fakes: get_active_fakes(zapret_root),
    }
}

fn resolve_whitelisted_list(zapret_root: &Path, name: &str) -> Result<PathBuf, String> {
    match name {
        "list-general-user.txt" => Ok(zapret_root.join("lists").join("list-general-user.txt")),
        "list-exclude-user.txt" => Ok(zapret_root.join("lists").join("list-exclude-user.txt")),
        "ipset-exclude-user.txt" => Ok(zapret_root.join("lists").join("ipset-exclude-user.txt")),
        "targets.txt" => Ok(zapret_root.join("utils").join("targets.txt")),
        _ => Err("Доступ к этому файлу не разрешён".to_string()),
    }
}

pub fn read_list_file(zapret_root: &Path, name: &str) -> Result<String, String> {
    let path = resolve_whitelisted_list(zapret_root, name)?;
    if !path.exists() {
        return Ok(String::new());
    }
    fs::read_to_string(&path).map_err(|e| format!("Ошибка чтения {}: {e}", path.display()))
}

pub fn write_list_file(zapret_root: &Path, name: &str, content: &str) -> Result<(), String> {
    let path = resolve_whitelisted_list(zapret_root, name)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if path.exists() {
        let bak = path.with_extension("txt.bak");
        let _ = fs::copy(&path, bak);
    }
    let final_content = if content.trim().is_empty() && name.ends_with("-user.txt") {
        if name == "ipset-exclude-user.txt" {
            "203.0.113.113/32\r\n".to_string()
        } else {
            "domain.example.abc\r\n".to_string()
        }
    } else {
        content.to_string()
    };
    fs::write(&path, final_content).map_err(|e| format!("Ошибка записи {}: {e}", path.display()))
}

fn decode_windows_output(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    unsafe {
        let len = MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            std::ptr::null_mut(),
            0,
        );
        if len > 0 {
            let mut wide = vec![0u16; len as usize];
            let res = MultiByteToWideChar(
                CP_OEMCP,
                0,
                bytes.as_ptr(),
                bytes.len() as i32,
                wide.as_mut_ptr(),
                len,
            );
            if res > 0 {
                return String::from_utf16_lossy(&wide[..res as usize]);
            }
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn run_hidden_cmd(program: &str, args: &[&str]) -> (bool, String) {
    match Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(out) => {
            let stdout = decode_windows_output(&out.stdout);
            let stderr = decode_windows_output(&out.stderr);
            (out.status.success(), format!("{stdout}\n{stderr}"))
        }
        Err(e) => (false, e.to_string()),
    }
}

pub fn enable_tcp_timestamps() -> Result<String, String> {
    let (ok, out) = run_hidden_cmd("netsh", &["interface", "tcp", "set", "global", "timestamps=enabled"]);
    if ok {
        Ok("TCP Timestamps успешно включены".to_string())
    } else {
        Err(format!("Не удалось включить TCP Timestamps (нужны права администратора): {out}"))
    }
}

pub fn clear_discord_cache() -> Result<(Vec<String>, String), String> {
    let appdata = std::env::var("APPDATA").map_err(|_| "APPDATA не задан".to_string())?;
    let variants = [
        ("Discord.exe", "discord"),
        ("DiscordPTB.exe", "discordptb"),
        ("DiscordCanary.exe", "discordcanary"),
        ("DiscordDevelopment.exe", "discorddevelopment"),
    ];

    let mut cleared = Vec::new();
    for (exe, folder) in variants {
        let dir = Path::new(&appdata).join(folder);
        if dir.exists() {
            let _ = run_hidden_cmd("taskkill", &["/F", "/IM", exe]);
            for sub in ["Cache", "Code Cache", "GPUCache"] {
                let target = dir.join(sub);
                if target.exists() {
                    let _ = fs::remove_dir_all(&target);
                }
            }
            cleared.push(folder.to_string());
        }
    }

    if cleared.is_empty() {
        Ok((cleared, "Установки Discord в %APPDATA% не найдены".to_string()))
    } else {
        Ok((
            cleared.clone(),
            format!("Кэш очищен для: {}", cleared.join(", ")),
        ))
    }
}

pub fn run_system_diagnostics(zapret_root: &Path) -> SystemDiagnosticsReport {
    let mut checks = Vec::new();

    // 1. BFE service
    let (_, bfe_out) = run_hidden_cmd("sc.exe", &["query", "BFE"]);
    let bfe_running = bfe_out.to_ascii_uppercase().contains("RUNNING");
    checks.push(DiagnosticCheckItem {
        id: "bfe".to_string(),
        name: "Base Filtering Engine (BFE)".to_string(),
        status: if bfe_running { "ok" } else { "error" }.to_string(),
        message: if bfe_running {
            "Служба BFE запущена".to_string()
        } else {
            "Служба BFE не запущена — без неё WinDivert/Zapret работать не будет".to_string()
        },
        detail: None,
        can_auto_fix: false,
        fix_action: None,
    });

    // 2. TCP timestamps (force chcp 437 so Windows GUI locale never mangles netsh output)
    let (_, ts_out) = run_hidden_cmd(
        "cmd.exe",
        &["/c", "chcp 437 >nul && netsh interface tcp show global"],
    );
    let ts_enabled = ts_out.lines().any(|line| {
        let low = line.to_ascii_lowercase();
        low.contains("timestamps") && low.contains("enabled")
    });
    checks.push(DiagnosticCheckItem {
        id: "tcp_timestamps".to_string(),
        name: "TCP Timestamps (для --dpi-desync-fooling=ts)".to_string(),
        status: if ts_enabled { "ok" } else { "warn" }.to_string(),
        message: if ts_enabled {
            "TCP Timestamps включены".to_string()
        } else {
            "TCP Timestamps отключены — стратегии с fooling=ts не будут срабатывать".to_string()
        },
        detail: None,
        can_auto_fix: !ts_enabled,
        fix_action: if ts_enabled { None } else { Some("fix_timestamps".to_string()) },
    });

    // 3. WinDivert64.sys, winws2.exe / winws.exe & lua scripts
    let has_winws2 = zapret_root.join("bin").join("winws2.exe").exists();
    let has_winws1 = zapret_root.join("bin").join("winws.exe").exists();
    let has_lua = zapret_root.join("lua").join("zapret-antidpi.lua").exists()
        && zapret_root.join("lua").join("blobs.lua").exists();
    let sys_ok = zapret_root.join("bin").join("WinDivert64.sys").exists()
        && ((has_winws2 && has_lua) || has_winws1);
    checks.push(DiagnosticCheckItem {
        id: "binaries".to_string(),
        name: "Бинарники winws2.exe, WinDivert64.sys и Lua".to_string(),
        status: if sys_ok { "ok" } else { "error" }.to_string(),
        message: if sys_ok {
            if has_winws2 {
                "Файлы ядра zapret2 (winws2.exe, WinDivert64.sys, lua\\) на месте".to_string()
            } else {
                "Файлы winws.exe и WinDivert64.sys на месте".to_string()
            }
        } else {
            "Не найден winws2.exe, WinDivert64.sys или lua\\ (проверьте антивирус)".to_string()
        },
        detail: None,
        can_auto_fix: false,
        fix_action: None,
    });

    // 3b. Legacy v1 process check
    let (_, tasks_pre) = run_hidden_cmd("tasklist", &[]);
    if has_winws2 && tasks_pre.to_ascii_lowercase().contains("winws.exe") {
        checks.push(DiagnosticCheckItem {
            id: "v1_process_check".to_string(),
            name: "Миграция ядра со старого winws.exe на winws2.exe".to_string(),
            status: "warn".to_string(),
            message: "Запущен процесс старого ядра winws.exe — переустановите службу на выбранную стратегию 2.0 для перехода на winws2.exe".to_string(),
            detail: None,
            can_auto_fix: false,
            fix_action: None,
        });
    }

    // 4. Cyrillic / OneDrive path
    let root_str = zapret_root.to_string_lossy();
    let has_cyrillic = root_str.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    let in_onedrive = std::env::var("OneDrive")
        .map(|od| !od.is_empty() && root_str.to_ascii_lowercase().starts_with(&od.to_ascii_lowercase()))
        .unwrap_or(false);
    checks.push(DiagnosticCheckItem {
        id: "path_check".to_string(),
        name: "Путь установки Zapret".to_string(),
        status: if has_cyrillic || in_onedrive { "warn" } else { "ok" }.to_string(),
        message: if has_cyrillic || in_onedrive {
            "Путь содержит кириллицу или OneDrive — возможны сбои".to_string()
        } else {
            format!("Корректный путь: {root_str}")
        },
        detail: None,
        can_auto_fix: false,
        fix_action: None,
    });

    // 5. System proxy
    let (_, proxy_out) = run_hidden_cmd(
        "reg",
        &[
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
            "/v",
            "ProxyEnable",
        ],
    );
    let proxy_on = proxy_out.contains("0x1");
    checks.push(DiagnosticCheckItem {
        id: "proxy".to_string(),
        name: "Системный прокси Windows".to_string(),
        status: if proxy_on { "warn" } else { "ok" }.to_string(),
        message: if proxy_on {
            "Включён системный прокси — он может перехватывать трафик мимо или поверх Zapret".to_string()
        } else {
            "Системный прокси отключён".to_string()
        },
        detail: None,
        can_auto_fix: false,
        fix_action: None,
    });

    // 6. Conflicting services & processes
    let (_, tasks_out) = run_hidden_cmd("tasklist", &[]);
    let (_, svc_out) = run_hidden_cmd("sc.exe", &["query", "state=", "all"]);
    let svc_lower = svc_out.to_ascii_lowercase();
    let mut conflicts = Vec::new();
    if tasks_out.to_ascii_lowercase().contains("adguardsvc.exe") {
        conflicts.push("AdguardSvc.exe");
    }
    for s in ["goodbyedpi", "discordfix_zapret", "winws1", "winws2", "killer", "smartbyte", "tracSrvWrapper", "epwd"] {
        if svc_lower.contains(&s.to_ascii_lowercase()) {
            conflicts.push(s);
        }
    }
    checks.push(DiagnosticCheckItem {
        id: "conflicts".to_string(),
        name: "Конфликтующие драйверы и обходы".to_string(),
        status: if conflicts.is_empty() { "ok" } else { "warn" }.to_string(),
        message: if conflicts.is_empty() {
            "Конфликтов (GoodbyeDPI, Killer, AdguardSvc, SmartByte) не найдено".to_string()
        } else {
            format!("Обнаружены потенциальные конфликты: {}", conflicts.join(", "))
        },
        detail: None,
        can_auto_fix: false,
        fix_action: None,
    });

    // 7. Hosts file check for youtube entries
    let hosts_path = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string()))
        .join("System32")
        .join("drivers")
        .join("etc")
        .join("hosts");
    let hosts_yt = fs::read_to_string(&hosts_path)
        .map(|s| {
            s.lines()
                .filter(|l| !l.trim_start().starts_with('#'))
                .any(|l| l.contains("youtube.com") || l.contains("youtu.be"))
        })
        .unwrap_or(false);
    checks.push(DiagnosticCheckItem {
        id: "hosts_yt".to_string(),
        name: "Системный файл hosts (YouTube)".to_string(),
        status: if hosts_yt { "warn" } else { "ok" }.to_string(),
        message: if hosts_yt {
            "В файле hosts есть активные записи youtube.com/youtu.be — они могут мешать доступу".to_string()
        } else {
            "Конфликтующих записей YouTube в hosts нет".to_string()
        },
        detail: None,
        can_auto_fix: false,
        fix_action: None,
    });

    // 8. Windows DoH check
    let (_, doh_out) = run_hidden_cmd(
        "reg",
        &[
            "query",
            r"HKLM\SYSTEM\CurrentControlSet\Services\Dnscache\InterfaceSpecificParameters",
            "/s",
            "/v",
            "DohFlags",
        ],
    );
    let has_doh = doh_out.lines().any(|l| l.contains("DohFlags") && !l.trim().ends_with("0x0"));
    checks.push(DiagnosticCheckItem {
        id: "windows_doh".to_string(),
        name: "Шифрованный DNS (DoH в Windows)".to_string(),
        status: if has_doh { "ok" } else { "warn" }.to_string(),
        message: if has_doh {
            "Обнаружены интерфейсы с активным DoH".to_string()
        } else {
            "Системный DoH не настроен (рекомендуется включить в Windows/браузере: 1.1.1.1 или 8.8.8.8)".to_string()
        },
        detail: None,
        can_auto_fix: false,
        fix_action: None,
    });

    SystemDiagnosticsReport {
        checked_at: Utc::now().to_rfc3339(),
        zapret_root: zapret_root.to_string_lossy().into_owned(),
        checks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn game_filter_and_ipset_roundtrip_on_tempdir() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        let gf = write_game_filter(root, "all", "1024-1934,1936-65535", "50000-50100").unwrap();
        assert_eq!(gf.mode, "all");
        let read_back = read_game_filter(root);
        assert_eq!(read_back.tcp_range, "1024-1934,1936-65535");
        assert_eq!(read_back.udp_range, "50000-50100");
        assert!(!validate_port_range("70000"));
        assert!(!validate_port_range("200-100"));

        let lists = root.join("lists");
        fs::create_dir_all(&lists).unwrap();
        fs::write(lists.join("ipset-all.txt"), "1.1.1.0/24\n8.8.8.0/24\n").unwrap();
        assert_eq!(get_ipset_status(root).mode, "loaded");

        let st_none = set_ipset_mode(root, "none").unwrap();
        assert_eq!(st_none.mode, "none");
        let st_any = set_ipset_mode(root, "any").unwrap();
        assert_eq!(st_any.mode, "any");
        let st_loaded = set_ipset_mode(root, "loaded").unwrap();
        assert_eq!(st_loaded.mode, "loaded");
        assert_eq!(st_loaded.line_count, 2);
    }
}
