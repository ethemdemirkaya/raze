fn main() {
    // Release builds run elevated (see app.manifest). Debug builds stay unelevated so
    // `tauri dev` works from a normal terminal; the app offers "Run as administrator" there.
    let mut windows = tauri_build::WindowsAttributes::new();
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        windows = windows.app_manifest(include_str!("app.manifest"));
    }
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("tauri build script");
}
