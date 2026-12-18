//! Windows USB writer.
//!
//! Full mode:     diskpart clean → GPT → one 4 GB FAT32 "MAXEFI" partition
//!                (Dortania's Windows method), then EFI + com.apple.recovery.boot.
//! EFI-only mode: the stick already has a macOS installer made with
//!                createinstallmedia (GPT + 200 MB EFI partition) — only the
//!                EFI folder is written into that partition, nothing is erased.
//!
//! Only USB/SD disks that are neither boot nor system disks are ever listed or touched.

use crate::fetch;
use crate::winscan::{bus_name, powershell};
use crate::uerr;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const ESP_GUID: &str = "c12a7328-f81f-11d2-ba4b-00a0c93ec93b";
const FULL_SIZE_MB: u64 = 4096;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UsbDrive {
    pub number: u32,
    pub model: String,
    pub size: u64,
    pub bus: String,
    /// "GPT" | "MBR" | "RAW"
    pub style: String,
    pub letters: Vec<String>,
    /// Get-Disk UniqueId (or SerialNumber) — identifies the physical stick across renumbering
    #[serde(default)]
    pub uid: String,
    /// GPT EFI partition number (createinstallmedia stick), if any
    pub esp: Option<u32>,
    /// Looks like a stick made by createinstallmedia (GPT + ESP + Apple HFS/APFS partition)
    pub mac_installer: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Mode { Full, EfiOnly }

const LIST_SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$disks = @(Get-Disk | ForEach-Object { [pscustomobject]@{ number = [int]$_.Number; name = [string]$_.FriendlyName; uid = [string]$_.UniqueId; serial = [string]$_.SerialNumber; size = [int64]$_.Size; bus = [string]$_.BusType; boot = [bool]$_.IsBoot; system = [bool]$_.IsSystem; style = [string]$_.PartitionStyle } })
$parts = @(Get-Partition | ForEach-Object { [pscustomobject]@{ disk = [int]$_.DiskNumber; number = [int]$_.PartitionNumber; gpt = [string]$_.GptType; letter = $(if ([int][char]$_.DriveLetter -ge 65) { [string]$_.DriveLetter } else { '' }) } })
$used = @([System.IO.DriveInfo]::GetDrives() | ForEach-Object { $_.Name.Substring(0,1) }) + @(Get-PSDrive -PSProvider FileSystem | ForEach-Object { [string]$_.Name })
[pscustomobject]@{ disks = $disks; parts = $parts; used = @($used | Where-Object { $_.Length -eq 1 }) } | ConvertTo-Json -Depth 4 -Compress
"#;

fn arr(v: &Value) -> Vec<Value> {
    match v { Value::Array(a) => a.clone(), Value::Null => vec![], o => vec![o.clone()] }
}
fn st(v: &Value) -> String { v.as_str().unwrap_or("").trim_matches(|c: char| c.is_whitespace() || c == '\0').to_string() }

fn style_name(v: &Value) -> String {
    match v.as_i64().or_else(|| st(v).parse().ok()) {
        Some(1) => "MBR".into(),
        Some(2) => "GPT".into(),
        Some(_) => "RAW".into(),
        None => st(v).to_uppercase(),
    }
}

/// Parse LIST_SCRIPT output. Keeps only removable buses, never boot/system disks.
pub fn parse_list(v: &Value) -> Vec<UsbDrive> {
    let parts = arr(&v["parts"]);
    let mut out = vec![];
    for d in arr(&v["disks"]) {
        let bus = bus_name(&d["bus"]);
        if !matches!(bus.as_str(), "USB" | "SD" | "MMC") { continue; }
        if d["boot"].as_bool().unwrap_or(true) || d["system"].as_bool().unwrap_or(true) { continue; }
        let n = d["number"].as_u64().unwrap_or(0) as u32;
        let mine: Vec<&Value> = parts.iter().filter(|p| p["disk"].as_u64() == Some(n as u64)).collect();
        let letters = mine.iter().map(|p| st(&p["letter"])).filter(|l| l.len() == 1 && l.chars().all(|c| c.is_ascii_alphabetic())).map(|l| format!("{}:", l.to_uppercase())).collect();
        let uid = { let u = st(&d["uid"]); if u.is_empty() { st(&d["serial"]) } else { u } };
        let esp = mine.iter().find(|p| st(&p["gpt"]).to_lowercase().contains(ESP_GUID)).and_then(|p| p["number"].as_u64()).map(|x| x as u32);
        // Apple HFS+ 48465300-…, APFS 7c3457ef-…
        let apple = mine.iter().any(|p| { let g = st(&p["gpt"]).to_lowercase(); g.contains("48465300-0000-11aa-aa11-00306543ecac") || g.contains("7c3457ef-0000-11aa-aa11-00306543ecac") });
        out.push(UsbDrive { number: n, model: st(&d["name"]), size: d["size"].as_u64().unwrap_or(0), bus, style: style_name(&d["style"]), letters, uid, esp, mac_installer: esp.is_some() && apple });
    }
    out.sort_by_key(|d| d.number);
    out
}

fn query() -> Result<Value> {
    let out = powershell(LIST_SCRIPT)?;
    if out.trim().is_empty() { return Ok(Value::Null); }
    crate::winscan::parse_json_out(&out).context("Disklar roʻyxatini oʻqib boʻlmadi")
}

pub fn list() -> Result<Vec<UsbDrive>> { Ok(parse_list(&query()?)) }

/// The stick the user confirmed in the UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Target { pub number: u32, pub uid: String, pub size: u64 }

/// Re-read the disk right before touching it: same number, same physical stick, still removable and not a system disk.
pub fn recheck(t: &Target) -> Result<UsbDrive> {
    let d = list()?.into_iter().find(|d| d.number == t.number).ok_or_else(|| uerr("usb_gone", "Fleşka topilmadi yoki u tizim diski — yozilmaydi"))?;
    if d.size != t.size || d.uid != t.uid { return Err(uerr("usb_changed", "Fleşka almashgan koʻrinadi. Roʻyxatni yangilab, qayta tanlang")); }
    Ok(d)
}

/// First letter from F: upward that is not used by any volume, mapped drive or PSDrive.
pub fn pick_free_letter(used: &[String]) -> Option<char> {
    ('F'..='Y').find(|c| !used.iter().any(|u| u.eq_ignore_ascii_case(&c.to_string())))
}
fn free_letter() -> Result<char> {
    let v = query()?;
    let used: Vec<String> = arr(&v["used"]).iter().map(st).collect();
    pick_free_letter(&used).ok_or_else(|| uerr("no_letter", "Boʻsh disk harfi yoʻq"))
}

fn wait_root(root: &Path) -> Result<()> {
    for _ in 0..60 { if root.exists() { return Ok(()); } std::thread::sleep(std::time::Duration::from_millis(250)); }
    bail!("{} ochilmadi", root.display())
}

#[cfg(windows)]
fn diskpart(script: &str) -> Result<String> {
    use std::os::windows::process::CommandExt;
    let f = std::env::temp_dir().join(format!("maxefi-diskpart-{}.txt", std::process::id()));
    fs::write(&f, script)?;
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let out = std::process::Command::new(Path::new(&root).join(r"System32\diskpart.exe")).arg("/s").arg(&f).creation_flags(0x0800_0000).output().context("diskpart ishga tushmadi")?;
    let _ = fs::remove_file(&f);
    // diskpart prints in the OEM code page (866 on Russian/Uzbek Windows)
    let text = match std::str::from_utf8(&out.stdout) { Ok(s) => s.to_string(), Err(_) => encoding_rs::IBM866.decode(&out.stdout).0.into_owned() };
    if !out.status.success() {
        let tail: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        return Err(uerr("diskpart", tail[tail.len().saturating_sub(3)..].join("\n")));
    }
    Ok(text)
}
#[cfg(not(windows))]
fn diskpart(_script: &str) -> Result<String> { bail!("diskpart faqat Windows'da") }

pub fn full_script(number: u32, size: u64, letter: char) -> String {
    // Small sticks: use the whole disk
    let size_arg = if size / 1_048_576 > FULL_SIZE_MB + 256 { format!(" size={}", FULL_SIZE_MB) } else { String::new() };
    format!("select disk {number}\nonline disk noerr\nattributes disk clear readonly noerr\nclean\nconvert gpt\ncreate partition primary{size_arg}\nformat fs=fat32 quick label=MAXEFI\nassign letter={letter}\nexit\n")
}

pub struct WriteJob<'a> {
    pub target: Target,
    pub mode: Mode,
    /// Built EFI folder (…/EFI)
    pub efi_dir: &'a Path,
    /// Folder with BaseSystem.dmg + .chunklist (Full mode)
    pub recovery_dir: Option<&'a Path>,
    /// Extra text files for the stick root, e.g. MaxEFI-BIOS.txt
    pub extra: Vec<(String, String)>,
}

