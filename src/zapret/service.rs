use std::ffi::OsStr;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::models::ZapretStatus;
use crate::zapret::bat_parser::list_strategies;
use crate::zapret::settings::{
    enable_tcp_timestamps, get_active_fakes, get_ipset_status, read_game_filter, read_youtube_ws,
    run_hidden_cmd, set_ipset_mode,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut size = std::mem::size_of::<TOKEN_ELEVATION>() as u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            size,
            &mut size,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

pub fn relaunch_elevated() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let verb: Vec<u16> = OsStr::new("runas").encode_wide().chain(Some(0)).collect();
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res as usize) <= 32 {
        return Err("Не удалось запросить права администратора (UAC отменён)".to_string());
    }
    Ok(())
}

fn query_sc_state(service_name: &str) -> (bool, String) {
    let (ok, out) = run_hidden_cmd("sc.exe", &["query", service_name]);
    let upper = out.to_ascii_uppercase();
    if !ok && (upper.contains("1060") || !upper.contains("STATE")) {
        return (false, "NOT_INSTALLED".to_string());
    }
    if upper.contains("STOP_PENDING") {
        return (true, "STOP_PENDING".to_string());
    }
    if upper.contains("RUNNING") {
        return (true, "RUNNING".to_string());
    }
    if upper.contains("STOPPED") {
        return (true, "STOPPED".to_string());
    }
    (ok, "UNKNOWN".to_string())
}

