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
    workspace::{
        checkpoint::{apply_label, CheckpointStore, SnapshotInfo},
        git_ops, memory,
        memory::MemoryFile,
        worktree::{WorktreeInfo, WorktreeStore},
        DirectoryListing, TextFile, Workspace,
    },
};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
};
use tauri::Manager;

struct Service {
    storage: Storage,
    roots: Arc<HashMap<String, Workspace>>,
    root_generation: Arc<AtomicU64>,
    shutting_down: Arc<AtomicBool>,
    checkpoints: CheckpointStore,
    worktrees: WorktreeStore,
}
impl Service {
    fn workspace_snapshot(&self, project_id: &str) -> Result<Arc<HashMap<String, Workspace>>> {
        if !self.roots.contains_key(project_id) {
            return Err(AppError::new("outside_workspace"));
        }
        Ok(self.roots.clone())
    }
}
type NativeChat = Coordinator<DesktopCredentialStore, LiveTextTransport>;
struct AppState {
    service: Mutex<Option<Service>>,
    chat: Option<Arc<NativeChat>>,
    initial_error: Option<&'static str>,
    picking: AtomicBool,
    previewing: AtomicBool,
    shutting_down: Arc<AtomicBool>,
    terminals: Mutex<crate::terminal::Terminals>,
    workspace_jobs: crate::workspace_jobs::WorkspaceJobs,
    gate: Mutex<crate::gate::CommandGate>,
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
// History is best-effort. A logging failure must never turn a successful
// side-effecting operation into a false failure that encourages a replay.
async fn recorded<T>(
    app: tauri::AppHandle,
    operation: crate::activity::Operation,
    result: Result<T>,
) -> Result<T> {
    let ok = result.is_ok();
    let _ = task(app, move |s| s.storage.record_activity(operation, ok)).await;
    result
}
#[tauri::command]
async fn get_activity(app: tauri::AppHandle) -> Result<Vec<crate::activity::ActivityEntry>> {
    task(app, |s| s.storage.activity()).await
}
#[tauri::command]
async fn clear_activity(app: tauri::AppHandle) -> Result<()> {
    task(app, |s| s.storage.clear_activity()).await
}
#[tauri::command]
async fn audit_entries(
    app: tauri::AppHandle,
    limit: usize,
) -> Result<Vec<crate::audit::AuditEntry>> {
    task(app, move |s| s.storage.audit_entries(limit)).await
}
#[tauri::command]
async fn export_audit_log(app: tauri::AppHandle) -> Result<Option<String>> {
    let dialog = rfd::AsyncFileDialog::new();
    let dialog = dialog.set_file_name("trulek-audit.jsonl");
    let picked = dialog.save_file().await;
    let Some(file) = picked else {
        return Ok(None);
    };
    let path = file.path().to_path_buf();
    let jsonl = task(app.clone(), |s| s.storage.export_audit_jsonl()).await?;
    filesystem_task(app, move || {
        std::fs::write(&path, jsonl).map_err(|_| AppError::new("io"))?;
        path.to_str()
            .map(str::to_owned)
            .ok_or_else(|| AppError::new("unsupported_name"))
    })
    .await
    .map(Some)
}
#[tauri::command]
async fn command_rules(
    app: tauri::AppHandle,
    scope: Option<String>,
) -> Result<crate::permissions::RuleSet> {
    task(app, move |s| s.storage.command_rules(scope.as_deref())).await
}
#[tauri::command]
async fn save_command_rules(
    app: tauri::AppHandle,
    scope: Option<String>,
    rules: crate::permissions::RuleSet,
) -> Result<()> {
    task(app, move |s| {
        rules
            .validate()
            .map_err(|_| AppError::new("invalid_request"))?;
        s.storage.save_command_rules(scope.as_deref(), &rules)
    })
    .await
}
// The permit moves into the worker: dropping an async caller does not allow
// unlimited detached filesystem jobs. OS filesystem calls are not cancellable.
async fn filesystem_task<T: Send + 'static>(
    app: tauri::AppHandle,
    f: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    let permit = app.state::<AppState>().workspace_jobs.acquire()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        f()
    })
    .await
    .map_err(|_| AppError::new("io"))?
}

