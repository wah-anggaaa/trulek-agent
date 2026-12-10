use crate::{
    chat::{
        native_credentials::{
            desktop_policy, management_secret, DesktopCredentialStore, ManagementPolicy,
        },
        provider::{CustomInput, ProviderConfig, ProviderPreset},
        runner::{
            service::{Coordinator, LiveTextTransport, Poll, Status},
            TurnTicket,
        },
        workspace_tool::{prepare_reviewed_prompt, ReviewedProjectFile},
        AccessMode, Session, Turn,
    },
    error::{AppError, Result},
    storage::{Project, Snapshot, Storage},
    workspace::{Entry, TextFile, Workspace},
};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tauri::Manager;

struct Service {
    storage: Storage,
    roots: HashMap<String, Workspace>,
}
type NativeChat = Coordinator<DesktopCredentialStore, LiveTextTransport>;
struct AppState {
    service: Mutex<Option<Service>>,
    chat: Option<Arc<NativeChat>>,
    initial_error: Option<&'static str>,
    picking: AtomicBool,
    previewing: AtomicBool,
    terminals: Mutex<crate::terminal::Terminals>,
}
struct PickerGuard<'a>(&'a AtomicBool);
impl Drop for PickerGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

async fn task<T, F>(app: tauri::AppHandle, f: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce(&mut Service) -> Result<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut service = state.service.lock().map_err(|_| AppError::new("busy"))?;
        let service = service
            .as_mut()
            .ok_or_else(|| AppError::new(state.initial_error.unwrap_or("storage")))?;
        f(service)
    })
    .await
    .map_err(|_| AppError::new("io"))?
}
fn activate(service: &mut Service, path: &Path) -> Result<Project> {
    let canonical = path.canonicalize()?;
    let root = Workspace::open(&canonical)?;
    // Fail before changing persistent/active state if the directory cannot be listed.
    root.list("")?;
    let path = canonical
        .to_str()
        .ok_or_else(|| AppError::new("unsupported_name"))?;
    let name = canonical
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path);
    let project = service.storage.remember(name, path)?;
    service.roots.clear();
    service.roots.insert(project.id.clone(), root);
    Ok(project)
}
#[tauri::command]
async fn snapshot(app: tauri::AppHandle) -> Result<Snapshot> {
    task(app, |s| s.storage.snapshot()).await
}
#[tauri::command]
async fn terminal_start(
    app: tauri::AppHandle,
    project_id: String,
    selection: Option<crate::shell::ShellSelection>,
    cols: u16,
    rows: u16,
    confirmed: bool,
) -> Result<crate::terminal::TerminalInfo> {
    if !confirmed {
        return Err(AppError::new("permission_denied"));
    }
    let handle = app.clone();
    task(app, move |s| {
        if !s.roots.contains_key(&project_id) {
            return Err(AppError::new("outside_workspace"));
        }
        let project = s.storage.project(&project_id)?;
        let state = handle.state::<AppState>();
        let result = state
            .terminals
            .lock()
            .map_err(|_| AppError::new("busy"))?
            .start(
                &s.storage,
                &project_id,
                Path::new(&project.path),
                selection,
                cols,
                rows,
            );
        result
    })
    .await
}
async fn terminal_task<T: Send + 'static>(
    app: tauri::AppHandle,
    f: impl FnOnce(&mut crate::terminal::Terminals) -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut terminals = state.terminals.lock().map_err(|_| AppError::new("busy"))?;
        f(&mut terminals)
    })
    .await
    .map_err(|_| AppError::new("io"))?
}
#[tauri::command]
async fn terminal_list(app: tauri::AppHandle) -> Result<Vec<crate::terminal::TerminalInfo>> {
    terminal_task(app, |t| t.list()).await
}
#[tauri::command]
async fn terminal_poll(
    app: tauri::AppHandle,
    id: String,
    cursor: u64,
) -> Result<crate::terminal::TerminalPoll> {
    terminal_task(app, move |t| t.poll(&id, cursor)).await
}
#[tauri::command]
async fn terminal_input(app: tauri::AppHandle, id: String, data: String) -> Result<()> {
    terminal_task(app, move |t| t.input(&id, &data)).await
}
#[tauri::command]
async fn terminal_resize(app: tauri::AppHandle, id: String, cols: u16, rows: u16) -> Result<()> {
    terminal_task(app, move |t| t.resize(&id, cols, rows)).await
}
#[tauri::command]
async fn terminal_close(app: tauri::AppHandle, id: String) -> Result<()> {
    terminal_task(app, move |t| t.close(&id)).await
}
#[tauri::command]
async fn project_changes(
    app: tauri::AppHandle,
    project_id: String,
) -> Result<crate::changes::Changes> {
    let root = task(app, move |s| {
        if !s.roots.contains_key(&project_id) {
            return Err(AppError::new("outside_workspace"));
        }
        Ok(s.storage.project(&project_id)?.path)
    })
    .await?;
    tauri::async_runtime::spawn_blocking(move || crate::changes::inspect(Path::new(&root)))
        .await
        .map_err(|_| AppError::new("io"))?
}
#[tauri::command]
async fn open_project_preview(app: tauri::AppHandle, project_id: String, port: u16) -> Result<()> {
    if port < 1024 {
        return Err(AppError::new("invalid_request"));
    }
    task(app.clone(), move |s| {
        if !s.roots.contains_key(&project_id) {
            return Err(AppError::new("outside_workspace"));
        }
        s.storage.project(&project_id).map(|_| ())
    })
    .await?;
    let state = app.state::<AppState>();
    if state.previewing.swap(true, Ordering::SeqCst) {
        return Err(AppError::new("busy"));
    }
    let _guard = PickerGuard(&state.previewing);
    if app
        .webview_windows()
        .keys()
        .filter(|k| k.starts_with("project-preview-"))
        .count()
        >= 4
    {
        return Err(AppError::new("busy"));
    }
    let url = reqwest::Url::parse(&format!("http://127.0.0.1:{port}"))
        .map_err(|_| AppError::new("invalid_request"))?;
    // Remote preview label has NO main-window capabilities. Never render a project app in the privileged main origin.
    tauri::WebviewWindowBuilder::new(
        &app,
        format!("project-preview-{}", uuid::Uuid::new_v4()),
        tauri::WebviewUrl::External(url),
    )
    .title("TRULEK · Project preview (untrusted)")
    .build()
    .map_err(|_| AppError::new("io"))?;
    Ok(())
}
#[tauri::command]
async fn shell_settings(app: tauri::AppHandle) -> Result<crate::shell::ShellSettings> {
    task(app, |s| {
        Ok(crate::shell::ShellSettings::from_preferences(
            s.storage.shell_preferences()?,
        ))
    })
    .await
}
#[tauri::command]
async fn set_shell_preferences(
    app: tauri::AppHandle,
    preferences: crate::shell::ShellPreferences,
) -> Result<crate::shell::ShellSettings> {
    task(app, move |s| {
        s.storage.set_shell_preferences(&preferences)?;
        Ok(crate::shell::ShellSettings::from_preferences(
            s.storage.shell_preferences()?,
        ))
    })
    .await
}
#[tauri::command]
async fn pick_shell_executable(app: tauri::AppHandle) -> Result<Option<String>> {
    let state = app.state::<AppState>();
    if state.picking.swap(true, Ordering::SeqCst) {
        return Err(AppError::new("busy"));
    }
    let _guard = PickerGuard(&state.picking);
    let file = rfd::AsyncFileDialog::new().pick_file().await;
    file.map(|file| {
        file.path()
            .to_str()
            .map(str::to_owned)
            .ok_or_else(|| AppError::new("unsupported_name"))
    })
    .transpose()
}
#[tauri::command]
async fn pick_workspace(app: tauri::AppHandle) -> Result<Option<Project>> {
    let state = app.state::<AppState>();
    if state.picking.swap(true, Ordering::SeqCst) {
        return Err(AppError::new("busy"));
    }
    let _guard = PickerGuard(&state.picking);
    // Renderer cannot submit a root path; only a native, user-initiated selection grants it.
    let Some(folder) = rfd::AsyncFileDialog::new().pick_folder().await else {
        return Ok(None);
    };
    let path = folder.path().to_path_buf();
    task(app.clone(), move |s| activate(s, &path).map(Some)).await
}
#[tauri::command]
async fn activate_recent(app: tauri::AppHandle, id: String) -> Result<Project> {
    task(app, move |s| {
        let p = s.storage.project(&id)?;
        activate(s, Path::new(&p.path))
    })
    .await
}
#[tauri::command]
async fn list_directory(
    app: tauri::AppHandle,
    project_id: String,
    path: String,
) -> Result<Vec<Entry>> {
    task(app, move |s| {
        s.roots
            .get(&project_id)
            .ok_or_else(|| AppError::new("outside_workspace"))?
            .list(&path)
    })
    .await
}
#[tauri::command]
async fn read_text(app: tauri::AppHandle, project_id: String, path: String) -> Result<TextFile> {
    task(app, move |s| {
        s.roots
            .get(&project_id)
            .ok_or_else(|| AppError::new("outside_workspace"))?
            .read(&path)
    })
    .await
}
#[tauri::command]
async fn set_locale(app: tauri::AppHandle, locale: String) -> Result<()> {
    task(app, move |s| s.storage.set_locale(&locale)).await
}

