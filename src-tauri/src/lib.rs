//! Tauri GUI layer over maxefi-core.

use maxefi::{build::{build_efi, BuildOptions}, plan::{make_plan, Plan}, rules::Rules, scan, HardwareProfile, compat, windows};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
struct AppState {
    profile: Mutex<Option<HardwareProfile>>,
    plan: Mutex<Option<Plan>>,
}

fn rules(app: &AppHandle) -> Result<Rules, String> {
    // bundled resources/rules first, then dev tree
    let mut cands: Vec<PathBuf> = vec![];
    if let Ok(r) = app.path().resource_dir() { cands.push(r.join("rules")); }
    cands.push(maxefi::rules_dir());
    for c in cands { if c.join("cpu.json").exists() { return Rules::load(&c).map_err(|e| e.to_string()); } }
    Err("rules/ papkasi topilmadi".into())
}

#[derive(Serialize)]
struct ScanResult { profile: HardwareProfile, plan: Plan }

#[tauri::command]
fn scan_this_machine(app: AppHandle, st: State<AppState>) -> Result<ScanResult, String> {
    let hw = scan::scan().map_err(|e| e.to_string())?;
    let r = rules(&app)?;
    let plan = make_plan(&hw, &r, None).map_err(|e| e.to_string())?;
    *st.profile.lock().unwrap() = Some(hw.clone());
    *st.plan.lock().unwrap() = Some(plan.clone());
    Ok(ScanResult { profile: hw, plan })
}

#[tauri::command]
fn load_profile(app: AppHandle, st: State<AppState>, path: String) -> Result<ScanResult, String> {
    let hw = HardwareProfile::load(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    let r = rules(&app)?;
    let plan = make_plan(&hw, &r, None).map_err(|e| e.to_string())?;
    *st.profile.lock().unwrap() = Some(hw.clone());
    *st.plan.lock().unwrap() = Some(plan.clone());
    Ok(ScanResult { profile: hw, plan })
}

#[tauri::command]
fn load_profile_json(app: AppHandle, st: State<AppState>, json: String) -> Result<ScanResult, String> {
    let hw: HardwareProfile = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    let r = rules(&app)?;
    let plan = make_plan(&hw, &r, None).map_err(|e| e.to_string())?;
    *st.profile.lock().unwrap() = Some(hw.clone());
    *st.plan.lock().unwrap() = Some(plan.clone());
    Ok(ScanResult { profile: hw, plan })
}

#[tauri::command]
fn set_macos(app: AppHandle, st: State<AppState>, version: String) -> Result<Plan, String> {
    let hw = st.profile.lock().unwrap().clone().ok_or("avval skaner")?;
    let r = rules(&app)?;
    let plan = make_plan(&hw, &r, Some(&version)).map_err(|e| e.to_string())?;
    *st.plan.lock().unwrap() = Some(plan.clone());
    Ok(plan)
}

#[tauri::command]
fn update_plan(st: State<AppState>, plan: Plan) -> Result<(), String> {
    *st.plan.lock().unwrap() = Some(plan);
    Ok(())
}

#[tauri::command]
fn save_profile(st: State<AppState>, path: String) -> Result<(), String> {
    let hw = st.profile.lock().unwrap().clone().ok_or("avval skaner")?;
    hw.save(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[derive(Serialize, Clone)]
struct BuildDone { efi_dir: String, report: String, opencore: String, ocvalidate_ok: bool, ocvalidate: String, serial: String, model: String }

#[tauri::command]
async fn build(app: AppHandle, st: State<'_, AppState>, out_dir: String, offline: bool, release: bool, smbios: Option<String>) -> Result<BuildDone, String> {
    let hw = st.profile.lock().unwrap().clone().ok_or("avval skaner")?;
    let plan = st.plan.lock().unwrap().clone().ok_or("reja yoʻq")?;
    let r = rules(&app)?;
    let opts = BuildOptions { out_dir: PathBuf::from(out_dir), offline, debug: !release, smbios_model: smbios };
    let app2 = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        build_efi(&hw, &plan, &r, &opts, |p| { let _ = app2.emit("build-progress", &p); })
    }).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    Ok(BuildDone { efi_dir: res.efi_dir.display().to_string(), report: res.report.display().to_string(), opencore: res.opencore_version, ocvalidate_ok: res.ocvalidate_ok, ocvalidate: res.ocvalidate, serial: res.smbios.serial, model: res.smbios.model })
}

#[tauri::command]
fn platform() -> String { std::env::consts::OS.into() }

#[tauri::command]
fn overview(app: AppHandle, st: State<AppState>, iso_dir: String, macos_installers: Vec<String>) -> Result<compat::Overview, String> {
    let hw = match st.profile.lock().unwrap().clone() { Some(h) => h, None => { let h = scan::scan().map_err(|e| e.to_string())?; h } };
    *st.profile.lock().unwrap() = Some(hw.clone());
    let r = rules(&app)?;
    let plan = make_plan(&hw, &r, None).map_err(|e| e.to_string())?;
    *st.plan.lock().unwrap() = Some(plan);
    compat::overview(&hw, &r, &PathBuf::from(iso_dir), &macos_installers).map_err(|e| e.to_string())
}

#[tauri::command]
fn isos(app: AppHandle, iso_dir: String) -> Result<Vec<windows::WinIso>, String> {
    let r = rules(&app)?;
    let mut v = windows::list_isos(&PathBuf::from(iso_dir), &r);
    for i in v.iter_mut() { let _ = windows::inspect_iso(i); }
    Ok(v)
}

#[tauri::command]
fn disks() -> Vec<windows::BlockDev> { windows::list_disks() }

#[tauri::command]
fn oem_key() -> Option<String> { windows::oem_key() }

#[tauri::command]
async fn win_install(app: AppHandle, options: windows::WinInstallOptions) -> Result<(), String> {
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        windows::run_install(&options, |p| { let _ = app2.emit("win-progress", &p); })
    }).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

#[tauri::command]
fn reboot() { let _ = std::process::Command::new("systemctl").arg("reboot").status(); }

/// macOS installer volumes present on the Max Boot SSD (Live: labels "Install macOS *").
#[tauri::command]
fn macos_installers() -> Vec<String> {
    let out = std::process::Command::new("lsblk").args(["-rno", "LABEL"]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let mut v = vec![];
    for l in out.lines() { let l = l.replace("\\x20", " "); if let Some(rest) = l.strip_prefix("Install macOS ") { v.push(rest.trim().to_string()); } }
    // map names → versions
    let map = [("Catalina","10.15"),("Big Sur","11"),("Monterey","12"),("Ventura","13"),("Sonoma","14"),("Sequoia","15"),("Tahoe","26")];
    v.into_iter().map(|n| map.iter().find(|(nm,_)| n.contains(nm)).map(|(_,ver)| ver.to_string()).unwrap_or(n)).collect()
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![scan_this_machine, load_profile, load_profile_json, set_macos, update_plan, save_profile, build, platform, overview, isos, disks, oem_key, win_install, reboot, macos_installers])
        .run(tauri::generate_context!())
        .expect("Max Boot ishga tushmadi");
}
