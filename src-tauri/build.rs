fn main() {
    #[cfg(windows)]
    {
        let is_release = std::env::var("PROFILE").as_deref() == Ok("release");
        if is_release {
            let windows = tauri_build::WindowsAttributes::new()
                .app_manifest(include_str!("app.manifest"));
            let attrs = tauri_build::Attributes::new().windows_attributes(windows);
            tauri_build::try_build(attrs).expect("failed to run tauri-build");
            return;
        }
    }
    tauri_build::build();
}
