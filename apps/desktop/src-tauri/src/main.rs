#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai_titlebar;
mod ai_tools;
mod app_catalog;
mod app_commands;
mod app_reload;
mod app_upgrade;
mod browser_download;
mod business_web_dialogs;
mod business_window_lifetime;
mod desktop_app_events;
mod desktop_installation;
mod desktop_menu;
mod desktop_monitor;
mod desktop_partial_startup;
mod desktop_path_io;
mod desktop_shell;
mod desktop_shutdown;
mod desktop_shutdown_native;
mod desktop_webview_profile;
mod engine_downloads;
mod local_data_cleanup;
mod local_directory;
mod native_process;
mod native_stores;
mod platform_update;
mod project_onboarding;
mod project_webview_profile;
mod project_window_cleanup;
mod source_import;
mod ui_locale;
mod window_sizes;
mod workspace_migration_native;

use platform_core::build_profile::PRODUCTION_PROFILE;
use platform_core::{
    ApiError, BootstrapInfo, CreateProjectInput, RuntimeHandle, RuntimePaths, RuntimeService,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use tauri::{webview::NewWindowResponse, Emitter, Manager, Url};
use tauri_plugin_dialog::DialogExt;

#[derive(Clone, Serialize)]
struct ResourceInfo {
    sdk: bool,
    template: bool,
    readme: bool,
    cli: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopInfo {
    #[serde(flatten)]
    runtime: BootstrapInfo,
    version: String,
    resources: ResourceInfo,
    cli_path: Option<String>,
    platform: Value,
}

struct StartupFailure {
    code: &'static str,
    message: String,
    // Runtime startup can succeed before native initialization fails.
    runtime: Option<std::sync::Arc<RuntimeService>>,
    shutdown: std::sync::Arc<desktop_shutdown::DesktopShutdown>,
    exit_ready: std::sync::atomic::AtomicBool,
}

struct AppState {
    info: DesktopInfo,
    handle: RuntimeHandle,
    runtime: std::sync::Arc<RuntimeService>,
    platform_update: std::sync::Arc<platform_update::PlatformUpdate>,
    desktop_shutdown: std::sync::Arc<desktop_shutdown::DesktopShutdown>,
    local_data_cleanup: local_data_cleanup::LocalDataCleanup,
    window_lifetimes: business_window_lifetime::WindowLifetimes,
    engine_downloads: std::sync::Arc<engine_downloads::EngineDownloads>,
    project_windows: std::sync::Arc<tokio::sync::Mutex<()>>,
    documents:
        std::sync::Mutex<std::collections::BTreeMap<String, std::sync::Arc<app_reload::Document>>>,
    reload_documents: std::sync::Mutex<
        std::collections::BTreeMap<String, Option<std::sync::Arc<app_reload::Document>>>,
    >,
    node_monitor: desktop_monitor::OwnedMonitor,
    window_sizes: window_sizes::WindowSizes,
    shutting_down: std::sync::atomic::AtomicBool,
    exit_ready: std::sync::atomic::AtomicBool,
}

fn is_manager_url(url: &Url, development: bool) -> bool {
    desktop_webview_profile::is_manager_url(url, development)
}

fn require_manager(window: &tauri::WebviewWindow) -> Result<(), ApiError> {
    let url = window
        .url()
        .map_err(|_| ApiError::new("MANAGER_ONLY", "无法验证管理窗口身份"))?;
    // Custom commands are checked here in addition to capabilities. No project
    // webview, including one that navigates to a bundled URL, has native access.
    if window.label() != "manager" || !is_manager_url(&url, tauri::is_dev()) {
        return Err(ApiError::new(
            "MANAGER_ONLY",
            "此操作仅允许本机平台管理窗口调用",
        ));
    }
    if let Some(state) = window.app_handle().try_state::<AppState>() {
        state.handle.check_native_ready()?;
    }
    Ok(())
}

#[tauri::command]
fn bootstrap_info(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
) -> Result<DesktopInfo, ApiError> {
    require_manager(&window)?;
    if let Some(failure) = app.try_state::<StartupFailure>() {
        return Err(ApiError::new(failure.code, &failure.message));
    }
    let state = app.state::<AppState>();
    let _io_lease = state.handle.io_lifetime().admit()?;
    let mut info = state.info.clone();
    info.runtime = state.handle.info();
    info.platform = state.handle.platform_info();
    state
        .platform_update
        .decorate_platform_info(&mut info.platform);
    Ok(info)
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum PathChoice {
    Workspace,
    Nodeapp,
    Source,
    Agent,
}

#[tauri::command]
async fn choose_path(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    kind: PathChoice,
) -> Result<Option<String>, ApiError> {
    require_manager(&window)?;
    if matches!(&kind, PathChoice::Agent) {
        source_import::require_selected_directory()?;
    }
    let io_lifetime = app.state::<AppState>().handle.io_lifetime();
    io_lifetime.check_open()?;
    let dialog = app.dialog().file().set_parent(&window);
    let (sender, receiver) = tokio::sync::oneshot::channel();
    match kind {
        PathChoice::Workspace => dialog
            .set_title(ui_locale::text("选择独立、为空的存放位置目录"))
            .pick_folder(move |path| {
                let _ = sender.send(path);
            }),
        PathChoice::Nodeapp => dialog
            .set_title(ui_locale::text("选择本地应用文件夹（空目录或已有应用）"))
            .pick_folder(move |path| {
                let _ = sender.send(path);
            }),
        PathChoice::Source => dialog
            .set_title(ui_locale::text("选择要检查的应用源码文件夹"))
            .pick_folder(move |path| {
                let _ = sender.send(path);
            }),
        PathChoice::Agent => dialog
            .set_title(ui_locale::text("选择一个空文件夹作为 AI 的工作目录"))
            .pick_folder(move |path| {
                let _ = sender.send(path);
            }),
    }
    let selected = receiver
        .await
        .map_err(|_| ApiError::new("DIALOG_FAILED", "路径选择未完成"))?;
    io_lifetime.check_open()?;
    selected
        .map(|path| {
            path.into_path()
                .map(|path| path.to_string_lossy().into_owned())
                .map_err(|error| ApiError::new("DIALOG_FAILED", error.to_string()))
        })
        .transpose()
}

#[tauri::command]
async fn project_list(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            let projects = state.handle.projects().await?;
            Ok(projects)
        })
        .await?
}

#[tauri::command]
async fn storage_info(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.storage_info(&project_id).await
        })
        .await?
}
#[tauri::command]
async fn storage_scan(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.storage_scan(&project_id).await
        })
        .await?
}
#[tauri::command]
async fn storage_files(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
    input: Value,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.storage_files(&project_id, input).await
        })
        .await?
}
#[tauri::command]
async fn storage_cleanup(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
    input: Value,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.storage_cleanup(&project_id, input).await
        })
        .await?
}
#[tauri::command]
async fn workspace_storage(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.workspace_storage().await
        })
        .await?
}
#[tauri::command]
async fn storage_preview(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
    path: String,
    document_epoch: String,
) -> Result<Value, ApiError> {
    use base64::Engine;
    use std::io::Read;
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease.run(async move {
        let state = io_app.state::<AppState>();
    let (file, lease, info) = state
        .handle
        .attachment_read(&project_id, &path, &document_epoch)
        .await?;
    let mime = info["mediaType"].as_str().unwrap_or("").to_owned();
    if ![
        "image/png",
        "image/jpeg",
        "image/gif",
        "image/webp",
        "audio/mpeg",
        "audio/wav",
        "audio/mp4",
        "audio/ogg",
        "audio/webm",
        "video/mp4",
        "video/webm",
    ]
    .contains(&mime.as_str())
    {
        return Err(ApiError::new(
            "PREVIEW_UNSUPPORTED",
            "此格式提供下载，不在管理页执行",
        ));
    }
    if info["size"].as_u64().unwrap_or(u64::MAX) > 16_000_000 {
        return Err(ApiError::new(
            "PREVIEW_TOO_LARGE",
            "预览上限为内部测试参数 16 MB；请下载完整文件",
        ));
    }
    tauri::async_runtime::spawn_blocking(move || {let _lease=lease;let mut bytes=Vec::new();file.take(16_000_001).read_to_end(&mut bytes)?;if bytes.len()>16_000_000{return Err(ApiError::new("PREVIEW_TOO_LARGE","文件在读取期间超出预览上限"));} Ok(serde_json::json!({"dataUrl":format!("data:{mime};base64,{}",base64::engine::general_purpose::STANDARD.encode(&bytes)),"mimeType":mime,"sizeBytes":bytes.len()}))}).await.map_err(|_|ApiError::new("PREVIEW_FAILED","预览读取未完成"))?

    }).await?
}
#[tauri::command]
async fn storage_download(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    project_id: String,
    path: String,
    document_epoch: String,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let name = std::path::Path::new(&path)
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or("attachment")
        .to_owned();
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let (global_lease, project_lease) =
        state.engine_downloads.admit_project_io(&project_id, || {
            let lease = state.handle.io_lifetime().admit()?;
            state
                .handle
                .store()
                .project(&project_id)?
                .validate_epoch(Some(&document_epoch))?;
            Ok(lease)
        })?;
    let key = project_id.clone();
    let deferred = state.engine_downloads.defer_project(
        &key,
        project_lease.hold(global_lease.hold((project_id, path, document_epoch))),
    )?;
    drop(key);
    app.dialog()
        .file()
        .set_parent(&window)
        .set_title(ui_locale::text("保存应用附件"))
        .set_file_name(name)
        .save_file(move |value| {
            let selected = match value {
                Some(value) => deferred.claim().map(|intent| Some((value, intent))),
                None => Ok(None),
            };
            let _ = sender.send(selected);
        });
    let selected = receiver
        .await
        .map_err(|_| ApiError::new("DIALOG_FAILED", "保存选择未完成"))??;
    let Some((destination, intent)) = selected else {
        return Ok(Value::Null);
    };
    let destination = destination
        .into_path()
        .map_err(|e| ApiError::new("INVALID_PATH", e.to_string()))?;
    // Selection is not an I/O lease. Recheck admission only when actual copying
    // can start, then let the owned task outlive a lost native reply.
    let io_lease = state.handle.io_lifetime().admit()?;
    let handle = state.handle.clone();
    io_lease
        .run(async move {
            handle.validate_download_destination(&destination)?;
            let (id, path, epoch) = intent.resource().resource();
            let guard = handle.native_project_io(id, epoch, "native-attachment-copy")?;
            let file = match guard.attachment_file(path) {
                Ok(file) => file,
                Err(error) => {
                    guard.finish()?;
                    return Err(error);
                }
            };
            tauri::async_runtime::spawn_blocking(move || {
                let result = handle.publish_native_file(&guard, file, &destination);
                let completion = guard.finish();
                drop(intent);
                result?;
                completion?;
                Ok(serde_json::json!({"savedPath":destination}))
            })
            .await
            .map_err(|_| ApiError::new("DOWNLOAD_FAILED", "附件保存未完成"))?
        })
        .await?
}
#[tauri::command]
async fn project_reveal(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
    target: String,
) -> Result<(), ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            let location = state.handle.project_location(&project_id, &target).await?;
            desktop_shell::reveal(location, target == "readme")
        })
        .await?
}

