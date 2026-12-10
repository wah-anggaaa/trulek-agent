fn main() {
    #[cfg(feature = "desktop")]
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "snapshot",
            "shell_settings",
            "set_shell_preferences",
            "pick_shell_executable",
            "pick_workspace",
            "activate_recent",
            "list_directory",
            "read_text",
            "set_locale",
            "create_session",
            "list_sessions",
            "list_turns",
            "provider_status",
            "set_provider_config",
            "clear_provider_config",
            "credential_policy",
            "replace_provider_key",
            "delete_provider_key",
            "fetch_provider_models",
            "pending_turns",
            "start_turn",
            "stop_turn",
            "poll_turn",
            "acknowledge_turn",
        ]),
    ))
    .expect("TRULEK build configuration is invalid");
}
