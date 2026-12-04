use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, Mutex};
use tokio_util::sync::CancellationToken;

use crate::diagnostics::ip_pools::run_ip_pools_report;
use crate::diagnostics::restrictions::run_network_restrictions_report;
use crate::diagnostics::tspu::run_tspu_lab_report;
use crate::models::{
    AbCompareResult, SmartPickerRequest, SmartPickerResult, WsEvent, ZapretUpdateConfig,
    ZapretUpdateInfo,
};
use crate::smart_picker::engine::run_smart_picker;
use crate::zapret::bat_parser::{build_custom_bat, list_strategies};
use crate::zapret::service::{
    get_status, install_and_start_service, relaunch_elevated, remove_service,
    start_standalone_strategy, stop_all_zapret, TestSessionGuard,
};
use crate::zapret::settings::{
    clear_discord_cache, enable_tcp_timestamps, get_all_settings, read_game_filter,
    read_list_file, read_youtube_ws, replace_active_fake, run_system_diagnostics, set_ipset_mode,
    update_ipset_from_github, write_game_filter, write_list_file, write_youtube_ws,
};
use crate::zapret::updater::{
    check_for_updates, install_update, local_only_update_info, write_update_config,
};

#[derive(RustEmbed)]
#[folder = "frontend/dist"]
struct FrontendAssets;

#[derive(Clone)]
pub struct AppState {
    pub zapret_root: PathBuf,
    pub session_token: String,
    pub tx: broadcast::Sender<WsEvent>,
    pub active_job: Arc<Mutex<Option<&'static str>>>,
    pub picker_cancel: Arc<Mutex<Option<CancellationToken>>>,
    pub lab_cancel: Arc<Mutex<Option<CancellationToken>>>,
    pub last_picker: Arc<Mutex<Option<SmartPickerResult>>>,
    pub update_info: Arc<Mutex<Option<ZapretUpdateInfo>>>,
    pub update_running: Arc<Mutex<bool>>,
    pub shutdown_tx: tokio::sync::watch::Sender<bool>,
}

fn json_err(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(serde_json::json!({ "error": msg.into() }))).into_response()
}

async fn auth_middleware(
    State(state): State<AppState>,
    req: axum::extract::Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    if path.starts_with("/api/") {
        let token = req
            .headers()
            .get("X-Session-Token")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if token != state.session_token {
            return json_err(StatusCode::UNAUTHORIZED, "Invalid session token");
        }
    }
    next.run(req).await
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/api/status", get(api_status))
        .route("/api/system/elevate", post(api_elevate))
        .route("/api/system/exit", post(api_exit))
        .route("/api/strategies", get(api_strategies))
        .route("/api/strategies/apply", post(api_apply_strategy))
        .route("/api/strategies/stop", post(api_stop_zapret))
        .route("/api/strategies/remove-service", post(api_remove_service))
        .route("/api/strategies/create", post(api_create_strategy))
        .route("/api/settings", get(api_settings))
        .route("/api/settings/game-filter", post(api_set_game_filter))
        .route("/api/settings/youtube-ws", post(api_set_youtube_ws))
        .route("/api/settings/ipset", post(api_set_ipset))
        .route("/api/settings/ipset/update", post(api_update_ipset))
        .route("/api/settings/fakes", post(api_replace_fake))
        .route("/api/lists/:name", get(api_read_list).put(api_write_list))
        .route("/api/diagnostics/system", post(api_system_diagnostics))
        .route("/api/diagnostics/fix-timestamps", post(api_fix_timestamps))
        .route("/api/diagnostics/clear-discord-cache", post(api_clear_discord_cache))
        .route("/api/smart-picker/start", post(api_start_smart_picker))
        .route("/api/smart-picker/cancel", post(api_cancel_smart_picker))
        .route("/api/smart-picker/last", get(api_last_smart_picker))
        .route("/api/smart-picker/history", get(api_picker_history))
        .route("/api/smart-picker/history/:name", get(api_read_report))
        .route("/api/lab/tspu", post(api_lab_tspu))
        .route("/api/lab/ip-pools", post(api_lab_ip_pools))
        .route("/api/lab/restrictions", post(api_lab_restrictions))
        .route("/api/lab/cancel", post(api_lab_cancel))
        .route("/api/updater/status", get(api_updater_status))
        .route("/api/updater/check", post(api_updater_check))
        .route("/api/updater/config", post(api_updater_config))
        .route("/api/updater/install", post(api_updater_install))
        .route("/ws/events", get(ws_handler))
        .fallback(static_handler)
        .layer(middleware::from_fn_with_state(state.clone(), auth_middleware))
        .with_state(state)
}

