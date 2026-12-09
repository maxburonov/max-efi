//! Tauri GUI layer over maxefi-core.

use maxefi::{build::{build_efi, BuildOptions}, plan::{make_plan, Plan}, rules::Rules, scan, HardwareProfile};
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

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![scan_this_machine, load_profile, load_profile_json, set_macos, update_plan, save_profile, build, platform])
        .run(tauri::generate_context!())
        .expect("Max EFI ishga tushmadi");
}