#[tauri::command]
async fn project_open_source(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
) -> Result<(), ApiError> {
    require_manager(&window)?;
    let lease = state.handle.io_lifetime().admit()?;
    let handle = state.handle.clone();
    lease
        .run(async move { open_node_url(handle.project_source_page(&project_id).await?) })
        .await?
}

#[tauri::command]
async fn project_create(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    input: CreateProjectInput,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.create_project(input).await
        })
        .await?
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum OpenTarget {
    Desktop,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenProjectResult {
    project_id: String,
    target: OpenTarget,
    reused: bool,
}

fn project_label(id: &str) -> String {
    format!("app-{id}")
}

fn project_title(name: &str) -> String {
    let brand = if PRODUCTION_PROFILE {
        ui_locale::text("熊猫小抽屉")
    } else {
        ui_locale::text("熊猫小抽屉（开发版）")
    };
    format!("{name} · {brand}")
}

#[tauri::command]
async fn web_app_configuration(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let lease = state.handle.io_lifetime().admit()?;
    let handle = state.handle.clone();
    lease
        .run(async move { handle.web_configuration(&project_id).await })
        .await?
}
#[tauri::command]
async fn web_app_configuration_save(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
    input: Value,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let lease = state.handle.io_lifetime().admit()?;
    let handle = state.handle.clone();
    lease
        .run(async move { handle.save_web_configuration(&project_id, input).await })
        .await?
}
#[tauri::command]
async fn web_app_close(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let lease = state.handle.io_lifetime().admit_cleanup()?;
    let handle = state.handle.clone();
    lease
        .run(async move { handle.close_web(&project_id).await })
        .await?
}
#[tauri::command]
async fn web_app_open_help(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
    field_name: String,
) -> Result<(), ApiError> {
    require_manager(&window)?;
    let lease = state.handle.io_lifetime().admit()?;
    let handle = state.handle.clone();
    lease
        .run(async move {
            let detail = handle.web_configuration(&project_id).await?;
            let url = detail["fields"]
                .as_array()
                .and_then(|fields| fields.iter().find(|field| field["name"] == field_name))
                .and_then(|field| field["helpUrl"].as_str())
                .ok_or_else(|| {
                    ApiError::new("HELP_URL_UNAVAILABLE", "这个配置项没有官方说明地址。")
                })?;
            let url = Url::parse(url)
                .map_err(|_| ApiError::new("HELP_URL_UNAVAILABLE", "官方说明地址无效。"))?;
            if !external_link_allowed(&url) {
                return Err(ApiError::new("HELP_URL_UNAVAILABLE", "官方说明地址无效。"));
            }
            open_node_url(url.to_string())
        })
        .await?
}

fn is_project_url(url: &Url, base: &Url) -> bool {
    url.origin() == base.origin()
        && url.scheme() == "http"
        && url.host_str() == Some("127.0.0.1")
        && url.username().is_empty()
        && url.password().is_none()
}

fn external_link_allowed(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.as_str().len() <= 4096
        && host.contains('.')
        && host.parse::<std::net::IpAddr>().is_err()
        && !host.ends_with(".local")
        && !host.ends_with(".localhost")
}
fn request_external_link(app: &tauri::AppHandle, url: Url) {
    if !external_link_allowed(&url) {
        return;
    }
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let io_lifetime = state.handle.io_lifetime();
    if io_lifetime.check_open().is_err() {
        return;
    }
    app.dialog()
        .message(format!(
            "{}\n{}\n\n{}",
            ui_locale::text("将在默认浏览器打开："),
            url.as_str(),
            ui_locale::text("应用窗口仍保留当前内容。")
        ))
        .title(ui_locale::text("打开外部链接"))
        .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCancelCustom(
            ui_locale::text("打开浏览器").into(),
            ui_locale::text("取消").into(),
        ))
        .show(move |approved| {
            if !approved {
                return;
            }
            let Ok(lease) = io_lifetime.admit() else {
                return;
            };
            let work = lease.hold(move || {
                desktop_shell::external_link(&url);
            });
            tauri::async_runtime::spawn_blocking(move || work.run_blocking());
        });
}

