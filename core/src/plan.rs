//! Rules engine: HardwareProfile + Rules → Plan.

use crate::profile::HardwareProfile;
use crate::rules::{strs, Rules};
use crate::version;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Status { Ok, Warn, Bad, Info }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompatItem {
    pub category: String, // cpu, board, gpu, audio, ethernet, wifi, bluetooth, storage, bios
    pub name: String,
    pub status: Status,
    pub badge: String,  // short label shown in the pill
    pub detail: String, // longer explanation
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacOsOption {
    pub version: String,
    pub name: String,
    pub status: Status, // Ok native, Warn needs root patch, Bad unsupported
    pub note: String,
    pub root_patches: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KextChoice {
    pub name: String,
    pub reason: String,
    pub enabled: bool,
    pub order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SsdtChoice {
    pub name: String,
    pub reason: String,
    pub enabled: bool,
    /// Needs to be generated (SSDT-PM) rather than downloaded
    pub generate: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Plan {
    pub cpu_gen: String,
    pub cpu_gen_name: String,
    pub laptop: bool,
    pub macos: String, // chosen target
    pub macos_options: Vec<MacOsOption>,
    pub smbios: String,
    pub kexts: Vec<KextChoice>,
    pub ssdts: Vec<SsdtChoice>,
    pub boot_args: Vec<String>,
    /// DevicePath → { key: hex-data-string }
    pub device_properties: BTreeMap<String, BTreeMap<String, String>>,
    pub booter_quirks: Map<String, Value>,
    pub kernel_quirks: Map<String, Value>,
    pub uefi_quirks: Map<String, Value>,
    pub amd_patches: bool,
    pub cpu_cores: u32,
    pub audio_layout: Option<i64>,
    pub audio_device_path: Option<String>,
    pub igpu_device_path: Option<String>,
    pub secure_boot_model: String, // "Default" | "Disabled"
    pub csr_active_config: String, // hex "00000000" | "03080000"
    pub root_patches: Vec<String>,
    pub compat: Vec<CompatItem>,
    pub score: u8,
    pub warnings: Vec<String>,
    pub bios: Vec<String>, // BIOS settings to change
    pub legacy_bios: bool,
    pub needs_duet: bool,
}

fn push(c: &mut Vec<CompatItem>, cat: &str, name: &str, st: Status, badge: &str, detail: &str) {
    c.push(CompatItem { category: cat.into(), name: name.into(), status: st, badge: badge.into(), detail: detail.into() });
}

/// `target` = requested macOS version or None for "best".
pub fn make_plan(hw: &HardwareProfile, rules: &Rules, target: Option<&str>) -> Result<Plan> {
    let mut plan = Plan::default();
    let mut compat = vec![];
    let mut warnings = vec![];
    let mut root: Vec<String> = vec![];
    let mut kexts: Vec<KextChoice> = vec![];
    let mut boot_args: Vec<String> = vec![];
    plan.laptop = hw.laptop;
    plan.cpu_cores = hw.cpu.cores;

    // -------- CPU
    let gen = rules.cpu_gen(&hw.cpu.vendor, hw.cpu.model, hw.cpu.stepping, &hw.chipset);
    let gen = match gen {
        Some(g) => g,
        None => {
            let note = rules.unsupported_cpu_note(hw.cpu.model).unwrap_or_else(|| "Bu protsessor avlodi qoidalar bazasida yoʻq".into());
            push(&mut compat, "cpu", &hw.cpu.name, Status::Bad, "Mos emas", &note);
            plan.compat = compat; plan.score = 0; plan.warnings = vec![note];
            return Ok(plan);
        }
    };
    plan.cpu_gen = gen["id"].as_str().unwrap_or("").into();
    plan.cpu_gen_name = gen["name"].as_str().unwrap_or("").into();
    plan.amd_patches = gen["amd_patches"] == true;
    let max_native = gen["max_native"].as_str().unwrap_or("12").to_string();
    let max_patched = gen["max_patched"].as_str().unwrap_or("26").to_string();
    let min_macos = gen["min_macos"].as_str().unwrap_or("10.15").to_string();
    push(&mut compat, "cpu", &hw.cpu.name, Status::Ok, "Mos", &format!("{} · {} yadro / {} oqim", plan.cpu_gen_name, hw.cpu.cores, hw.cpu.threads));

    // -------- Board / BIOS
    let board_name = format!("{} {}", hw.board.manufacturer, hw.board.product).trim().to_string();
    if hw.board.uefi {
        push(&mut compat, "board", &board_name, Status::Ok, "UEFI", &format!("Chipset {} · BIOS {} ({})", hw.chipset, hw.board.bios_version, hw.board.bios_date));
    } else {
        plan.legacy_bios = true;
        plan.needs_duet = true;
        push(&mut compat, "board", &board_name, Status::Warn, "Legacy BIOS", "UEFI yoʻq — OpenCore DUET (BOOTx64 → boot) ishlatiladi. BIOS'da UEFI boʻlsa yoqing");
        warnings.push("Legacy BIOS: OpenDuet yuklovchi qoʻshiladi. Iloji boʻlsa BIOS'da UEFI rejimini yoqing".into());
    }
    if !hw.has_avx2() {
        warnings.push("CPU'da AVX2 yoʻq — macOS 13+ uchun CryptexFixup kerak (avtomatik qoʻshildi)".into());
    }
    push(&mut compat, "memory", &format!("{} GB", hw.memory_gb), if hw.memory_gb >= 8.0 { Status::Ok } else { Status::Warn }, if hw.memory_gb >= 8.0 { "Mos" } else { "Kam" }, "macOS uchun kamida 8 GB tavsiya");

    // -------- GPU
    let mut igpu: Option<Value> = None;
    let mut dgpu_ok = false;
    let mut dgpu_unsupported: Vec<String> = vec![]; // device paths of dGPUs macOS can't drive
    let mut spoofs: Vec<(String, String)> = vec![]; // (device path, device-id data)
    let mut dgpu_patched = false;
    let mut gpu_root_from: Option<String> = None; // earliest version that needs root patch for *any* used GPU
    let mut gpu_native_max: Option<String> = None;
    for g in &hw.gpus {
        match g.vendor.as_str() {
            "8086" => {
                if let Some(r) = rules.intel_igpu(&g.device) {
                    let name = r["name"].as_str().unwrap_or("Intel iGPU");
                    if r["unsupported"] == true {
                        push(&mut compat, "gpu", name, Status::Bad, "Mos emas", &strs(&r["notes"]).join(". "));
                    } else {
                        let rp = r["root_patch_from"].as_str().map(String::from);
                        let badge = match &rp { Some(v) => format!("Root patch kerak ({}+)", v), None => "Native".into() };
                        push(&mut compat, "gpu", name, if rp.is_some() { Status::Warn } else { Status::Ok }, &badge, &strs(&r["notes"]).join(". "));
                        if r["metal"] == false { warnings.push(format!("{}: Metal yoʻq — macOS 11+ juda sekin, dGPU tavsiya", name)); }
                        plan.igpu_device_path = Some(g.device_path());
                        igpu = Some(r);
                    }
                } else {
                    push(&mut compat, "gpu", &format!("Intel {} ({})", g.name, g.device), Status::Warn, "Nomaʼlum", "Qoidalar bazasida yoʻq — WhateverGreen bilan sinab koʻring");
                }
            }
            "1002" => {
                if let Some(r) = rules.amd_gpu(&g.device) {
                    let name = r["name"].as_str().unwrap_or("AMD GPU");
                    if r["unsupported"] == true {
                        push(&mut compat, "gpu", name, Status::Bad, "Mos emas", &strs(&r["notes"]).join(". "));
                        dgpu_unsupported.push(g.device_path());
                    } else {
                        let rp = r["root_patch_from"].as_str().map(String::from);
                        push(&mut compat, "gpu", name, if rp.is_some() { Status::Warn } else { Status::Ok }, &rp.as_ref().map(|v| format!("Root patch ({}+)", v)).unwrap_or("Native".into()), &strs(&r["notes"]).join(". "));
                        if let Some(sp) = r["spoof_device_id"].as_str() { spoofs.push((g.device_path(), sp.into())); }
                        for a in strs(&r["boot_args"]) { if !boot_args.contains(&a) { boot_args.push(a); } }
                        if rp.is_some() { dgpu_patched = true; gpu_root_from = min_ver(gpu_root_from, rp); if let Some(m) = r["max_native"].as_str() { gpu_native_max = min_ver(gpu_native_max, Some(m.into())); } } else { dgpu_ok = true; }
                    }
                } else {
                    push(&mut compat, "gpu", &format!("AMD {} ({})", g.name, g.device), Status::Warn, "Nomaʼlum", "Qoidalar bazasida yoʻq — Polaris/Vega/Navi boʻlsa native boʻlishi mumkin");
                }
            }
            "10DE" => {
                if let Some(r) = rules.nvidia_gpu(&g.device) {
                    let name = r["name"].as_str().unwrap_or("NVIDIA GPU");
                    if r["unsupported"] == true {
                        push(&mut compat, "gpu", name, Status::Bad, "Mos emas", &strs(&r["notes"]).join(". "));
                        warnings.push(format!("{}: macOS'da ishlamaydi — iGPU'ni BIOS'da yoqing yoki AMD kartaga oʻting", name));
                        dgpu_unsupported.push(g.device_path());
                    } else {
                        let rp = r["root_patch_from"].as_str().map(String::from);
                        push(&mut compat, "gpu", name, Status::Warn, &rp.as_ref().map(|v| format!("Root patch ({}+)", v)).unwrap_or("Native".into()), &strs(&r["notes"]).join(". "));
                        dgpu_patched = true; gpu_root_from = min_ver(gpu_root_from, rp);
                        if let Some(m) = r["max_native"].as_str() { gpu_native_max = min_ver(gpu_native_max, Some(m.into())); }
                    }
                } else {
                    push(&mut compat, "gpu", &format!("NVIDIA {} ({})", g.name, g.device), Status::Bad, "Mos emas", "Yangi NVIDIA kartalar macOS'da ishlamaydi");
                    dgpu_unsupported.push(g.device_path());
                }
            }
            _ => push(&mut compat, "gpu", &g.name, Status::Warn, "Nomaʼlum", ""),
        }
    }
    if hw.gpus.is_empty() {
        push(&mut compat, "gpu", "GPU topilmadi", Status::Bad, "Yoʻq", "Hech qanday videokarta aniqlanmadi");
    }

    // -------- Audio
    let mut audio_layout = None;
    let mut audio_name = String::new();
    for id in &hw.audio_codecs {
        if let Some(c) = rules.codec(id) {
            if c["skip"] == true { continue; }
            let l = c["layouts"].as_array().and_then(|a| a.first()).and_then(|x| x.as_i64());
            audio_name = c["name"].as_str().unwrap_or(id).into();
            audio_layout = l;
            break;
        }
    }
    if let Some(l) = audio_layout {
        push(&mut compat, "audio", &audio_name, Status::Ok, &format!("AppleALC layout {}", l), "Ovoz chiqmasa Ekspert rejimida boshqa layout-id sinab koʻring");
    } else if let Some(id) = hw.audio_codecs.first() {
        push(&mut compat, "audio", id, Status::Warn, "Nomaʼlum codec", "AppleALC roʻyxatida yoʻq — layout 1 bilan sinab koʻriladi");
        audio_layout = Some(rules.audio["default_layout_if_unknown"].as_i64().unwrap_or(1));
    } else if !hw.audio_controllers.is_empty() {
        push(&mut compat, "audio", "HDA kontroller", Status::Warn, "Codec aniqlanmadi", "Live rejimida codec oʻqilmadi — layout 1 sinab koʻriladi");
        audio_layout = Some(1);
    }
    plan.audio_layout = audio_layout;
    let hdmi_ctrl = ["0C0C", "0A0C", "0D0C", "160C"];
    plan.audio_device_path = hw.audio_controllers.iter()
        .filter(|a| (a.vendor == "8086" || a.vendor == "1022") && !hdmi_ctrl.contains(&a.device.as_str()))
        .min_by_key(|a| if a.addr.ends_with("1b.0") || a.addr.ends_with("1f.3") { 0 } else { 1 })
        .map(|a| a.device_path());

    // -------- Ethernet
    for e in &hw.ethernet {
        match rules.ethernet(&e.vendor, &e.device) {
            Some(r) => {
                let name = r["name"].as_str().unwrap_or(&e.name);
                let k = r["kext"].as_str();
                push(&mut compat, "ethernet", name, if r["weak"] == true { Status::Warn } else { Status::Ok }, k.unwrap_or("Native"), &strs(&r["notes"]).join(". "));
                if let Some(sp) = r["spoof_device_id"].as_str() { spoofs.push((e.device_path(), sp.into())); }
                if let Some(k) = k { add_kext(&mut kexts, rules, k, &format!("Ethernet: {}", name)); }
            }
            None => push(&mut compat, "ethernet", &format!("{} ({}:{})", e.name, e.vendor, e.device), Status::Warn, "Nomaʼlum", "Driver topilmadi — USB Ethernet adapter kerak boʻlishi mumkin"),
        }
    }

    // -------- Wi-Fi
    let mut wifi_root: Option<String> = None;
    for w in &hw.wifi {
        match rules.wifi(&w.vendor, &w.device) {
            Some(r) => {
                let name = r["name"].as_str().unwrap_or(&w.name);
                if r["unsupported"] == true {
                    push(&mut compat, "wifi", name, Status::Bad, "Mos emas", &strs(&r["notes"]).join(". "));
                } else {
                    let k = r["kext"].as_str();
                    let rp = r["root_patch_from"].as_str().map(String::from);
                    let cont = r["continuity"] == true;
                    let badge = format!("{}{}", k.unwrap_or("Native"), if cont { "" } else { " · AirDrop yoʻq" });
                    push(&mut compat, "wifi", name, if rp.is_some() || !cont { Status::Warn } else { Status::Ok }, &badge, &strs(&r["notes"]).join(". "));
                    if let Some(k) = k { add_kext(&mut kexts, rules, k, &format!("Wi-Fi: {}", name)); }
                    if rp.is_some() { wifi_root = min_ver(wifi_root, rp); }
                }
            }
            None => push(&mut compat, "wifi", &format!("{} ({}:{})", w.name, w.vendor, w.device), Status::Warn, "Nomaʼlum", "Qoidalar bazasida yoʻq"),
        }
    }

    // -------- Bluetooth
    for b in &hw.bluetooth {
        match rules.bluetooth(&b.vendor, &b.device) {
            Some(r) => {
                let name = r["name"].as_str().unwrap_or(&b.name);
                let ks = strs(&r["kexts"]);
                push(&mut compat, "bluetooth", name, if r["weak"] == true { Status::Warn } else { Status::Ok }, &ks.first().cloned().unwrap_or("Native".into()), &strs(&r["notes"]).join(". "));
                for k in ks { add_kext(&mut kexts, rules, &k, &format!("Bluetooth: {}", name)); }
            }
            None => push(&mut compat, "bluetooth", &format!("{} ({}:{})", b.name, b.vendor, b.device), Status::Warn, "Nomaʼlum", ""),
        }
    }

    // -------- Storage
    for d in &hw.storage {
        if d.removable { continue; }
        let m = d.model.to_uppercase();
        let bad_nvme = m.contains("PM981") || m.contains("PM991") || m.contains("SN520") || m.contains("PM951") || m.contains("600P") || m.contains("660P") || m.contains("INTEL SSDPEK");
        let st = if bad_nvme { Status::Bad } else { Status::Ok };
        push(&mut compat, "storage", &format!("{} {} GB", if d.model.is_empty() { d.name.clone() } else { d.model.clone() }, d.size_gb), st.clone(), if bad_nvme { "Mos emas" } else if d.nvme { "NVMe" } else { "SATA" }, if bad_nvme { "Bu NVMe macOS'da ishlamaydi (kernel panic) — boshqa disk kerak" } else if d.has_windows { "Windows bor — dual boot mumkin" } else { "" });
        if bad_nvme { warnings.push(format!("{}: macOS'da ishlamaydigan NVMe", d.model)); }
    }

    // -------- USB ports
    let usb_map = crate::usbports::make_map(hw);
    if !usb_map.is_empty() {
        let n = usb_map.port_count();
        let cut: usize = usb_map.controllers.iter().map(|c| c.left_out.len()).sum();
        let name = format!("{} ta port, {} ta kontroller", n, usb_map.controllers.len());
        if cut > 0 {
            push(&mut compat, "usb", &name, Status::Ok, "Xarita tuziladi", &format!("macOS bitta kontrollerda 15 tadan koʻp portni ishlatmaydi. {} ta port xaritaga kirmadi (asosan USB3 rozetkalarning USB2 yarmi) — bu rozetkalar USB3 tezligida ishlaydi.", cut));
        } else {
            push(&mut compat, "usb", &name, Status::Ok, "Xarita tuziladi", "Har bir rozetka va ichki qurilmalar (Bluetooth) shu kompyuter uchun xaritaga yoziladi.");
        }
    }

    // -------- macOS options
    let user_igpu_only = !dgpu_ok && !dgpu_patched;
    let igpu_root_from = igpu.as_ref().and_then(|r| r["root_patch_from"].as_str().map(String::from));
    let igpu_metal = igpu.as_ref().map(|r| r["metal"] != false).unwrap_or(true);
    let mut options = vec![];
    for m in version::all() {
        let v = &m.version;
        if version::key(v) < version::key(&min_macos) { continue; }
        let mut status = Status::Ok;
        let mut notes = vec![];
        let mut rps = vec![];
        if version::gt(v, &max_patched) { continue; }
        if version::gt(v, &max_native) {
            // CPU itself unsupported natively → SMBIOS spoof + possibly patches
            notes.push(format!("{} rasman {}gacha; {} da SMBIOS spoof", plan.cpu_gen_name, max_native, m.name));
            status = Status::Warn;
        }
        if (plan.cpu_gen == "sandy" || plan.cpu_gen == "ivy") && version::ge(v, "13") { status = Status::Warn; rps.push("CPU quvvat boshqaruvi (AppleIntelCPUPowerManagement, OCLP)".to_string()); }
        // GPU
        if user_igpu_only {
            if let Some(rp) = &igpu_root_from {
                if version::ge(v, rp) {
                    if !igpu_metal { status = Status::Bad; notes.push("iGPU Metal'siz — bu versiyada amalda ishlamaydi".into()); }
                    else { status = Status::Warn; rps.push("iGPU grafika (OCLP)".to_string()); }
                }
            }
        } else if dgpu_patched && !dgpu_ok {
            if let Some(rp) = &gpu_root_from { if version::ge(v, rp) { status = Status::Warn; rps.push("dGPU grafika (OCLP)".into()); } }
        }
        // iGPU present alongside native dGPU: still note
        if dgpu_ok { if let Some(rp) = &igpu_root_from { if version::ge(v, rp) { notes.push("iGPU bu versiyada patchsiz — dGPU ishlatiladi, iGPU headless".into()); } } }
        if let Some(rp) = &wifi_root { if version::ge(v, rp) { if status == Status::Ok { status = Status::Warn; } rps.push("Wi-Fi (Broadcom) root patch".into()); } }
        if !hw.has_avx2() && version::ge(v, "13") { notes.push("AVX2 yoʻq → CryptexFixup".into()); }
        let note = if rps.is_empty() && notes.is_empty() { "Native, patchsiz".into() } else { [rps.clone(), notes].concat().join(" · ") };
        options.push(MacOsOption { version: v.clone(), name: m.name.clone(), status, note, root_patches: rps });
    }
    plan.macos_options = options.clone();

    // choose target
    let chosen = match target {
        Some(t) if options.iter().any(|o| o.version == t) => t.to_string(),
        _ => {
            // newest that is Ok, else newest Warn
            options.iter().rev().find(|o| o.status == Status::Ok).or_else(|| options.iter().rev().find(|o| o.status == Status::Warn)).map(|o| o.version.clone()).unwrap_or("13".into())
        }
    };
    plan.macos = chosen.clone();
    if let Some(o) = options.iter().find(|o| o.version == chosen) { root = o.root_patches.clone(); }

    // -------- SMBIOS
    let ff = if hw.laptop { "laptop" } else if hw.chipset.starts_with('X') && hw.chipset.len() >= 3 { "hedt" } else { "desktop" };
    let mut smbios = gen["smbios"][ff].as_str().unwrap_or("iMac15,1").to_string();
    let keep_native_smbios = plan.cpu_gen == "sandy" || plan.cpu_gen == "ivy";
    if version::gt(&chosen, &max_native) && keep_native_smbios {
        warnings.push(format!("{} macOS {} da rasman yoʻq — OCLP usuli: asl SMBIOS {} + -no_compat_check + revpatch=sbvmm", plan.cpu_gen_name, chosen, smbios));
    } else if version::gt(&chosen, &max_native) {
        // CPU not officially supported on this macOS → spoof a model Apple still supports there
        smbios = if hw.laptop {
            if version::ge(&chosen, "26") { "MacBookPro16,1" } else if version::ge(&chosen, "14") { "MacBookPro15,2" } else { "MacBookPro14,1" }
        } else if dgpu_ok {
            "MacPro7,1"
        } else if version::ge(&chosen, "26") { "iMac20,1" } else if version::ge(&chosen, "14") { "iMac19,1" } else { "iMac18,3" }.to_string();
        warnings.push(format!("{} macOS {} da rasman yoʻq — SMBIOS {} + RestrictEvents + -no_compat_check bilan", plan.cpu_gen_name, chosen, smbios));
    }
    if plan.cpu_gen == "haswell-e" && version::ge(&chosen, "12") { smbios = "MacPro7,1".into(); }
    plan.smbios = smbios;

    // -------- Kexts (base)
    add_kext(&mut kexts, rules, "Lilu", "Asosiy patch framework");
    add_kext(&mut kexts, rules, "VirtualSMC", "SMC emulyatsiya");
    if hw.laptop { add_kext(&mut kexts, rules, "SMCBatteryManager", "Noutbuk batareya"); } else {
        if !plan.amd_patches { add_kext(&mut kexts, rules, "SMCProcessor", "CPU harorat"); }
        add_kext(&mut kexts, rules, "SMCSuperIO", "Fan/sensor");
    }
    add_kext(&mut kexts, rules, "WhateverGreen", "Grafika patchlar");
    if audio_layout.is_some() { add_kext(&mut kexts, rules, "AppleALC", "Ovoz"); }
    add_kext(&mut kexts, rules, "RestrictEvents", "SMBIOS/yangilanish ogohlantirishlarini yashirish");
    for k in strs(&gen["extra_kexts"]) { add_kext(&mut kexts, rules, &k, "CPU avlodi uchun"); }
    if hw.has_nvme() { add_kext(&mut kexts, rules, "NVMeFix", "NVMe quvvat boshqaruvi"); }
    if !hw.has_avx2() && version::ge(&chosen, "13") { add_kext(&mut kexts, rules, "CryptexFixup", "AVX2 yoʻq (macOS 13+)"); }
    if hw.usb_hosts.iter().any(|h| h.kind == "xhci" && !h.ports.is_empty()) {
        kexts.push(KextChoice { name: "USBMap".into(), reason: "USB port xaritasi — shu kompyuter uchun yozilgan".into(), enabled: true, order: 90 });
    } else {
        add_kext(&mut kexts, rules, "USBToolBox", "USB port xaritasi");
    }
    if hw.laptop {
        add_kext(&mut kexts, rules, "VoodooPS2Controller", "Klaviatura/touchpad (PS2)");
        add_kext(&mut kexts, rules, "VoodooI2C", "I2C touchpad");
        add_kext(&mut kexts, rules, "VoodooI2CHID", "I2C touchpad HID");
        add_kext(&mut kexts, rules, "ECEnabler", "Batareya (EC)");
        add_kext(&mut kexts, rules, "BrightnessKeys", "Yorqinlik tugmalari");
    }
    if plan.amd_patches {
        add_kext(&mut kexts, rules, "AMDRyzenCPUPowerManagement", "AMD CPU PM");
        add_kext(&mut kexts, rules, "SMCAMDProcessor", "AMD CPU sensor");
    }
    if kexts.iter().any(|k| k.name == "AirportItlwm") {
        if version::ge(&chosen, "14") {
            kexts.retain(|k| k.name != "AirportItlwm");
            add_kext(&mut kexts, rules, "itlwm", "Intel Wi-Fi (macOS 14+: itlwm + HeliPort ilovasi)");
            warnings.push("Intel Wi-Fi macOS 14+: itlwm ishlatiladi — Wi-Fi'ga ulanish uchun HeliPort ilovasini oʻrnating".into());
        } else { kexts.retain(|k| k.name != "itlwm"); }
    }
    // macOS version gating of bundled BT kexts
    kexts.retain(|k| {
        let r = rules.kext(&k.name).unwrap_or(Value::Null);
        let min = r["min_macos"].as_str(); let max = r["max_macos"].as_str();
        min.map(|m| version::ge(&chosen, m)).unwrap_or(true) && max.map(|m| version::le(&chosen, m)).unwrap_or(true)
    });
    // AirportItlwm vs itlwm: both exist in rules; prefer AirportItlwm (native UI)
    kexts.sort_by_key(|k| k.order);
    plan.kexts = kexts;

    // -------- SSDTs
    let mut ssdts = vec![];
    for s in strs(&gen["ssdt"]) {
        let r = rules.ssdt(&s).unwrap_or(Value::Null);
        // chipset-gated
        if let Some(cs) = r["chipset"].as_array() {
            if !cs.iter().any(|c| c.as_str().map(|c| hw.chipset.eq_ignore_ascii_case(c)).unwrap_or(false)) && !hw.chipset.is_empty() {
                // unknown or non-matching chipset: keep AWAC (harmless with fallback), drop PMC/RHUB if chipset doesn't match
                if s == "SSDT-PMC" || s == "SSDT-RHUB" || s == "SSDT-CPUR" { continue; }
            }
        }
        if s == "SSDT-PM" {
            // XCPM plugin-type=1 only makes sense on 12.3+ (Ventura+ here) for Sandy/Ivy; otherwise rely on AppleCpuPmCfgLock + native ACPI_SMC_PlatformPlugin
            if version::ge(&chosen, "13") { ssdts.push(SsdtChoice { name: "SSDT-PLUG".into(), reason: "Sandy/Ivy 13+: XCPM (plugin-type)".into(), enabled: true, generate: false }); }
            continue;
        }
        ssdts.push(SsdtChoice { name: s.clone(), reason: r["desc"].as_str().unwrap_or("").into(), enabled: true, generate: r["generate"] == true });
    }
    if hw.laptop {
        ssdts.push(SsdtChoice { name: "SSDT-PNLF".into(), reason: "Ekran yorqinligi".into(), enabled: true, generate: false });
        ssdts.push(SsdtChoice { name: "SSDT-XOSI".into(), reason: "_OSI → Windows (I2C)".into(), enabled: true, generate: false });
    }
    plan.ssdts = ssdts;

    // -------- Quirks
    plan.booter_quirks = gen["booter"].as_object().cloned().unwrap_or_default();
    plan.kernel_quirks = gen["kernel"].as_object().cloned().unwrap_or_default();
    plan.uefi_quirks = gen["uefi"].as_object().cloned().unwrap_or_default();
    plan.uefi_quirks.remove("ProtocolOverrides");
    let chip = hw.chipset.to_uppercase();
    if plan.cpu_gen == "coffeelake" && chip.contains("Z390") { plan.booter_quirks.insert("ProtectUefiServices".into(), Value::Bool(true)); }
    if plan.amd_patches && (chip.contains("B550") || chip.contains("A520") || chip.contains("TRX40")) { plan.booter_quirks.insert("SetupVirtualMap".into(), Value::Bool(false)); }
    for a in strs(&gen["boot_args"]) { if !boot_args.contains(&a) { boot_args.push(a); } }
    if let Some(l) = audio_layout { boot_args.push(format!("alcid={}", l)); }
    // keepsyms + debug for first boot
    boot_args.push("-v".into()); boot_args.push("keepsyms=1".into()); boot_args.push("debug=0x100".into());
    if version::gt(&chosen, &max_native) && !boot_args.contains(&"-no_compat_check".to_string()) { boot_args.push("-no_compat_check".into()); }
    if version::gt(&chosen, &max_native) && keep_native_smbios { boot_args.push("revpatch=sbvmm".into()); }
    // Unsupported dGPU handling:
    //  - only iGPU usable → -wegnoegpu (disables every external GPU)
    //  - a native dGPU is also present → disable just the bad card(s) via class-code spoof on its PCI path
    let mut disabled_dgpus: Vec<String> = vec![];
    if !dgpu_unsupported.is_empty() {
        if !dgpu_ok && !dgpu_patched && igpu.is_some() { boot_args.push("-wegnoegpu".into()); }
        else if dgpu_ok || dgpu_patched { disabled_dgpus = dgpu_unsupported.clone(); }
    }
    if dgpu_ok { if let Some(rp) = &igpu_root_from { if version::ge(&chosen, rp) { boot_args.push("-wegnoigpu".into()); } } }
    plan.boot_args = boot_args;

    // -------- DeviceProperties
    let igpu_disabled = plan.boot_args.iter().any(|a| a == "-wegnoigpu");
    if let (Some(r), Some(path), false) = (&igpu, &plan.igpu_device_path, igpu_disabled) {
        let mode = if hw.laptop { "laptop" } else if dgpu_ok || dgpu_patched { "headless" } else { "desktop" };
        if let Some(props) = r[mode].as_object() {
            let mut m = BTreeMap::new();
            for (k, v) in props { if let Some(s) = v.as_str() { m.insert(k.clone(), s.to_string()); } }
            if !hw.laptop && mode == "desktop" { m.insert("framebuffer-patch-enable".into(), "01000000".into()); m.insert("framebuffer-stolenmem".into(), "00003001".into()); m.insert("framebuffer-fbmem".into(), "00009000".into()); }
            plan.device_properties.insert(path.clone(), m);
        }
    }
    if let (Some(l), Some(path)) = (audio_layout, &plan.audio_device_path) {
        let mut m = BTreeMap::new();
        m.insert("layout-id".into(), format!("{:02X}000000", l as u8));
        plan.device_properties.insert(path.clone(), m);
    }
    for (path, id) in &spoofs { plan.device_properties.entry(path.clone()).or_default().insert("device-id".into(), id.clone()); }
    for path in &disabled_dgpus {
        // class-code FFFFFFFF: macOS won't match any driver → card ignored (Dortania "Disabling GPU" alternative to SSDT-GPU-DISABLE)
        plan.device_properties.entry(path.clone()).or_default().insert("class-code".into(), "FFFFFFFF".into());
        warnings.push(format!("Mos boʻlmagan videokarta oʻchirildi: {} (class-code spoof)", path));
    }

    // -------- Security for root patches
    if !root.is_empty() {
        plan.secure_boot_model = "Disabled".into();
        plan.csr_active_config = "03080000".into();
        warnings.push(format!("Root patch kerak ({}): SecureBootModel=Disabled, SIP qisman oʻchiq. macOS oʻrnatilgach OpenCore Legacy Patcher'ning «Post-Install Root Patch» bosqichi kerak (AMFIPass, Broadcom uchun IOSkywalk — OCLP oʻzi qoʻshadi)", root.join(", ")));
    } else {
        plan.secure_boot_model = "Default".into();
        plan.csr_active_config = "00000000".into();
    }
    plan.root_patches = root;

    // -------- BIOS checklist
    let mut bios = vec!["Fast Boot — oʻchirish".into(), "Secure Boot — oʻchirish".into(), "CSM — oʻchirish (UEFI only)".into(), "VT-d — oʻchirish (yoki DisableIoMapper yoqilgan)".into(), "XHCI Hand-off — yoqish".into(), "SATA rejimi — AHCI".into(), "Above 4G Decoding — yoqish (bor boʻlsa)".into(), "Serial/Parallel port — oʻchirish".into(), "Intel SGX — oʻchirish (bor boʻlsa)".into(), "Intel Platform Trust (PTT/TPM) — oʻchirish".into(), "CFG Lock — oʻchirish (bor boʻlsa)".into()];
    if igpu.is_some() && (dgpu_ok || dgpu_patched) { bios.push("iGPU Multi-Monitor — yoqish (headless iGPU)".into()); bios.push("Primary display — PCIe".into()); }
    if igpu.is_some() && user_igpu_only { bios.push("DVMT Pre-Allocated — 64 MB yoki undan koʻp".into()); }
    if hw.gpus.iter().any(|g| g.vendor == "10DE") && igpu.is_some() { bios.push("NVIDIA karta boʻlsa: iGPU'ni Primary qilish (karta macOS'da ishlamasa)".into()); }
    plan.bios = bios;

    // -------- Score
    let mut score: i32 = 100;
    for c in &compat {
        match c.status {
            Status::Bad => score -= match c.category.as_str() { "cpu" => 100, "gpu" => 35, "storage" => 25, "wifi" => 8, _ => 15 },
            Status::Warn => score -= match c.category.as_str() { "gpu" => 8, "board" => 10, "wifi" => 5, "memory" => 5, _ => 4 },
            _ => {}
        }
    }
    if hw.ethernet.is_empty() && hw.wifi.is_empty() { score -= 10; }
    plan.score = score.clamp(0, 100) as u8;
    plan.compat = compat;
    plan.warnings = warnings;
    Ok(plan)
}

fn min_ver(a: Option<String>, b: Option<String>) -> Option<String> {
    match (a, b) { (None, x) | (x, None) => x, (Some(a), Some(b)) => Some(if version::key(&a) <= version::key(&b) { a } else { b }) }
}

fn add_kext(list: &mut Vec<KextChoice>, rules: &Rules, name: &str, reason: &str) {
    if list.iter().any(|k| k.name == name) { return; }
    let order = rules.kext(name).and_then(|r| r["order"].as_i64()).unwrap_or(50);
    list.push(KextChoice { name: name.into(), reason: reason.into(), enabled: true, order });
}

/// Re-plan with a different macOS target.
pub fn replan(hw: &HardwareProfile, rules: &Rules, target: &str) -> Result<Plan> {
    make_plan(hw, rules, Some(target))
}

pub fn plan_json(p: &Plan) -> Value { json!(p) }

#[cfg(test)]
mod tests {
    use super::*;
    fn rules() -> Rules { Rules::load(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../rules"))).unwrap() }
    fn hw(name: &str) -> HardwareProfile { serde_json::from_str(&std::fs::read_to_string(format!("{}/../tests/{}", env!("CARGO_MANIFEST_DIR"), name)).unwrap()).unwrap() }

    #[test]
    fn usb_ports_give_own_map_instead_of_usbtoolbox() {
        let mut h = hw("haswell.json");
        assert!(make_plan(&h, &rules(), Some("13")).unwrap().kexts.iter().any(|k| k.name == "USBToolBox"));
        h.usb_hosts = vec![crate::profile::UsbHost { vendor: "8086".into(), device: "8CB1".into(), kind: "xhci".into(), acpi: "\\_SB_.PCI0.XHC_".into(),
            ports: (1..=6).map(|n| crate::profile::UsbPort { number: n, usb2: n <= 4, usb3: n > 4, user: true, ..Default::default() }).collect(), ..Default::default() }];
        let p = make_plan(&h, &rules(), Some("13")).unwrap();
        assert!(p.kexts.iter().any(|k| k.name == "USBMap") && !p.kexts.iter().any(|k| k.name == "USBToolBox"));
        assert!(p.compat.iter().any(|c| c.category == "usb"));
    }
    #[test]
    fn booter_key_spelling() {
        let p = make_plan(&hw("haswell.json"), &rules(), Some("13")).unwrap();
        assert!(p.booter_quirks.contains_key("EnableWriteUnprotector"));
        assert!(!p.booter_quirks.contains_key("EnableWriteUnprotect"));
    }
    #[test]
    fn native_amd_plus_nvidia_disables_only_nvidia() {
        let p = make_plan(&hw("haswell_rx580_gtx1660.json"), &rules(), Some("13")).unwrap();
        assert!(!p.boot_args.iter().any(|a| a == "-wegnoegpu"));
        assert_eq!(p.device_properties.get("PciRoot(0x0)/Pci(0x1,0x1)/Pci(0x0,0x0)").and_then(|m| m.get("class-code")).map(String::as_str), Some("FFFFFFFF"));
    }
    #[test]
    fn igpu_plus_nvidia_uses_wegnoegpu() {
        let p = make_plan(&hw("haswell_igpu_gtx1660.json"), &rules(), Some("12")).unwrap();
        assert!(p.boot_args.iter().any(|a| a == "-wegnoegpu"));
    }
    #[test]
    fn haswell_monterey_spoofs_smbios() {
        let p = make_plan(&hw("haswell.json"), &rules(), Some("12")).unwrap();
        assert_ne!(p.smbios, "iMac15,1");
    }
    #[test]
    fn coffee_uhd630_not_kaby_and_z390_quirks() {
        let p = make_plan(&hw("coffee_z390.json"), &rules(), Some("13")).unwrap();
        assert_eq!(p.device_properties.get("PciRoot(0x0)/Pci(0x2,0x0)").and_then(|m| m.get("AAPL,ig-platform-id")).map(String::as_str), Some("07009B3E"));
        assert_eq!(p.booter_quirks.get("ProtectUefiServices"), Some(&Value::Bool(true)));
        assert_eq!(p.booter_quirks.get("DevirtualiseMmio"), Some(&Value::Bool(true)));
    }
    #[test]
    fn intel_wifi_kext_per_version() {
        let r = rules();
        let k13: Vec<String> = make_plan(&hw("haswell.json"), &r, Some("13")).unwrap().kexts.into_iter().map(|k| k.name).collect();
        let k26: Vec<String> = make_plan(&hw("haswell.json"), &r, Some("26")).unwrap().kexts.into_iter().map(|k| k.name).collect();
        assert!(k13.contains(&"AirportItlwm".into()));
        assert!(k26.contains(&"itlwm".into()) && !k26.contains(&"AirportItlwm".into()));
    }
}
