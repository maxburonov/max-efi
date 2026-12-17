//! Windows module: ISO inspection, compatibility, and direct-to-disk install
//! (no Windows Setup). Linux only (Live mode, runs as root).
//!
//! Install pipeline:
//!   1. GPT: ESP 1 GB (FAT32) · MSR 16 MB · Windows (NTFS)
//!   2. wimlib-imagex apply install.wim <index> → Windows partition
//!   3. unattend.xml → Windows\Panther ; drivers → \Drivers ; SetupComplete.cmd
//!   4. Stage 2 on ESP: ISO's bootx64.efi + BCD + boot.wim with injected startnet.cmd
//!      → WinPE boots once, runs `bcdboot` + `dism /add-driver`, cleans up, reboots
//!   5. efibootmgr → first boot = this ESP
//!
//! Every step is a shell command list so the UI can show exactly what runs.

use crate::profile::HardwareProfile;
use crate::rules::{strs, Rules};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WinEdition { pub index: u32, pub name: String, pub description: String, pub arch: String, pub build: String, pub lang: String, pub size_gb: f64 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WinIso { pub path: PathBuf, pub file_name: String, pub size_gb: f64, pub family: String, pub family_name: String, pub editions: Vec<WinEdition>, pub has_boot_wim: bool, pub install_file: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WinCompat { pub id: String, pub name: String, pub status: String, pub badge: String, pub note: String, pub iso: Option<String> }

/// Scan DATA/ISO folder for Windows ISOs (by name; deep inspection on demand).
pub fn list_isos(dir: &Path, rules: &Rules) -> Vec<WinIso> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map(|x| x.to_string_lossy().to_lowercase()) != Some("iso".into()) { continue; }
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            let size = e.metadata().map(|m| m.len() as f64 / 1e9).unwrap_or(0.0);
            let (fam, fam_name) = family_of(&name, rules);
            if fam.is_empty() { continue; }
            out.push(WinIso { path: p.clone(), file_name: name, size_gb: (size * 10.0).round() / 10.0, family: fam, family_name: fam_name, editions: vec![], has_boot_wim: false, install_file: String::new() });
        }
    }
    out.sort_by(|a, b| b.family.cmp(&a.family));
    out
}

fn family_of(name: &str, rules: &Rules) -> (String, String) {
    let low = name.to_lowercase().replace([' ', '-', '_', '.'], "");
    for w in rules.os["windows"].as_array().unwrap_or(&vec![]) {
        for m in strs(&w["iso_match"]) {
            if low.contains(&m.to_lowercase().replace([' ', '-', '_', '.'], "")) {
                return (w["id"].as_str().unwrap_or("").into(), w["name"].as_str().unwrap_or("").into());
            }
        }
    }
    (String::new(), String::new())
}

/// Mount ISO read-only and read editions from install.wim/esd via wimlib.
pub fn inspect_iso(iso: &mut WinIso) -> Result<()> {
    let mnt = mount_iso(&iso.path)?;
    let res = (|| -> Result<()> {
        let install = ["sources/install.wim", "sources/install.esd", "sources/install.swm"].iter().map(|s| mnt.join(s)).find(|p| p.exists()).context("ISO ichida sources/install.wim topilmadi — bu Windows oʻrnatish obrazi emas")?;
        iso.install_file = install.file_name().unwrap().to_string_lossy().into();
        iso.has_boot_wim = mnt.join("sources/boot.wim").exists();
        let out = Command::new("wimlib-imagex").arg("info").arg(&install).output().context("wimlib-imagex yoʻq")?;
        let txt = String::from_utf8_lossy(&out.stdout);
        iso.editions = parse_wiminfo(&txt);
        Ok(())
    })();
    let _ = umount(&mnt);
    res
}

