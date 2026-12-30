//! Tauri GUI layer over maxefi-core.

use maxefi::{build::{build_efi, BuildOptions}, plan::{make_plan, Plan}, recovery, rules::Rules, scan, startlog, usb, HardwareProfile};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
struct AppState {
    profile: Mutex<Option<HardwareProfile>>,
    plan: Mutex<Option<Plan>>,
    /// Output folder of the last successful build (contains EFI/)
    built: Mutex<Option<PathBuf>>,
    cancel: Arc<AtomicBool>,
    /// Booter quirks of the plan as first made, for the memory tries of the start-log fixes
    base_booter: Mutex<serde_json::Map<String, serde_json::Value>>,
    memory_try: Mutex<usize>,
}

use maxefi::applog;

/// Log an error before handing it to the window.
fn logged<T>(what: &str, r: Result<T, String>) -> Result<T, String> {
    if let Err(e) = &r { applog::write(what, &format!("XATO: {}", e)); }
    r
}

fn rules(app: &AppHandle) -> Result<Rules, String> {
    let mut cands: Vec<PathBuf> = vec![];
    if let Ok(r) = app.path().resource_dir() { cands.push(r.join("rules")); }
    cands.push(maxefi::rules_dir());
    for c in cands { if c.join("cpu.json").exists() { return Rules::load(&c).map_err(|e| e.to_string()); } }
    Err("rules papkasi topilmadi".into())
}

#[derive(Serialize)]
struct ScanResult { profile: HardwareProfile, plan: Plan }

fn set_profile(app: &AppHandle, st: &AppState, hw: HardwareProfile) -> Result<ScanResult, String> {
    let r = rules(app)?;
    let plan = make_plan(&hw, &r, None).map_err(|e| e.to_string())?;
    applog::write("scan", &format!("{} {} · {} · {} GB · GPU: {} · tavsiya: macOS {} ({}) · USB portlar: {} · ACPI: {}",
        hw.board.manufacturer, hw.board.product, hw.cpu.name, hw.memory_gb, hw.gpus.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(", "),
        plan.macos, plan.smbios, hw.usb_hosts.iter().map(|h| h.ports.len()).sum::<usize>(), hw.acpi.len()));
    *st.base_booter.lock().unwrap() = plan.booter_quirks.clone();
    *st.memory_try.lock().unwrap() = 0;
    *st.profile.lock().unwrap() = Some(hw.clone());
    *st.plan.lock().unwrap() = Some(plan.clone());
    *st.built.lock().unwrap() = None;
    Ok(ScanResult { profile: hw, plan })
}

#[tauri::command]
async fn scan_this_machine(app: AppHandle, st: State<'_, AppState>) -> Result<ScanResult, String> {
    applog::write("scan", "Tekşiruv boşlandi");
    let hw = logged("scan", tauri::async_runtime::spawn_blocking(scan::scan).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string()))?;
    logged("scan", set_profile(&app, &st, hw))
}

#[tauri::command]
fn load_profile(app: AppHandle, st: State<AppState>, path: String) -> Result<ScanResult, String> {
    let hw = HardwareProfile::load(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    set_profile(&app, &st, hw)
}

#[tauri::command]
fn set_macos(app: AppHandle, st: State<AppState>, version: String) -> Result<Plan, String> {
    let hw = st.profile.lock().unwrap().clone().ok_or("avval skaner")?;
    let r = rules(&app)?;
    let plan = make_plan(&hw, &r, Some(&version)).map_err(|e| e.to_string())?;
    applog::write("plan", &format!("macOS {} tanlandi ({})", plan.macos, plan.smbios));
    *st.base_booter.lock().unwrap() = plan.booter_quirks.clone();
    *st.memory_try.lock().unwrap() = 0;
    *st.plan.lock().unwrap() = Some(plan.clone());
    *st.built.lock().unwrap() = None;
    Ok(plan)
}

#[tauri::command]
fn update_plan(st: State<AppState>, plan: Plan) -> Result<(), String> {
    *st.plan.lock().unwrap() = Some(plan);
    *st.built.lock().unwrap() = None;
    Ok(())
}

#[tauri::command]
fn save_profile(st: State<AppState>, path: String) -> Result<(), String> {
    let hw = st.profile.lock().unwrap().clone().ok_or("avval skaner")?;
    hw.save(&PathBuf::from(path)).map_err(|e| e.to_string())
}

/// Documents\Max EFI\<board> — easy to find from Explorer.
fn out_dir(hw: &HardwareProfile, macos: &str) -> PathBuf {
    let base = dirs::document_dir().unwrap_or_else(|| ".".into()).join("Max EFI");
    let mut name: String = hw.board.product.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == ' ' { c } else { '_' }).collect();
    if name.trim().is_empty() { name = "PC".into(); }
    base.join(format!("{} - macOS {}", name.trim(), macos))
}