async fn static_handler(uri: axum::http::Uri) -> Response {
    let raw_path = uri.path();
    if raw_path == "/api" || raw_path.starts_with("/api/") {
        return json_err(StatusCode::NOT_FOUND, "API endpoint not found");
    }

    let mut path = raw_path.trim_start_matches('/').to_string();
    if path.is_empty() {
        path = "index.html".to_string();
    }

    if let Some(file) = FrontendAssets::get(&path) {
        let mime = mime_guess::from_path(&path).first_or_octet_stream();
        return (
            [(axum::http::header::CONTENT_TYPE, mime.as_ref())],
            file.data.into_owned(),
        )
            .into_response();
    }

    if let Some(index) = FrontendAssets::get("index.html") {
        return (
            [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
            index.data.into_owned(),
        )
            .into_response();
    }

    (StatusCode::NOT_FOUND, "Frontend assets not embedded").into_response()
}

#[derive(Deserialize)]
struct WsQuery {
    token: Option<String>,
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    Query(q): Query<WsQuery>,
    State(state): State<AppState>,
) -> Response {
    if q.token.as_deref() != Some(&state.session_token) {
        return json_err(StatusCode::UNAUTHORIZED, "Invalid WS token");
    }
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: AppState) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.tx.subscribe();

    let send_task = tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    if let Ok(json) = serde_json::to_string(&ev) {
                        if sender.send(Message::Text(json)).await.is_err() {
                            break;
                        }
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    while let Some(Ok(_)) = receiver.next().await {}
    send_task.abort();
}

async fn api_status(State(state): State<AppState>) -> Response {
    let root = state.zapret_root.clone();
    let st = tokio::task::spawn_blocking(move || get_status(&root))
        .await
        .unwrap();
    Json(st).into_response()
}

async fn api_elevate(State(state): State<AppState>) -> Response {
    match relaunch_elevated() {
        Ok(()) => {
            let shutdown_tx = state.shutdown_tx.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                let _ = shutdown_tx.send(true);
            });
            Json(serde_json::json!({ "ok": true })).into_response()
        }
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

async fn api_exit(State(state): State<AppState>) -> Response {
    let shutdown_tx = state.shutdown_tx.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        let _ = shutdown_tx.send(true);
    });
    Json(serde_json::json!({ "ok": true })).into_response()
}

async fn api_strategies(State(state): State<AppState>) -> Response {
    let root = state.zapret_root.clone();
    let list = tokio::task::spawn_blocking(move || {
        let gf = read_game_filter(&root);
        let ytws = read_youtube_ws(&root);
        list_strategies(&root, &gf, &ytws)
    })
    .await
    .unwrap();
    Json(list).into_response()
}

#[derive(Deserialize)]
struct ApplyStrategyReq {
    file_name: String,
    mode: String,
}