#[tauri::command]
async fn create_session(
    app: tauri::AppHandle,
    project_id: Option<String>,
    title: String,
    locale: String,
    access_mode: Option<AccessMode>,
) -> Result<Session> {
    task(app, move |s| {
        s.storage.create_session(
            project_id.as_deref(),
            &title,
            &locale,
            access_mode.unwrap_or(AccessMode::Workspace),
        )
    })
    .await
}
#[tauri::command]
async fn list_sessions(
    app: tauri::AppHandle,
    project_id: Option<String>,
    offset: Option<u32>,
) -> Result<Vec<Session>> {
    task(app, move |s| {
        s.storage
            .list_sessions(project_id.as_deref(), offset.unwrap_or(0))
    })
    .await
}
#[tauri::command]
async fn list_turns(
    app: tauri::AppHandle,
    session_id: String,
    after_ordinal: Option<u32>,
) -> Result<Vec<Turn>> {
    task(app, move |s| {
        s.storage
            .list_turns(&session_id, after_ordinal.unwrap_or(0))
    })
    .await
}

// Separate ownership/state from the workspace-wide SQLite mutex. Native vault
// work must never hold that mutex or run on the UI thread. Production factory
// is text-only; no model tool execution or generic shell IPC exists.
async fn chat_task<T, F>(app: tauri::AppHandle, f: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce(&Arc<NativeChat>) -> Result<T> + Send + 'static,
{
    let chat = {
        let state = app.state::<AppState>();
        state
            .chat
            .clone()
            .ok_or_else(|| AppError::new(state.initial_error.unwrap_or("storage")))?
    };
    tauri::async_runtime::spawn_blocking(move || f(&chat))
        .await
        .map_err(|_| AppError::new("backend_failed"))?
}
#[tauri::command]
async fn provider_status(app: tauri::AppHandle) -> Result<Status> {
    chat_task(app, |c| c.status()).await
}
#[tauri::command]
async fn set_provider_config(
    app: tauri::AppHandle,
    preset: String,
    model: String,
    custom: Option<CustomInput>,
) -> Result<()> {
    let preset =
        ProviderPreset::from_stored(&preset).ok_or_else(|| AppError::new("invalid_request"))?;
    let config = ProviderConfig::with_custom(preset, &model, custom)
        .map_err(|_| AppError::new("invalid_request"))?;
    chat_task(app, move |c| c.set_config(config)).await
}
#[tauri::command]
async fn clear_provider_config(app: tauri::AppHandle) -> Result<()> {
    chat_task(app, |c| c.clear_config()).await
}
#[tauri::command]
fn credential_policy() -> ManagementPolicy {
    desktop_policy()
}
#[tauri::command]
async fn replace_provider_key(
    app: tauri::AppHandle,
    preset: String,
    key: String,
    custom: Option<CustomInput>,
) -> Result<()> {
    // Wrap FIRST, so malformed preset/closed/busy/error paths drop a zeroizing key.
    let secret = management_secret(key).map_err(|e| AppError::new(e.code()))?;
    let preset =
        ProviderPreset::from_stored(&preset).ok_or_else(|| AppError::new("invalid_request"))?;
    let config = ProviderConfig::with_custom(preset, "catalog", custom)?;
    chat_task(app, move |c| c.replace_key_config(config, secret)).await
}
#[tauri::command]
async fn delete_provider_key(
    app: tauri::AppHandle,
    preset: String,
    custom: Option<CustomInput>,
) -> Result<()> {
    let preset =
        ProviderPreset::from_stored(&preset).ok_or_else(|| AppError::new("invalid_request"))?;
    let config = ProviderConfig::with_custom(preset, "catalog", custom)?;
    chat_task(app, move |c| c.delete_key_config(config)).await
}
#[tauri::command]
async fn fetch_provider_models(
    app: tauri::AppHandle,
    preset: String,
    custom: Option<CustomInput>,
) -> Result<Vec<String>> {
    let preset =
        ProviderPreset::from_stored(&preset).ok_or_else(|| AppError::new("invalid_request"))?;
    let config = ProviderConfig::with_custom(preset, "catalog", custom)?;
    chat_task(app, move |c| c.fetch_models_config(config)).await
}
#[tauri::command]
async fn pending_turns(app: tauri::AppHandle) -> Result<Vec<TurnTicket>> {
    chat_task(app, |c| c.pending_tickets()).await
}
#[tauri::command]
async fn start_turn(
    app: tauri::AppHandle,
    session_id: String,
    text: String,
    project_file: Option<ReviewedProjectFile>,
) -> Result<TurnTicket> {
    let text = if let Some(reviewed) = project_file {
        if uuid::Uuid::parse_str(&session_id).is_err() {
            return Err(AppError::new("invalid_request"));
        }
        let id = session_id.clone();
        task(app.clone(), move |s| {
            let session = s.storage.session(&id)?;
            prepare_reviewed_prompt(&session, &s.roots, &text, &reviewed)
        })
        .await?
    } else {
        text
    };
    chat_task(app, move |c| {
        c.start(&session_id, &text, std::time::Duration::from_secs(120))
    })
    .await
}
#[tauri::command]
async fn stop_turn(app: tauri::AppHandle, session_id: String, turn_id: String) -> Result<bool> {
    chat_task(app, move |c| c.stop(&session_id, &turn_id)).await
}
#[tauri::command]
async fn poll_turn(app: tauri::AppHandle, session_id: String, turn_id: String) -> Result<Poll> {
    chat_task(app, move |c| c.poll(&session_id, &turn_id)).await
}
#[tauri::command]
async fn acknowledge_turn(
    app: tauri::AppHandle,
    session_id: String,
    turn_id: String,
) -> Result<()> {
    chat_task(app, move |c| c.acknowledge(&session_id, &turn_id)).await
}

fn private_data_dir(data: &Path) -> Result<()> {
    // App-controlled local data only,never a workspace/renderer-supplied root.
    if let Ok(meta) = std::fs::symlink_metadata(data) {
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err(AppError::new("storage"));
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err(AppError::new("storage"));
            }
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(data)?;
        let meta = std::fs::symlink_metadata(data)?;
        // SAFETY:geteuid has no pointer arguments or ownership requirements.
        if meta.uid() != unsafe { libc::geteuid() } {
            return Err(AppError::new("storage"));
        }
        std::fs::set_permissions(data, std::fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(data)?;
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // Keep the window available for a localized error if storage cannot initialize.
            // No reset, fallback DB or destructive schema downgrade.
            let initialized = (|| -> Result<(Service, Arc<NativeChat>)> {
                let data = app
                    .path()
                    .app_data_dir()
                    .map_err(|_| AppError::new("storage"))?;
                private_data_dir(&data)?;
                let path = data.join("trulek.sqlite3");
                // Ownership MUST precede every app Storage connection/migration.
                // Windows key management + catalog-only reads; inference remains disabled.
                let chat = Arc::new(Coordinator::open(
                    &path,
                    DesktopCredentialStore,
                    LiveTextTransport,
                )?);
                let storage = Storage::open(&path)?;
                Ok((
                    Service {
                        storage,
                        roots: HashMap::new(),
                    },
                    chat,
                ))
            })();
            let (service, chat, initial_error) = match initialized {
                Ok((service, chat)) => (Some(service), Some(chat), None),
                Err(error) => (None, None, Some(error.code)),
            };
            app.manage(AppState {
                service: Mutex::new(service),
                chat,
                initial_error,
                picking: AtomicBool::new(false),
                previewing: AtomicBool::new(false),
                terminals: Mutex::new(crate::terminal::Terminals::default()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            shell_settings,
            terminal_start,
            terminal_list,
            terminal_poll,
            terminal_input,
            terminal_resize,
            terminal_close,
            project_changes,
            open_project_preview,
            set_shell_preferences,
            pick_shell_executable,
            pick_workspace,
            activate_recent,
            list_directory,
            read_text,
            set_locale,
            create_session,
            list_sessions,
            list_turns,
            provider_status,
            set_provider_config,
            clear_provider_config,
            credential_policy,
            replace_provider_key,
            delete_provider_key,
            fetch_provider_models,
            pending_turns,
            start_turn,
            stop_turn,
            poll_turn,
            acknowledge_turn
        ])
        .build(tauri::generate_context!())
        .expect("TRULEK desktop could not start")
        .run(|app, event| {
            if matches!(
                event,
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
            ) {
                if let Some(state) = app.try_state::<AppState>() {
                    if let Ok(mut terminals) = state.terminals.lock() {
                        terminals.shutdown();
                    }
                    if let Some(chat) = &state.chat {
                        let _ = chat.shutdown();
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_app_data_directory_is_private_and_rejects_non_directory() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("private-app");
        private_data_dir(&dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
        let file = temp.path().join("file");
        std::fs::write(&file, b"untouched").unwrap();
        assert_eq!(private_data_dir(&file).unwrap_err().code, "storage");
        assert_eq!(std::fs::read(file).unwrap(), b"untouched");
    }
    #[cfg(unix)]
    #[test]
    fn startup_rejects_final_symlink_and_tightens_only_owned_app_directory() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("app");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let link = temp.path().join("alias");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert_eq!(private_data_dir(&link).unwrap_err().code, "storage");
        assert_eq!(
            std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o755
        );
        private_data_dir(&dir).unwrap();
        assert_eq!(
            std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
}