#[derive(Serialize, Clone)]
struct BuildDone { out_dir: String, efi_dir: String, report: String, opencore: String, ocvalidate_ok: bool, ocvalidate: String, serial: String, model: String, kexts: usize, ssdts: Vec<String>, drivers: usize }

#[tauri::command]
async fn build(app: AppHandle, st: State<'_, AppState>, release: bool, smbios: Option<String>) -> Result<BuildDone, String> {
    let hw = st.profile.lock().unwrap().clone().ok_or("avval skaner")?;
    let plan = st.plan.lock().unwrap().clone().ok_or("reja yoʻq")?;
    let r = rules(&app)?;
    let out = out_dir(&hw, &plan.macos);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let opts = BuildOptions { out_dir: out.clone(), offline: false, debug: !release, smbios_model: smbios };
    let app2 = app.clone();
    applog::write("build", &format!("EFI yiğiş: macOS {} · {} · {} · kextlar: {} · boot-args: {}", plan.macos, plan.smbios, if release { "RELEASE" } else { "DEBUG (jurnal yoqilgan)" },
        plan.kexts.iter().filter(|k| k.enabled).map(|k| k.name.as_str()).collect::<Vec<_>>().join(", "), plan.boot_args.join(" ")));
    let res = logged("build", tauri::async_runtime::spawn_blocking(move || {
        build_efi(&hw, &plan, &r, &opts, |p| { let _ = app2.emit("build-progress", &p); })
    }).await.map_err(|e| e.to_string())?.map_err(|e| format!("{:#}", e)))?;
    applog::write("build", &format!("Tayyor: OpenCore {} · ocvalidate {} · {}\n{}", res.opencore_version, if res.ocvalidate_ok { "OK" } else { "XATO" }, out.display(), res.ocvalidate));
    *st.built.lock().unwrap() = Some(out.clone());
    let drivers = std::fs::read_dir(res.efi_dir.join("OC/Drivers")).map(|d| d.count()).unwrap_or(0);
    Ok(BuildDone {
        out_dir: out.display().to_string(), efi_dir: res.efi_dir.display().to_string(), report: res.report.display().to_string(),
        opencore: res.opencore_version, ocvalidate_ok: res.ocvalidate_ok, ocvalidate: res.ocvalidate, serial: res.smbios.serial, model: res.smbios.model,
        kexts: res.kexts.len(), ssdts: res.ssdts, drivers,
    })
}