async fn open_app_window(
    app: tauri::AppHandle,
    project_id: String,
) -> Result<OpenProjectResult, ApiError> {
    let state = app.state::<AppState>();
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = app.clone();
    let target = OpenTarget::Desktop;
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            // Creation is serialized, so two close clicks cannot create two containers.
            // Reuse only focuses the current document and never exchanges a new ticket.
            window_creation_allowed(&state)?;
            let native_admission = state
                .window_lifetimes
                .admit_project("app", &project_id)
                .map_err(|issue| ApiError::new(issue.code, "应用窗口正在关闭，请稍后重试。"))?;
            let _project_creation = native_admission
                .operation()
                .await
                .map_err(|issue| ApiError::new(issue.code, "应用窗口正在关闭。"))?;
            window_creation_allowed(&state)?;
            if matches!(target, OpenTarget::Desktop) {
                if let Some(existing) = app.get_webview_window(&project_label(&project_id)) {
                    if state
                        .window_lifetimes
                        .receipt(existing.label())
                        .is_some_and(|receipt| receipt.obsolete())
                    {
                        return Err(ApiError::new(
                            "PROJECT_RELOAD_REQUIRED",
                            "存放位置已切换，请先保存窗口中的草稿，再明确重新打开应用。",
                        ));
                    }
                    let label = existing.label().to_owned();
                    let registration = state.project_windows.clone().lock_owned().await;
                    native_ui(&app, move |app, state| {
                        let _registration = registration;
                        if state
                            .window_lifetimes
                            .receipt(&label)
                            .is_none_or(|receipt| receipt.obsolete())
                        {
                            return Err(ApiError::new(
                                "PROJECT_RELOAD_REQUIRED",
                                "窗口身份已变化，请先保存草稿再重新打开。",
                            ));
                        }
                        native_admission
                            .check()
                            .map_err(|issue| ApiError::new(issue.code, "应用窗口正在关闭。"))?;
                        app.get_webview_window(&label)
                            .ok_or_else(|| ApiError::new("WINDOW_OPEN_FAILED", "应用窗口已关闭"))?
                            .show()
                            .and_then(|_| existing.unminimize())
                            .and_then(|_| existing.set_focus())
                            .map_err(|_| ApiError::new("WINDOW_OPEN_FAILED", "无法显示应用窗口"))
                    })
                    .await?;
                    return Ok(OpenProjectResult {
                        project_id,
                        target,
                        reused: true,
                    });
                }
            }

            let maintenance = state.handle.maintenance_status(&project_id).await?;
            if maintenance["recoveryRequired"] == true {
                return Err(ApiError::new(
                    "RECOVERY_REQUIRED",
                    "此应用有待处理的恢复操作，请先查看备份与维护。",
                ));
            }
            if maintenance["mode"] == "maintenance" {
                return Err(ApiError::new(
                    "PROJECT_MAINTENANCE",
                    "应用仍处于维护。完成检查并显式结束维护后，再重新加载应用。",
                ));
            }
            let project = state.handle.store().info(&project_id).await?;
            if project.state != "ready" {
                return Err(ApiError::new(
                    if project.state == "needsConfiguration" {
                        "WEB_CONFIGURATION_REQUIRED"
                    } else {
                        "PROJECT_NOT_READY"
                    },
                    match project.state.as_str() {
                        "needsBuild" => "请先构建应用后再打开。",
                        "entryMissing" => "网页入口缺失，请让 AI 补齐后打开。",
                        "needsConfiguration" => "请先完成应用的必要配置。",
                        "missing" => "应用文件缺失，请查看应用详情。",
                        _ => "此应用暂时无法打开，请查看应用详情。",
                    },
                ));
            }
            let (launch, open_lease) = state.handle.launch_window(&project_id).await?;
            let resolved = state.handle.store().project(&project_id)?;
            resolved.validate_epoch(None)?;
            // Startup failure may itself need the write gate to close SQLite.
            // The runtime lease protects this generation until native binding.
            let project_read = resolved.operation_gate.clone().read_owned().await;
            resolved.validate_epoch(Some(&launch.document_epoch))?;
            let base = Url::parse(&launch.url)
                .map_err(|_| ApiError::new("INVALID_RUNTIME_URL", "本地服务地址无效"))?;
            let launch_url = Url::parse(&launch.launch_url)
                .map_err(|_| ApiError::new("INVALID_LAUNCH_URL", "应用入口地址无效"))?;
            if !is_project_url(&launch_url, &base) || launch_url.path() != "/_platform/bootstrap" {
                return Err(ApiError::new(
                    "INVALID_LAUNCH_URL",
                    "应用入口不属于当前本地服务",
                ));
            }

            window_creation_allowed(&state)?;
            match target {
                OpenTarget::Desktop => {
                    let window_config = project
                        .manifest
                        .as_ref()
                        .and_then(|manifest| manifest.window)
                        .unwrap_or_default();
                    let id = project_id.clone();
                    let title_names = app_reload::title_names(&resolved.manifest);
                    let epoch = launch.document_epoch;
                    let registration = state.project_windows.clone().lock_owned().await;
                    native_ui(&app, move |app, state| {
                        let _registration = registration;
                        let _read = project_read;
                        resolved.validate_epoch(Some(&epoch))?;
                        native_admission
                            .check()
                            .map_err(|issue| ApiError::new(issue.code, "应用窗口正在关闭。"))?;
                        build_project_window(
                            app,
                            state,
                            ProjectWindowInput {
                                project_id: id,
                                title_names,
                                launch_url,
                                window_config,
                                document_epoch: epoch,
                                native_admission,
                                open_lease,
                            },
                        )
                    })
                    .await?;
                }
            }
            Ok(OpenProjectResult {
                project_id,
                target,
                reused: false,
            })
        })
        .await?
}

