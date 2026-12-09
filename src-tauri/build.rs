fn main() {
    #[cfg(feature = "desktop")]
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "snapshot",
            "pick_workspace",
            "activate_recent",
            "list_directory",
            "read_text",
            "set_locale",
            "create_session",
            "list_sessions",
            "list_turns",
        ]),
    ))
    .expect("TRULEK build configuration is invalid");
}