fn parse_wiminfo(txt: &str) -> Vec<WinEdition> {
    let mut v = vec![];
    let mut cur: Option<WinEdition> = None;
    for line in txt.lines() {
        let l = line.trim();
        if let Some(i) = l.strip_prefix("Index:") {
            if let Some(c) = cur.take() { v.push(c); }
            cur = Some(WinEdition { index: i.trim().parse().unwrap_or(0), name: String::new(), description: String::new(), arch: String::new(), build: String::new(), lang: String::new(), size_gb: 0.0 });
        } else if let Some(c) = cur.as_mut() {
            if let Some(x) = l.strip_prefix("Name:") { c.name = x.trim().into(); }
            else if let Some(x) = l.strip_prefix("Description:") { c.description = x.trim().into(); }
            else if let Some(x) = l.strip_prefix("Architecture:") { c.arch = x.trim().into(); }
            else if let Some(x) = l.strip_prefix("Build:") { c.build = x.trim().into(); }
            else if let Some(x) = l.strip_prefix("Default Language:") { c.lang = x.trim().into(); }
            else if let Some(x) = l.strip_prefix("Total Bytes:") { c.size_gb = (x.trim().parse::<f64>().unwrap_or(0.0) / 1e9 * 10.0).round() / 10.0; }
        }
    }
    if let Some(c) = cur { v.push(c); }
    v
}

pub fn mount_iso(iso: &Path) -> Result<PathBuf> {
    let mnt = PathBuf::from(format!("/run/maxboot/iso-{}", std::process::id()));
    std::fs::create_dir_all(&mnt)?;
    let st = Command::new("mount").args(["-o", "loop,ro"]).arg(iso).arg(&mnt).status()?;
    if !st.success() { bail!("ISO mount boʻlmadi: {}", iso.display()); }
    Ok(mnt)
}
pub fn umount(p: &Path) -> Result<()> { Command::new("umount").arg(p).status()?; Ok(()) }

/// Windows compatibility table for this machine.
pub fn compat(hw: &HardwareProfile, cpu_gen: &str, rules: &Rules, isos: &[WinIso]) -> Vec<WinCompat> {
    let order = strs(&rules.os["cpu_order"]);
    let pos = |g: &str| order.iter().position(|x| x == g);
    let mut out = vec![];
    for w in rules.os["windows"].as_array().unwrap_or(&vec![]) {
        let id = w["id"].as_str().unwrap_or("").to_string();
        let name = w["name"].as_str().unwrap_or("").to_string();
        let iso = isos.iter().find(|i| i.family == id).map(|i| i.file_name.clone());
        let mut status = "ok".to_string();
        let mut badge = "Mos".to_string();
        let mut notes: Vec<String> = vec![];
        if hw.memory_gb < w["min_ram_gb"].as_f64().unwrap_or(0.0) { status = "bad".into(); badge = "RAM kam".into(); notes.push(format!("Kamida {} GB RAM kerak", w["min_ram_gb"])); }
        if w["needs_uefi"] == true && !hw.board.uefi { status = "bad".into(); badge = "UEFI kerak".into(); notes.push("Legacy BIOS — Windows 11 UEFI talab qiladi".into()); }
        if id == "win11" {
            let official = strs(&w["official_cpu_min"]).iter().any(|c| c == cpu_gen);
            if !official { if status == "ok" { status = "warn".into(); badge = "TPM/CPU talabi — bypass".into(); } notes.push(w["notes_bypass"].as_str().unwrap_or("").into()); }
            else { notes.push("Bu CPU rasmiy roʻyxatda; TPM BIOS'da yoqilgan boʻlsa yangilanishlar toʻliq".into()); }
        }
        if id == "win7" {
            let maxc = strs(&w["max_cpu"]);
            if let (Some(p), Some(pm)) = (pos(cpu_gen), maxc.last().and_then(|m| pos(m))) {
                if p > pm { status = "bad".into(); badge = "Juda yangi platforma".into(); notes.push("Coffee Lake va keyingi avlodlarda Windows 7 rasman ishlamaydi".into()); }
                else if p >= pos("skylake").unwrap_or(99) { status = "warn".into(); badge = "USB3/NVMe driver kerak".into(); notes.push(w["notes_warn"].as_str().unwrap_or("").into()); }
            }
            if hw.has_nvme() && status != "bad" { status = "warn".into(); notes.push("NVMe diskka Windows 7 uchun KB2990941 hotfix obrazga qoʻshiladi".into()); }
            if hw.gpus.iter().any(|g| g.vendor == "10DE" && u32::from_str_radix(&g.device, 16).unwrap_or(0) >= 0x1E00) { notes.push("RTX karta uchun Windows 7 driveri yoʻq".into()); }
        }
        if iso.is_none() { notes.push("ISO yoʻq — DATA/ISO papkasiga tashlang".into()); }
        if status == "ok" { notes.insert(0, w["notes_ok"].as_str().unwrap_or("").into()); }
        out.push(WinCompat { id, name, status, badge, note: notes.join(" · "), iso });
    }
    out
}

