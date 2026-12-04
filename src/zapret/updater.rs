use std::cmp::Ordering;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use chrono::Utc;
use futures_util::StreamExt;
use regex::Regex;
use serde::Deserialize;
use tokio::io::AsyncWriteExt;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::models::{WsEvent, ZapretUpdateConfig, ZapretUpdateInfo};
use crate::zapret::service::{
    get_status, install_and_start_service, is_elevated, stop_all_zapret,
};
use crate::zapret::settings::get_ipset_status;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const GITHUB_LATEST_API: &str =
    "https://api.github.com/repos/Flowseal/zapret-discord-youtube/releases/latest";
const GITHUB_VERSION_TXT: &str =
    "https://raw.githubusercontent.com/Flowseal/zapret-discord-youtube/main/.service/version.txt";
const GITHUB_RELEASES_PAGE: &str =
    "https://github.com/Flowseal/zapret-discord-youtube/releases/latest";

pub fn parse_local_version(zapret_root: &Path) -> String {
    let service_bat = zapret_root.join("service.bat");
    let Ok(raw) = fs::read_to_string(service_bat) else {
        return "unknown".to_string();
    };
    let re = Regex::new(r#"LOCAL_VERSION=([^\r\n"]+)"#).unwrap();
    re.captures(&raw)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

pub fn compare_versions(local: &str, remote: &str) -> Ordering {
    let parse_parts = |s: &str| -> Vec<(u64, String)> {
        s.trim()
            .trim_start_matches(['v', 'V'])
            .split(|c: char| c == '.' || c == '-')
            .filter(|part| !part.is_empty())
            .filter_map(|part| {
                let split_idx = part
                    .find(|c: char| !c.is_ascii_digit())
                    .unwrap_or(part.len());
                if split_idx == 0 {
                    return None;
                }
                let num = part[..split_idx].parse::<u64>().ok()?;
                let suf = part[split_idx..].to_ascii_lowercase();
                Some((num, suf))
            })
            .collect()
    };

    let a = parse_parts(local);
    let b = parse_parts(remote);
    if a.is_empty() || b.is_empty() {
        return local.cmp(remote);
    }
    let max_len = a.len().max(b.len());
    for i in 0..max_len {
        let (an, asuf) = a.get(i).cloned().unwrap_or((0, String::new()));
        let (bn, bsuf) = b.get(i).cloned().unwrap_or((0, String::new()));
        match an.cmp(&bn).then_with(|| asuf.cmp(&bsuf)) {
            Ordering::Equal => continue,
            ord => return ord,
        }
    }
    Ordering::Equal
}

fn config_file_path(zapret_root: &Path) -> PathBuf {
    zapret_root.join("gui").join("updater_config.json")
}

pub fn read_update_config(zapret_root: &Path) -> ZapretUpdateConfig {
    let check_flag = zapret_root.join("utils").join("check_updates.enabled");
    let auto_check_flag = check_flag.exists();

    let cfg_path = config_file_path(zapret_root);
    if let Ok(raw) = fs::read_to_string(&cfg_path) {
        if let Ok(mut parsed) = serde_json::from_str::<ZapretUpdateConfig>(&raw) {
            parsed.auto_check_on_startup = auto_check_flag;
            return parsed;
        }
    }

    ZapretUpdateConfig {
        auto_check_on_startup: auto_check_flag,
        auto_install: false,
    }
}

pub fn write_update_config(
    zapret_root: &Path,
    cfg: &ZapretUpdateConfig,
) -> Result<ZapretUpdateConfig, String> {
    let utils_dir = zapret_root.join("utils");
    fs::create_dir_all(&utils_dir).map_err(|e| e.to_string())?;
    let check_flag = utils_dir.join("check_updates.enabled");
    if cfg.auto_check_on_startup {
        fs::write(&check_flag, "ENABLED \r\n").map_err(|e| e.to_string())?;
    } else if check_flag.exists() {
        fs::remove_file(&check_flag).map_err(|e| e.to_string())?;
    }

    let cfg_path = config_file_path(zapret_root);
    if let Some(parent) = cfg_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(&cfg_path, json).map_err(|e| e.to_string())?;

    Ok(cfg.clone())
}

pub fn local_only_update_info(zapret_root: &Path) -> ZapretUpdateInfo {
    ZapretUpdateInfo {
        local_version: parse_local_version(zapret_root),
        latest_version: None,
        update_available: false,
        release_name: None,
        published_at: None,
        release_url: GITHUB_RELEASES_PAGE.to_string(),
        changelog: None,
        asset_name: None,
        asset_size_bytes: None,
        download_url: None,
        checked_at: Utc::now().to_rfc3339(),
        error: None,
        config: read_update_config(zapret_root),
    }
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    name: Option<String>,
    published_at: Option<String>,
    html_url: Option<String>,
    body: Option<String>,
    assets: Vec<GhAsset>,
}

pub async fn check_for_updates(zapret_root: &Path) -> ZapretUpdateInfo {
    let local_version = parse_local_version(zapret_root);
    let config = read_update_config(zapret_root);
    let checked_at = Utc::now().to_rfc3339();

    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
    else {
        return ZapretUpdateInfo {
            local_version,
            latest_version: None,
            update_available: false,
            release_name: None,
            published_at: None,
            release_url: GITHUB_RELEASES_PAGE.to_string(),
            changelog: None,
            asset_name: None,
            asset_size_bytes: None,
            download_url: None,
            checked_at,
            error: Some("Не удалось инициализировать HTTP-клиент".to_string()),
            config,
        };
    };

    let api_res = client
        .get(GITHUB_LATEST_API)
        .header("User-Agent", "ZapretStudio")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await;

    if let Ok(resp) = api_res {
        if resp.status().is_success() {
            if let Ok(rel) = resp.json::<GhRelease>().await {
                let latest = rel.tag_name.trim_start_matches(['v', 'V']).to_string();
                let update_available = local_version != "unknown"
                    && compare_versions(&local_version, &latest) == Ordering::Less;

                let chosen_asset = rel
                    .assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".zip"))
                    .or_else(|| {
                        rel.assets
                            .iter()
                            .find(|a| a.name.to_ascii_lowercase().ends_with(".tar.gz"))
                    });

                return ZapretUpdateInfo {
                    local_version,
                    latest_version: Some(latest),
                    update_available,
                    release_name: rel.name,
                    published_at: rel.published_at,
                    release_url: rel
                        .html_url
                        .unwrap_or_else(|| GITHUB_RELEASES_PAGE.to_string()),
                    changelog: rel.body,
                    asset_name: chosen_asset.map(|a| a.name.clone()),
                    asset_size_bytes: chosen_asset.map(|a| a.size),
                    download_url: chosen_asset.map(|a| a.browser_download_url.clone()),
                    checked_at,
                    error: None,
                    config,
                };
            }
        }
    }

    // Fallback to raw version.txt if GitHub API is rate-limited
    match client
        .get(GITHUB_VERSION_TXT)
        .header("Cache-Control", "no-cache")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let txt = resp.text().await.unwrap_or_default();
            let latest = txt.trim().trim_start_matches(['v', 'V']).to_string();
            if !latest.is_empty() {
                let update_available = local_version != "unknown"
                    && compare_versions(&local_version, &latest) == Ordering::Less;
                let asset_name = format!("zapret-discord-youtube-{latest}.zip");
                let download_url = format!(
                    "https://github.com/Flowseal/zapret-discord-youtube/releases/download/{latest}/{asset_name}"
                );
                return ZapretUpdateInfo {
                    local_version,
                    latest_version: Some(latest.clone()),
                    update_available,
                    release_name: Some(format!("v{latest}")),
                    published_at: None,
                    release_url: format!(
                        "https://github.com/Flowseal/zapret-discord-youtube/releases/tag/{latest}"
                    ),
                    changelog: None,
                    asset_name: Some(asset_name),
                    asset_size_bytes: None,
                    download_url: Some(download_url),
                    checked_at,
                    error: None,
                    config,
                };
            }
        }
        _ => {}
    }

    ZapretUpdateInfo {
        local_version,
        latest_version: None,
        update_available: false,
        release_name: None,
        published_at: None,
        release_url: GITHUB_RELEASES_PAGE.to_string(),
        changelog: None,
        asset_name: None,
        asset_size_bytes: None,
        download_url: None,
        checked_at,
        error: Some("Не удалось получить информацию о релизе с GitHub".to_string()),
        config,
    }
}