#[tauri::command]
async fn list_usb() -> Result<Vec<usb::UsbDrive>, String> {
    tauri::async_runtime::spawn_blocking(usb::list).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

#[derive(Serialize, Clone)]
struct UsbProgress { phase: String, message: String, done: u64, total: u64, speed: f64 }

#[tauri::command]
async fn write_usb(app: AppHandle, st: State<'_, AppState>, target: usb::Target, only_efi: bool, lang: String) -> Result<String, String> {
    let out = st.built.lock().unwrap().clone().ok_or("[no_efi] Avval EFI yigʻing")?;
    let (macos, bios_lines) = st.plan.lock().unwrap().as_ref().map(|p| (p.macos.clone(), p.bios.clone())).ok_or("reja yoʻq")?;
    let cancel = st.cancel.clone();
    cancel.store(false, Ordering::Relaxed);
    let app2 = app.clone();
    applog::write("usb", &format!("Fleşkaga yoziş: disk {} ({} bayt) · {} · macOS {}", target.number, target.size, if only_efi { "faqat EFI" } else { "EFI + Recovery" }, macos));
    let r = tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<String> {
        let emit = |phase: &str, message: &str, done: u64, total: u64, speed: f64| {
            if phase == "write" { applog::write("usb", message); }
            let _ = app2.emit("usb-progress", UsbProgress { phase: phase.into(), message: message.into(), done, total, speed });
        };
        // Check the stick before the long download (right stick, big enough)
        let d = usb::recheck(&target)?;
        if !only_efi && d.size < 2_000_000_000 { return Err(maxefi::uerr("usb_small", "Fleşka kamida 2 GB boʻlishi kerak")); }
        // Download first: the stick is erased only after Recovery is safely on disk.
        let rec = if only_efi { None } else {
            emit("download", "Apple serveriga ulanmoqda…", 0, 0, 0.0);
            Some(recovery::fetch(&macos, &cancel, &mut |p| emit("download", &p.file, p.done, p.total, p.speed))?)
        };
        if cancel.load(Ordering::Relaxed) { return Err(maxefi::uerr("cancelled", "Bekor qilindi")); }
        let bios = maxefi::bios::text(&bios_lines, &lang);
        let job = usb::WriteJob {
            target,
            mode: if only_efi { usb::Mode::EfiOnly } else { usb::Mode::Full },
            efi_dir: &out.join("EFI"),
            recovery_dir: rec.as_deref(),
            extra: vec![("MaxEFI-BIOS.txt".into(), bios)],
        };
        let root = usb::write(&job, |m| emit("write", m, 0, 0, 0.0))?;
        emit("done", "", 0, 0, 0.0);
        Ok(root.display().to_string())
    }).await.map_err(|e| e.to_string())?.map_err(|e| format!("{:#}", e));
    if let Ok(root) = &r { applog::write("usb", &format!("Tayyor: {}", root)); }
    logged("usb", r)
}

// ── Logs ────────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct AppLog { path: String, text: String }

#[tauri::command]
fn app_log() -> AppLog { AppLog { path: applog::path().display().to_string(), text: applog::tail(400) } }

/// Errors the window shows (things that never reach Rust) also go into the journal.
#[tauri::command]
fn log_note(what: String, text: String) { applog::write(&what.chars().take(16).collect::<String>(), &text.chars().take(4000).collect::<String>()); }

#[tauri::command]
fn open_log_folder() -> Result<(), String> {
    let d = applog::dir();
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    #[cfg(windows)] { let _ = maxefi::quiet_cmd("explorer.exe").arg(&d).spawn(); }
    #[cfg(target_os = "macos")] { let _ = std::process::Command::new("open").arg(&d).spawn(); }
    Ok(())
}

/// OpenCore's start logs and macOS crash reports on every stick (or in a chosen folder).
#[tauri::command]
async fn find_boot_logs(folder: Option<String>) -> Result<Vec<startlog::LogFile>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let roots = match folder { Some(f) => vec![std::path::PathBuf::from(f)], None => startlog::drive_roots() };
        startlog::find(&roots)
    }).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn read_boot_log(path: String) -> Result<startlog::Diagnosis, String> {
    let r = tauri::async_runtime::spawn_blocking(move || startlog::diagnose_file(&path)).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string());
    if let Ok(d) = &r {
        applog::write("bootlog", &format!("{} · bosqiç {:?} · sabablar: {}", d.file, d.stage, d.causes.iter().map(|c| c.id.as_str()).collect::<Vec<_>>().join(", ")));
    }
    logged("bootlog", r)
}

/// Change the plan for a found cause. The window rebuilds afterwards.
#[tauri::command]
fn apply_boot_fix(app: AppHandle, st: State<AppState>, fix: String) -> Result<Plan, String> {
    let r = rules(&app)?;
    let mut guard = st.plan.lock().unwrap();
    let plan = guard.as_mut().ok_or("reja yoʻq")?;
    let base = st.base_booter.lock().unwrap().clone();
    let mut tries = st.memory_try.lock().unwrap();
    let changed = logged("fix", startlog::apply_fix(plan, &r, &fix, &base, *tries).map_err(|e| e.to_string()))?;
    if fix == "memory" { *tries += 1; }
    applog::write("fix", &format!("Tuzatiş {} ({})", fix, if changed { "reja özgardi" } else { "faqat qayta yiğiş" }));
    *st.built.lock().unwrap() = None;
    Ok(plan.clone())
}

#[tauri::command]
fn cancel(st: State<AppState>) { st.cancel.store(true, Ordering::Relaxed); }

/// %APPDATA%\MaxEFI\Backgrounds — user images named 1015/11/12/13/14/15/26 (.jpg/.png/.webp)
fn backgrounds_dir() -> PathBuf { dirs::data_dir().unwrap_or_else(|| ".".into()).join("MaxEFI").join("Backgrounds") }

