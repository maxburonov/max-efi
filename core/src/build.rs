//! EFI builder: Plan → EFI folder on disk.

use crate::config::{self, ConfigInput, KextEntry};
use crate::fetch::{self, Fetcher};
use crate::plan::Plan;
use crate::profile::HardwareProfile;
use crate::rules::Rules;
use crate::{report, smbios, version};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildOptions {
    pub out_dir: PathBuf, // where "EFI" will be created
    pub offline: bool,
    pub debug: bool,      // DEBUG-ish config (verbose, panic logs). First boot = true
    pub smbios_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildProgress {
    pub step: u32,
    pub total: u32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildResult {
    pub efi_dir: PathBuf,
    pub opencore_version: String,
    pub kexts: Vec<(String, String)>, // name, version tag
    pub ssdts: Vec<String>,
    pub smbios: smbios::Smbios,
    pub ocvalidate: String,
    pub ocvalidate_ok: bool,
    pub report: PathBuf,
}

pub fn build_efi(hw: &HardwareProfile, plan: &Plan, rules: &Rules, opts: &BuildOptions, mut progress: impl FnMut(BuildProgress)) -> Result<BuildResult> {
    let total = 9;
    let mut step = 0;
    let mut log_lines: Vec<String> = vec![];
    macro_rules! say { ($($a:tt)*) => {{ step += 1; let m = format!($($a)*); log_lines.push(m.clone()); progress(BuildProgress { step, total, message: m }); }} }

    let cache = crate::cache_dir();
    let mut f = Fetcher::new(cache.clone(), opts.offline)?;
    let efi = opts.out_dir.join("EFI");
    if efi.exists() { fs::remove_dir_all(&efi)?; }
    let oc = efi.join("OC");
    for d in ["BOOT", "OC/ACPI", "OC/Drivers", "OC/Kexts", "OC/Resources", "OC/Tools"] { fs::create_dir_all(efi.join(d))?; }

    // 1. OpenCore
    say!("OpenCore yuklanmoqda…");
    // DEBUG OpenCore for the first starts: it writes every step into opencore-….txt, which Max EFI reads back
    let oc_asset = rules.kexts["opencore"]["asset"].as_str().unwrap().to_string();
    let oc_asset = if opts.debug { oc_asset.replace("RELEASE", "DEBUG") } else { oc_asset };
    let (oc_zip, oc_tag) = f.fetch_release(rules.kexts["opencore"]["repo"].as_str().unwrap(), &oc_asset)?;
    let oc_dir = fetch::unzip(&oc_zip, &cache.join("x").join(format!("OpenCore-{}-{}", oc_tag, if opts.debug { "DEBUG" } else { "RELEASE" })))?;
    let x64 = oc_dir.join("X64").join("EFI");
    fs::copy(x64.join("BOOT/BOOTx64.efi"), efi.join("BOOT/BOOTx64.efi"))?;
    fs::copy(x64.join("OC/OpenCore.efi"), oc.join("OpenCore.efi"))?;
    let mut drivers: Vec<String> = crate::rules::strs(&rules.kexts["drivers"]["always"]);
    let hfs_name: String = if plan.cpu_gen == "sandy" { rules.kexts["drivers"]["hfs_legacy"].as_str().unwrap_or("HfsPlusLegacy.efi").into() } else { rules.kexts["drivers"]["hfs"].as_str().unwrap_or("HfsPlus.efi").into() };
    drivers.push(hfs_name.clone());
    if plan.legacy_bios { for d in crate::rules::strs(&rules.kexts["drivers"]["legacy_bios"]) { drivers.push(d); } }
    if plan.cpu_gen == "sandy" || plan.cpu_gen == "ivy" { for d in crate::rules::strs(&rules.kexts["drivers"]["sandy_ivy_firmware"]) { drivers.push(d); } }
    let mut final_drivers = vec![];
    for d in &drivers {
        let src = x64.join("OC/Drivers").join(d);
        if src.exists() { fs::copy(&src, oc.join("Drivers").join(d))?; final_drivers.push(d.clone()); continue; }
        if d.starts_with("HfsPlus") { continue; } // from OcBinaryData below
        log_lines.push(format!("! driver yoʻq: {}", d));
    }
    let tools = crate::rules::strs(&rules.kexts["tools"]);
    let mut final_tools = vec![];
    for t in &tools { let src = x64.join("OC/Tools").join(t); if src.exists() { fs::copy(&src, oc.join("Tools").join(t))?; final_tools.push(t.clone()); } }
    if plan.legacy_bios {
        let b = oc_dir.join("Utilities/LegacyBoot/boot");
        if b.exists() { fs::copy(&b, opts.out_dir.join("boot"))?; }
    }

    // 2. OcBinaryData (HfsPlus + Resources)
    say!("OcBinaryData (HfsPlus, picker rasmlari)…");
    let ob_zip = f.raw(rules.kexts["ocbinary"]["zip"].as_str().unwrap(), "OcBinaryData-master.zip")?;
    let ob_dir = fetch::unzip(&ob_zip, &cache.join("x").join("OcBinaryData"))?;
    let ob = ob_dir.join("OcBinaryData-master");
    let hfs = ob.join("Drivers").join(&hfs_name);
    if hfs.exists() { fs::copy(&hfs, oc.join("Drivers").join(&hfs_name))?; if !final_drivers.contains(&hfs_name) { final_drivers.push(hfs_name.clone()); } }
    if ob.join("Resources").exists() { fetch::copy_dir(&ob.join("Resources"), &oc.join("Resources"))?; }

    // 3. Kexts
    say!("Kext'lar yuklanmoqda ({} ta)…", plan.kexts.len());
    let mut kext_entries: Vec<KextEntry> = vec![];
    let mut kext_versions: Vec<(String, String)> = vec![];
    let model = opts.smbios_model.clone().unwrap_or(plan.smbios.clone());
    for k in plan.kexts.iter().filter(|k| k.enabled) {
        if k.name == "USBMap" {
            // written here for this PC's ports, nothing to download
            let map = crate::usbports::make_map(hw);
            if crate::usbports::write_kext(&map, &model, &oc.join("Kexts"))? {
                kext_entries.push(KextEntry { bundle: "USBMap.kext".into(), executable: String::new(), plist: "Contents/Info.plist".into(), comment: format!("USB xarita: {} port", map.port_count()), min_kernel: String::new(), max_kernel: String::new() });
                kext_versions.push(("USBMap".into(), "Max EFI".into()));
            }
            continue;
        }
        let rule = match rules.kext(&k.name) { Some(r) => r, None => { log_lines.push(format!("! qoida yoʻq: {}", k.name)); continue; } };
        // resolve source archive (own or parent's)
        let (src_name, src_rule) = match rule["from"].as_str() { Some(p) => (p.to_string(), rules.kext(p).unwrap()), None => (k.name.clone(), rule.clone()) };
        let repo = src_rule["repo"].as_str().unwrap_or("");
        let mut asset = src_rule["asset"].as_str().unwrap_or("").to_string();
        if src_rule["per_macos"] == true {
            let nm = src_rule["macos_names"][&plan.macos].as_str().unwrap_or("Sonoma");
            asset = asset.replace("{macos}", nm);
        }
        let (zip, tag) = match f.fetch_release(repo, &asset) { Ok(x) => x, Err(e) => { log_lines.push(format!("! {}: {}", k.name, e)); continue; } };
        let xdir = fetch::unzip(&zip, &cache.join("x").join(format!("{}-{}", src_name, tag)))?;
        // path inside archive
        let inner = if !rule["from"].is_null() { src_rule["bundled"][&k.name].as_str().unwrap_or("").to_string() } else { rule["path"].as_str().unwrap_or("").to_string() };
        if inner.contains(".kext/Contents/PlugIns/") {
            // plugin of an already-copied kext: just reference it
            let bundle = inner.clone();
            let kext_path = oc.join("Kexts").join(&bundle);
            if kext_path.exists() { kext_entries.push(entry_for(&kext_path, &bundle, &k.reason, &plan.macos, &rule)); kext_versions.push((k.name.clone(), tag)); }
            continue;
        }
        let found: Option<PathBuf> = if inner.contains('*') { fetch::find_glob(&xdir, &inner) } else { let p = xdir.join(&inner); if p.exists() { Some(p) } else { fetch::find_glob(&xdir, &format!("**/{}", inner.rsplit('/').next().unwrap())) } };
        let found = match found { Some(p) => p, None => { log_lines.push(format!("! {} arxivda topilmadi ({})", k.name, inner)); continue; } };
        let bundle = format!("{}.kext", k.name);
        let dst = oc.join("Kexts").join(&bundle);
        fetch::copy_dir(&found, &dst)?;
        kext_entries.push(entry_for(&dst, &bundle, &k.reason, &plan.macos, &rule));
        // OpenCore does not auto-load Contents/PlugIns — add each plugin after its parent
        let has_i2c = plan.kexts.iter().any(|x| x.enabled && x.name == "VoodooI2C");
        if let Ok(rd) = fs::read_dir(dst.join("Contents/PlugIns")) {
            let mut plugs: Vec<_> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".kext")).collect();
            plugs.sort_by_key(|n| if n.starts_with("VoodooInput") || n.starts_with("VoodooGPIO") || n.starts_with("VoodooI2CServices") { 0 } else { 1 });
            for pl in plugs {
                if k.name == "VoodooPS2Controller" && pl == "VoodooInput.kext" && has_i2c { continue; } // only one VoodooInput
                if k.name == "AirportBrcmFixup" { continue; } // AirPortBrcmNIC_Injector handled by its own rule
                let pb = format!("{}/Contents/PlugIns/{}", bundle, pl);
                kext_entries.push(entry_for(&dst.join("Contents/PlugIns").join(&pl), &pb, &format!("{} plugin", k.name), &plan.macos, &rule));
            }
        }
        kext_versions.push((k.name.clone(), tag));
    }

    // 4. SSDTs
    say!("SSDT'lar…");
    let base = rules.ssdt["base_url"].as_str().unwrap_or("");
    let mut ssdt_files = vec![];
    for s in plan.ssdts.iter().filter(|s| s.enabled) {
        // Written for this PC's own ACPI names when Windows told them
        if let Some((out_name, bytes)) = crate::aml::generate(&s.name, hw, &plan.cpu_gen) {
            fs::write(oc.join("ACPI").join(&out_name), bytes)?;
            log_lines.push(format!("{}: shu kompyuter uchun yozildi", out_name));
            ssdt_files.push(out_name);
            continue;
        }
        let have_acpi = !hw.acpi.is_empty();
        if have_acpi && (s.name == "SSDT-AWAC" || s.name == "SSDT-RTC0") {
            log_lines.push(format!("{}: bu kompyuterga kerak emas (AWAC yoʻq, RTC bor)", s.name));
            continue;
        }
        let r = match rules.ssdt(&s.name) { Some(r) => r, None => continue };
        let file = if hw.laptop { r["laptop_file"].as_str().or(r["file"].as_str()) } else { r["file"].as_str() };
        let file = match file { Some(f) => f, None => { log_lines.push(format!("! {} yaratilishi kerak (ssdtPRGen) — oʻtkazib yuborildi", s.name)); continue; } };
        let p = match f.raw(&format!("{}{}", base, file), file) { Ok(p) => p, Err(e) => { log_lines.push(format!("! {}: {}", s.name, e)); continue; } };
        let out_name = format!("{}.aml", s.name);
        fs::copy(&p, oc.join("ACPI").join(&out_name))?;
        ssdt_files.push(out_name);
    }

    // 5. AMD patches
    let mut amd_patches = None;
    if plan.amd_patches {
        say!("AMD Vanilla patchlar…");
        let p = f.raw(rules.kexts["amd_patches"]["url"].as_str().unwrap(), "amd_patches.plist")?;
        amd_patches = Some(amd_patch_array(&p, plan.cpu_cores)?);
    } else { say!("Intel: kernel patch kerak emas"); }

    // 6. SMBIOS
    say!("SMBIOS yaratilmoqda…");
    let model = opts.smbios_model.clone().unwrap_or(plan.smbios.clone());
    let sm = match smbios::generate(&oc_dir, &model, hw.primary_mac().as_deref()) {
        Ok(s) => s,
        Err(e) => { log_lines.push(format!("! macserial: {} — vaqtinchalik serial qoʻyildi, Ekspert rejimida almashtiring", e)); smbios::placeholder(&model, hw.primary_mac().as_deref()) }
    };

    // 7. config.plist
    say!("config.plist…");
    let sample = oc_dir.join("Docs/Sample.plist");
    let input = ConfigInput { plan, smbios: &sm, kexts: kext_entries.clone(), ssdts: ssdt_files.clone(), drivers: final_drivers.clone(), tools: final_tools.clone(), amd_patches, debug: opts.debug };
    config::generate(&sample, &input, &oc.join("config.plist"))?;

    // 8. ocvalidate
    say!("ocvalidate tekshiruvi…");
    let (ocv_out, ocv_ok) = match smbios::ocvalidate_path(&oc_dir) {
        Some(b) => {
            #[cfg(unix)]
            { use std::os::unix::fs::PermissionsExt; let _ = fs::set_permissions(&b, fs::Permissions::from_mode(0o755)); }
            match crate::quiet_cmd(&b).arg(oc.join("config.plist")).output() {
                Ok(o) => { let s = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)); (s, o.status.success()) }
                Err(e) => (format!("ocvalidate ishga tushmadi: {}", e), false),
            }
        }
        None => ("ocvalidate topilmadi".into(), false),
    };

    // 9. Report
    say!("Hisobot…");
    hw.save(&opts.out_dir.join("MaxEFI-profile.json"))?;
    fs::write(opts.out_dir.join("MaxEFI-plan.json"), serde_json::to_string_pretty(plan)?)?;
    fs::write(opts.out_dir.join("MaxEFI-BIOS.txt"), crate::bios::text(&plan.bios, "uz"))?;
    let rep = opts.out_dir.join("MaxEFI-Report.html");
    report::write_html(&rep, hw, plan, &sm, &oc_tag, &kext_versions, &ssdt_files, &ocv_out, ocv_ok, &log_lines)?;

    Ok(BuildResult { efi_dir: efi, opencore_version: oc_tag, kexts: kext_versions, ssdts: ssdt_files, smbios: sm, ocvalidate: ocv_out, ocvalidate_ok: ocv_ok, report: rep })
}