pub fn is_protected_rel_path(rel: &Path) -> bool {
    let norm = rel.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    if norm == "gui"
        || norm.starts_with("gui/")
        || norm == "zapretgui.exe"
        || norm == "zapretgui.bat"
        || norm == "zapret-studio.ico"
    {
        return true;
    }

    if matches!(
        norm.as_str(),
        "lists/list-general-user.txt"
            | "lists/list-exclude-user.txt"
            | "lists/ipset-exclude-user.txt"
            | "lists/ipset-all.txt.backup"
            | "utils/game_filter.enabled"
            | "utils/youtube_ws.enabled"
            | "utils/check_updates.enabled"
            | "utils/targets.txt"
    ) {
        return true;
    }

    if norm == "utils/test results" || norm.starts_with("utils/test results/") {
        return true;
    }

    false
}

pub fn copy_staging_into_root(staging_root: &Path, zapret_root: &Path) -> Result<usize, String> {
    let ipset_mode = get_ipset_status(zapret_root).mode;
    let preserve_ipset_all = ipset_mode == "none" || ipset_mode == "any";
    let mut copied = 0usize;

    fn walk(
        dir: &Path,
        base: &Path,
        zapret_root: &Path,
        preserve_ipset_all: bool,
        copied: &mut usize,
    ) -> Result<(), String> {
        let entries = fs::read_dir(dir).map_err(|e| e.to_string())?;
        for entry in entries.flatten() {
            let path = entry.path();
            let rel = path.strip_prefix(base).map_err(|e| e.to_string())?;
            if is_protected_rel_path(rel) {
                continue;
            }
            let rel_norm = rel.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
            if preserve_ipset_all && rel_norm == "lists/ipset-all.txt" {
                continue;
            }
            let dest = zapret_root.join(rel);
            if path.is_dir() {
                fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
                walk(&path, base, zapret_root, preserve_ipset_all, copied)?;
            } else if path.is_file() {
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::copy(&path, &dest)
                    .map_err(|e| format!("Ошибка копирования {}: {e}", rel.display()))?;
                *copied += 1;
            }
        }
        Ok(())
    }

    walk(
        staging_root,
        staging_root,
        zapret_root,
        preserve_ipset_all,
        &mut copied,
    )?;

    // In 2.0+, GitHub release ships lists/ipset-all.txt as 203.0.113.113/32 and full list in ipset-all.txt.backup.
    // Keep user's active 'loaded' mode intact by updating both files from staging backup.
    if ipset_mode == "loaded" {
        let st_backup = staging_root.join("lists").join("ipset-all.txt.backup");
        if st_backup.is_file() {
            let lists_dir = zapret_root.join("lists");
            let _ = fs::create_dir_all(&lists_dir);
            let _ = fs::copy(&st_backup, lists_dir.join("ipset-all.txt.backup"));
            let _ = fs::copy(&st_backup, lists_dir.join("ipset-all.txt"));
        }
    }

    Ok(copied)
}