#[derive(Serialize)]
struct Backgrounds { dir: String, images: BTreeMap<String, String> }

#[tauri::command]
async fn backgrounds() -> Result<Backgrounds, String> {
    tauri::async_runtime::spawn_blocking(load_backgrounds).await.map_err(|e| e.to_string())
}

fn load_backgrounds() -> Backgrounds {
    use base64::Engine;
    let dir = backgrounds_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut images = BTreeMap::new();
    for key in ["1015", "11", "12", "13", "14", "15", "26"] {
        for (ext, mime) in [("jpg", "image/jpeg"), ("jpeg", "image/jpeg"), ("png", "image/png"), ("webp", "image/webp")] {
            let p = dir.join(format!("{}.{}", key, ext));
            if let Ok(b) = std::fs::read(&p) {
                if b.len() < 8_000_000 { images.insert(key.to_string(), format!("data:{};base64,{}", mime, base64::engine::general_purpose::STANDARD.encode(b))); }
                break;
            }
        }
    }
    Backgrounds { dir: dir.display().to_string(), images }
}

#[derive(Serialize)]
struct UsbView { map: maxefi::usbports::UsbMap, hosts: Vec<maxefi::profile::UsbHost> }

/// The USB map that the build writes, plus the ports as Windows sees them now (re-read each call).
#[tauri::command]
async fn usb_ports(st: State<'_, AppState>) -> Result<UsbView, String> {
    let hw = st.profile.lock().unwrap().clone().ok_or("avval skaner")?;
    let live = tauri::async_runtime::spawn_blocking(maxefi::usbports::read).await.map_err(|e| e.to_string())?;
    let map = maxefi::usbports::make_map(&hw);
    Ok(UsbView { map, hosts: if live.is_empty() { hw.usb_hosts } else { live } })
}

#[tauri::command]
fn save_text(path: String, text: String) -> Result<(), String> { std::fs::write(path, text).map_err(|e| e.to_string()) }

#[tauri::command]
fn platform() -> String { std::env::consts::OS.into() }

/// BIOS checklist of the current plan in the UI language.
#[tauri::command]
fn bios_list(st: State<AppState>, lang: String) -> Vec<String> {
    st.plan.lock().unwrap().as_ref().map(|p| p.bios.iter().map(|l| maxefi::bios::translate(l, &lang)).collect()).unwrap_or_default()
}

#[derive(Serialize)]
struct AppInfo { version: String, cache_dir: String, cache_mb: f64, efi_dir: String, backgrounds_dir: String }

fn dir_size(p: &std::path::Path) -> u64 {
    std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| {
        let m = e.metadata().ok();
        if m.as_ref().map(|m| m.is_dir()).unwrap_or(false) { dir_size(&e.path()) } else { m.map(|m| m.len()).unwrap_or(0) }
    }).sum()).unwrap_or(0)
}

#[tauri::command]
async fn app_info(app: AppHandle) -> AppInfo {
    let cache = maxefi::cache_dir();
    let c2 = cache.clone();
    let size = tauri::async_runtime::spawn_blocking(move || dir_size(&c2)).await.unwrap_or(0);
    AppInfo {
        version: app.package_info().version.to_string(),
        cache_dir: cache.display().to_string(),
        cache_mb: (size as f64 / 1e6 * 10.0).round() / 10.0,
        efi_dir: dirs::document_dir().unwrap_or_else(|| ".".into()).join("Max EFI").display().to_string(),
        backgrounds_dir: backgrounds_dir().display().to_string(),
    }
}

/// Deletes downloaded OpenCore, drivers and Recovery images; they are fetched again when needed.
#[tauri::command]
async fn clear_cache() -> Result<(), String> {
    let c = maxefi::cache_dir();
    tauri::async_runtime::spawn_blocking(move || { if c.exists() { std::fs::remove_dir_all(&c) } else { Ok(()) } })
        .await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![scan_this_machine, load_profile, set_macos, update_plan, save_profile, build, list_usb, write_usb, cancel, backgrounds, platform, bios_list, app_info, clear_cache, save_text, usb_ports, app_log, log_note, open_log_folder, find_boot_logs, read_boot_log, apply_boot_fix])
        .run(tauri::generate_context!())
        .expect("Max EFI ishga tushmadi");
}