fn window_creation_allowed(state: &AppState) -> Result<(), ApiError> {
    state.handle.check_native_ready()?;
    if state
        .shutting_down
        .load(std::sync::atomic::Ordering::Acquire)
    {
        return Err(ApiError::new(
            "DESKTOP_STOPPING",
            "平台正在退出，暂时不能打开新窗口",
        ));
    }
    state.handle.io_lifetime().check_open()
}
async fn native_ui<T: Send + 'static>(
    app: &tauri::AppHandle,
    work: impl FnOnce(&tauri::AppHandle, &AppState) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    let (send, receive) = tokio::sync::oneshot::channel();
    let owner = app.clone();
    app.run_on_main_thread(move || {
        let state = owner.state::<AppState>();
        let result = window_creation_allowed(&state).and_then(|()| work(&owner, &state));
        let _ = send.send(result);
    })
    .map_err(|_| {
        ApiError::new(
            "WINDOW_UI_DISPATCH_FAILED",
            "窗口操作尚未完成，已保留原状态",
        )
    })?;
    receive
        .await
        .map_err(|_| ApiError::new("WINDOW_UI_REPLY_LOST", "未收到窗口操作回执，已保留原状态"))?
}
fn observe_project_window(
    app: &tauri::AppHandle,
    window: &tauri::WebviewWindow,
    id: String,
    receipt: std::sync::Arc<business_window_lifetime::Receipt>,
    admission: business_window_lifetime::ProjectAdmission,
) {
    let app = app.clone();
    window.on_window_event(move |event| match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            // Ordinary close cannot destroy WebKit before its real download
            // Finished callbacks. Global shutdown uses trusted destroy instead.
            api.prevent_close();
            if let Some(document) = app
                .state::<AppState>()
                .documents
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get(&id)
            {
                document
                    .close_requested
                    .store(true, std::sync::atomic::Ordering::Release);
            }
            project_window_cleanup::request_web_close(
                &app,
                &id,
                receipt.clone(),
                admission.clone(),
            );
        }
        tauri::WindowEvent::Destroyed => {
            let state = app.state::<AppState>();
            state
                .documents
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&id);
            state.window_lifetimes.destroyed(&receipt, || {
                if !state
                    .shutting_down
                    .load(std::sync::atomic::Ordering::Acquire)
                {
                    if let Ok(_lease) = state.handle.io_lifetime().admit_cleanup() {
                        state.window_sizes.flush();
                    }
                }
                state.window_sizes.untrack(&receipt.label);
            });
            project_webview_profile::window_destroyed(&app, &receipt.label, receipt.generation);
        }
        _ => {}
    });
}
struct ProjectWindowInput {
    project_id: String,
    title_names: [String; 2],
    launch_url: Url,
    window_config: platform_core::app_windows::AppWindowConfig,
    document_epoch: String,
    native_admission: business_window_lifetime::ProjectAdmission,
    open_lease: Option<platform_core::WebWindowLease>,
}
fn build_project_window(
    app: &tauri::AppHandle,
    state: &AppState,
    input: ProjectWindowInput,
) -> Result<(), ApiError> {
    let ProjectWindowInput {
        project_id,
        title_names,
        launch_url,
        window_config,
        document_epoch,
        native_admission,
        open_lease,
    } = input;
    let allowed_origin = launch_url.clone();
    let permission_origin = launch_url.clone();
    let permission_handle = state.handle.clone();
    let permission_id = project_id.clone();
    // Pointer lock is a browser interaction, independent of media device grants.
    let lock_handle = state.handle.clone();
    let lock_id = project_id.clone();
    let lock_origin = launch_url.clone();
    let navigation_app = app.clone();
    let new_window_app = app.clone();
    let window_identity = platform_core::app_windows::WindowIdentity::project(
        &state.handle.info().workspace_root,
        &project_id,
    );
    let size = state
        .window_sizes
        .initial(app, &window_identity, window_config);
    let store_identifier = state.handle.webview_stores().record(
        platform_core::project_cleanup::ProjectKind::App,
        &project_id,
    )?;
    let profile = project_webview_profile::Profile::prepare(
        app,
        &state.handle.webview_stores(),
        platform_core::project_cleanup::ProjectKind::App,
        &project_id,
        &project_label(&project_id),
        store_identifier,
    )?;
    let receipt = state
        .window_lifetimes
        .reserve_project(&project_label(&project_id), &native_admission)
        .map_err(|_| ApiError::new("WINDOW_GENERATION_STILL_OWNED", "上次应用窗口尚未确认关闭"))?;
    profile.reserve(app, receipt.generation).inspect_err(|_| {
        receipt.failed();
    })?;
    let document = app_reload::Document::new(open_lease, title_names);
    let name = document.localized_name();
    profile.hold_resource(&receipt, document.clone())?;
    document.bind_download(browser_download::handler(
        app.clone(),
        state.handle.clone(),
        project_id.clone(),
        document_epoch,
        launch_url.clone(),
        state.engine_downloads.clone(),
    ));
    let download_document = document.clone();
    let load_document = document.clone();
    let navigation_profile = profile.clone();
    let project_window = profile
        .configure(tauri::WebviewWindowBuilder::new(
            app,
            project_label(&project_id),
            profile.initial_url(launch_url.clone()),
        ))
        .title(project_title(&name))
        .inner_size(size.width, size.height)
        .min_inner_size(
            platform_core::app_windows::MIN_WIDTH,
            platform_core::app_windows::MIN_HEIGHT,
        )
        .on_navigation(move |url| {
            navigation_profile.navigation(|| {
                let local = url.as_str() == "about:blank" || is_project_url(url, &allowed_origin);
                if !local {
                    request_external_link(&navigation_app, url.clone());
                }
                local
            })
        })
        .on_download(move |view, event| download_document.download(view, event))
        .on_page_load(move |_, payload| load_document.page_loaded(payload))
        .disable_drag_drop_handler()
        .on_permission_request(move |webview, kind| {
            use tauri::webview::{PermissionKind, PermissionResponse};
            let Some(device) = (match kind {
                PermissionKind::Camera => Some("camera"),
                PermissionKind::Microphone => Some("microphone"),
                _ => None,
            }) else {
                return PermissionResponse::Deny;
            };
            let Ok(_io_lease) = permission_handle.io_lifetime().admit() else {
                return PermissionResponse::Deny;
            };
            let allowed = webview
                .url()
                .ok()
                .is_some_and(|url| is_project_url(&url, &permission_origin))
                && permission_handle.device_permission_declared(&permission_id, device);
            if allowed {
                PermissionResponse::Default
            } else {
                PermissionResponse::Deny
            }
        })
        // Project windows have browser APIs, never native management access.
        .on_new_window(move |url, _| {
            request_external_link(&new_window_app, url);
            NewWindowResponse::Deny
        })
        .build()
        .map_err(|_| {
            receipt.failed();
            profile.creation_failed();
            ApiError::new("WINDOW_OPEN_FAILED", "无法创建应用窗口，关闭状态须保留核对")
        })?;
    state
        .documents
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(project_id.clone(), document);
    state
        .window_sizes
        .track(&project_window, window_identity, window_config);
    ai_titlebar::install(
        &project_window,
        ai_titlebar::HandoffRequest {
            project_id: Some(project_id.clone()),
            app_id: None,
            app_name: name.clone(),
            window_generation: receipt.generation,
        },
    );
    let activation_admission = native_admission.clone();
    observe_project_window(
        app,
        &project_window,
        project_id,
        receipt.clone(),
        native_admission,
    );
    if let Err(issue) = profile.bind_window(&project_window, move |url| {
        let Ok(_io_lease) = lock_handle.io_lifetime().admit() else {
            return false;
        };
        is_project_url(url, &lock_origin) && lock_handle.web_is_running(&lock_id)
    }) {
        profile.abort_start(app, &project_window, receipt.generation);
        return Err(issue);
    }
    if let Err(issue) = profile.activate(&project_window, launch_url, || {
        window_creation_allowed(state)?;
        activation_admission
            .check()
            .map_err(|issue| ApiError::new(issue.code, "应用窗口接纳已经结束，应用页面尚未加载"))
    }) {
        profile.abort_start(app, &project_window, receipt.generation);
        return Err(issue);
    }
    Ok(())
}

