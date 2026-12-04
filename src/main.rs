#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod diagnostics;
mod models;
mod smart_picker;
mod tray;
mod zapret;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, watch, Mutex};
use uuid::Uuid;

use crate::api::{build_router, AppState};
use crate::models::WsEvent;
use crate::tray::{open_app_window, run_tray_loop};
use crate::zapret::bat_parser::locate_zapret_root;
use crate::zapret::service::{is_elevated, migrate_v1_service_if_needed, recover_if_needed};
use crate::zapret::updater::{check_for_updates, install_update, read_update_config};

#[derive(Serialize, Deserialize)]
struct InstanceInfo {
    pid: u32,
    port: u16,
    url: String,
}

fn instance_lock_path() -> PathBuf {
    std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("ZapretStudio")
        .join("instance.json")
}

fn try_reuse_existing_instance() -> bool {
    let path = instance_lock_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return false;
    };
    let Ok(info) = serde_json::from_str::<InstanceInfo>(&raw) else {
        return false;
    };
    let addr = SocketAddr::from(([127, 0, 0, 1], info.port));
    if std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok() {
        open_app_window(&info.url);
        return true;
    }
    false
}

fn write_instance_lock(port: u16, url: &str) {
    let path = instance_lock_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let info = InstanceInfo {
        pid: std::process::id(),
        port,
        url: url.to_string(),
    };
    if let Ok(json) = serde_json::to_string(&info) {
        let _ = std::fs::write(path, json);
    }
}

fn remove_instance_lock_if_owner() {
    let path = instance_lock_path();
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(info) = serde_json::from_str::<InstanceInfo>(&raw) {
            if info.pid == std::process::id() {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let headless = args.iter().any(|a| a == "--headless" || a == "--no-browser");
    let no_tray = args.iter().any(|a| a == "--no-tray");
    let elevated_relaunch = args.iter().any(|a| a == "--elevated-relaunch");

    if elevated_relaunch {
        std::thread::sleep(Duration::from_millis(350));
    } else if !headless && !no_tray && try_reuse_existing_instance() {
        return;
    }

    let mut requested_port: u16 = 0;
    let mut fixed_token: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--port" && i + 1 < args.len() {
            requested_port = args[i + 1].parse().unwrap_or(0);
            i += 2;
        } else if args[i] == "--token" && i + 1 < args.len() {
            fixed_token = Some(args[i + 1].clone());
            i += 2;
        } else {
            i += 1;
        }
    }

    let zapret_root = locate_zapret_root();
    recover_if_needed(&zapret_root);
    if !headless {
        migrate_v1_service_if_needed(&zapret_root);
    }

    let session_token = fixed_token.unwrap_or_else(|| Uuid::new_v4().to_string());
    let (tx, _) = broadcast::channel(256);
    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

    let state = AppState {
        zapret_root,
        session_token: session_token.clone(),
        tx,
        active_job: Arc::new(Mutex::new(None)),
        picker_cancel: Arc::new(Mutex::new(None)),
        lab_cancel: Arc::new(Mutex::new(None)),
        last_picker: Arc::new(Mutex::new(None)),
        update_info: Arc::new(Mutex::new(None)),
        update_running: Arc::new(Mutex::new(false)),
        shutdown_tx: shutdown_tx.clone(),
    };

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Failed to build Tokio runtime");

    let bind_addr = SocketAddr::from(([127, 0, 0, 1], requested_port));
    let listener = rt
        .block_on(tokio::net::TcpListener::bind(bind_addr))
        .expect("Failed to bind local HTTP port");
    let local_port = listener.local_addr().unwrap().port();
    let app_url = format!("http://127.0.0.1:{local_port}/?token={session_token}");

    if !headless && !no_tray {
        write_instance_lock(local_port, &app_url);
    }

    if !headless {
        let state_bg = state.clone();
        rt.spawn(async move {
            tokio::time::sleep(Duration::from_millis(1400)).await;
            let cfg = read_update_config(&state_bg.zapret_root);
            if !cfg.auto_check_on_startup {
                return;
            }
            let info = check_for_updates(&state_bg.zapret_root).await;
            *state_bg.update_info.lock().await = Some(info.clone());
            if info.update_available {
                let _ = state_bg
                    .tx
                    .send(WsEvent::UpdateAvailable { info: info.clone() });

                if cfg.auto_install && is_elevated() && info.download_url.is_some() {
                    let mut lock = state_bg.update_running.lock().await;
                    if !*lock {
                        *lock = true;
                        drop(lock);
                        match install_update(&state_bg.zapret_root, &info, state_bg.tx.clone())
                            .await
                        {
                            Ok(new_info) => {
                                *state_bg.update_info.lock().await = Some(new_info);
                            }
                            Err(e) => {
                                let _ = state_bg.tx.send(WsEvent::UpdateError { message: e });
                            }
                        }
                        *state_bg.update_running.lock().await = false;
                    }
                }
            }
        });
    }

    let app = build_router(state);

    let server_handle = rt.spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                while !*shutdown_rx.borrow() {
                    if shutdown_rx.changed().await.is_err() {
                        break;
                    }
                }
            })
            .await
            .ok();
    });

    if !headless {
        open_app_window(&app_url);
    }

    if !no_tray {
        let mut rx_exit = shutdown_tx.subscribe();
        std::thread::spawn(move || {
            let rt_wait = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt_wait.block_on(async move {
                while !*rx_exit.borrow() {
                    if rx_exit.changed().await.is_err() {
                        break;
                    }
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
                remove_instance_lock_if_owner();
                std::process::exit(0);
            });
        });
        run_tray_loop(app_url, shutdown_tx);
        remove_instance_lock_if_owner();
    } else {
        rt.block_on(server_handle).ok();
    }
}