// ---------------------------------------------------------------- install

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WinInstallOptions {
    pub iso: PathBuf,
    pub edition_index: u32,
    pub target_disk: String,      // /dev/sda or /dev/nvme0n1
    pub mode: String,             // "wipe" | "dualboot" (dualboot = use free space, keep existing partitions)
    pub user_name: String,
    pub computer_name: String,
    pub locale: String,           // "ru-RU", "en-US", "uz-Latn-UZ"
    pub keyboard_layouts: Vec<String>, // "0419:00000419", "0409:00000409", "0443:00010443"
    pub timezone: String,         // "West Asia Standard Time"
    pub local_account: bool,
    pub use_oem_key: bool,
    pub debloat: bool,
    pub minimal_telemetry: bool,
    pub drivers_dir: Option<PathBuf>, // DATA/Drivers
    pub defer_updates: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step { pub title: String, pub cmd: Vec<String> }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WinProgress { pub step: u32, pub total: u32, pub title: String, pub log: String }

fn part(disk: &str, n: u32) -> String { if disk.contains("nvme") || disk.contains("mmcblk") { format!("{}p{}", disk, n) } else { format!("{}{}", disk, n) } }

/// OEM product key from ACPI MSDM table (Linux, root).
pub fn oem_key() -> Option<String> {
    let b = std::fs::read("/sys/firmware/acpi/tables/MSDM").ok()?;
    if b.len() < 56 { return None; }
    let key = String::from_utf8_lossy(&b[56..]).trim_matches(char::from(0)).trim().to_string();
    if key.len() == 29 { Some(key) } else { None }
}

pub fn run_install(o: &WinInstallOptions, mut progress: impl FnMut(WinProgress)) -> Result<()> {
    let total = 9;
    let mut n = 0;
    macro_rules! say { ($t:expr, $l:expr) => {{ n += 1; progress(WinProgress { step: n, total, title: $t.to_string(), log: $l.to_string() }); }} }
    let run = |args: &[&str]| -> Result<String> {
        let out = Command::new(args[0]).args(&args[1..]).output().with_context(|| format!("ishga tushmadi: {}", args.join(" ")))?;
        let s = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        if !out.status.success() { bail!("{} → {}", args.join(" "), s.trim()); }
        Ok(s)
    };

    let disk = &o.target_disk;
    let (esp, win) = if o.mode == "wipe" {
        say!("Diskni tayyorlash (GPT)", format!("{} toʻliq tozalanadi", disk));
        run(&["wipefs", "-a", disk])?;
        run(&["sgdisk", "-Z", disk])?;
        run(&["sgdisk", "-n", "1:0:+1G", "-t", "1:ef00", "-c", "1:EFI", disk])?;
        run(&["sgdisk", "-n", "2:0:+16M", "-t", "2:0c01", "-c", "2:MSR", disk])?;
        run(&["sgdisk", "-n", "3:0:0", "-t", "3:0700", "-c", "3:Windows", disk])?;
        run(&["partprobe", disk])?;
        std::thread::sleep(std::time::Duration::from_secs(2));
        (part(disk, 1), part(disk, 3))
    } else {
        say!("Boʻsh joyda yangi boʻlimlar (dual boot)", "Mavjud boʻlimlar saqlanadi");
        // find existing ESP; create Windows partition in largest free space
        let lsblk = run(&["lsblk", "-rno", "NAME,PARTTYPE", disk])?;
        let esp_name = lsblk.lines().find(|l| l.to_lowercase().contains("c12a7328")).and_then(|l| l.split_whitespace().next()).map(|s| format!("/dev/{}", s));
        let esp = esp_name.context("Mavjud EFI boʻlimi topilmadi — dual boot uchun UEFI disk kerak")?;
        let out = run(&["sgdisk", "-n", "0:0:0", "-t", "0:0700", "-c", "0:Windows", disk])?;
        let _ = out;
        run(&["partprobe", disk])?;
        std::thread::sleep(std::time::Duration::from_secs(2));
        let lsblk = run(&["lsblk", "-rno", "NAME,PARTLABEL", disk])?;
        let winp = lsblk.lines().find(|l| l.ends_with(" Windows")).and_then(|l| l.split_whitespace().next()).map(|s| format!("/dev/{}", s)).context("Windows boʻlimi yaratilmadi")?;
        (esp, winp)
    };

    say!("Formatlash", format!("{} → FAT32, {} → NTFS", esp, win));
    if o.mode == "wipe" { run(&["mkfs.fat", "-F32", "-n", "EFI", &esp])?; }
    run(&["mkfs.ntfs", "-Q", "-L", "Windows", &win])?;
    std::fs::create_dir_all("/mnt/maxboot/esp")?; std::fs::create_dir_all("/mnt/maxboot/win")?; std::fs::create_dir_all("/mnt/maxboot/iso")?;
    run(&["mount", &esp, "/mnt/maxboot/esp"])?;
    run(&["mount", "-t", "ntfs3", &win, "/mnt/maxboot/win"]).or_else(|_| run(&["mount", "-t", "ntfs-3g", &win, "/mnt/maxboot/win"]))?;
    run(&["mount", "-o", "loop,ro", o.iso.to_str().unwrap(), "/mnt/maxboot/iso"])?;

    let install = ["install.wim", "install.esd", "install.swm"].iter().map(|f| format!("/mnt/maxboot/iso/sources/{}", f)).find(|p| Path::new(p).exists()).context("install.wim yoʻq")?;
    say!("Obrazni diskka yozish (wimlib)", format!("{} · indeks {}", install, o.edition_index));
    let st = Command::new("wimlib-imagex").args(["apply", &install, &o.edition_index.to_string(), "/mnt/maxboot/win", "--check"]).status()?;
    if !st.success() { bail!("wimlib apply xato"); }

    say!("Sozlamalar (unattend.xml, driverlar)", format!("foydalanuvchi {} · {}", o.user_name, o.locale));
    let panther = Path::new("/mnt/maxboot/win/Windows/Panther");
    std::fs::create_dir_all(panther)?;
    std::fs::write(panther.join("unattend.xml"), crate::unattend::generate(o, oem_key().filter(|_| o.use_oem_key)))?;
    let scripts = Path::new("/mnt/maxboot/win/Windows/Setup/Scripts");
    std::fs::create_dir_all(scripts)?;
    std::fs::write(scripts.join("SetupComplete.cmd"), crate::unattend::setup_complete(o))?;
    if let Some(d) = &o.drivers_dir { if d.exists() { crate::fetch::copy_dir(d, Path::new("/mnt/maxboot/win/Drivers"))?; } }

    say!("Yuklovchi fayllar (ESP)", "bootmgfw.efi + boot.wim (1 martalik WinPE)");
    // Stage 2: ISO's EFI loader + BCD + boot.wim with our startnet.cmd
    let esp_root = Path::new("/mnt/maxboot/esp");
    std::fs::create_dir_all(esp_root.join("EFI/Boot"))?;
    std::fs::create_dir_all(esp_root.join("EFI/Microsoft/Boot"))?;
    std::fs::create_dir_all(esp_root.join("sources"))?;
    std::fs::copy("/mnt/maxboot/iso/efi/boot/bootx64.efi", esp_root.join("EFI/Boot/bootx64.efi")).context("ISO efi/boot/bootx64.efi")?;
    let bcd_src = ["/mnt/maxboot/iso/efi/microsoft/boot/bcd", "/mnt/maxboot/iso/EFI/Microsoft/Boot/BCD"].iter().find(|p| Path::new(p).exists()).context("ISO BCD")?;
    std::fs::copy(bcd_src, esp_root.join("EFI/Microsoft/Boot/BCD"))?;
    if Path::new("/mnt/maxboot/iso/boot/boot.sdi").exists() { std::fs::create_dir_all(esp_root.join("boot"))?; std::fs::copy("/mnt/maxboot/iso/boot/boot.sdi", esp_root.join("boot/boot.sdi"))?; }
    // copy ISO's fonts/resources used by bootmgr
    for d in ["efi/microsoft/boot/fonts", "efi/microsoft/boot/resources"] { let s = Path::new("/mnt/maxboot/iso").join(d); if s.exists() { let _ = crate::fetch::copy_dir(&s, &esp_root.join(d.replace("efi/microsoft/boot", "EFI/Microsoft/Boot"))); } }
    std::fs::copy("/mnt/maxboot/iso/sources/boot.wim", esp_root.join("sources/boot.wim")).context("boot.wim")?;
    // inject startnet.cmd into boot.wim image 2 (Setup) and 1 (PE) — both, to be safe
    let startnet = crate::unattend::startnet(&win, &esp, o.drivers_dir.is_some());
    std::fs::write("/tmp/startnet.cmd", startnet)?;
    for idx in ["2", "1"] {
        let _ = Command::new("wimlib-imagex").args(["update", esp_root.join("sources/boot.wim").to_str().unwrap(), idx, "--command=add /tmp/startnet.cmd /Windows/System32/startnet.cmd"]).status();
    }
    // Rename setup.exe autorun: PE runs startnet.cmd via winpeshl → remove winpeshl.ini so cmd runs
    let _ = Command::new("wimlib-imagex").args(["update", esp_root.join("sources/boot.wim").to_str().unwrap(), "2", "--command=delete --force /Windows/System32/winpeshl.ini"]).status();

    say!("UEFI yuklash tartibi", "Bu disk birinchi");
    let pnum = esp.trim_start_matches(disk).trim_start_matches('p');
    let _ = run(&["efibootmgr", "-c", "-d", disk, "-p", pnum, "-L", "Windows Boot Manager", "-l", "\\EFI\\Microsoft\\Boot\\bootmgfw.efi"]);
    let _ = run(&["efibootmgr", "-c", "-d", disk, "-p", pnum, "-L", "Max Boot Stage2", "-l", "\\EFI\\Boot\\bootx64.efi"]);

    say!("Yakunlash", "sync, umount");
    run(&["sync"])?;
    for m in ["/mnt/maxboot/iso", "/mnt/maxboot/win", "/mnt/maxboot/esp"] { let _ = run(&["umount", m]); }

    say!("Tayyor", "Qayta yuklang: WinPE 1 marta ochilib bcdboot + driverlarni oʻrnatadi, keyin Windows ish stoli (≈3 daqiqa)");
    Ok(())
}

/// Linux block devices (for target selection).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockDev { pub path: String, pub model: String, pub size_gb: f64, pub removable: bool, pub has_windows: bool, pub has_esp: bool, pub is_live_media: bool }

pub fn list_disks() -> Vec<BlockDev> {
    let out = Command::new("lsblk").args(["-dbno", "PATH,MODEL,SIZE,RM,TYPE"]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let live_src = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    let mut v = vec![];
    for l in out.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 5 || f[f.len() - 1] != "disk" { continue; }
        let path = f[0].to_string();
        let size = f[f.len() - 3].parse::<f64>().unwrap_or(0.0) / 1e9;
        let rm = f[f.len() - 2] == "1";
        let model = f[1..f.len() - 3].join(" ");
        let parts = Command::new("lsblk").args(["-rno", "PARTTYPE,FSTYPE", &path]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase()).unwrap_or_default();
        v.push(BlockDev { has_windows: parts.contains("ntfs") || parts.contains("ebd0a0a2"), has_esp: parts.contains("c12a7328"), is_live_media: live_src.contains(&path), path, model, size_gb: (size * 10.0).round() / 10.0, removable: rm });
    }
    v
}
