use crate::{
    chat::{AccessMode, Session, Turn},
    error::{AppError, Result},
    storage::{Project, Snapshot, Storage},
    workspace::{Entry, TextFile, Workspace},
};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};
use tauri::Manager;

struct Service {
    storage: Storage,
    roots: HashMap<String, Workspace>,
}
struct AppState {
    service: Mutex<Option<Service>>,
    picking: AtomicBool,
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
        let mut state = state.service.lock().map_err(|_| AppError::new("busy"))?;
        let service = state.as_mut().ok_or_else(|| AppError::new("storage"))?;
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

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // Keep the window available for a localized error if storage cannot initialize.
            // No reset, fallback DB or destructive schema downgrade.
            let service = (|| -> Result<Service> {
                let data = app
                    .path()
                    .app_data_dir()
                    .map_err(|_| AppError::new("storage"))?;
                std::fs::create_dir_all(&data).map_err(|_| AppError::new("storage"))?;
                let storage = Storage::open(&data.join("trulek.sqlite3"))?;
                Ok(Service {
                    storage,
                    roots: HashMap::new(),
                })
            })()
            .ok();
            app.manage(AppState {
                service: Mutex::new(service),
                picking: AtomicBool::new(false),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            pick_workspace,
            activate_recent,
            list_directory,
            read_text,
            set_locale,
            create_session,
            list_sessions,
            list_turns
        ])
        .run(tauri::generate_context!())
        .expect("TRULEK desktop could not start");
}
