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
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$disks = @(Get-Disk | ForEach-Object { [pscustomobject]@{ number = [int]$_.Number; name = [string]$_.FriendlyName; size = [int64]$_.Size; bus = [string]$_.BusType; boot = [bool]$_.IsBoot; system = [bool]$_.IsSystem; style = [string]$_.PartitionStyle } })
$parts = @(Get-Partition | ForEach-Object { [pscustomobject]@{ disk = [int]$_.DiskNumber; number = [int]$_.PartitionNumber; gpt = [string]$_.GptType; letter = $(if ($_.DriveLetter) { [string]$_.DriveLetter } else { '' }) } })
[pscustomobject]@{ disks = $disks; parts = $parts } | ConvertTo-Json -Depth 4 -Compress
"#;

fn arr(v: &Value) -> Vec<Value> {
    match v { Value::Array(a) => a.clone(), Value::Null => vec![], o => vec![o.clone()] }
}
fn st(v: &Value) -> String { v.as_str().unwrap_or("").trim().to_string() }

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
        let letters = mine.iter().map(|p| st(&p["letter"])).filter(|l| !l.is_empty()).map(|l| format!("{}:", l)).collect();
        let esp = mine.iter().find(|p| st(&p["gpt"]).to_lowercase().contains(ESP_GUID)).and_then(|p| p["number"].as_u64()).map(|x| x as u32);
        // Apple HFS+ 48465300-…, APFS 7c3457ef-…
        let apple = mine.iter().any(|p| { let g = st(&p["gpt"]).to_lowercase(); g.contains("48465300-0000-11aa-aa11-00306543ecac") || g.contains("7c3457ef-0000-11aa-aa11-00306543ecac") });
        out.push(UsbDrive { number: n, model: st(&d["name"]), size: d["size"].as_u64().unwrap_or(0), bus, style: style_name(&d["style"]), letters, esp, mac_installer: esp.is_some() && apple });
    }
    out.sort_by_key(|d| d.number);
    out
}

pub fn list() -> Result<Vec<UsbDrive>> {
    let out = powershell(LIST_SCRIPT)?;
    if out.trim().is_empty() { return Ok(vec![]); }
    let v: Value = serde_json::from_str(out.trim()).context("Disklar roʻyxatini oʻqib boʻlmadi")?;
    Ok(parse_list(&v))
}

/// Re-read the disk right before touching it: must still be a removable, non-system disk.
fn recheck(number: u32) -> Result<UsbDrive> {
    list()?.into_iter().find(|d| d.number == number).context("Fleşka topilmadi yoki u tizim diski — yozilmaydi")
}

#[cfg(windows)]
fn diskpart(script: &str) -> Result<String> {
    use std::os::windows::process::CommandExt;
    let f = std::env::temp_dir().join(format!("maxefi-diskpart-{}.txt", std::process::id()));
    fs::write(&f, script)?;
    let out = std::process::Command::new("diskpart.exe").arg("/s").arg(&f).creation_flags(0x0800_0000).output().context("diskpart ishga tushmadi")?;
    let _ = fs::remove_file(&f);
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    if !out.status.success() { bail!("diskpart xatosi:\n{}", text.trim()); }
    Ok(text)
}
#[cfg(not(windows))]
fn diskpart(_script: &str) -> Result<String> { bail!("diskpart faqat Windows'da") }

pub fn full_script(number: u32, size: u64) -> String {
    // Small sticks: use the whole disk
    let size_arg = if size / 1_048_576 > FULL_SIZE_MB + 256 { format!(" size={}", FULL_SIZE_MB) } else { String::new() };
    format!("select disk {number}\nclean\nconvert gpt\ncreate partition primary{size_arg}\nformat fs=fat32 quick label=MAXEFI\nassign\nexit\n")
}

/// First free drive letter from Z: down to D:.
fn free_letter() -> Result<char> {
    ('D'..='Z').rev().find(|c| !Path::new(&format!("{}:\\", c)).exists()).context("Boʻsh disk harfi yoʻq")
}

fn wait_letter(number: u32) -> Result<String> {
    for _ in 0..30 {
        if let Some(d) = list()?.into_iter().find(|d| d.number == number) {
            if let Some(l) = d.letters.first() { return Ok(l.clone()); }
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    bail!("Fleşka formatlandi, lekin Windows unga harf bermadi")
}

pub struct WriteJob<'a> {
    pub disk: u32,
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
    let d = recheck(job.disk)?;
    if !job.efi_dir.join("OC").join("config.plist").exists() { bail!("EFI hali yigʻilmagan"); }
    match job.mode {
        Mode::Full => {
            if d.size < 2_000_000_000 { bail!("Fleşka kamida 2 GB boʻlishi kerak"); }
            let rec = job.recovery_dir.context("Recovery yuklanmagan")?;
            log("Fleşka tozalanmoqda va formatlanmoqda…");
            diskpart(&full_script(d.number, d.size))?;
            let letter = wait_letter(d.number)?;
            let root = PathBuf::from(format!("{}\\", letter));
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
            let part = d.esp.context("Bu fleşkada EFI boʻlimi yoʻq. Avval Mac'da createinstallmedia bilan macOS oʻrnatgichini yozing (GUID sxema)")?;
            let letter = free_letter()?;
            log("EFI boʻlimi ulanmoqda…");
            diskpart(&format!("select disk {}\nselect partition {}\nassign letter={}\nexit\n", d.number, part, letter))?;
            let root = PathBuf::from(format!("{}:\\", letter));
            let res = (|| -> Result<()> {
                for _ in 0..20 { if root.exists() { break; } std::thread::sleep(std::time::Duration::from_millis(250)); }
                if !root.exists() { bail!("EFI boʻlimi ochilmadi (FAT32 emas boʻlishi mumkin)"); }
                log("EFI yozilmoqda…");
                let dst = root.join("EFI");
                if dst.exists() { fs::remove_dir_all(&dst).context("Eski EFI papkasini oʻchirib boʻlmadi")?; }
                fetch::copy_dir(job.efi_dir, &dst)?;
                for (name, text) in &job.extra { fs::write(root.join(name), text)?; }
                Ok(())
            })();
            let _ = diskpart(&format!("select disk {}\nselect partition {}\nremove letter={}\nexit\n", d.number, part, letter));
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
        assert!(full_script(1, 30_752_636_928).contains("create partition primary size=4096"));
        assert!(full_script(1, 4_000_000_000).contains("create partition primary\n"));
    }
}
