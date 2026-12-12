fn main() {
    #[cfg(feature = "desktop")]
    {
        let commands = tauri_build::AppManifest::new().commands(&[
            "desktop_deck",
            "desktop_icon",
            "desktop_run",
            "desktop_settings",
            "desktop_save",
            "desktop_pair",
            "desktop_revoke",
            "desktop_apps",
        ]);
        tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))
            .expect("failed to build the CueGrid desktop application");
    }
}
