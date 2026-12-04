use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, LoadIconW, LoadImageW, PostMessageW, PostQuitMessage,
    RegisterClassW, SetForegroundWindow, TrackPopupMenu, TranslateMessage, CW_USEDEFAULT, HICON,
    IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR, MF_STRING, MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    WM_APP, WM_COMMAND, WM_DESTROY, WM_LBUTTONDBLCLK, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
};

use crate::zapret::service::{is_elevated, relaunch_elevated};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const WM_TRAYICON: u32 = WM_APP + 1;
const CMD_OPEN: usize = 1001;
const CMD_ELEVATE: usize = 1002;
const CMD_EXIT: usize = 1003;

static APP_URL: OnceLock<String> = OnceLock::new();
static SHUTDOWN_TX: OnceLock<tokio::sync::watch::Sender<bool>> = OnceLock::new();

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

unsafe fn load_embedded_icon(hinstance: HINSTANCE, res_id: usize, size: i32) -> HICON {
    let icon = LoadImageW(
        hinstance,
        res_id as *const u16,
        IMAGE_ICON,
        size,
        size,
        LR_DEFAULTCOLOR,
    );
    if !icon.is_null() {
        return icon as HICON;
    }
    if res_id != 1 {
        let fallback_main = LoadImageW(
            hinstance,
            1usize as *const u16,
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        );
        if !fallback_main.is_null() {
            return fallback_main as HICON;
        }
    }
    LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
}

pub fn open_app_window(url: &str) {
    let edge_candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ];

    let profile_dir = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("ZapretStudio")
        .join("edge-profile");
    let _ = std::fs::create_dir_all(&profile_dir);

    for edge in edge_candidates {
        if PathBuf::from(edge).exists() {
            let app_arg = format!("--app={url}");
            let data_arg = format!("--user-data-dir={}", profile_dir.display());
            if Command::new(edge)
                .args([
                    &app_arg,
                    "--window-size=1360,860",
                    "--disable-features=msEdgeSidebarV2",
                    &data_arg,
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .is_ok()
            {
                return;
            }
        }
    }

    let _ = Command::new("cmd")
        .args(["/c", "start", "", url])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAYICON => {
            let event = lparam as u32;
            if event == WM_LBUTTONDBLCLK {
                if let Some(url) = APP_URL.get() {
                    open_app_window(url);
                }
            } else if event == WM_RBUTTONUP {
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                let hmenu = CreatePopupMenu();
                let open_lbl = to_wide("Открыть Zapret Studio");
                AppendMenuW(hmenu, MF_STRING, CMD_OPEN, open_lbl.as_ptr());

                if !is_elevated() {
                    let elev_lbl = to_wide("Перезапустить от имени администратора");
                    AppendMenuW(hmenu, MF_STRING, CMD_ELEVATE, elev_lbl.as_ptr());
                }

                let exit_lbl = to_wide("Выход");
                AppendMenuW(hmenu, MF_STRING, CMD_EXIT, exit_lbl.as_ptr());

                SetForegroundWindow(hwnd);
                TrackPopupMenu(
                    hmenu,
                    TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                    pt.x,
                    pt.y,
                    0,
                    hwnd,
                    std::ptr::null(),
                );
                PostMessageW(hwnd, WM_NULL, 0, 0);
                DestroyMenu(hmenu);
            }
            0
        }
        WM_COMMAND => {
            let cmd_id = wparam & 0xFFFF;
            match cmd_id {
                CMD_OPEN => {
                    if let Some(url) = APP_URL.get() {
                        open_app_window(url);
                    }
                }
                CMD_ELEVATE => {
                    if relaunch_elevated().is_ok() {
                        if let Some(tx) = SHUTDOWN_TX.get() {
                            let _ = tx.send(true);
                        }
                        PostQuitMessage(0);
                    }
                }
                CMD_EXIT => {
                    if let Some(tx) = SHUTDOWN_TX.get() {
                        let _ = tx.send(true);
                    }
                    PostQuitMessage(0);
                }
                _ => {}
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run_tray_loop(url: String, shutdown_tx: tokio::sync::watch::Sender<bool>) {
    let _ = APP_URL.set(url);
    let _ = SHUTDOWN_TX.set(shutdown_tx);

    unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name = to_wide("ZapretStudioTrayClass");
        let app_icon = load_embedded_icon(hinstance, 1, 32);
        let tray_icon = load_embedded_icon(hinstance, 2, 16);

        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: app_icon,
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let title = to_wide("Zapret Studio");
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            0,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );

        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAYICON;
        nid.hIcon = tray_icon;
        let tip = to_wide("Zapret Studio");
        let copy_len = tip.len().min(nid.szTip.len());
        nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);

        Shell_NotifyIconW(NIM_ADD, &nid);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}