fn entry_for(kext_path: &Path, bundle: &str, comment: &str, macos: &str, rule: &serde_json::Value) -> KextEntry {
    let info = kext_path.join("Contents/Info.plist");
    let exec = plist::Value::from_file(&info).ok().and_then(|v| v.as_dictionary().and_then(|d| d.get("CFBundleExecutable")).and_then(|s| s.as_string().map(String::from)));
    let executable = match exec { Some(e) if kext_path.join("Contents/MacOS").join(&e).exists() => format!("Contents/MacOS/{}", e), _ => String::new() };
    let _ = macos;
    let min_kernel = rule["min_macos"].as_str().map(|v| format!("{}.0.0", version::kernel_of(v))).unwrap_or_default();
    let max_kernel = rule["max_macos"].as_str().map(|v| format!("{}.99.99", version::kernel_of(v))).unwrap_or_default();
    KextEntry { bundle: bundle.into(), executable, plist: "Contents/Info.plist".into(), comment: comment.into(), min_kernel, max_kernel }
}

/// AMD_Vanilla patches.plist → Kernel.Patch array with core count applied.
fn amd_patch_array(p: &Path, cores: u32) -> Result<plist::Value> {
    let v = plist::Value::from_file(p).context("AMD patches.plist")?;
    let arr = v.as_dictionary().and_then(|d| d.get("Kernel")).and_then(|k| k.as_dictionary()).and_then(|k| k.get("Patch")).and_then(|a| a.as_array()).cloned().context("Kernel.Patch yoʻq")?;
    let mut out = vec![];
    for mut e in arr {
        if let Some(d) = e.as_dictionary_mut() {
            let comment = d.get("Comment").and_then(|s| s.as_string()).unwrap_or("").to_string();
            if comment.contains("cpuid_cores_per_package") {
                if let Some(plist::Value::Data(r)) = d.get("Replace").cloned() {
                    let mut r = r;
                    // AMD_Vanilla: replace byte at index 1 (BA 08 00 00 00 → BA <cores>)
                    if comment.contains("algrey") && r.len() >= 2 { r[1] = cores as u8; }
                    if r.len() >= 2 && r[0] == 0xBA { r[1] = cores as u8; }
                    d.insert("Replace".into(), plist::Value::Data(r));
                }
            }
        }
        out.push(e);
    }
    Ok(plist::Value::Array(out))
}
