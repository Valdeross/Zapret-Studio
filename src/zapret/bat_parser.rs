use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

use crate::models::{
    GameFilterSettings, StrategyInfo, StrategySection, ValidationWarning, YoutubeWsSettings,
};
use crate::zapret::settings::expand_youtube_ws_vars;

pub fn has_zapret_root_marker(dir: &Path) -> bool {
    let bin = dir.join("bin");
    bin.join("winws2.exe").exists() || bin.join("winws.exe").exists()
}

pub fn locate_zapret_root() -> PathBuf {
    if let Ok(env_root) = std::env::var("ZAPRET_ROOT") {
        let p = PathBuf::from(env_root);
        if has_zapret_root_marker(&p) {
            return p;
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if has_zapret_root_marker(dir) {
                return dir.to_path_buf();
            }
            if let Some(parent) = dir.parent() {
                if has_zapret_root_marker(parent) {
                    return parent.to_path_buf();
                }
            }
            if let Some(grand) = dir.parent().and_then(|p| p.parent()) {
                if has_zapret_root_marker(grand) {
                    return grand.to_path_buf();
                }
            }
            if let Some(great) = dir.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
                if has_zapret_root_marker(great) {
                    return great.to_path_buf();
                }
            }
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        if has_zapret_root_marker(&cwd) {
            return cwd;
        }
        if let Some(parent) = cwd.parent() {
            if has_zapret_root_marker(parent) {
                return parent.to_path_buf();
            }
        }
    }

    PathBuf::from(r"C:\Users\John\Zapret")
}