fn find_extracted_root(extract_dir: &Path) -> PathBuf {
    if extract_dir.join("service.bat").exists() && extract_dir.join("bin").exists() {
        return extract_dir.to_path_buf();
    }
    if let Ok(entries) = fs::read_dir(extract_dir) {
        let dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        if dirs.len() == 1 {
            let candidate = &dirs[0];
            if candidate.join("service.bat").exists() && candidate.join("bin").exists() {
                return candidate.clone();
            }
        }
    }
    extract_dir.to_path_buf()
}

fn extract_archive(archive_path: &Path, extract_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(extract_dir).map_err(|e| e.to_string())?;
    let out = Command::new("tar.exe")
        .args([
            "-xf",
            archive_path.to_str().unwrap_or_default(),
            "-C",
            extract_dir.to_str().unwrap_or_default(),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    if let Ok(o) = out {
        if o.status.success() {
            return Ok(());
        }
    }

    if archive_path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("zip"))
        .unwrap_or(false)
    {
        let ps = Command::new("powershell")
            .env("ZAPRET_ARC", archive_path)
            .env("ZAPRET_DST", extract_dir)
            .args([
                "-NoProfile",
                "-Command",
                "Expand-Archive -LiteralPath $env:ZAPRET_ARC -DestinationPath $env:ZAPRET_DST -Force",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if ps.status.success() {
            return Ok(());
        }
        return Err(format!(
            "Не удалось распаковать архив: {}",
            String::from_utf8_lossy(&ps.stderr)
        ));
    }

    Err("Не удалось распаковать архив обновления".to_string())
}

fn emit_progress(tx: &broadcast::Sender<WsEvent>, stage: &str, percent: u8, message: &str) {
    let _ = tx.send(WsEvent::UpdateProgress {
        stage: stage.to_string(),
        percent,
        message: message.to_string(),
    });
}

pub async fn install_update(
    zapret_root: &Path,
    info: &ZapretUpdateInfo,
    tx: broadcast::Sender<WsEvent>,
) -> Result<ZapretUpdateInfo, String> {
    if !is_elevated() {
        return Err("Для установки обновления требуются права администратора".to_string());
    }
    let Some(download_url) = info.download_url.clone() else {
        return Err("Ссылка на скачивание релиза не найдена".to_string());
    };
    let trusted_url = download_url.starts_with("https://github.com/")
        || download_url.starts_with("https://objects.githubusercontent.com/")
        || download_url.starts_with("https://release-assets.githubusercontent.com/");
    if !trusted_url {
        return Err("Недопустимый источник загрузки обновления".to_string());
    }

    let work_dir = std::env::temp_dir().join(format!("zapret_update_{}", Uuid::new_v4()));
    fs::create_dir_all(&work_dir).map_err(|e| e.to_string())?;

    let result = async {
        let raw_asset = info
            .asset_name
            .as_deref()
            .unwrap_or("zapret-release.zip");
        let asset_name = Path::new(raw_asset)
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("zapret-release.zip")
            .to_string();
        let archive_path = work_dir.join(&asset_name);
        let extract_dir = work_dir.join("extracted");

        emit_progress(&tx, "download", 10, &format!("Скачивание {asset_name}..."));

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(90))
            .build()
            .map_err(|e| e.to_string())?;
        let resp = client
            .get(&download_url)
            .header("User-Agent", "ZapretStudio")
            .send()
            .await
            .map_err(|e| format!("Ошибка скачивания: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!("GitHub вернул HTTP {}", resp.status()));
        }

        let total_len = resp.content_length().or(info.asset_size_bytes).unwrap_or(0);
        let mut file = tokio::fs::File::create(&archive_path)
            .await
            .map_err(|e| e.to_string())?;
        let mut stream = resp.bytes_stream();
        let mut downloaded = 0u64;

        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| format!("Ошибка загрузки потока: {e}"))?;
            file.write_all(&bytes).await.map_err(|e| e.to_string())?;
            downloaded += bytes.len() as u64;
            if total_len > 0 {
                let pct = 10 + ((downloaded as f64 / total_len as f64) * 45.0) as u8;
                emit_progress(
                    &tx,
                    "download",
                    pct.min(55),
                    &format!("Загружено {} / {} КБ", downloaded / 1024, total_len / 1024),
                );
            }
        }
        file.flush().await.map_err(|e| e.to_string())?;
        drop(file);

        emit_progress(&tx, "extract", 62, "Распаковка архива...");
        let archive_clone = archive_path.clone();
        let extract_clone = extract_dir.clone();
        tokio::task::spawn_blocking(move || extract_archive(&archive_clone, &extract_clone))
            .await
            .map_err(|e| e.to_string())??;

        let staging_root = find_extracted_root(&extract_dir);
        let has_bin = staging_root.join("bin").join("winws2.exe").exists()
            || staging_root.join("bin").join("winws.exe").exists();
        if !staging_root.join("service.bat").exists() || !has_bin {
            return Err("В архиве не найдены service.bat или bin\\winws2.exe".to_string());
        }

        let prev_status = get_status(zapret_root);
        let was_service_running = prev_status.service_status == "RUNNING";
        let prev_strategy = prev_status.service_strategy.clone();

        emit_progress(&tx, "stop", 74, "Остановка службы zapret и WinDivert...");
        tokio::task::spawn_blocking(stop_all_zapret)
            .await
            .map_err(|e| e.to_string())??;
        tokio::time::sleep(Duration::from_millis(600)).await;

        emit_progress(
            &tx,
            "copy",
            84,
            "Обновление файлов с сохранением пользовательских списков и GUI...",
        );
        let zr = zapret_root.to_path_buf();
        let copied = tokio::task::spawn_blocking(move || copy_staging_into_root(&staging_root, &zr))
            .await
            .map_err(|e| e.to_string())??;

        if was_service_running {
            let bat_name = prev_strategy
                .map(|s| format!("{s}.bat"))
                .filter(|b| zapret_root.join(b).exists())
                .unwrap_or_else(|| "general.bat".to_string());

            emit_progress(
                &tx,
                "restart",
                94,
                &format!("Переустановка и запуск службы ({bat_name})..."),
            );
            let zr2 = zapret_root.to_path_buf();
            tokio::task::spawn_blocking(move || install_and_start_service(&zr2, &bat_name))
                .await
                .map_err(|e| e.to_string())??;
        }

        emit_progress(&tx, "done", 100, "Обновление завершено");

        let refreshed_status = get_status(zapret_root);
        let _ = tx.send(WsEvent::Status {
            status: refreshed_status,
        });

        let mut new_info = check_for_updates(zapret_root).await;
        new_info.update_available = false;
        let msg = format!(
            "Zapret обновлён до версии {} (обновлено файлов: {})",
            new_info.local_version, copied
        );
        let _ = tx.send(WsEvent::UpdateDone {
            info: new_info.clone(),
            message: msg,
        });

        Ok(new_info)
    }
    .await;

    let _ = fs::remove_dir_all(&work_dir);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn semver_comparison_works() {
        assert_eq!(compare_versions("1.10.4", "2.0.0"), Ordering::Less);
        assert_eq!(compare_versions("1.9.9", "1.10.0"), Ordering::Less);
        assert_eq!(compare_versions("v2.0.0", "2.0.0"), Ordering::Equal);
        assert_eq!(compare_versions("2.1.0", "2.0.9"), Ordering::Greater);
        assert_eq!(compare_versions("1.9.0", "1.9.0b"), Ordering::Less);
        assert_eq!(compare_versions("1.9.0b", "1.9.1"), Ordering::Less);
        assert_eq!(compare_versions("1.9", "1.9.0"), Ordering::Equal);
    }

    #[test]
    fn reads_real_local_version() {
        let root = PathBuf::from(r"C:\Users\John\Zapret");
        if !root.join("service.bat").exists() {
            return;
        }
        let v = parse_local_version(&root);
        assert_ne!(v, "unknown");
    }

    #[test]
    fn staging_copy_preserves_user_files_and_gui() {
        let staging_dir = tempdir().unwrap();
        let target_dir = tempdir().unwrap();
        let st = staging_dir.path();
        let tg = target_dir.path();

        // Setup existing user files in target
        fs::create_dir_all(tg.join("gui")).unwrap();
        fs::create_dir_all(tg.join("lists")).unwrap();
        fs::create_dir_all(tg.join("utils").join("test results")).unwrap();
        fs::create_dir_all(tg.join("bin")).unwrap();

        fs::write(tg.join("ZapretGUI.exe"), "MY_GUI_EXE").unwrap();
        fs::write(tg.join("gui").join("updater_config.json"), "MY_CFG").unwrap();
        fs::write(tg.join("lists").join("list-general-user.txt"), "deadbydaylight.com\n").unwrap();
        fs::write(tg.join("lists").join("ipset-all.txt"), "203.0.113.113/32\n").unwrap();
        fs::write(tg.join("utils").join("game_filter.enabled"), "mode=all\n").unwrap();
        fs::write(tg.join("utils").join("test results").join("rep.txt"), "REPORT").unwrap();
        fs::write(tg.join("custom-mine.bat"), "CUSTOM_BAT").unwrap();
        fs::write(tg.join("service.bat"), "OLD_SERVICE").unwrap();

        // Setup new release files in staging
        fs::create_dir_all(st.join("lists")).unwrap();
        fs::create_dir_all(st.join("utils")).unwrap();
        fs::create_dir_all(st.join("bin")).unwrap();
        fs::write(st.join("service.bat"), "set \"LOCAL_VERSION=2.0.0\"\n").unwrap();
        fs::write(st.join("general.bat"), "NEW_GENERAL").unwrap();
        fs::write(st.join("bin").join("winws.exe"), "NEW_WINWS").unwrap();
        fs::write(st.join("lists").join("list-general-user.txt"), "SHOULD_NOT_OVERWRITE").unwrap();
        fs::write(st.join("lists").join("ipset-all.txt"), "SHOULD_NOT_OVERWRITE_NONE_MODE").unwrap();
        fs::write(st.join("utils").join("game_filter.enabled"), "disabled").unwrap();

        let copied = copy_staging_into_root(st, tg).unwrap();
        assert!(copied >= 3);
        assert_eq!(fs::read_to_string(tg.join("ZapretGUI.exe")).unwrap(), "MY_GUI_EXE");
        assert_eq!(fs::read_to_string(tg.join("gui").join("updater_config.json")).unwrap(), "MY_CFG");
        assert_eq!(
            fs::read_to_string(tg.join("lists").join("list-general-user.txt")).unwrap(),
            "deadbydaylight.com\n"
        );
        assert_eq!(
            fs::read_to_string(tg.join("lists").join("ipset-all.txt")).unwrap(),
            "203.0.113.113/32\n"
        );
        assert_eq!(
            fs::read_to_string(tg.join("utils").join("game_filter.enabled")).unwrap(),
            "mode=all\n"
        );
        assert_eq!(fs::read_to_string(tg.join("custom-mine.bat")).unwrap(), "CUSTOM_BAT");
        assert!(fs::read_to_string(tg.join("service.bat")).unwrap().contains("2.0.0"));
        assert_eq!(fs::read_to_string(tg.join("general.bat")).unwrap(), "NEW_GENERAL");
    }
}