fn query_service_strategy_name() -> Option<String> {
    let (ok, out) = run_hidden_cmd(
        "reg",
        &[
            "query",
            r"HKLM\System\CurrentControlSet\Services\zapret",
            "/v",
            "zapret-discord-youtube",
        ],
    );
    if !ok {
        return None;
    }
    for line in out.lines() {
        if let Some(pos) = line.find("REG_SZ") {
            let val = line[pos + "REG_SZ".len()..].trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn query_service_image_path() -> Option<String> {
    let (ok, out) = run_hidden_cmd(
        "reg",
        &[
            "query",
            r"HKLM\System\CurrentControlSet\Services\zapret",
            "/v",
            "ImagePath",
        ],
    );
    if !ok {
        return None;
    }
    for line in out.lines() {
        if let Some(pos) = line.find("REG_EXPAND_SZ").or_else(|| line.find("REG_SZ")) {
            let marker = if line.contains("REG_EXPAND_SZ") {
                "REG_EXPAND_SZ"
            } else {
                "REG_SZ"
            };
            let val = line[pos + marker.len()..].trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn query_winws_processes() -> (Vec<u32>, Vec<String>) {
    let (ok, out) = run_hidden_cmd(
        "powershell",
        &[
            "-NoProfile",
            "-Command",
            "Get-CimInstance Win32_Process -Filter \"Name='winws2.exe' OR Name='winws.exe'\" | ForEach-Object { \"$($_.ProcessId)|$($_.CommandLine)\" }",
        ],
    );
    if !ok {
        return (Vec::new(), Vec::new());
    }
    let mut pids = Vec::new();
    let mut cmds = Vec::new();
    for line in out.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((pid_str, cmd)) = trimmed.split_once('|') {
            if let Ok(pid) = pid_str.trim().parse::<u32>() {
                pids.push(pid);
                cmds.push(cmd.trim().to_string());
            }
        }
    }
    (pids, cmds)
}

pub fn get_status(zapret_root: &Path) -> ZapretStatus {
    let (service_installed, service_status) = query_sc_state("zapret");
    let (_, windivert_status) = query_sc_state("WinDivert");
    let service_strategy = if service_installed {
        query_service_strategy_name()
    } else {
        None
    };

    let (winws_pids, winws_cmdlines) = query_winws_processes();
    let winws_running = !winws_pids.is_empty();

    let active_mode = if service_status == "RUNNING" {
        "service".to_string()
    } else if winws_running {
        "standalone".to_string()
    } else {
        "stopped".to_string()
    };

    let active_strategy_guess = if active_mode == "service" {
        service_strategy.clone()
    } else {
        None
    };

    let core_engine = if zapret_root.join("bin").join("winws2.exe").exists() {
        "winws2".to_string()
    } else {
        "winws".to_string()
    };

    let ipset = get_ipset_status(zapret_root);
    let gf = read_game_filter(zapret_root);
    let ytws = read_youtube_ws(zapret_root);
    let fakes = get_active_fakes(zapret_root);

    ZapretStatus {
        zapret_root: zapret_root.to_string_lossy().into_owned(),
        is_elevated: is_elevated(),
        core_engine,
        service_installed,
        service_status,
        service_strategy,
        windivert_status,
        winws_running,
        winws_pids,
        winws_cmdlines,
        active_mode,
        active_strategy_guess,
        ipset_mode: ipset.mode,
        ipset_count: ipset.line_count,
        game_filter_mode: gf.mode,
        youtube_ws_mode: ytws.mode,
        active_discord_fake: fakes.current_discord_fake,
        active_game_fake: fakes.current_game_fake,
    }
}

pub fn apply_pending_windivert_if_any(zapret_root: &Path) {
    let pending = zapret_root.join("bin").join("WinDivert.dll.pending");
    if pending.exists() {
        let dest = zapret_root.join("bin").join("WinDivert.dll");
        if fs::copy(&pending, &dest).is_ok() {
            let _ = fs::remove_file(&pending);
        }
    }
}

pub fn stop_winws_only() {
    let _ = run_hidden_cmd("taskkill", &["/F", "/IM", "winws2.exe"]);
    let _ = run_hidden_cmd("taskkill", &["/F", "/IM", "winws.exe"]);
}

pub fn stop_all_zapret() -> Result<(), String> {
    let (installed, status) = query_sc_state("zapret");
    if installed && status != "STOPPED" {
        let _ = run_hidden_cmd("sc.exe", &["stop", "zapret"]);
        for _ in 0..20 {
            let (_, st) = query_sc_state("zapret");
            if st == "STOPPED" || st == "NOT_INSTALLED" {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    stop_winws_only();
    let _ = run_hidden_cmd("sc.exe", &["stop", "WinDivert"]);
    std::thread::sleep(Duration::from_millis(200));
    Ok(())
}

pub fn start_existing_service() -> Result<(), String> {
    let (installed, status) = query_sc_state("zapret");
    if !installed {
        return Err("Служба zapret не установлена".to_string());
    }
    if status == "RUNNING" {
        return Ok(());
    }
    let (ok, out) = run_hidden_cmd("sc.exe", &["start", "zapret"]);
    if !ok && !out.to_ascii_uppercase().contains("RUNNING") {
        return Err(format!("Не удалось запустить службу zapret: {out}"));
    }
    Ok(())
}

pub fn remove_service() -> Result<(), String> {
    if !is_elevated() {
        return Err("Требуются права администратора".to_string());
    }
    let _ = stop_all_zapret();
    let _ = run_hidden_cmd("sc.exe", &["delete", "zapret"]);
    let _ = run_hidden_cmd("sc.exe", &["stop", "WinDivert"]);
    let _ = run_hidden_cmd("sc.exe", &["delete", "WinDivert"]);
    let _ = run_hidden_cmd("sc.exe", &["stop", "WinDivert14"]);
    let _ = run_hidden_cmd("sc.exe", &["delete", "WinDivert14"]);
    Ok(())
}

pub fn install_and_start_service(zapret_root: &Path, bat_file_name: &str) -> Result<(), String> {
    if !is_elevated() {
        return Err("Для установки службы требуются права администратора".to_string());
    }
    let gf = read_game_filter(zapret_root);
    let ytws = read_youtube_ws(zapret_root);
    let strategies = list_strategies(zapret_root, &gf, &ytws);
    let strat = strategies
        .into_iter()
        .find(|s| s.file_name == bat_file_name)
        .ok_or_else(|| format!("Стратегия {bat_file_name} не найдена"))?;

    let _ = enable_tcp_timestamps();
    let _ = stop_all_zapret();
    apply_pending_windivert_if_any(zapret_root);
    let _ = run_hidden_cmd("sc.exe", &["delete", "zapret"]);
    std::thread::sleep(Duration::from_millis(300));

    let exe_name = if strat.engine == "winws2" {
        "winws2.exe"
    } else {
        "winws.exe"
    };
    let winws_bin = zapret_root.join("bin").join(exe_name);
    let bin_path = format!("\"{}\" {}", winws_bin.display(), strat.service_args);

    let (ok, out) = run_hidden_cmd(
        "sc.exe",
        &[
            "create",
            "zapret",
            "binPath=",
            &bin_path,
            "DisplayName=",
            "zapret",
            "start=",
            "auto",
        ],
    );
    if !ok {
        return Err(format!("Ошибка sc create zapret: {out}"));
    }
    let _ = run_hidden_cmd(
        "sc.exe",
        &["description", "zapret", "Zapret DPI bypass software"],
    );
    let _ = run_hidden_cmd(
        "reg",
        &[
            "add",
            r"HKLM\System\CurrentControlSet\Services\zapret",
            "/v",
            "zapret-discord-youtube",
            "/t",
            "REG_SZ",
            "/d",
            &strat.name,
            "/f",
        ],
    );

    let (start_ok, start_out) = run_hidden_cmd("sc.exe", &["start", "zapret"]);
    if !start_ok {
        return Err(format!("Служба создана, но не запустилась: {start_out}"));
    }

    Ok(())
}

pub fn start_standalone_strategy(zapret_root: &Path, bat_file_name: &str) -> Result<(), String> {
    if !is_elevated() {
        return Err("Для запуска winws2.exe (WinDivert) требуются права администратора".to_string());
    }
    let gf = read_game_filter(zapret_root);
    let ytws = read_youtube_ws(zapret_root);
    let strategies = list_strategies(zapret_root, &gf, &ytws);
    let strat = strategies
        .into_iter()
        .find(|s| s.file_name == bat_file_name)
        .ok_or_else(|| format!("Стратегия {bat_file_name} не найдена"))?;

    let _ = enable_tcp_timestamps();
    let _ = stop_all_zapret();
    apply_pending_windivert_if_any(zapret_root);

    let bin_dir = zapret_root.join("bin");
    let exe_name = if strat.engine == "winws2" {
        "winws2.exe"
    } else {
        "winws.exe"
    };
    let winws_bin = bin_dir.join(exe_name);

    let mut child = Command::new(&winws_bin)
        .args(&strat.raw_args)
        .current_dir(&bin_dir)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Не удалось запустить {exe_name}: {e}"))?;

    for _ in 0..20 {
        if let Ok(Some(exit)) = child.try_wait() {
            return Err(format!("{exe_name} завершился сразу с кодом {exit}"));
        }
        let (pids, _) = query_winws_processes();
        if !pids.is_empty() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    Ok(())
}

/// Automatically migrates an existing v1 (`winws.exe`) Windows service to v2 (`winws2.exe`)
/// when Zapret Studio starts with elevated privileges.
pub fn migrate_v1_service_if_needed(zapret_root: &Path) {
    if !is_elevated() || !zapret_root.join("bin").join("winws2.exe").exists() {
        return;
    }
    let (installed, status) = query_sc_state("zapret");
    if !installed {
        return;
    }

    let img = query_service_image_path().unwrap_or_default().to_ascii_lowercase();
    let is_v1_service = img.contains("winws.exe") && !img.contains("winws2.exe");
    if !is_v1_service {
        return;
    }

    let strat_name = query_service_strategy_name().unwrap_or_else(|| "general".to_string());
    let candidate = format!("{strat_name}.bat");
    let bat_file = if zapret_root.join(&candidate).exists() {
        candidate
    } else {
        "general.bat".to_string()
    };

    if status == "RUNNING" {
        let _ = install_and_start_service(zapret_root, &bat_file);
    } else {
        let _ = install_and_start_service(zapret_root, &bat_file);
        let _ = stop_all_zapret();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoveryState {
    pub was_service_running: bool,
    pub original_ipset_mode: String,
    pub switched_ipset: bool,
}

fn recovery_file(zapret_root: &Path) -> PathBuf {
    zapret_root.join("gui").join("state_recovery.json")
}

pub fn recover_if_needed(zapret_root: &Path) {
    let path = recovery_file(zapret_root);
    let Ok(raw) = fs::read_to_string(&path) else {
        return;
    };
    if let Ok(state) = serde_json::from_str::<RecoveryState>(&raw) {
        if state.switched_ipset && state.original_ipset_mode != "any" {
            let _ = set_ipset_mode(zapret_root, &state.original_ipset_mode);
        }
        if state.was_service_running {
            stop_winws_only();
            let _ = start_existing_service();
        }
    }
    let _ = fs::remove_file(&path);
}

pub struct TestSessionGuard {
    zapret_root: PathBuf,
    state: RecoveryState,
    skip_restore: bool,
}

impl TestSessionGuard {
    pub fn enter(zapret_root: &Path, switch_ipset_any: bool) -> Result<Self, String> {
        if !is_elevated() {
            return Err("Для переключения стратегий во время теста нужны права администратора".to_string());
        }
        let status = get_status(zapret_root);
        let was_service_running = status.service_status == "RUNNING";
        let original_ipset_mode = status.ipset_mode.clone();

        let mut switched_ipset = false;
        if switch_ipset_any && original_ipset_mode != "any" {
            set_ipset_mode(zapret_root, "any")?;
            switched_ipset = true;
        }

        let state = RecoveryState {
            was_service_running,
            original_ipset_mode,
            switched_ipset,
        };
        let rec_path = recovery_file(zapret_root);
        if let Some(parent) = rec_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(
            &rec_path,
            serde_json::to_string_pretty(&state).unwrap_or_default(),
        );

        let _ = stop_all_zapret();

        Ok(Self {
            zapret_root: zapret_root.to_path_buf(),
            state,
            skip_restore: false,
        })
    }

    pub fn restore(mut self) {
        self.do_restore();
        self.skip_restore = true;
    }

    fn do_restore(&self) {
        stop_winws_only();
        if self.state.switched_ipset && self.state.original_ipset_mode != "any" {
            let _ = set_ipset_mode(&self.zapret_root, &self.state.original_ipset_mode);
        }
        if self.state.was_service_running {
            let _ = start_existing_service();
        }
        let _ = fs::remove_file(recovery_file(&self.zapret_root));
    }
}

impl Drop for TestSessionGuard {
    fn drop(&mut self) {
        if !self.skip_restore {
            self.do_restore();
        }
    }
}