#[tauri::command]
async fn project_build(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
    input: Option<Value>,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state
                .handle
                .build_project_with_input(
                    &project_id,
                    input.unwrap_or_else(|| serde_json::json!({})),
                )
                .await
        })
        .await?
}

#[tauri::command]
async fn maintenance_status(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.maintenance_status(&project_id).await
        })
        .await?
}

#[tauri::command]
async fn project_delete_preview(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit_cleanup()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            io_app
                .state::<AppState>()
                .handle
                .project_delete_preview(&project_id)
                .await
        })
        .await?
}

#[tauri::command]
async fn project_delete(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
    input: Value,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.project_delete(&project_id, input).await
        })
        .await?
}

#[tauri::command]
async fn workspace_migrate(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    input: Value,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.workspace_migrate(input).await
        })
        .await?
}

#[tauri::command]
async fn workspace_migration_cleanup(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    migration_id: String,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            io_app
                .state::<AppState>()
                .handle
                .workspace_migration_cleanup(migration_id)
                .await
        })
        .await?
}

fn open_node_url(url: String) -> Result<(), ApiError> {
    desktop_shell::node_help(url)
}
#[tauri::command]
async fn workspace_info(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.workspace_info().await
        })
        .await?
}

#[tauri::command]
async fn task_get(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    task_id: String,
    project_id: Option<String>,
    task_type: Option<String>,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit_cleanup()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            match (project_id.as_deref(), task_type.as_deref()) {
                (Some(project_id), Some(task_type)) => {
                    state
                        .handle
                        .task_for_project(&task_id, project_id, task_type)
                        .await
                }
                (None, None) => state.handle.task(&task_id).await,
                _ => Err(ApiError::new(
                    "INVALID_INPUT",
                    "任务查询的应用身份和类型必须同时提供。",
                )),
            }
        })
        .await?
}