async fn api_apply_strategy(
    State(state): State<AppState>,
    Json(req): Json<ApplyStrategyReq>,
) -> Response {
    let root = state.zapret_root.clone();
    let res = tokio::task::spawn_blocking(move || {
        if req.mode == "service" {
            install_and_start_service(&root, &req.file_name)?;
        } else {
            start_standalone_strategy(&root, &req.file_name)?;
        }
        Ok::<_, String>(get_status(&root))
    })
    .await
    .unwrap();

    match res {
        Ok(st) => {
            let _ = state.tx.send(WsEvent::Status { status: st.clone() });
            Json(st).into_response()
        }
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

async fn api_stop_zapret(State(state): State<AppState>) -> Response {
    let root = state.zapret_root.clone();
    let res = tokio::task::spawn_blocking(move || {
        stop_all_zapret()?;
        Ok::<_, String>(get_status(&root))
    })
    .await
    .unwrap();

    match res {
        Ok(st) => {
            let _ = state.tx.send(WsEvent::Status { status: st.clone() });
            Json(st).into_response()
        }
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

async fn api_remove_service(State(state): State<AppState>) -> Response {
    let root = state.zapret_root.clone();
    let res = tokio::task::spawn_blocking(move || {
        remove_service()?;
        Ok::<_, String>(get_status(&root))
    })
    .await
    .unwrap();

    match res {
        Ok(st) => {
            let _ = state.tx.send(WsEvent::Status { status: st.clone() });
            Json(st).into_response()
        }
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
struct CreateStrategyReq {
    base_file: String,
    new_name: String,
    discord_ttl: Option<u8>,
    discord_repeats: Option<u32>,
    tcp_repeats: Option<u32>,
    tcp_fooling: Option<String>,
    use_active_discord_fake: bool,
}

async fn api_create_strategy(
    State(state): State<AppState>,
    Json(req): Json<CreateStrategyReq>,
) -> Response {
    let root = state.zapret_root.clone();
    let res = tokio::task::spawn_blocking(move || {
        let gf = read_game_filter(&root);
        let ytws = read_youtube_ws(&root);
        build_custom_bat(
            &root,
            &req.base_file,
            &req.new_name,
            req.discord_ttl,
            req.discord_repeats,
            req.tcp_repeats,
            req.tcp_fooling.as_deref(),
            req.use_active_discord_fake,
            &gf,
            &ytws,
        )
    })
    .await
    .unwrap();

    match res {
        Ok(s) => Json(s).into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

async fn api_settings(State(state): State<AppState>) -> Response {
    let root = state.zapret_root.clone();
    let s = tokio::task::spawn_blocking(move || get_all_settings(&root))
        .await
        .unwrap();
    Json(s).into_response()
}

#[derive(Deserialize)]
struct SetGameFilterReq {
    mode: String,
    tcp_range: String,
    udp_range: String,
}

async fn api_set_game_filter(
    State(state): State<AppState>,
    Json(req): Json<SetGameFilterReq>,
) -> Response {
    let root = state.zapret_root.clone();
    let res = tokio::task::spawn_blocking(move || {
        write_game_filter(&root, &req.mode, &req.tcp_range, &req.udp_range)?;
        Ok::<_, String>(get_all_settings(&root))
    })
    .await
    .unwrap();

    match res {
        Ok(s) => Json(s).into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
struct SetYoutubeWsReq {
    mode: String,
}

async fn api_set_youtube_ws(
    State(state): State<AppState>,
    Json(req): Json<SetYoutubeWsReq>,
) -> Response {
    let root = state.zapret_root.clone();
    let res = tokio::task::spawn_blocking(move || {
        write_youtube_ws(&root, &req.mode)?;
        Ok::<_, String>(get_all_settings(&root))
    })
    .await
    .unwrap();

    match res {
        Ok(s) => {
            let st = get_status(&state.zapret_root);
            let _ = state.tx.send(WsEvent::Status { status: st });
            Json(s).into_response()
        }
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
struct SetIpsetReq {
    mode: String,
}

async fn api_set_ipset(State(state): State<AppState>, Json(req): Json<SetIpsetReq>) -> Response {
    let root = state.zapret_root.clone();
    let res = tokio::task::spawn_blocking(move || {
        set_ipset_mode(&root, &req.mode)?;
        Ok::<_, String>(get_all_settings(&root))
    })
    .await
    .unwrap();

    match res {
        Ok(s) => Json(s).into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

async fn api_update_ipset(State(state): State<AppState>) -> Response {
    match update_ipset_from_github(&state.zapret_root).await {
        Ok(_) => {
            let root = state.zapret_root.clone();
            let s = tokio::task::spawn_blocking(move || get_all_settings(&root))
                .await
                .unwrap();
            Json(s).into_response()
        }
        Err(e) => json_err(StatusCode::BAD_GATEWAY, e),
    }
}

#[derive(Deserialize)]
struct ReplaceFakeReq {
    target: String,
    source_file: String,
}

async fn api_replace_fake(
    State(state): State<AppState>,
    Json(req): Json<ReplaceFakeReq>,
) -> Response {
    let root = state.zapret_root.clone();
    let res = tokio::task::spawn_blocking(move || {
        replace_active_fake(&root, &req.target, &req.source_file)?;
        Ok::<_, String>(get_all_settings(&root))
    })
    .await
    .unwrap();

    match res {
        Ok(s) => Json(s).into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

async fn api_read_list(State(state): State<AppState>, Path(name): Path<String>) -> Response {
    let root = state.zapret_root.clone();
    let name_clone = name.clone();
    let res = tokio::task::spawn_blocking(move || read_list_file(&root, &name_clone))
        .await
        .unwrap();
    match res {
        Ok(content) => Json(serde_json::json!({ "name": name, "content": content })).into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
struct WriteListReq {
    content: String,
}

async fn api_write_list(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Json(req): Json<WriteListReq>,
) -> Response {
    let root = state.zapret_root.clone();
    let name_clone = name.clone();
    let content = req.content;
    let res = tokio::task::spawn_blocking(move || write_list_file(&root, &name_clone, &content))
        .await
        .unwrap();
    match res {
        Ok(()) => Json(serde_json::json!({ "name": name, "saved": true })).into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

async fn api_system_diagnostics(State(state): State<AppState>) -> Response {
    let root = state.zapret_root.clone();
    let rep = tokio::task::spawn_blocking(move || run_system_diagnostics(&root))
        .await
        .unwrap();
    Json(rep).into_response()
}

async fn api_fix_timestamps() -> Response {
    let res = tokio::task::spawn_blocking(enable_tcp_timestamps).await.unwrap();
    match res {
        Ok(msg) => Json(serde_json::json!({ "ok": true, "message": msg })).into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

async fn api_clear_discord_cache() -> Response {
    let res = tokio::task::spawn_blocking(clear_discord_cache).await.unwrap();
    match res {
        Ok((cleared, msg)) => {
            Json(serde_json::json!({ "ok": true, "cleared": cleared, "message": msg })).into_response()
        }
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

async fn api_start_smart_picker(
    State(state): State<AppState>,
    Json(req): Json<SmartPickerRequest>,
) -> Response {
    {
        let mut job = state.active_job.lock().await;
        if let Some(cur) = *job {
            return json_err(
                StatusCode::CONFLICT,
                format!("Уже выполняется задача ({cur}) — дождитесь завершения или отмените её"),
            );
        }
        *job = Some("smart_picker");
    }

    let token = CancellationToken::new();
    *state.picker_cancel.lock().await = Some(token.clone());

    let state_clone = state.clone();
    tokio::spawn(async move {
        let res = run_smart_picker(&state_clone.zapret_root, req, state_clone.tx.clone(), token).await;
        match res {
            Ok(r) => {
                *state_clone.last_picker.lock().await = Some(r);
            }
            Err(e) => {
                let _ = state_clone.tx.send(WsEvent::SmartPickerError { message: e });
            }
        }
        *state_clone.picker_cancel.lock().await = None;
        *state_clone.active_job.lock().await = None;
    });

    Json(serde_json::json!({ "started": true })).into_response()
}

async fn api_cancel_smart_picker(State(state): State<AppState>) -> Response {
    if let Some(tok) = state.picker_cancel.lock().await.as_ref() {
        tok.cancel();
        return Json(serde_json::json!({ "cancelled": true })).into_response();
    }
    Json(serde_json::json!({ "cancelled": false })).into_response()
}

async fn api_last_smart_picker(State(state): State<AppState>) -> Response {
    let val = state.last_picker.lock().await.clone();
    Json(val).into_response()
}

#[derive(Serialize)]
struct HistoryFileItem {
    name: String,
    modified: String,
    size_bytes: u64,
}

async fn api_picker_history(State(state): State<AppState>) -> Response {
    let root = state.zapret_root.clone();
    let files = tokio::task::spawn_blocking(move || {
        let dir = root.join("utils").join("test results");
        let mut files = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                if let Ok(meta) = e.metadata() {
                    if meta.is_file() {
                        let name = e.file_name().to_string_lossy().into_owned();
                        let modified = meta
                            .modified()
                            .ok()
                            .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339())
                            .unwrap_or_default();
                        files.push(HistoryFileItem {
                            name,
                            modified,
                            size_bytes: meta.len(),
                        });
                    }
                }
            }
        }
        files.sort_by(|a, b| b.modified.cmp(&a.modified));
        files
    })
    .await
    .unwrap();
    Json(serde_json::json!({ "files": files })).into_response()
}

async fn api_read_report(State(state): State<AppState>, Path(name): Path<String>) -> Response {
    if name.contains("..") || name.contains('\\') || name.contains('/') {
        return json_err(StatusCode::BAD_REQUEST, "Некорректное имя файла");
    }
    let root = state.zapret_root.clone();
    let name_clone = name.clone();
    let res = tokio::task::spawn_blocking(move || {
        let path = root.join("utils").join("test results").join(&name_clone);
        std::fs::read_to_string(path).map_err(|e| e.to_string())
    })
    .await
    .unwrap();
    match res {
        Ok(content) => Json(serde_json::json!({ "name": name, "content": content })).into_response(),
        Err(e) => json_err(StatusCode::NOT_FOUND, e),
    }
}

#[derive(Deserialize)]
struct TspuLabReq {
    custom_16kb_host: Option<String>,
    ttl_target: Option<String>,
    #[serde(default)]
    ab_compare: bool,
}

async fn api_lab_tspu(State(state): State<AppState>, Json(req): Json<TspuLabReq>) -> Response {
    {
        let mut job = state.active_job.lock().await;
        if let Some(cur) = *job {
            return json_err(
                StatusCode::CONFLICT,
                format!("Уже выполняется задача ({cur}) — дождитесь завершения или отмените её"),
            );
        }
        *job = Some("lab_tspu");
    }

    let token = CancellationToken::new();
    *state.lab_cancel.lock().await = Some(token.clone());

    let res = async {
        let _ = state.tx.send(WsEvent::LabProgress {
            task: "tspu".into(),
            step: "Запуск тестов ТСПУ / DPI...".into(),
            percent: 15,
        });

        if req.ab_compare {
            let root = state.zapret_root.clone();
            let st = tokio::task::spawn_blocking(move || get_status(&root))
                .await
                .unwrap();
            if st.active_mode == "stopped" {
                return json_err(
                    StatusCode::BAD_REQUEST,
                    "Для A/B сравнения сначала запустите стратегию Zapret (сейчас обход выключен)",
                );
            }
            let strat_name = st.service_strategy.or(st.active_strategy_guess);
            let with_zapret = run_tspu_lab_report(
                "С Zapret",
                req.custom_16kb_host.as_deref(),
                req.ttl_target.as_deref(),
                token.clone(),
            )
            .await;

            if token.is_cancelled() {
                return json_err(StatusCode::BAD_REQUEST, "Тест остановлен пользователем");
            }

            let _ = state.tx.send(WsEvent::LabProgress {
                task: "tspu".into(),
                step: "Временная остановка Zapret для контрольного замера без обхода...".into(),
                percent: 60,
            });

            let root_enter = state.zapret_root.clone();
            let guard = match tokio::task::spawn_blocking(move || {
                TestSessionGuard::enter(&root_enter, false)
            })
            .await
            .unwrap()
            {
                Ok(g) => g,
                Err(e) => return json_err(StatusCode::BAD_REQUEST, e),
            };
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            let without_zapret = run_tspu_lab_report(
                "Без Zapret",
                req.custom_16kb_host.as_deref(),
                req.ttl_target.as_deref(),
                token.clone(),
            )
            .await;
            let _ = tokio::task::spawn_blocking(move || guard.restore()).await;

            if token.is_cancelled() {
                return json_err(StatusCode::BAD_REQUEST, "Тест остановлен пользователем");
            }

            Json(AbCompareResult {
                without_zapret,
                with_zapret,
                strategy_name: strat_name,
            })
            .into_response()
        } else {
            let rep = run_tspu_lab_report(
                "Текущее состояние",
                req.custom_16kb_host.as_deref(),
                req.ttl_target.as_deref(),
                token.clone(),
            )
            .await;
            if token.is_cancelled() {
                return json_err(StatusCode::BAD_REQUEST, "Тест остановлен пользователем");
            }
            Json(rep).into_response()
        }
    }
    .await;

    *state.lab_cancel.lock().await = None;
    *state.active_job.lock().await = None;
    let _ = state.tx.send(WsEvent::LabProgress {
        task: "tspu".into(),
        step: "Готово".into(),
        percent: 100,
    });
    res
}

#[derive(Deserialize)]
struct IpPoolsReq {
    #[serde(default)]
    custom_targets: Vec<String>,
    #[serde(default = "default_true")]
    sample_amazon_ipset: bool,
    #[serde(default = "default_true")]
    sample_cloudflare_ipset: bool,
    #[serde(default)]
    ab_compare: bool,
}

fn default_true() -> bool {
    true
}

async fn api_lab_ip_pools(State(state): State<AppState>, Json(req): Json<IpPoolsReq>) -> Response {
    {
        let mut job = state.active_job.lock().await;
        if let Some(cur) = *job {
            return json_err(
                StatusCode::CONFLICT,
                format!("Уже выполняется задача ({cur}) — дождитесь завершения или отмените её"),
            );
        }
        *job = Some("lab_ip_pools");
    }

    let token = CancellationToken::new();
    *state.lab_cancel.lock().await = Some(token.clone());

    let res = async {
        let _ = state.tx.send(WsEvent::LabProgress {
            task: "ip_pools".into(),
            step: "Проверка матриц IP-пулов...".into(),
            percent: 25,
        });

        if req.ab_compare {
            let root = state.zapret_root.clone();
            let st = tokio::task::spawn_blocking(move || get_status(&root))
                .await
                .unwrap();
            if st.active_mode == "stopped" {
                return json_err(
                    StatusCode::BAD_REQUEST,
                    "Для A/B сравнения сначала запустите стратегию Zapret (сейчас обход выключен)",
                );
            }
            let strat_name = st.service_strategy.or(st.active_strategy_guess);
            let with_zapret = run_ip_pools_report(
                &state.zapret_root,
                "С Zapret",
                req.custom_targets.clone(),
                req.sample_amazon_ipset,
                req.sample_cloudflare_ipset,
                token.clone(),
            )
            .await;

            if token.is_cancelled() {
                return json_err(StatusCode::BAD_REQUEST, "Тест остановлен пользователем");
            }

            let _ = state.tx.send(WsEvent::LabProgress {
                task: "ip_pools".into(),
                step: "Контрольная проверка IP-пулов без Zapret...".into(),
                percent: 65,
            });

            let root_enter = state.zapret_root.clone();
            let guard = match tokio::task::spawn_blocking(move || {
                TestSessionGuard::enter(&root_enter, false)
            })
            .await
            .unwrap()
            {
                Ok(g) => g,
                Err(e) => return json_err(StatusCode::BAD_REQUEST, e),
            };
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            let without_zapret = run_ip_pools_report(
                &state.zapret_root,
                "Без Zapret",
                req.custom_targets,
                req.sample_amazon_ipset,
                req.sample_cloudflare_ipset,
                token.clone(),
            )
            .await;
            let _ = tokio::task::spawn_blocking(move || guard.restore()).await;

            if token.is_cancelled() {
                return json_err(StatusCode::BAD_REQUEST, "Тест остановлен пользователем");
            }

            Json(AbCompareResult {
                without_zapret,
                with_zapret,
                strategy_name: strat_name,
            })
            .into_response()
        } else {
            let rep = run_ip_pools_report(
                &state.zapret_root,
                "Текущее состояние",
                req.custom_targets,
                req.sample_amazon_ipset,
                req.sample_cloudflare_ipset,
                token.clone(),
            )
            .await;
            if token.is_cancelled() {
                return json_err(StatusCode::BAD_REQUEST, "Тест остановлен пользователем");
            }
            Json(rep).into_response()
        }
    }
    .await;

    *state.lab_cancel.lock().await = None;
    *state.active_job.lock().await = None;
    let _ = state.tx.send(WsEvent::LabProgress {
        task: "ip_pools".into(),
        step: "Готово".into(),
        percent: 100,
    });
    res
}

async fn api_lab_restrictions(State(state): State<AppState>) -> Response {
    {
        let mut job = state.active_job.lock().await;
        if let Some(cur) = *job {
            return json_err(
                StatusCode::CONFLICT,
                format!("Уже выполняется задача ({cur}) — дождитесь завершения или отмените её"),
            );
        }
        *job = Some("lab_restrictions");
    }

    let token = CancellationToken::new();
    *state.lab_cancel.lock().await = Some(token.clone());

    let _ = state.tx.send(WsEvent::LabProgress {
        task: "restrictions".into(),
        step: "Проверка DNS Spoofing, MTU, скорости и портов...".into(),
        percent: 30,
    });
    let rep = run_network_restrictions_report(token.clone()).await;

    *state.lab_cancel.lock().await = None;
    *state.active_job.lock().await = None;
    let _ = state.tx.send(WsEvent::LabProgress {
        task: "restrictions".into(),
        step: "Готово".into(),
        percent: 100,
    });
    if token.is_cancelled() {
        return json_err(StatusCode::BAD_REQUEST, "Тест остановлен пользователем");
    }
    Json(rep).into_response()
}

async fn api_lab_cancel(State(state): State<AppState>) -> Response {
    if let Some(tok) = state.lab_cancel.lock().await.as_ref() {
        tok.cancel();
        return Json(serde_json::json!({ "cancelled": true })).into_response();
    }
    Json(serde_json::json!({ "cancelled": false })).into_response()
}

async fn api_updater_status(State(state): State<AppState>) -> Response {
    let cached = state.update_info.lock().await.clone();
    let info = match cached {
        Some(i) => i,
        None => {
            let root = state.zapret_root.clone();
            tokio::task::spawn_blocking(move || local_only_update_info(&root))
                .await
                .unwrap()
        }
    };
    Json(info).into_response()
}

async fn api_updater_check(State(state): State<AppState>) -> Response {
    let info = check_for_updates(&state.zapret_root).await;
    *state.update_info.lock().await = Some(info.clone());
    if info.update_available {
        let _ = state.tx.send(WsEvent::UpdateAvailable { info: info.clone() });
    }
    Json(info).into_response()
}

async fn api_updater_config(
    State(state): State<AppState>,
    Json(req): Json<ZapretUpdateConfig>,
) -> Response {
    let root = state.zapret_root.clone();
    let req_clone = req.clone();
    let res = tokio::task::spawn_blocking(move || write_update_config(&root, &req_clone))
        .await
        .unwrap();
    match res {
        Ok(cfg) => {
            let mut lock = state.update_info.lock().await;
            let info = if let Some(existing) = lock.as_mut() {
                existing.config = cfg;
                existing.clone()
            } else {
                let root2 = state.zapret_root.clone();
                let fresh = tokio::task::spawn_blocking(move || local_only_update_info(&root2))
                    .await
                    .unwrap();
                *lock = Some(fresh.clone());
                fresh
            };
            Json(info).into_response()
        }
        Err(e) => json_err(StatusCode::BAD_REQUEST, e),
    }
}

async fn api_updater_install(State(state): State<AppState>) -> Response {
    {
        let mut running = state.update_running.lock().await;
        if *running {
            return json_err(StatusCode::CONFLICT, "Обновление уже устанавливается");
        }
        *running = true;
    }

    let state_clone = state.clone();
    tokio::spawn(async move {
        let mut info = state_clone.update_info.lock().await.clone();
        if info.as_ref().and_then(|i| i.download_url.as_ref()).is_none() {
            info = Some(check_for_updates(&state_clone.zapret_root).await);
        }
        if let Some(upd_info) = info {
            match install_update(&state_clone.zapret_root, &upd_info, state_clone.tx.clone()).await
            {
                Ok(new_info) => {
                    *state_clone.update_info.lock().await = Some(new_info);
                }
                Err(e) => {
                    let _ = state_clone.tx.send(WsEvent::UpdateError { message: e });
                }
            }
        } else {
            let _ = state_clone.tx.send(WsEvent::UpdateError {
                message: "Не удалось получить информацию об обновлении".to_string(),
            });
        }
        *state_clone.update_running.lock().await = false;
    });

    Json(serde_json::json!({ "started": true })).into_response()
}