async fn activate(app: tauri::AppHandle, path: std::path::PathBuf) -> Result<Project> {
    let (canonical, root) = filesystem_task(app.clone(), move || {
        let canonical = path.canonicalize()?;
        let root = Workspace::open(&canonical)?;
        root.probe()?;
        Ok((canonical, root))
    })
    .await?;
    task(app, move |service| {
        let path = canonical
            .to_str()
            .ok_or_else(|| AppError::new("unsupported_name"))?;
        let name = canonical
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(path);
        let project = service.storage.remember(name, path)?;
        service.roots = Arc::new(HashMap::from([(project.id.clone(), root)]));
        service.root_generation.fetch_add(1, Ordering::AcqRel);
        Ok(project)
    })
    .await
}

/// A command admitted against the active capability may finish after a project
/// switch, but can never retarget itself to the new root. New requests must pass
/// admission again. The UI ignores responses from obsolete selection requests.
async fn workspace_snapshot(
    app: tauri::AppHandle,
    project_id: String,
) -> Result<Arc<HashMap<String, Workspace>>> {
    task(app, move |s| s.workspace_snapshot(&project_id)).await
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
    recorded(
        app.clone(),
        crate::activity::Operation::TerminalStart,
        async move {
            if !confirmed {
                return Err(AppError::new("permission_denied"));
            }
            let (project, selection) = task(app.clone(), move |s| {
                if !s.roots.contains_key(&project_id) {
                    return Err(AppError::new("outside_workspace"));
                }
                let selection = selection.unwrap_or(s.storage.shell_preferences()?.terminal);
                Ok((s.storage.project(&project_id)?, selection))
            })
            .await?;
            terminal_task(app, move |terminals| {
                terminals.start_selected(
                    &project.id,
                    Path::new(&project.path),
                    selection,
                    cols,
                    rows,
                )
            })
            .await
        }
        .await,
    )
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
async fn gate_task<T: Send + 'static>(
    app: tauri::AppHandle,
    f: impl FnOnce(&mut crate::gate::CommandGate) -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut gate = state.gate.lock().map_err(|_| AppError::new("busy"))?;
        f(&mut gate)
    })
    .await
    .map_err(|_| AppError::new("io"))?
}
/// Feeds terminal input through the command gate. Risky or dirty lines hold
/// their Enter behind a pending approval, denied lines are cancelled with
/// Ctrl-C, and every evaluated line is audited before anything reaches the
/// PTY — a rejected command can never execute.
async fn gate_feed_and_forward(
    app: tauri::AppHandle,
    terminal_id: String,
    data: String,
) -> Result<()> {
    let (global, project) = task(app.clone(), |s| {
        let global = s.storage.command_rules(None)?;
        let project = match s.storage.snapshot()?.last_project_id {
            Some(id) if s.roots.contains_key(&id) => Some(s.storage.command_rules(Some(&id))?),
            _ => None,
        };
        Ok((global, project))
    })
    .await?;
    let forward_id = terminal_id.clone();
    let outcome = gate_task(app.clone(), move |gate| {
        Ok(gate.feed(&terminal_id, &data, &global, project.as_ref()))
    })
    .await?;
    if !outcome.resolved.is_empty() {
        let resolved = outcome.resolved.clone();
        task(app.clone(), move |s| {
            for entry in &resolved {
                s.storage.record_audit(
                    crate::audit::Actor::User,
                    crate::audit::Action::Command,
                    &entry.command,
                    entry.decision,
                    entry.rule_id.as_deref(),
                    true,
                )?;
            }
            Ok(())
        })
        .await?;
    }
    if !outcome.forward.is_empty() {
        let payload = outcome.forward.join("");
        terminal_task(app.clone(), move |t| t.input(&forward_id, &payload)).await?;
    }
    Ok(())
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
    gate_feed_and_forward(app, id, data).await
}
#[tauri::command]
async fn command_pending(app: tauri::AppHandle) -> Result<Vec<crate::gate::PendingCommand>> {
    gate_task(app, |gate| Ok(gate.pending())).await
}
#[tauri::command]
async fn command_decide(app: tauri::AppHandle, request_id: String, approve: bool) -> Result<()> {
    let outcome = gate_task(app.clone(), move |gate| {
        let decided = gate.decide(&request_id, approve);
        decided.ok_or_else(|| AppError::new("not_found"))
    })
    .await?;
    let (command, rule_id) = (outcome.command.clone(), outcome.rule_id.clone());
    let decision = if approve {
        crate::permissions::Decision::Allow
    } else {
        crate::permissions::Decision::Deny
    };
    task(app.clone(), move |s| {
        s.storage.record_audit(
            crate::audit::Actor::User,
            crate::audit::Action::Approval,
            &command,
            decision,
            rule_id.as_deref(),
            true,
        )
    })
    .await?;
    let terminal_id = outcome.terminal_id.clone();
    let response = outcome.response.clone();
    terminal_task(app.clone(), move |t| t.input(&terminal_id, &response)).await?;
    if !outcome.replay.is_empty() {
        gate_feed_and_forward(app, outcome.terminal_id, outcome.replay).await?;
    }
    Ok(())
}
#[tauri::command]
async fn terminal_resize(app: tauri::AppHandle, id: String, cols: u16, rows: u16) -> Result<()> {
    terminal_task(app, move |t| t.resize(&id, cols, rows)).await
}
#[tauri::command]
async fn terminal_close(app: tauri::AppHandle, id: String) -> Result<()> {
    recorded(
        app.clone(),
        crate::activity::Operation::TerminalClose,
        async move { terminal_task(app, move |t| t.close(&id)).await }.await,
    )
    .await
}
#[tauri::command]
async fn project_changes(
    app: tauri::AppHandle,
    project_id: String,
) -> Result<crate::changes::Changes> {
    recorded(
        app.clone(),
        crate::activity::Operation::ProjectChanges,
        async move {
            let root = task(app.clone(), move |s| {
                if !s.roots.contains_key(&project_id) {
                    return Err(AppError::new("outside_workspace"));
                }
                Ok(s.storage.project(&project_id)?.path)
            })
            .await?;
            filesystem_task(app, move || crate::changes::inspect(Path::new(&root))).await
        }
        .await,
    )
    .await
}
#[tauri::command]
async fn open_project_preview(app: tauri::AppHandle, project_id: String, port: u16) -> Result<()> {
    recorded(
        app.clone(),
        crate::activity::Operation::OpenProjectPreview,
        async move {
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
        .await,
    )
    .await
}
#[tauri::command]
async fn shell_settings(app: tauri::AppHandle) -> Result<crate::shell::ShellSettings> {
    let preferences = task(app.clone(), |s| s.storage.shell_preferences()).await?;
    filesystem_task(app, move || {
        Ok(crate::shell::ShellSettings::from_preferences(preferences))
    })
    .await
}
#[tauri::command]
async fn set_shell_preferences(
    app: tauri::AppHandle,
    preferences: crate::shell::ShellPreferences,
) -> Result<crate::shell::ShellSettings> {
    recorded(
        app.clone(),
        crate::activity::Operation::SetShellPreferences,
        async move {
            let (prepared, settings) = filesystem_task(app.clone(), move || {
                crate::shell::PreparedShellPreferences::prepare(preferences)
            })
            .await?;
            task(app, move |s| {
                s.storage.set_prepared_shell_preferences(&prepared)?;
                Ok(settings)
            })
            .await
        }
        .await,
    )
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
    recorded(
        app.clone(),
        crate::activity::Operation::PickWorkspace,
        async move {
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
            activate(app.clone(), path).await.map(Some)
        }
        .await,
    )
    .await
}
#[tauri::command]
async fn activate_recent(app: tauri::AppHandle, id: String) -> Result<Project> {
    recorded(
        app.clone(),
        crate::activity::Operation::ActivateRecent,
        async move {
            let path = task(app.clone(), move |s| Ok(s.storage.project(&id)?.path)).await?;
            activate(app, path.into()).await
        }
        .await,
    )
    .await
}
#[tauri::command]
async fn list_directory(
    app: tauri::AppHandle,
    project_id: String,
    path: String,
) -> Result<DirectoryListing> {
    recorded(
        app.clone(),
        crate::activity::Operation::ListDirectory,
        async move {
            let roots = workspace_snapshot(app.clone(), project_id.clone()).await?;
            filesystem_task(app, move || {
                roots
                    .get(&project_id)
                    .ok_or_else(|| AppError::new("outside_workspace"))?
                    .list(&path)
            })
            .await
        }
        .await,
    )
    .await
}
#[tauri::command]
async fn read_text(app: tauri::AppHandle, project_id: String, path: String) -> Result<TextFile> {
    let audit_app = app.clone();
    let audit_path = path.clone();
    let file = recorded(
        app.clone(),
        crate::activity::Operation::ReadText,
        async move {
            let roots = workspace_snapshot(app.clone(), project_id.clone()).await?;
            filesystem_task(app, move || {
                roots
                    .get(&project_id)
                    .ok_or_else(|| AppError::new("outside_workspace"))?
                    .read(&path)
            })
            .await
        }
        .await,
    )
    .await?;
    // Reads are passive: audit best-effort so a logging hiccup cannot fail the
    // read itself and encourage a repeated side effect.
    let _ = task(audit_app, move |s| {
        s.storage.record_audit(
            crate::audit::Actor::User,
            crate::audit::Action::Read,
            &audit_path,
            crate::permissions::Decision::Allow,
            None,
            true,
        )
    })
    .await;
    Ok(file)
}
#[tauri::command]
async fn set_locale(app: tauri::AppHandle, locale: String) -> Result<()> {
    recorded(
        app.clone(),
        crate::activity::Operation::SetLocale,
        async move { task(app, move |s| s.storage.set_locale(&locale)).await }.await,
    )
    .await
}

#[tauri::command]
async fn create_session(
    app: tauri::AppHandle,
    project_id: Option<String>,
    title: String,
    locale: String,
    access_mode: Option<AccessMode>,
) -> Result<Session> {
    recorded(
        app.clone(),
        crate::activity::Operation::CreateSession,
        async move {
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
        .await,
    )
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
    request_project_read: Option<bool>,
    request_change_review: Option<bool>,
    memory: Option<String>,
) -> Result<TurnTicket> {
    recorded(
        app.clone(),
        crate::activity::Operation::StartTurn,
        async move {
            let request_read = request_project_read.unwrap_or(false);
            let review_only = request_change_review.unwrap_or(false);
            if (request_read && project_file.is_some()) || (review_only && !request_read) {
                return Err(AppError::new("invalid_request"));
            }
            let roots = if request_read {
                Some(task(app.clone(), |s| Ok(s.roots.clone())).await?)
            } else {
                None
            };
            let text = if let Some(reviewed) = project_file {
                if uuid::Uuid::parse_str(&session_id).is_err() {
                    return Err(AppError::new("invalid_request"));
                }
                let id = session_id.clone();
                let (session, roots) = task(app.clone(), move |s| {
                    Ok((s.storage.session(&id)?, s.roots.clone()))
                })
                .await?;
                filesystem_task(app.clone(), move || {
                    prepare_reviewed_prompt(&session, &roots, &text, &reviewed)
                })
                .await?
            } else {
                text
            };
            let text = match memory {
                Some(memory) => memory::prepare_memory_prompt(&text, &memory)?,
                None => text,
            };
            chat_task(app, move |c| match roots {
                Some(roots) => c.start_read_mode(
                    &session_id,
                    &text,
                    std::time::Duration::from_secs(120),
                    roots,
                    review_only,
                ),
                None => c.start(&session_id, &text, std::time::Duration::from_secs(120)),
            })
            .await
        }
        .await,
    )
    .await
}
#[tauri::command]
async fn decide_project_read(
    app: tauri::AppHandle,
    session_id: String,
    turn_id: String,
    request_id: String,
    approve: bool,
) -> Result<()> {
    let chat = app
        .state::<AppState>()
        .chat
        .clone()
        .ok_or_else(|| AppError::new("backend_failed"))?;
    // Revalidate the capability and consume consent under the SAME Service
    // lock as activation. No filesystem/keychain/provider I/O under this lock.
    task(app, move |s| {
        chat.decide_read(&session_id, &turn_id, &request_id, approve, &s.roots)
    })
    .await
}
#[tauri::command]
async fn get_change_review(
    app: tauri::AppHandle,
    session_id: String,
    turn_id: String,
) -> Result<Option<crate::chat::review_store::ChangeReview>> {
    chat_task(app, move |chat| chat.change_review(&session_id, &turn_id)).await
}
#[tauri::command]
async fn preflight_change_review(
    app: tauri::AppHandle,
    session_id: String,
    turn_id: String,
    proposal_id: String,
) -> Result<crate::chat::review_store::ChangePreflight> {
    let chat = app
        .state::<AppState>()
        .chat
        .clone()
        .ok_or_else(|| AppError::new("backend_failed"))?;
    let roots = task(app.clone(), |s| Ok(s.roots.clone())).await?;
    let captured = roots.clone();
    let result = filesystem_task(app.clone(), move || {
        chat.preflight_change_review(&session_id, &turn_id, &proposal_id, &captured)
    })
    .await?;
    // Activation may run while filesystem work is in progress. Fail closed
    // before returning; even success remains only a point-in-time observation.
    task(app, move |s| {
        if !Arc::ptr_eq(&s.roots, &roots) {
            return Err(AppError::new("outside_workspace"));
        }
        Ok(result)
    })
    .await
}
#[tauri::command]
async fn decide_change_review(
    app: tauri::AppHandle,
    session_id: String,
    turn_id: String,
    proposal_id: String,
    accept: bool,
) -> Result<crate::chat::review_store::ChangeReview> {
    let chat = app
        .state::<AppState>()
        .chat
        .clone()
        .ok_or_else(|| AppError::new("backend_failed"))?;
    // No disk/provider I/O: activation and capability-generation validation are atomic.
    task(app, move |s| {
        chat.decide_change_review(&session_id, &turn_id, &proposal_id, accept, &s.roots)
    })
    .await
}
#[tauri::command]
async fn request_change_apply(
    app: tauri::AppHandle,
    session_id: String,
    turn_id: String,
    proposal_id: String,
) -> Result<crate::chat::apply_authorization::ApplyRequest> {
    let roots = task(app.clone(), |s| Ok(s.roots.clone())).await?;
    chat_task(app, move |chat| {
        chat.request_change_apply(&session_id, &turn_id, &proposal_id, &roots)
    })
    .await
}
#[tauri::command]
async fn decide_change_apply(
    app: tauri::AppHandle,
    request: crate::chat::apply_authorization::ApplyRequest,
    approve: bool,
) -> Result<crate::chat::apply_authorization::ApplyResult> {
    let request_result = request.clone();
    let (roots, generation, expected_generation, shutting_down) = task(app.clone(), |s| {
        Ok((
            s.roots.clone(),
            s.root_generation.clone(),
            s.root_generation.load(Ordering::Acquire),
            s.shutting_down.clone(),
        ))
    })
    .await?;
    if shutting_down.load(Ordering::Acquire) {
        return Err(AppError::new("backend_closed"));
    }
    // Write rules gate the apply path: a deny rule wins even over an explicit
    // approve, because rules are project policy, not per-click preference.
    let rule_path = request.path.clone();
    let rule_project = request.project_id.clone();
    let write_rule = task(app.clone(), move |s| {
        let mut merged = s.storage.command_rules(None)?;
        if !rule_project.is_empty() {
            let project_rules = s.storage.command_rules(Some(&rule_project))?;
            merged.rules.extend(project_rules.rules);
        }
        let action = crate::permissions::ActionKind::Write;
        Ok(merged.resolve(action, &rule_path, None))
    })
    .await?;
    if approve && write_rule.decision == crate::permissions::Decision::Deny {
        let deny_path = request.path.clone();
        let deny_rule = write_rule.rule_id.clone();
        task(app.clone(), move |s| {
            s.storage.record_audit(
                crate::audit::Actor::Agent,
                crate::audit::Action::Write,
                &deny_path,
                crate::permissions::Decision::Deny,
                deny_rule.as_deref(),
                true,
            )
        })
        .await?;
        let decision_roots = roots.clone();
        let _ = chat_task(app.clone(), move |chat| {
            chat.decide_change_apply(&request, false, &decision_roots)
        })
        .await;
        return Err(AppError::new("permission_denied"));
    }
    if !approve {
        let reject_path = request.path.clone();
        let reject_rule = write_rule.rule_id.clone();
        task(app.clone(), move |s| {
            s.storage.record_audit(
                crate::audit::Actor::User,
                crate::audit::Action::Approval,
                &reject_path,
                crate::permissions::Decision::Deny,
                reject_rule.as_deref(),
                true,
            )
        })
        .await?;
    }
    let snapshot_root = roots
        .get(&request_result.project_id)
        .map(|workspace| workspace.root.clone());
    let snapshot_label = apply_label(&request_result.path);
    let checkpoints = task(app.clone(), |s| Ok(s.checkpoints.clone())).await?;
    let decision_roots = roots.clone();
    let candidate = chat_task(app.clone(), move |chat| {
        chat.decide_change_apply(&request, approve, &decision_roots)
    })
    .await?;
    let applied = if let Some(candidate) = candidate {
        let generation_check = generation.clone();
        let shutdown_check = shutting_down.clone();
        if shutdown_check.load(Ordering::Acquire) {
            return Err(AppError::new("backend_closed"));
        }
        filesystem_task(app.clone(), move || {
            let result = candidate.apply_guarded(&roots, || {
                if generation_check.load(Ordering::Acquire) != expected_generation {
                    return Err(AppError::new("outside_workspace"));
                }
                if shutdown_check.load(Ordering::Acquire) {
                    return Err(AppError::new("backend_closed"));
                }
                Ok(())
            });
            // Best-effort shadow snapshot of the published step: the write has
            // already happened, so a missing git binary must not flip the result.
            if let (true, Some(root)) = (result.is_ok(), snapshot_root) {
                let _ = checkpoints.snapshot(&root, &snapshot_label);
            }
            result
        })
        .await?;
        true
    } else {
        false
    };
    Ok(crate::chat::apply_authorization::ApplyResult {
        request_id: request_result.request_id,
        proposal_id: request_result.proposal_id,
        session_id: request_result.session_id,
        turn_id: request_result.turn_id,
        project_id: request_result.project_id,
        path: request_result.path,
        applied,
    })
}
#[tauri::command]
async fn checkpoint_list(app: tauri::AppHandle, project_id: String) -> Result<Vec<SnapshotInfo>> {
    let root = task(app.clone(), move |s| match s.roots.get(&project_id) {
        Some(workspace) => Ok(workspace.root.clone()),
        None => Err(AppError::new("outside_workspace")),
    })
    .await?;
    let checkpoints = task(app.clone(), |s| Ok(s.checkpoints.clone())).await?;
    filesystem_task(app, move || checkpoints.list(&root)).await
}
#[tauri::command]
async fn checkpoint_restore(
    app: tauri::AppHandle,
    project_id: String,
    snapshot_id: String,
) -> Result<Vec<String>> {
    let root = task(app.clone(), move |s| match s.roots.get(&project_id) {
        Some(workspace) => Ok(workspace.root.clone()),
        None => Err(AppError::new("outside_workspace")),
    })
    .await?;
    let checkpoints = task(app.clone(), |s| Ok(s.checkpoints.clone())).await?;
    filesystem_task(app, move || checkpoints.restore(&root, &snapshot_id)).await
}
#[tauri::command]
async fn worktree_add(
    app: tauri::AppHandle,
    project_id: String,
    name: String,
) -> Result<WorktreeInfo> {
    let root = task(app.clone(), move |s| match s.roots.get(&project_id) {
        Some(workspace) => Ok(workspace.root.clone()),
        None => Err(AppError::new("outside_workspace")),
    })
    .await?;
    let worktrees = task(app.clone(), |s| Ok(s.worktrees.clone())).await?;
    filesystem_task(app, move || worktrees.add(&root, &name)).await
}
#[tauri::command]
async fn worktree_list(app: tauri::AppHandle, project_id: String) -> Result<Vec<WorktreeInfo>> {
    let root = task(app.clone(), move |s| match s.roots.get(&project_id) {
        Some(workspace) => Ok(workspace.root.clone()),
        None => Err(AppError::new("outside_workspace")),
    })
    .await?;
    let worktrees = task(app.clone(), |s| Ok(s.worktrees.clone())).await?;
    filesystem_task(app, move || worktrees.list(&root)).await
}
#[tauri::command]
async fn worktree_open(app: tauri::AppHandle, project_id: String, name: String) -> Result<Project> {
    let root = task(app.clone(), move |s| match s.roots.get(&project_id) {
        Some(workspace) => Ok(workspace.root.clone()),
        None => Err(AppError::new("outside_workspace")),
    })
    .await?;
    let worktrees = task(app.clone(), |s| Ok(s.worktrees.clone())).await?;
    // The renderer submits a name; only the managed store resolves a path.
    let dest = filesystem_task(app.clone(), move || {
        worktrees
            .list(&root)?
            .into_iter()
            .find(|info| info.name == name)
            .map(|info| std::path::PathBuf::from(info.path))
            .ok_or_else(|| AppError::new("not_found"))
    })
    .await?;
    activate(app, dest).await
}
#[tauri::command]
async fn worktree_remove(app: tauri::AppHandle, project_id: String, name: String) -> Result<()> {
    let root = task(app.clone(), move |s| match s.roots.get(&project_id) {
        Some(workspace) => Ok(workspace.root.clone()),
        None => Err(AppError::new("outside_workspace")),
    })
    .await?;
    let worktrees = task(app.clone(), |s| Ok(s.worktrees.clone())).await?;
    filesystem_task(app, move || worktrees.remove(&root, &name)).await
}
#[tauri::command]
async fn memory_load(app: tauri::AppHandle, project_id: String) -> Result<Option<MemoryFile>> {
    let root = task(app.clone(), move |s| match s.roots.get(&project_id) {
        Some(workspace) => Ok(workspace.root.clone()),
        None => Err(AppError::new("outside_workspace")),
    })
    .await?;
    filesystem_task(app, move || Ok(memory::load_memory(&root))).await
}
#[tauri::command]
async fn memory_save(app: tauri::AppHandle, project_id: String, content: String) -> Result<()> {
    recorded(
        app.clone(),
        crate::activity::Operation::MemorySave,
        async move {
            let root = task(app.clone(), move |s| match s.roots.get(&project_id) {
                Some(workspace) => Ok(workspace.root.clone()),
                None => Err(AppError::new("outside_workspace")),
            })
            .await?;
            filesystem_task(app, move || memory::save_memory(&root, &content)).await
        }
        .await,
    )
    .await
}
#[tauri::command]
async fn git_branch(app: tauri::AppHandle, project_id: String, name: String) -> Result<()> {
    recorded(
        app.clone(),
        crate::activity::Operation::GitBranch,
        async move {
            let root = task(app.clone(), move |s| match s.roots.get(&project_id) {
                Some(workspace) => Ok(workspace.root.clone()),
                None => Err(AppError::new("outside_workspace")),
            })
            .await?;
            filesystem_task(app, move || git_ops::create_branch(&root, &name)).await
        }
        .await,
    )
    .await
}
#[tauri::command]
async fn git_commit(app: tauri::AppHandle, project_id: String, message: String) -> Result<String> {
    recorded(
        app.clone(),
        crate::activity::Operation::GitCommit,
        async move {
            let root = task(app.clone(), move |s| match s.roots.get(&project_id) {
                Some(workspace) => Ok(workspace.root.clone()),
                None => Err(AppError::new("outside_workspace")),
            })
            .await?;
            filesystem_task(app, move || git_ops::commit(&root, &message)).await
        }
        .await,
    )
    .await
}
#[tauri::command]
async fn git_push(app: tauri::AppHandle, project_id: String) -> Result<()> {
    recorded(
        app.clone(),
        crate::activity::Operation::GitPush,
        async move {
            let root = task(app.clone(), move |s| match s.roots.get(&project_id) {
                Some(workspace) => Ok(workspace.root.clone()),
                None => Err(AppError::new("outside_workspace")),
            })
            .await?;
            filesystem_task(app, move || git_ops::push(&root)).await
        }
        .await,
    )
    .await
}
#[tauri::command]
async fn pr_create(
    app: tauri::AppHandle,
    project_id: String,
    title: String,
    body: String,
    base: String,
) -> Result<String> {
    recorded(
        app.clone(),
        crate::activity::Operation::PrCreate,
        async move {
            let root = task(app.clone(), move |s| match s.roots.get(&project_id) {
                Some(workspace) => Ok(workspace.root.clone()),
                None => Err(AppError::new("outside_workspace")),
            })
            .await?;
            filesystem_task(app, move || git_ops::create_pr(&root, &title, &body, &base)).await
        }
        .await,
    )
    .await
}
#[tauri::command]
async fn stop_turn(app: tauri::AppHandle, session_id: String, turn_id: String) -> Result<bool> {
    recorded(
        app.clone(),
        crate::activity::Operation::StopTurn,
        async move { chat_task(app, move |c| c.stop(&session_id, &turn_id)).await }.await,
    )
    .await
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
            let shutting_down = Arc::new(AtomicBool::new(false));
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
                        roots: Arc::new(HashMap::new()),
                        root_generation: Arc::new(AtomicU64::new(0)),
                        shutting_down: shutting_down.clone(),
                        checkpoints: CheckpointStore::new(data.join("checkpoints")),
                        worktrees: WorktreeStore::new(data.join("worktrees")),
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
                shutting_down,
                terminals: Mutex::new(crate::terminal::Terminals::default()),
                workspace_jobs: crate::workspace_jobs::WorkspaceJobs::default(),
                gate: Mutex::new(crate::gate::CommandGate::new()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_activity,
            clear_activity,
            audit_entries,
            export_audit_log,
            command_rules,
            save_command_rules,
            snapshot,
            shell_settings,
            terminal_start,
            terminal_list,
            terminal_poll,
            terminal_input,
            command_pending,
            command_decide,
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
            decide_project_read,
            get_change_review,
            preflight_change_review,
            decide_change_review,
            request_change_apply,
            decide_change_apply,
            checkpoint_list,
            checkpoint_restore,
            worktree_add,
            worktree_list,
            worktree_open,
            worktree_remove,
            memory_load,
            memory_save,
            git_branch,
            git_commit,
            git_push,
            pr_create,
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
                    state.shutting_down.store(true, Ordering::Release);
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
    fn admitted_workspace_job_does_not_hold_service_lock_or_retarget_after_switch() {
        let temp = tempfile::tempdir().unwrap();
        let old = temp.path().join("old");
        let new = temp.path().join("new");
        std::fs::create_dir(&old).unwrap();
        std::fs::create_dir(&new).unwrap();
        std::fs::write(old.join("same.txt"), "old capability").unwrap();
        std::fs::write(new.join("same.txt"), "new capability").unwrap();
        let service = Arc::new(Mutex::new(Service {
            storage: Storage::open(&temp.path().join("state.db")).unwrap(),
            roots: Arc::new(HashMap::from([(
                "old".into(),
                Workspace::open(&old).unwrap(),
            )])),
            root_generation: Arc::new(AtomicU64::new(0)),
            shutting_down: Arc::new(AtomicBool::new(false)),
            checkpoints: CheckpointStore::new(temp.path().join("checkpoints")),
            worktrees: WorktreeStore::new(temp.path().join("worktrees")),
        }));
        let roots = service.lock().unwrap().workspace_snapshot("old").unwrap();
        let (release, wait) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            wait.recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
            roots.get("old").unwrap().read("same.txt").unwrap().content
        });
        {
            // A deliberately stalled I/O job must not block storage or activation.
            let mut state = service.try_lock().expect("I/O retained global lock");
            state.storage.set_locale("en").unwrap();
            state.roots = Arc::new(HashMap::from([(
                "new".into(),
                Workspace::open(&new).unwrap(),
            )]));
            state.root_generation.fetch_add(1, Ordering::AcqRel);
            assert!(state.workspace_snapshot("old").is_err());
            assert!(state.workspace_snapshot("new").is_ok());
        }
        release.send(()).unwrap();
        assert_eq!(worker.join().unwrap(), "old capability");
    }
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