#[tauri::command]
async fn environment_doctor(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.environment().await
        })
        .await?
}

#[tauri::command]
async fn environment_node_set(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    node_path: Option<String>,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.set_node_path(node_path).await
        })
        .await?
}

#[tauri::command]
async fn environment_git_doctor(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.git_environment().await
        })
        .await?
}

#[tauri::command]
async fn environment_git_set(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    git_path: Value,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            let path = match git_path {
                Value::Null => None,
                Value::String(path) => Some(path),
                _ => {
                    return Err(ApiError::new(
                        "INVALID_GIT_PATH",
                        "gitPath must be an absolute path string or null",
                    ))
                }
            };
            state.handle.set_git_path(path).await
        })
        .await?
}

#[tauri::command]
async fn environment_git_remote_check(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    input: platform_core::git_remote::GitRemoteCheckInput,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.check_git_remote(input).await
        })
        .await?
}

#[tauri::command]
async fn environment_git_source_inspect(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    input: platform_core::git_remote::GitSourceInspectInput,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            state.handle.inspect_git_source(input).await
        })
        .await?
}

#[tauri::command]
async fn project_handoff(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    project_id: String,
    purpose: Option<String>,
) -> Result<Value, ApiError> {
    require_manager(&window)?;
    let io_lease = state.handle.io_lifetime().admit()?;
    let io_app = window.app_handle().clone();
    io_lease
        .run(async move {
            let state = io_app.state::<AppState>();
            if purpose.as_deref() == Some("create") {
                state.handle.create_handoff(&project_id).await
            } else {
                state.handle.handoff(&project_id).await
            }
        })
        .await?
}

struct InstalledResources {
    info: ResourceInfo,
    cli_path: Option<String>,
    root: PathBuf,
    cli_executable: PathBuf,
}

fn resource_info(app: &tauri::App) -> Result<InstalledResources, Box<dyn std::error::Error>> {
    desktop_installation::resource_info(app)
}

fn show_manager(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("manager") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Translate platform titles and optional author-provided display names without
/// touching application documents, SDK context or running processes.
fn refresh_native_language(app: &tauri::AppHandle) -> tauri::Result<()> {
    desktop_menu::install_application_menu(app)?;
    desktop_menu::refresh_tray(app)?;
    for (label, window) in app.webview_windows() {
        if label == "manager" {
            window.set_title(ui_locale::application_title())?;
            continue;
        }
        ai_titlebar::refresh_language(&window);
        let title = window.title()?;
        let name = if PRODUCTION_PROFILE {
            title
                .strip_suffix(" · 熊猫小抽屉")
                .or_else(|| title.strip_suffix(" · Panda Drawer"))
        } else {
            title
                .strip_suffix(" · 熊猫小抽屉（开发版）")
                .or_else(|| title.strip_suffix(" · Panda Drawer · Development"))
        };
        if let Some(name) = name {
            let localized = label
                .strip_prefix("app-")
                .and_then(|id| app_reload::localized_name(app, id));
            window.set_title(&project_title(localized.as_deref().unwrap_or(name)))?;
        } else if title == "应用 · 正在关闭" || title == "App · Closing" {
            window.set_title(ui_locale::text("应用 · 正在关闭"))?;
        } else if title == "应用 · 正在重启" || title == "App · Restarting" {
            window.set_title(ui_locale::text("应用 · 正在重启"))?;
        }
    }
    Ok(())
}

fn request_safe_shutdown(app: &tauri::AppHandle) {
    desktop_shutdown_native::request(app);
}

fn install_project_cleanup_hook(app: &tauri::AppHandle) {
    let owner = app.clone();
    app.state::<AppState>()
        .handle
        .set_project_cleanup_hook(std::sync::Arc::new(move |stage, notice| {
            let app = owner.clone();
            Box::pin(async move {
                let state = app.try_state::<AppState>().ok_or_else(|| {
                    ApiError::new(
                        "PROJECT_CLEANUP_NOT_READY",
                        "应用清理尚未就绪，请稍后重试。",
                    )
                })?;
                match stage {
                    platform_core::project_cleanup::NativeCleanupStage::Prepare => {
                        state
                            .window_sizes
                            .forget_project(notice.kind.as_str(), &notice.id);
                        project_window_cleanup::prepare(&app, &notice).await
                    }
                    platform_core::project_cleanup::NativeCleanupStage::Purge => {
                        project_window_cleanup::purge(&app, &notice).await?;
                        let ledger = state.handle.webview_stores();
                        if ledger.contains(notice.kind, &notice.id)? {
                            native_stores::purge_project(&app, &ledger, notice.kind, &notice.id)
                                .await?;
                        }
                        Ok(())
                    }
                    platform_core::project_cleanup::NativeCleanupStage::Committed => {
                        project_window_cleanup::committed(&app, &notice).await?;
                        let mut payload = serde_json::to_value(notice).map_err(|error| {
                            ApiError::new("PROJECT_CLEANUP_NOTIFICATION_FAILED", error.to_string())
                        })?;
                        payload["instanceId"] = serde_json::json!(state.handle.info().instance_id);
                        app.emit_to("manager", "panda-project-deleted", payload)
                            .map_err(|error| {
                                ApiError::new(
                                    "PROJECT_CLEANUP_NOTIFICATION_FAILED",
                                    error.to_string(),
                                )
                            })
                    }
                }
            })
        }));
}

fn build_manager_window(app: &tauri::AppHandle) -> Result<(), ApiError> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "manager")
        .ok_or_else(|| ApiError::new("MANAGER_WINDOW_CONFIG_MISSING", "管理窗口配置缺失。"))?;
    let builder = desktop_webview_profile::manager_from_config(app, config)?;
    let builder = desktop_webview_profile::manager_builder(app, builder)?
        .title(if platform_core::build_profile::LOCAL_UPDATE_TEST_PROFILE {
            platform_core::build_profile::DISPLAY_NAME
        } else {
            ui_locale::application_title()
        })
        .on_navigation(|url| is_manager_url(url, tauri::is_dev()))
        .on_download(|_, _| false)
        .on_new_window(|_, _| NewWindowResponse::Deny);
    desktop_webview_profile::build_manager(app, builder)
}
async fn initialize_native_storage(app: tauri::AppHandle) {
    let handle = app.state::<AppState>().handle.clone();
    let Ok(lease) = handle.io_lifetime().admit_cleanup() else {
        return;
    };
    let _ = lease
        .run(async move {
            // Setup has returned to the native event loop. WK callbacks must never
            // be awaited by setup's main-thread block_on.
            let result = desktop_webview_profile::initialize_storage(&app).await;
            let ready = result.is_ok();
            desktop_webview_profile::finish_startup(app.clone(), result).await;
            if ready {
                let update = app.state::<AppState>().platform_update.clone();
                update.startup_completed(&app);
                update.start(app);
            }
        })
        .await;
}