/// Returns the drive root that was written (e.g. "E:\").
pub fn write(job: &WriteJob, mut log: impl FnMut(&str)) -> Result<PathBuf> {
    let d = recheck(&job.target)?;
    if !job.efi_dir.join("OC").join("config.plist").exists() { return Err(uerr("no_efi", "EFI hali yigʻilmagan")); }
    match job.mode {
        Mode::Full => {
            if d.size < 2_000_000_000 { return Err(uerr("usb_small", "Fleşka kamida 2 GB boʻlishi kerak")); }
            let rec = job.recovery_dir.context("Recovery yuklanmagan")?;
            let letter = free_letter()?;
            log("Fleşka tozalanmoqda va formatlanmoqda…");
            diskpart(&full_script(d.number, d.size, letter))?;
            let root = PathBuf::from(format!("{}:\\", letter));
            wait_root(&root)?;
            log("EFI yozilmoqda…");
            fetch::copy_dir(job.efi_dir, &root.join("EFI"))?;
            log("macOS Recovery yozilmoqda…");
            let rb = root.join("com.apple.recovery.boot");
            fs::create_dir_all(&rb)?;
            for e in fs::read_dir(rec)?.flatten() {
                let p = e.path();
                if matches!(p.extension().and_then(|x| x.to_str()), Some("dmg") | Some("chunklist")) {
                    fs::copy(&p, rb.join(e.file_name()))?;
                }
            }
            for (name, text) in &job.extra { fs::write(root.join(name), text)?; }
            Ok(root)
        }
        Mode::EfiOnly => {
            let part = d.esp.ok_or_else(|| uerr("usb_noesp", "Bu fleşkada EFI boʻlimi yoʻq. Avval Mac'da createinstallmedia bilan macOS oʻrnatgichini yozing (GUID sxema)"))?;
            let letter = free_letter()?;
            log("EFI boʻlimi ulanmoqda…");
            // Same partition numbers as Get-Partition (diskpart numbering can differ)
            powershell(&format!("$ErrorActionPreference='Stop'; Add-PartitionAccessPath -DiskNumber {} -PartitionNumber {} -AccessPath '{}:\\'", d.number, part, letter))
                .map_err(|e| uerr("esp_mount", e))?;
            let root = PathBuf::from(format!("{}:\\", letter));
            let res = (|| -> Result<()> {
                wait_root(&root).map_err(|_| uerr("esp_mount", "EFI boʻlimi ochilmadi (FAT32 emas boʻlishi mumkin)"))?;
                log("EFI yozilmoqda…");
                let dst = root.join("EFI");
                if dst.exists() {
                    // keep the previous EFI as EFI.bak (firmware only boots \EFI\BOOT)
                    let bak = root.join("EFI.bak");
                    if bak.exists() { let _ = fs::remove_dir_all(&bak); }
                    fs::rename(&dst, &bak).context("Eski EFI papkasini almashtirib boʻlmadi")?;
                }
                fetch::copy_dir(job.efi_dir, &dst)?;
                for (name, text) in &job.extra { fs::write(root.join(name), text)?; }
                Ok(())
            })();
            let _ = powershell(&format!("Remove-PartitionAccessPath -DiskNumber {} -PartitionNumber {} -AccessPath '{}:\\'", d.number, part, letter));
            res?;
            Ok(root)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_filters_system_disks() {
        let v = serde_json::json!({
            "disks": [
                {"number": 0, "name": "Samsung SSD", "size": 500107862016u64, "bus": "SATA", "boot": true, "system": true, "style": "GPT"},
                {"number": 1, "name": "SanDisk Ultra", "size": 30752636928u64, "bus": 7, "boot": false, "system": false, "style": 1},
                {"number": 2, "name": "Kingston DT", "size": 15502147584u64, "bus": "USB", "boot": false, "system": false, "style": "GPT"},
                {"number": 3, "name": "USB HDD booted", "size": 1000204886016u64, "bus": "USB", "boot": true, "system": true, "style": "GPT"}
            ],
            "parts": [
                {"disk": 1, "number": 1, "gpt": "", "letter": "E"},
                {"disk": 1, "number": 2, "gpt": "", "letter": "\u{0}"},
                {"disk": 2, "number": 1, "gpt": "{c12a7328-f81f-11d2-ba4b-00a0c93ec93b}", "letter": ""},
                {"disk": 2, "number": 2, "gpt": "{48465300-0000-11aa-aa11-00306543ecac}", "letter": ""}
            ]
        });
        let l = parse_list(&v);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].letters, vec!["E:"]);
        assert_eq!(l[0].style, "MBR");
        assert_eq!(l[1].esp, Some(1));
        assert!(l[1].mac_installer);
    }

    #[test]
    fn script() {
        assert!(full_script(1, 30_752_636_928, 'G').contains("create partition primary size=4096"));
        assert!(full_script(1, 4_000_000_000, 'G').contains("create partition primary\nformat"));
        assert!(full_script(1, 4_000_000_000, 'G').contains("assign letter=G"));
        assert_eq!(pick_free_letter(&["C".into(), "D".into(), "f".into(), "G".into()]), Some('H'));
    }
}