fn decode_bat_bytes(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn expand_vars_v1(input: &str, root: &Path, game_filter: &GameFilterSettings) -> String {
    let mut root_str = root.to_string_lossy().into_owned();
    if !root_str.ends_with('\\') {
        root_str.push('\\');
    }
    let bin_str = format!("{}bin\\", root_str);
    let lists_str = format!("{}lists\\", root_str);
    let lua_str = format!("{}lua\\", root_str);

    let (gf_legacy, gf_tcp, gf_udp) = game_filter_parts(game_filter);

    input
        .replace("%~dp0", &root_str)
        .replace("%BIN%", &bin_str)
        .replace("%LISTS%", &lists_str)
        .replace("%LUA%", &lua_str)
        .replace("%GameFilterTCP%", gf_tcp)
        .replace("%GameFilterUDP%", gf_udp)
        .replace("%GameFilter%", gf_legacy)
}

fn expand_vars_v2(
    input: &str,
    game_filter: &GameFilterSettings,
    youtube_ws: &YoutubeWsSettings,
) -> String {
    let (gf_legacy, gf_tcp, gf_udp) = game_filter_parts(game_filter);
    let (ws_opts, ws_prof) = expand_youtube_ws_vars(&youtube_ws.mode);

    input
        .replace("%BIN%", r".\")
        .replace("%LISTS%", r"..\lists\")
        .replace("%LUA%", r"..\lua\")
        .replace("%GameFilterTCP%", gf_tcp)
        .replace("%GameFilterUDP%", gf_udp)
        .replace("%GameFilter%", gf_legacy)
        .replace("%YoutubeWSOptions%", &ws_opts)
        .replace("%YoutubeWSProfile%", &ws_prof)
}

fn game_filter_parts(game_filter: &GameFilterSettings) -> (&str, &str, &str) {
    match game_filter.mode.as_str() {
        "all" => (
            game_filter.tcp_range.as_str(),
            game_filter.tcp_range.as_str(),
            game_filter.udp_range.as_str(),
        ),
        "tcp" => (
            game_filter.tcp_range.as_str(),
            game_filter.tcp_range.as_str(),
            "12",
        ),
        "udp" => (
            game_filter.udp_range.as_str(),
            "12",
            game_filter.udp_range.as_str(),
        ),
        _ => ("12", "12", "12"),
    }
}

fn tokenize_cmdline(cmd: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;

    for ch in cmd.chars() {
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if !in_quotes && ch.is_whitespace() {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            continue;
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

pub fn format_service_args_v1(args: &[String]) -> String {
    args.iter()
        .map(|arg| {
            if let Some((k, v)) = arg.split_once('=') {
                if v.contains(' ') || v.contains('\\') || (v.contains(':') && !v.contains(',')) {
                    if let Some(stripped) = v.strip_prefix('@') {
                        format!(r#"{}="@{}""#, k, stripped)
                    } else if v.contains('\\') {
                        format!(r#"{}="{}""#, k, v)
                    } else {
                        arg.clone()
                    }
                } else {
                    arg.clone()
                }
            } else if arg.contains(' ') || arg.contains('\\') {
                format!(r#""{}""#, arg)
            } else {
                arg.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_sections(args: &[String]) -> Vec<StrategySection> {
    let mut sections = Vec::new();
    let mut raw_groups: Vec<Vec<String>> = vec![Vec::new()];

    for arg in args {
        if arg == "--new" {
            raw_groups.push(Vec::new());
        } else if let Some(last) = raw_groups.last_mut() {
            last.push(arg.clone());
        }
    }

    for (idx, group) in raw_groups.into_iter().enumerate() {
        if group.is_empty() {
            continue;
        }
        let mut name: Option<String> = None;
        let mut protocol = "GLOBAL".to_string();
        let mut ports = String::new();
        let mut l7_filters = Vec::new();
        let mut payloads = Vec::new();
        let mut hostlists = Vec::new();
        let mut ipsets = Vec::new();
        let mut desync_methods = Vec::new();
        let mut fooling_parts: Vec<String> = Vec::new();
        let mut ttl = None;
        let mut autottl = None;
        let mut repeats = None;
        let mut seqovl = None;
        let mut fake_bins = Vec::new();

        for a in &group {
            if let Some(v) = a.strip_prefix("--name=") {
                name = Some(v.to_string());
            } else if let Some(v) = a.strip_prefix("--template=") {
                if name.is_none() {
                    name = Some(format!("Шаблон {v}"));
                }
            } else if let Some(v) = a.strip_prefix("--wf-tcp-out=").or_else(|| a.strip_prefix("--wf-tcp=")) {
                protocol = "WIN_FILTER".to_string();
                ports = format!("TCP:{v}");
            } else if let Some(v) = a.strip_prefix("--wf-udp-out=").or_else(|| a.strip_prefix("--wf-udp=")) {
                if protocol == "WIN_FILTER" {
                    ports = format!("{ports} UDP:{v}");
                } else {
                    protocol = "WIN_FILTER".to_string();
                    ports = format!("UDP:{v}");
                }
            } else if let Some(v) = a.strip_prefix("--filter-tcp=") {
                protocol = "TCP".to_string();
                ports = v.to_string();
            } else if let Some(v) = a.strip_prefix("--filter-udp=") {
                protocol = "UDP".to_string();
                ports = v.to_string();
            } else if let Some(v) = a.strip_prefix("--filter-l7=") {
                if protocol == "GLOBAL" {
                    protocol = "L7".to_string();
                }
                l7_filters.extend(v.split(',').map(|s| s.to_string()));
            } else if let Some(v) = a.strip_prefix("--payload=") {
                for p in v.split(',') {
                    if !payloads.iter().any(|x| x == p) {
                        payloads.push(p.to_string());
                    }
                }
            } else if let Some(v) = a.strip_prefix("--hostlist=") {
                hostlists.push(file_name_only(v));
            } else if let Some(v) = a.strip_prefix("--hostlist-domains=") {
                hostlists.push(format!("domains:{v}"));
            } else if let Some(v) = a.strip_prefix("--ipset=") {
                ipsets.push(file_name_only(v));
            } else if let Some(v) = a.strip_prefix("--dpi-desync=") {
                for m in v.split(',') {
                    if !desync_methods.iter().any(|x| x == m) {
                        desync_methods.push(m.to_string());
                    }
                }
            } else if let Some(v) = a.strip_prefix("--dpi-desync-fooling=") {
                fooling_parts.push(v.to_string());
            } else if let Some(v) = a.strip_prefix("--dpi-desync-ttl=") {
                ttl = v.parse::<u8>().ok();
            } else if let Some(v) = a.strip_prefix("--dpi-desync-autottl=") {
                autottl = Some(v.to_string());
            } else if let Some(v) = a.strip_prefix("--dpi-desync-repeats=") {
                repeats = v.parse::<u32>().ok();
            } else if let Some(v) = a.strip_prefix("--dpi-desync-split-seqovl=") {
                seqovl = v.parse::<u32>().ok();
            } else if let Some(v) = a.strip_prefix("--lua-desync=") {
                let mut segs = v.split(':');
                if let Some(method) = segs.next() {
                    if !method.is_empty() && !desync_methods.iter().any(|x| x == method) {
                        desync_methods.push(method.to_string());
                    }
                }
                for kv in segs {
                    if let Some((k, val)) = kv.split_once('=') {
                        match k {
                            "repeats" => repeats = val.parse::<u32>().ok(),
                            "seqovl" => seqovl = val.parse::<u32>().ok(),
                            "ip_ttl" => ttl = val.parse::<u8>().ok(),
                            "ip_autottl" => autottl = Some(val.to_string()),
                            "blob" | "seqovl_pattern" => {
                                if !fake_bins.iter().any(|x| x == val) {
                                    fake_bins.push(val.to_string());
                                }
                            }
                            "tcp_ts" | "tcp_seq" | "tcp_ack" | "ip_id" | "tls_mod" => {
                                if !fooling_parts.iter().any(|x| x == k) {
                                    fooling_parts.push(k.to_string());
                                }
                            }
                            _ => {}
                        }
                    }
                }
            } else if (a.contains("-fake-") || a.contains("-pattern=")) && a.contains('=') {
                if let Some((_, val)) = a.split_once('=') {
                    let f = file_name_only(val);
                    if !fake_bins.iter().any(|x| x == &f) {
                        fake_bins.push(f);
                    }
                }
            }
        }

        let fooling = if fooling_parts.is_empty() {
            None
        } else {
            Some(fooling_parts.join(","))
        };

        sections.push(StrategySection {
            index: idx,
            name,
            protocol,
            ports,
            l7_filters,
            payloads,
            hostlists,
            ipsets,
            desync_methods,
            fooling,
            ttl,
            autottl,
            repeats,
            seqovl,
            fake_bins,
            raw_args: group,
        });
    }

    sections
}

fn file_name_only(p: &str) -> String {
    Path::new(p.trim_matches('"'))
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.to_string())
}

pub fn parse_bat_file(
    path: &Path,
    zapret_root: &Path,
    game_filter: &GameFilterSettings,
    youtube_ws: &YoutubeWsSettings,
) -> Result<StrategyInfo, String> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
    let raw_text = decode_bat_bytes(&bytes);
    let uses_legacy_game_filter = raw_text.contains("%GameFilter%");

    let mut warnings: Vec<ValidationWarning> = Vec::new();
    let lines: Vec<&str> = raw_text.lines().collect();

    let mut start_idx = None;
    let mut engine = "winws";
    for (idx, line) in lines.iter().enumerate() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("winws2.exe") {
            start_idx = Some(idx);
            engine = "winws2";
            break;
        }
        if lower.contains("winws.exe") {
            start_idx = Some(idx);
            engine = "winws";
            break;
        }
    }

    let start_idx = start_idx
        .ok_or_else(|| format!("winws2.exe / winws.exe not found in {}", path.display()))?;

    let mut combined = String::new();
    let mut broken_continuation = false;
    let mut saw_caret = false;
    let exe_token = if engine == "winws2" {
        "winws2.exe"
    } else {
        "winws.exe"
    };

    for idx in start_idx..lines.len() {
        let trimmed = lines[idx].trim();
        if trimmed.is_empty() {
            if engine == "winws" && saw_caret {
                broken_continuation = true;
            }
            continue;
        }
        if trimmed.starts_with("::") || trimmed.to_ascii_lowercase().starts_with("rem ") {
            continue;
        }

        let mut line_part = trimmed.to_string();
        if idx == start_idx {
            if let Some(pos) = line_part.to_ascii_lowercase().find(exe_token) {
                let after = &line_part[pos + exe_token.len()..];
                line_part = after.trim_start_matches('"').trim().to_string();
            }
        }

        saw_caret = line_part.ends_with('^');
        if saw_caret {
            line_part.pop();
        }
        if !combined.is_empty() {
            combined.push(' ');
        }
        combined.push_str(line_part.trim());
        if engine == "winws2" && !saw_caret {
            break;
        }
    }

    if broken_continuation {
        warnings.push(ValidationWarning {
            code: "BROKEN_CARET_CONTINUATION".to_string(),
            severity: "error".to_string(),
            message: "Пустая строка после переноса '^' обрывает команду в cmd.exe".to_string(),
            detail: Some(
                "При запуске .bat напрямую часть правил после пустой строки не передаётся в winws.exe"
                    .to_string(),
            ),
        });
    }

    if engine == "winws" && zapret_root.join("bin").join("winws2.exe").exists() {
        warnings.push(ValidationWarning {
            code: "LEGACY_V1_ENGINE".to_string(),
            severity: "warning".to_string(),
            message: "Конфиг написан под старое ядро winws.exe (1.x)".to_string(),
            detail: Some("Используйте стратегии Zapret 2.0 (winws2.exe + Lua)".to_string()),
        });
    }

    if uses_legacy_game_filter {
        warnings.push(ValidationWarning {
            code: "LEGACY_GAME_FILTER".to_string(),
            severity: "info".to_string(),
            message: "Используется устаревшая переменная %GameFilter% вместо %GameFilterTCP%/%GameFilterUDP%".to_string(),
            detail: None,
        });
    }

    let (raw_args, service_args) = if engine == "winws2" {
        let expanded = format!("--chdir {}", expand_vars_v2(&combined, game_filter, youtube_ws));
        let svc_args = expanded.clone();
        let tokens = tokenize_cmdline(&expanded);
        (tokens, svc_args)
    } else {
        let expanded = expand_vars_v1(&combined, zapret_root, game_filter);
        let tokens = tokenize_cmdline(&expanded);
        let svc_args = format_service_args_v1(&tokens);
        (tokens, svc_args)
    };

    let sections = parse_sections(&raw_args);

    for sec in &sections {
        if let Some(ttl) = sec.ttl {
            if sec.l7_filters.iter().any(|l| l == "discord" || l == "stun") {
                warnings.push(ValidationWarning {
                    code: "HARDCODED_DISCORD_TTL".to_string(),
                    severity: "warning".to_string(),
                    message: format!("Жёсткий TTL={} на правиле Discord UDP", ttl),
                    detail: Some(
                        "Если ТСПУ провайдера расположен дальше или ближе указанного TTL, фейк либо не дойдёт, либо нарушит голосовой handshake"
                            .to_string(),
                    ),
                });
            }
        }
    }

    // Check referenced files exist (resolved from bin\ for winws2 relative paths)
    let bin_dir = zapret_root.join("bin");
    for arg in &raw_args {
        if let Some((_, val)) = arg.split_once('=') {
            let v = val.trim_matches('"').trim_start_matches('@');
            if (v.ends_with(".bin") || v.ends_with(".txt") || v.ends_with(".lua"))
                && (v.contains('\\') || v.contains('/'))
            {
                let p = if Path::new(v).is_absolute() {
                    PathBuf::from(v)
                } else {
                    bin_dir.join(v)
                };
                if !p.exists() {
                    warnings.push(ValidationWarning {
                        code: "MISSING_FILE".to_string(),
                        severity: "warning".to_string(),
                        message: format!("Отсутствует файл: {}", file_name_only(v)),
                        detail: Some(p.to_string_lossy().into_owned()),
                    });
                }
            }
        }
    }

    let mut tags = Vec::new();
    for sec in &sections {
        for m in &sec.desync_methods {
            if !tags.contains(m) {
                tags.push(m.clone());
            }
        }
    }

    let file_name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_name.clone());

    Ok(StrategyInfo {
        name,
        file_name,
        file_path: path.to_string_lossy().into_owned(),
        engine: engine.to_string(),
        tags,
        uses_legacy_game_filter,
        sections,
        warnings,
        raw_args,
        service_args,
    })
}

pub fn list_strategies(
    zapret_root: &Path,
    game_filter: &GameFilterSettings,
    youtube_ws: &YoutubeWsSettings,
) -> Vec<StrategyInfo> {
    let mut files = Vec::new();
    if let Ok(entries) = fs::read_dir(zapret_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                    if ext.eq_ignore_ascii_case("bat") {
                        let name = path
                            .file_name()
                            .map(|s| s.to_string_lossy().to_ascii_lowercase())
                            .unwrap_or_default();
                        if !name.starts_with("service") && !name.starts_with("zapretgui") {
                            files.push(path);
                        }
                    }
                }
            }
        }
    }

    let num_re = Regex::new(r"\d+").unwrap();
    files.sort_by_key(|p| {
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        num_re
            .replace_all(&name, |caps: &regex::Captures| {
                format!("{:08}", caps[0].parse::<u64>().unwrap_or(0))
            })
            .to_string()
    });

    files
        .into_iter()
        .filter_map(|p| parse_bat_file(&p, zapret_root, game_filter, youtube_ws).ok())
        .collect()
}

fn update_lua_desync_kv(arg: &str, key: &str, val: Option<&str>) -> String {
    let Some(rest) = arg.strip_prefix("--lua-desync=") else {
        return arg.to_string();
    };
    let mut parts: Vec<String> = Vec::new();
    let mut found = false;
    for (i, seg) in rest.split(':').enumerate() {
        if i == 0 {
            parts.push(seg.to_string());
            continue;
        }
        if let Some((k, _)) = seg.split_once('=') {
            if k == key {
                found = true;
                if let Some(v) = val {
                    parts.push(format!("{key}={v}"));
                }
                continue;
            }
        }
        parts.push(seg.to_string());
    }
    if !found {
        if let Some(v) = val {
            parts.push(format!("{key}={v}"));
        }
    }
    format!("--lua-desync={}", parts.join(":"))
}

pub fn build_custom_bat(
    zapret_root: &Path,
    base_file: &str,
    new_name: &str,
    discord_ttl: Option<u8>,
    discord_repeats: Option<u32>,
    tcp_repeats: Option<u32>,
    tcp_fooling: Option<&str>,
    use_active_discord_fake: bool,
    game_filter: &GameFilterSettings,
    youtube_ws: &YoutubeWsSettings,
) -> Result<StrategyInfo, String> {
    let clean_name: String = new_name
        .trim()
        .trim_end_matches(".bat")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if clean_name.is_empty() {
        return Err("Укажите корректное имя файла стратегии".to_string());
    }

    let base_path = zapret_root.join(base_file);
    let base_raw = fs::read_to_string(&base_path)
        .map_err(|e| format!("Не удалось прочитать {}: {e}", base_path.display()))?;
    let is_v2 = base_raw.to_ascii_lowercase().contains("winws2.exe");

    if is_v2 {
        // Modify the v2 .bat source lines cleanly preserving %YoutubeWSOptions%, %YoutubeWSProfile%, %LUA%, etc.
        let mut out_lines: Vec<String> = Vec::new();
        let mut in_discord_voice = false;
        let mut in_tcp_rule = false;

        for line in base_raw.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("--name=") {
                let lower = trimmed.to_ascii_lowercase();
                in_discord_voice = lower.contains("discord voice");
                in_tcp_rule = lower.contains("domain tls") || lower.contains("ip tls");
            } else if trimmed == "--new ^" || trimmed == "--new" {
                in_discord_voice = false;
                in_tcp_rule = false;
            }

            let mut updated = line.to_string();
            if in_discord_voice && trimmed.starts_with("--lua-desync=fake") {
                let trailing_caret = trimmed.ends_with('^');
                let mut core = trimmed.trim_end_matches('^').trim().to_string();
                if let Some(rep) = discord_repeats {
                    core = update_lua_desync_kv(&core, "repeats", Some(&rep.to_string()));
                }
                if let Some(ttl) = discord_ttl {
                    core = update_lua_desync_kv(&core, "ip_ttl", Some(&ttl.to_string()));
                } else {
                    core = update_lua_desync_kv(&core, "ip_ttl", None);
                }
                if use_active_discord_fake {
                    core = update_lua_desync_kv(&core, "blob", Some("ACTIVE_DISCORD"));
                }
                updated = if trailing_caret {
                    format!("{core} ^")
                } else {
                    core
                };
            } else if in_tcp_rule && trimmed.starts_with("--lua-desync=fake") {
                let trailing_caret = trimmed.ends_with('^');
                let mut core = trimmed.trim_end_matches('^').trim().to_string();
                if let Some(rep) = tcp_repeats {
                    core = update_lua_desync_kv(&core, "repeats", Some(&rep.to_string()));
                }
                if let Some(fl) = tcp_fooling {
                    if fl.contains("badseq") {
                        core = update_lua_desync_kv(&core, "tcp_seq", Some("-10000"));
                    }
                    if fl.contains("ts") {
                        core = update_lua_desync_kv(&core, "tcp_ts", Some("-600000"));
                    }
                }
                updated = if trailing_caret {
                    format!("{core} ^")
                } else {
                    core
                };
            }
            out_lines.push(updated);
        }

        let out_file = format!("{clean_name}.bat");
        let out_path = zapret_root.join(&out_file);
        fs::write(&out_path, out_lines.join("\r\n"))
            .map_err(|e| format!("Не удалось записать {}: {}", out_path.display(), e))?;
        return parse_bat_file(&out_path, zapret_root, game_filter, youtube_ws);
    }

    // Legacy v1 builder fallback
    let base = parse_bat_file(&base_path, zapret_root, game_filter, youtube_ws)?;
    let mut bin_prefix = zapret_root.join("bin").to_string_lossy().into_owned();
    if !bin_prefix.ends_with('\\') {
        bin_prefix.push('\\');
    }
    let mut lists_prefix = zapret_root.join("lists").to_string_lossy().into_owned();
    if !lists_prefix.ends_with('\\') {
        lists_prefix.push('\\');
    }

    let mut bat_lines = vec![
        "@echo off".to_string(),
        "chcp 65001 > nul".to_string(),
        ":: 65001 - UTF-8".to_string(),
        String::new(),
        "cd /d \"%~dp0\"".to_string(),
        "call service.bat status_zapret".to_string(),
        "call service.bat check_updates".to_string(),
        "call service.bat load_game_filter".to_string(),
        "call service.bat load_user_lists".to_string(),
        "echo:".to_string(),
        String::new(),
        "set \"BIN=%~dp0bin\\\"".to_string(),
        "set \"LISTS=%~dp0lists\\\"".to_string(),
        "cd /d %BIN%".to_string(),
        String::new(),
    ];

    let mut cmd_parts = Vec::new();
    for (idx, sec) in base.sections.iter().enumerate() {
        let is_discord_udp = sec.protocol == "UDP"
            && sec.l7_filters.iter().any(|l| l == "discord" || l == "stun");
        let is_tcp_rule = sec.protocol == "TCP";

        let mut sec_args: Vec<String> = Vec::new();
        for a in &sec.raw_args {
            if is_discord_udp && a.starts_with("--dpi-desync-ttl=") {
                continue;
            }
            if is_discord_udp
                && discord_repeats.is_some()
                && a.starts_with("--dpi-desync-repeats=")
            {
                continue;
            }
            if is_tcp_rule && tcp_repeats.is_some() && a.starts_with("--dpi-desync-repeats=") {
                continue;
            }
            if is_tcp_rule && tcp_fooling.is_some() && a.starts_with("--dpi-desync-fooling=") {
                continue;
            }
            if is_discord_udp && use_active_discord_fake && a.starts_with("--dpi-desync-fake-discord=")
            {
                continue;
            }
            sec_args.push(a.clone());
        }

        if is_discord_udp {
            if let Some(ttl) = discord_ttl {
                sec_args.push(format!("--dpi-desync-ttl={ttl}"));
            }
            if let Some(rep) = discord_repeats {
                sec_args.push(format!("--dpi-desync-repeats={rep}"));
            }
            if use_active_discord_fake {
                sec_args.push(
                    "--dpi-desync-fake-discord=\"%BIN%ACTIVE_DISCORD_UDP.bin\"".to_string(),
                );
            }
        }

        if is_tcp_rule {
            if let Some(rep) = tcp_repeats {
                sec_args.push(format!("--dpi-desync-repeats={rep}"));
            }
            if let Some(fl) = tcp_fooling {
                sec_args.push(format!("--dpi-desync-fooling={fl}"));
            }
        }

        let formatted: Vec<String> = sec_args
            .into_iter()
            .map(|a| {
                let mut s = a
                    .replace(&bin_prefix, "%BIN%")
                    .replace(&lists_prefix, "%LISTS%");
                if let Some((k, v)) = s.split_once('=') {
                    if (v.contains("%BIN%") || v.contains("%LISTS%")) && !v.starts_with('"') {
                        s = format!("{k}=\"{v}\"");
                    }
                }
                s
            })
            .collect();

        let mut line = formatted.join(" ");
        if idx + 1 < base.sections.len() {
            if idx > 0 {
                line.push_str(" --new ^");
            } else {
                line.push_str(" ^");
            }
        }
        cmd_parts.push(line);
    }

    if let Some((first, rest)) = cmd_parts.split_first() {
        bat_lines.push(format!("start \"zapret: %~n0\" /min \"%BIN%winws.exe\" {first}"));
        bat_lines.extend_from_slice(rest);
    }

    let out_file = format!("{clean_name}.bat");
    let out_path = zapret_root.join(&out_file);
    fs::write(&out_path, bat_lines.join("\r\n"))
        .map_err(|e| format!("Не удалось записать {}: {}", out_path.display(), e))?;

    parse_bat_file(&out_path, zapret_root, game_filter, youtube_ws)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parse_all_real_zapret_v2_bats_read_only() {
        let root = PathBuf::from(r"C:\Users\John\Zapret");
        if !root.join("bin").join("winws2.exe").exists() {
            return;
        }
        let gf = GameFilterSettings {
            mode: "all".to_string(),
            tcp_range: "1024-65535".to_string(),
            udp_range: "1024-65535".to_string(),
        };
        let ytws = YoutubeWsSettings {
            mode: "ws-disorder".to_string(),
        };
        let strategies = list_strategies(&root, &gf, &ytws);
        assert!(
            strategies.len() >= 24,
            "expected >= 24 v2 strategies, found {}",
            strategies.len()
        );

        for s in &strategies {
            assert_eq!(s.engine, "winws2", "{} should be winws2", s.file_name);
            assert!(
                s.raw_args.first().map(|a| a.as_str()) == Some("--chdir"),
                "{} must start with --chdir",
                s.file_name
            );
            assert!(
                s.service_args.starts_with("--chdir "),
                "{} service_args must start with --chdir",
                s.file_name
            );
            assert!(
                !s.service_args.contains(r#"\""#),
                "{} service_args must not contain manual backslash-quote escaping",
                s.file_name
            );
            assert!(!s.sections.is_empty(), "{} has no sections", s.file_name);
            assert!(
                !s.warnings.iter().any(|w| w.severity == "error"),
                "{} has unexpected error warnings: {:?}",
                s.file_name,
                s.warnings
            );
            assert!(
                s.sections
                    .iter()
                    .any(|sec| sec.name.as_deref() == Some("GooglevideoWS")),
                "{} should inject GooglevideoWS when ws-disorder is active",
                s.file_name
            );
        }

        assert!(strategies.iter().any(|s| s.file_name == "general (ALT14).bat"));
        assert!(strategies
            .iter()
            .any(|s| s.file_name == "general (FAKE TLS AUTO ALT4).bat"));
    }

    #[test]
    fn detects_broken_caret_and_legacy_game_filter_in_temp() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let gf = GameFilterSettings {
            mode: "all".to_string(),
            tcp_range: "1024-65535".to_string(),
            udp_range: "1024-65535".to_string(),
        };
        let ytws = YoutubeWsSettings {
            mode: "disabled".to_string(),
        };

        let broken_bat = root.join("broken.bat");
        fs::write(
            &broken_bat,
            "start \"z\" /min \"%BIN%winws.exe\" --wf-tcp=80,%GameFilter% ^\r\n\r\n--filter-tcp=80 --dpi-desync=fake\r\n",
        )
        .unwrap();

        let parsed = parse_bat_file(&broken_bat, root, &gf, &ytws).unwrap();
        assert_eq!(parsed.engine, "winws");
        assert!(parsed.uses_legacy_game_filter);
        assert!(parsed.raw_args.iter().any(|a| a.contains("1024-65535")));
        assert!(parsed
            .warnings
            .iter()
            .any(|w| w.code == "BROKEN_CARET_CONTINUATION"));
        assert!(parsed.warnings.iter().any(|w| w.code == "LEGACY_GAME_FILTER"));
    }
}