fn main() {
    #[cfg(any(target_os = "macos", windows))]
    platform_update::native::dispatch_helper();
    #[cfg(all(windows, feature = "production-profile"))]
    let production_cli_guard = match desktop_installation::verify_production_cli() {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    // Reject before Tauri plugins, setup and WebView creation. In particular,
    // do not turn an unopened Windows stage into a workspace-repair prompt.
    if let Err(error) = platform_core::platform_support::require_runtime() {
        eprintln!("{error}");
        std::process::exit(1);
    }
    #[cfg(any(target_os = "macos", windows))]
    let startup_update_lock = match platform_update::native::lock_before_startup() {
        Ok(lock) => lock,
        Err(error) => {
            eprintln!("Platform startup deferred; wait for any installation to finish and reopen the installed application: {error}");
            std::process::exit(75);
        }
    };
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_manager(app)
        }))
        .invoke_handler(tauri::generate_handler![
            local_data_cleanup::local_data_cleanup_preview,
            local_data_cleanup::local_data_cleanup_start,
            local_data_cleanup::local_data_cleanup_status,
            local_data_cleanup::local_data_cleanup_quit,
            platform_update::platform_update_state,
            platform_update::platform_update_check,
            platform_update::platform_update_download,
            platform_update::platform_update_set_route,
            platform_update::platform_update_skip,
            platform_update::platform_update_install_plan,
            platform_update::platform_update_install,
            bootstrap_info,
            app_commands::app_list, app_commands::app_create,
            app_commands::app_open, app_commands::app_reload,
            app_commands::app_configuration, app_commands::app_configuration_save,
            app_commands::app_close, app_commands::app_open_help,
            app_commands::app_build, app_commands::app_handoff,
            app_commands::app_delete_preview, app_commands::app_delete,
            app_commands::app_logs, app_commands::app_reserve,
            app_commands::app_directory_inspect, app_commands::app_directory_register,
            app_commands::app_directory_initialize_and_register,
            app_commands::management_request_resolve,
            ai_tools::ai_directory_handoff,
            ui_locale::get_ui_locale,
            ui_locale::set_ui_locale,
            ai_tools::detect_ai_tools,
            ai_tools::open_ai_handoff,
            ai_tools::ai_handoff_show_manager,
            ai_titlebar::set_ai_titlebar_tool,
            app_catalog::app_catalog,

            project_onboarding::source_review_context,
            source_import::source_import_location,source_import::source_import_recover,source_import::source_import_directory_inspect,source_import::source_import_confirm_placement,
            source_import::node_git_import_start,source_import::node_git_import_status,source_import::node_git_import_confirm_build,source_import::node_git_import_cancel,source_import::node_git_import_retry_cleanup,
            local_directory::open_project_folder,
            choose_path,
            project_delete,
            project_delete_preview,
            workspace_info,
            workspace_migrate,
            workspace_migration_cleanup,
            project_list,
            project_create,
            project_reveal,
            project_open_source,
            storage_info,storage_scan,storage_files,storage_cleanup,storage_preview,storage_download,workspace_storage,
            web_app_configuration,web_app_configuration_save,web_app_close,web_app_open_help,
            project_build,
            maintenance_status,
            task_get,
            environment_doctor,
            environment_node_set,
            environment_git_doctor,
            environment_git_set,
            environment_git_remote_check,
            environment_git_source_inspect,
            project_handoff,
        ])
        .on_menu_event(desktop_menu::handle_event)
        .setup(move |app| {
            platform_core::build_profile::validate_desktop_identity(
                &app.config().identifier,
                &app.package_info().version.to_string(),
            )?;
            #[cfg(all(windows, feature = "production-profile"))]
            {
                // Keep the object checked before startup discovery locked until
                // this process exits, including while an updater is waiting.
                app.manage(production_cli_guard);
            }
            platform_core::platform_support::require_runtime()?;
            ui_locale::initialize(app.handle());
            if !desktop_webview_profile::runtime_available(app.handle()) {
                return Ok(());
            }
            let mut started_runtime = None;
            let startup = (|| -> Result<AppState, Box<dyn std::error::Error>> {
                let paths = RuntimePaths::initialize()?;
                app_upgrade::check(&paths)?;
            let platform_update = platform_update::PlatformUpdate::new(
                paths.data_root(),
                #[cfg(any(target_os = "macos", windows))]
                startup_update_lock,
            )?;
            let lock = paths.acquire_lock()?;
            desktop_webview_profile::initialize(app.handle(), paths.data_root())?;
            let InstalledResources {
                info: resources,
                cli_path,
                root: resource_root,
                cli_executable,
            } = resource_info(app)?;
            let runtime = tauri::async_runtime::block_on(RuntimeService::start_desktop_with_resources(
                paths,
                lock,
                resource_root,
                cli_executable,
            ))?;
            let runtime = std::sync::Arc::new(runtime);
            let window_sizes = window_sizes::WindowSizes::new(runtime.handle().window_size_store());
            started_runtime = Some(runtime.clone());
            let node_monitor = desktop_monitor::OwnedMonitor::start(
                tauri::async_runtime::handle().inner().clone(), move |mut stop| async move {
                    while desktop_monitor::next_tick(&mut stop, std::time::Duration::from_secs(3)).await {}
                });
            // App pages may ask to hand a short text to the user's AI tool. The
            // manager decides how to open it; requests from a stopped host are dropped.
            // Only systems whose manager handles the request subscribe: without a
            // subscriber the service neither declares ai.open nor reports success.
            #[cfg(any(target_os = "macos", windows))]
            let mut ai_open_requests = runtime.handle().subscribe_ai_open_requests();
            #[cfg(any(target_os = "macos", windows))]
            let ai_open_app = app.handle().clone();
            #[cfg(any(target_os = "macos", windows))]
            tauri::async_runtime::spawn(async move {
                loop {
                    match ai_open_requests.recv().await {
                        Ok(request) => {
                            let _ = ai_open_app.emit_to("manager", "ai-handoff-request", &request);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });
            let runtime_info = runtime.handle().info();
            let mut platform = runtime.handle().platform_info();
            platform_update.decorate_platform_info(&mut platform);
            let info = DesktopInfo {
                runtime: runtime_info,
                version: app.package_info().version.to_string(),
                resources,
                cli_path,
                platform,
            };
            eprintln!("M5 development runtime ready: {}", info.runtime.base_url);
            Ok(AppState {
                info,
                handle: runtime.handle(),
                runtime,
                platform_update,
                desktop_shutdown: std::sync::Arc::new(desktop_shutdown::DesktopShutdown::default()),
                local_data_cleanup: local_data_cleanup::LocalDataCleanup::default(),
                window_lifetimes: business_window_lifetime::WindowLifetimes::default(),
                engine_downloads: std::sync::Arc::new(engine_downloads::EngineDownloads::default()),
                project_windows: std::sync::Arc::new(tokio::sync::Mutex::new(())),
                documents: std::sync::Mutex::new(std::collections::BTreeMap::new()),
                node_monitor,
                reload_documents: std::sync::Mutex::new(std::collections::BTreeMap::new()),
                window_sizes,
                shutting_down: std::sync::atomic::AtomicBool::new(false),
                exit_ready: std::sync::atomic::AtomicBool::new(false),
            })
            })();
            match startup {
                Ok(state) => {
                    app.manage(state);
                    install_project_cleanup_hook(app.handle());
                    app_reload::install(app.handle());
                    workspace_migration_native::install(app.handle());
                    tauri::async_runtime::spawn(initialize_native_storage(app.handle().clone()));
                }
                Err(error) => {
                    let old_data = error.downcast_ref::<ApiError>()
                        .is_some_and(|error| error.code == "OLD_APP_DATA_FOUND");
                    let code = if old_data { "OLD_APP_DATA_FOUND" } else { "WORKSPACE_START_FAILED" };
                    let message = if old_data {
                        ui_locale::text("发现旧数据，请先用旧版清理本机数据").to_owned()
                    } else {
                        let recovery = if PRODUCTION_PROFILE {
                            ui_locale::text("请连接目标磁盘或修复上述路径，再退出并重新打开熊猫小抽屉。为保护现有数据，平台没有创建空存放位置，也没有切回旧目录。")
                        } else {
                            ui_locale::text("请连接目标磁盘或修复上述路径，再退出并重新启动开发版。为保护现有数据，平台没有创建空存放位置，也没有切回旧目录。")
                        };
                        format!("{}{error:#}\n\n{recovery}", ui_locale::text("存放位置无法启动："))
                    };
                    eprintln!("{message}");
                    app.manage(StartupFailure {
                        code,
                        message,
                        runtime: started_runtime,
                        shutdown: std::sync::Arc::new(desktop_shutdown::DesktopShutdown::default()),
                        exit_ready: std::sync::atomic::AtomicBool::new(false),
                    });
                    desktop_webview_profile::build_failure_manager(app.handle())?;
                }
            }
            if let Some(failure) = app.try_state::<StartupFailure>() {
                let title = if failure.code == "OLD_APP_DATA_FOUND" { "熊猫小抽屉" } else { "熊猫小抽屉 · 存放位置无法启动" };
                app.dialog().message(&failure.message).title(ui_locale::text(title)).kind(tauri_plugin_dialog::MessageDialogKind::Error).buttons(tauri_plugin_dialog::MessageDialogButtons::OkCustom(ui_locale::text("确定").into())).show(|_| {});
            }
            desktop_menu::install_application_menu(app.handle())?;
            desktop_menu::install_tray(app.handle())?;
            Ok(())
        })
        .on_window_event(desktop_app_events::window_event)
        .build(tauri::generate_context!())
        .expect("Unable to start isolated M5 desktop application");

    app.run(desktop_app_events::run_event);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_window_titles_follow_the_compiled_profile() {
        let (manager, brand) = if PRODUCTION_PROFILE {
            ("熊猫小抽屉", "熊猫小抽屉")
        } else {
            ("熊猫小抽屉 · 开发版", "熊猫小抽屉（开发版）")
        };
        assert_eq!(ui_locale::application_title(), ui_locale::text(manager));
        assert_eq!(
            project_title("Radio Bob"),
            format!("Radio Bob · {}", ui_locale::text(brand))
        );
    }

    #[test]
    #[cfg(not(windows))]
    fn manager_urls_never_include_project_runtime() {
        assert!(is_manager_url(
            &Url::parse("tauri://localhost/index.html").unwrap(),
            false
        ));
        assert!(is_manager_url(
            &Url::parse("http://127.0.0.1:1420/").unwrap(),
            true
        ));
        for value in [
            "http://127.0.0.1:49152/",
            "http://localhost:1420/",
            "http://127.0.0.1.evil.test:1420/",
            "https://example.com/",
            "tauri://other/index.html",
            "tauri://user@localhost/index.html",
        ] {
            assert!(
                !is_manager_url(&Url::parse(value).unwrap(), true),
                "{value}"
            );
        }
        assert!(!is_manager_url(
            &Url::parse("http://127.0.0.1:1420/").unwrap(),
            false
        ));
    }

    #[test]
    fn project_navigation_stays_within_its_fixed_origin() {
        let base = Url::parse("http://127.0.0.1:49152").unwrap();
        for value in [
            "http://127.0.0.1:49152/_platform/bootstrap?token=test",
            "http://127.0.0.1:49152/",
            "http://127.0.0.1:49152/page?view=history#item",
        ] {
            assert!(
                is_project_url(&Url::parse(value).unwrap(), &base),
                "{value}"
            );
        }
        for value in [
            "http://127.0.0.1:49153/",
            "http://localhost:49152/",
            "http://user:password@127.0.0.1:49152/",
            "https://example.com/",
            "tauri://localhost/",
            "file:///etc/passwd",
            "javascript:alert(1)",
        ] {
            assert!(
                !is_project_url(&Url::parse(value).unwrap(), &base),
                "{value}"
            );
        }
    }
}
