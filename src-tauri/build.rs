fn main() {
    // Windows: the app formats USB sticks (diskpart), so it always runs elevated.
    let win = tauri_build::WindowsAttributes::new().app_manifest(include_str!("windows-app-manifest.xml"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(win)).expect("tauri build script failed");
}
