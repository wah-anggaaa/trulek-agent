//! Shell selection only. Detection/validation NEVER executes an executable.
//! PTY and agent command admission are separate boundaries, not enabled here.
use crate::{
    error::{AppError, Result},
    storage::Storage,
};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShellChoice {
    Auto,
    Pwsh,
    Powershell,
    Cmd,
    GitBash,
    Bash,
    Zsh,
    Sh,
    Custom,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dialect {
    Powershell,
    Cmd,
    Posix,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShellSelection {
    pub shell: ShellChoice,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dialect: Option<Dialect>,
}
impl Default for ShellSelection {
    fn default() -> Self {
        Self {
            shell: ShellChoice::Auto,
            path: None,
            dialect: None,
        }
    }
}
impl ShellSelection {
    fn validate(&self) -> Result<()> {
        if self.shell == ShellChoice::Custom {
            let path = self
                .path
                .as_deref()
                .ok_or_else(|| AppError::new("invalid_request"))?;
            if path.is_empty()
                || path.len() > 4096
                || path.chars().any(char::is_control)
                || !Path::new(path).is_absolute()
                || self.dialect.is_none()
            {
                return Err(AppError::new("invalid_request"));
            }
            #[cfg(windows)]
            if !Path::new(path)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            {
                return Err(AppError::new("invalid_request"));
            }
        } else if self.path.is_some() || self.dialect.is_some() {
            return Err(AppError::new("invalid_request"));
        }
        Ok(())
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShellPreferences {
    pub terminal: ShellSelection,
    pub agent: ShellSelection,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellOption {
    pub shell: ShellChoice,
    pub label: &'static str,
    pub path: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedShell {
    pub path: Option<String>,
    pub dialect: Option<Dialect>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellSettings {
    pub preferences: ShellPreferences,
    pub options: Vec<ShellOption>,
    pub terminal: ResolvedShell,
    pub agent: ResolvedShell,
}
fn executable(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    let Ok(meta) = path.metadata() else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    #[cfg(windows)]
    {
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            return false;
        }
    }
    path.to_str()
        .is_some_and(|s| s.len() <= 4096 && !s.chars().any(char::is_control))
}
fn locate(name: &str, known: Vec<PathBuf>) -> Option<String> {
    let mut candidates = Vec::new();
    if let Some(paths) = std::env::var_os("PATH").filter(|_| !name.is_empty()) {
        // Never search cwd or relative PATH entries (project-controlled shadowing).
        candidates.extend(
            std::env::split_paths(&paths)
                .filter(|p| p.is_absolute())
                .take(256)
                .map(|p| p.join(name)),
        );
    }
    candidates.extend(known);
    candidates
        .into_iter()
        .find(|p| executable(p))
        .and_then(|p| p.into_os_string().into_string().ok())
}
fn dialect(choice: ShellChoice) -> Dialect {
    match choice {
        ShellChoice::Pwsh | ShellChoice::Powershell => Dialect::Powershell,
        ShellChoice::Cmd => Dialect::Cmd,
        _ => Dialect::Posix,
    }
}
pub fn detect() -> Vec<ShellOption> {
    #[cfg(windows)]
    let templates = {
        let win = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let pf = std::env::var_os("ProgramFiles")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
        vec![
            (
                ShellChoice::Pwsh,
                "PowerShell 7",
                "pwsh.exe",
                vec![pf.join(r"PowerShell\7\pwsh.exe")],
            ),
            (
                ShellChoice::Powershell,
                "Windows PowerShell",
                "powershell.exe",
                vec![win.join(r"System32\WindowsPowerShell\v1.0\powershell.exe")],
            ),
            (
                ShellChoice::Cmd,
                "CMD",
                "cmd.exe",
                vec![win.join(r"System32\cmd.exe")],
            ),
            // Do not discover System32/bash.exe (WSL launcher) as Git Bash.
            (
                ShellChoice::GitBash,
                "Git Bash",
                "",
                vec![pf.join(r"Git\bin\bash.exe")],
            ),
        ]
    };
    #[cfg(not(windows))]
    let templates = vec![
        (
            ShellChoice::Bash,
            "Bash",
            "bash",
            vec![PathBuf::from("/bin/bash"), PathBuf::from("/usr/bin/bash")],
        ),
        (
            ShellChoice::Zsh,
            "Zsh",
            "zsh",
            vec![PathBuf::from("/bin/zsh"), PathBuf::from("/usr/bin/zsh")],
        ),
        (
            ShellChoice::Sh,
            "sh",
            "sh",
            vec![PathBuf::from("/bin/sh"), PathBuf::from("/usr/bin/sh")],
        ),
        (
            ShellChoice::Pwsh,
            "PowerShell 7",
            "pwsh",
            vec![PathBuf::from("/opt/microsoft/powershell/7/pwsh")],
        ),
    ];
    templates
        .into_iter()
        .map(|(shell, label, name, known)| ShellOption {
            shell,
            label,
            path: locate(name, known),
        })
        .collect()
}
fn resolve(selection: &ShellSelection, options: &[ShellOption]) -> ResolvedShell {
    if selection.shell == ShellChoice::Custom {
        let path = selection
            .path
            .as_ref()
            .filter(|p| executable(Path::new(p)))
            .cloned();
        return ResolvedShell {
            dialect: path.as_ref().and(selection.dialect),
            path,
        };
    }
    let selected = if selection.shell == ShellChoice::Auto {
        #[cfg(not(windows))]
        let login = std::env::var("SHELL")
            .ok()
            .filter(|p| executable(Path::new(p)));
        #[cfg(windows)]
        let login: Option<String> = None;
        options
            .iter()
            .find(|o| o.path.is_some() && o.path == login)
            .or_else(|| options.iter().find(|o| o.path.is_some()))
    } else {
        options
            .iter()
            .find(|o| o.shell == selection.shell && o.path.is_some())
    };
    ResolvedShell {
        path: selected.and_then(|o| o.path.clone()),
        dialect: selected.map(|o| dialect(o.shell)),
    }
}
/// Resolve fresh for every explicit launch; never trust cached renderer paths.
pub fn resolve_selection(selection: &ShellSelection) -> Result<(String, Dialect)> {
    selection.validate()?;
    let resolved = resolve(selection, &detect());
    Ok((
        resolved.path.ok_or_else(|| AppError::new("not_found"))?,
        resolved
            .dialect
            .ok_or_else(|| AppError::new("invalid_request"))?,
    ))
}
impl ShellSettings {
    pub fn from_preferences(preferences: ShellPreferences) -> Self {
        let options = detect();
        Self {
            terminal: resolve(&preferences.terminal, &options),
            agent: resolve(&preferences.agent, &options),
            preferences,
            options,
        }
    }
}
/// Opaque metadata-only preparation. Validation/detection runs before taking
/// the desktop storage mutex; persistence itself performs no filesystem probes.
pub struct PreparedShellPreferences {
    json: String,
}
impl PreparedShellPreferences {
    pub fn prepare(prefs: ShellPreferences) -> Result<(Self, ShellSettings)> {
        prefs.terminal.validate()?;
        prefs.agent.validate()?;
        let settings = ShellSettings::from_preferences(prefs);
        if settings.terminal.path.is_none() || settings.agent.path.is_none() {
            return Err(AppError::new("not_found"));
        }
        let json = serde_json::to_string(&settings.preferences)
            .map_err(|_| AppError::new("invalid_request"))?;
        Ok((Self { json }, settings))
    }
}
impl Storage {
    pub fn shell_preferences(&self) -> Result<ShellPreferences> {
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM preferences WHERE key='shell.preferences'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let prefs: ShellPreferences = match json {
            Some(json) if json.len() <= 20000 => {
                serde_json::from_str(&json).map_err(|_| AppError::new("storage"))?
            }
            Some(_) => return Err(AppError::new("storage")),
            None => ShellPreferences::default(),
        };
        prefs
            .terminal
            .validate()
            .and_then(|()| prefs.agent.validate())
            .map_err(|_| AppError::new("storage"))?;
        Ok(prefs)
    }
    pub fn set_shell_preferences(&self, prefs: &ShellPreferences) -> Result<()> {
        let (prepared, _) = PreparedShellPreferences::prepare(prefs.clone())?;
        self.set_prepared_shell_preferences(&prepared)
    }
    pub fn set_prepared_shell_preferences(
        &self,
        prepared: &PreparedShellPreferences,
    ) -> Result<()> {
        self.conn.execute("INSERT INTO preferences(key,value) VALUES ('shell.preferences',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[&prepared.json])?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selections_are_not_commands_and_never_silently_fall_back() {
        for path in ["", "bash", "bash -c whoami", "/bin/bash\n"] {
            assert!(ShellSelection {
                shell: ShellChoice::Custom,
                path: Some(path.into()),
                dialect: Some(Dialect::Posix)
            }
            .validate()
            .is_err());
        }
        assert!(ShellSelection {
            shell: ShellChoice::Bash,
            path: Some("/bin/sh".into()),
            dialect: None
        }
        .validate()
        .is_err());
        let options = vec![ShellOption {
            shell: ShellChoice::Sh,
            label: "sh",
            path: Some("/bin/sh".into()),
        }];
        assert!(resolve(
            &ShellSelection {
                shell: ShellChoice::Zsh,
                path: None,
                dialect: None
            },
            &options
        )
        .path
        .is_none());
    }
    #[test]
    fn preferences_round_trip_both_lanes_without_executing_custom_file() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(if cfg!(windows) {
            "synthetic.exe"
        } else {
            "synthetic-shell"
        });
        // A file that is NOT a valid shell: save validates metadata, not execution.
        std::fs::write(&path, b"not a program").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let selection = ShellSelection {
            shell: ShellChoice::Custom,
            path: Some(path.to_str().unwrap().into()),
            dialect: Some(Dialect::Posix),
        };
        let prefs = ShellPreferences {
            terminal: selection.clone(),
            agent: selection,
        };
        let db_path = temp.path().join("settings.db");
        let db = Storage::open(&db_path).unwrap();
        db.set_shell_preferences(&prefs).unwrap();
        let (prepared, _) = PreparedShellPreferences::prepare(prefs.clone()).unwrap();
        drop(db);
        let db = Storage::open(&db_path).unwrap();
        assert_eq!(
            serde_json::to_value(db.shell_preferences().unwrap()).unwrap(),
            serde_json::to_value(&prefs).unwrap()
        );
        std::fs::remove_file(path).unwrap();
        // The persistence-only phase does not probe the missing executable.
        // Launch-time resolution still fails closed for a disappeared shell.
        db.set_prepared_shell_preferences(&prepared).unwrap();
        assert!(
            ShellSettings::from_preferences(db.shell_preferences().unwrap())
                .terminal
                .path
                .is_none()
        );
        assert_eq!(
            db.set_shell_preferences(&prefs).unwrap_err().code,
            "not_found"
        );
    }
}
