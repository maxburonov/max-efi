//! "What can be installed on this computer" — the Live mode main table.
//! Combines macOS plan (plan.rs) and Windows rules (windows.rs).

use crate::plan::{make_plan, Status};
use crate::profile::HardwareProfile;
use crate::rules::Rules;
use crate::windows::{self, WinIso};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OsRow {
    pub kind: String,     // "windows" | "macos"
    pub id: String,       // win11 | 26 …
    pub name: String,
    pub status: String,   // ok | warn | bad
    pub badge: String,
    pub note: String,
    pub media: Option<String>, // ISO file name or "SSD'da o'rnatgich bor"
    pub action: String,   // "install" | "efi" | "none"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Overview {
    pub title: String,
    pub subtitle: String,
    pub facts: Vec<(String, String)>,
    pub rows: Vec<OsRow>,
    pub warnings: Vec<String>,
    pub cpu_gen: String,
    pub isos: Vec<WinIso>,
}

pub fn overview(hw: &HardwareProfile, rules: &Rules, iso_dir: &Path, macos_installers: &[String]) -> Result<Overview> {
    let plan = make_plan(hw, rules, None)?;
    let isos = windows::list_isos(iso_dir, rules);
    let mut rows = vec![];
    for w in windows::compat(hw, &plan.cpu_gen, rules, &isos) {
        rows.push(OsRow { kind: "windows".into(), id: w.id.clone(), name: w.name, status: w.status.clone(), badge: w.badge, note: w.note, action: if w.iso.is_some() && w.status != "bad" { "install".into() } else { "none".into() }, media: w.iso });
    }
    for o in plan.macos_options.iter().rev() {
        let has = macos_installers.iter().any(|m| m == &o.version);
        let st = match o.status { Status::Ok => "ok", Status::Warn => "warn", Status::Bad => "bad", Status::Info => "ok" };
        rows.push(OsRow { kind: "macos".into(), id: o.version.clone(), name: format!("macOS {} {}", o.version, o.name), status: st.into(), badge: match o.status { Status::Ok => "Toʻliq native".into(), Status::Warn => o.root_patches.first().cloned().unwrap_or("Patch bilan".into()), _ => "Mos emas".into() }, note: format!("{}{}", o.note, if has { " · Oʻrnatgich SSD'da bor" } else { " · Oʻrnatgich yoʻq — Mac'da qoʻshing" }), media: if has { Some(format!("Install macOS {}", o.version)) } else { None }, action: if st != "bad" { "efi".into() } else { "none".into() } });
    }
    let gpu = hw.gpus.iter().map(|g| g.name.clone()).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(" · ");
    let disk = hw.storage.iter().find(|d| !d.removable).map(|d| format!("{} {} GB{}", d.model, d.size_gb, if d.has_windows { " (Windows bor)" } else { "" })).unwrap_or_default();
    let facts = vec![
        ("Protsessor".into(), format!("{} · {}/{}", hw.cpu.name, hw.cpu.cores, hw.cpu.threads)),
        ("BIOS".into(), format!("{} {} · {}", hw.board.bios_vendor, hw.board.bios_version, if hw.board.uefi { "UEFI" } else { "Legacy" })),
        ("TPM".into(), if Path::new("/dev/tpm0").exists() { "Bor".into() } else { "Yoʻq".into() }),
        ("Disk".into(), disk),
    ];
    let mut warnings = plan.warnings.clone();
    if hw.storage.iter().any(|d| d.has_windows && !d.removable) { warnings.push("Ichki diskda Windows bor — oʻrnatishda «ustiga» yoki «yonma-yon» tanlanadi. macOS uchun kamida 60 GB alohida boʻlim kerak".into()); }
    Ok(Overview { title: format!("{} {} · {}", hw.board.manufacturer, hw.board.product, short_cpu(&hw.cpu.name)), subtitle: format!("{} · {} GB · {} · {}", plan.cpu_gen_name, hw.memory_gb, gpu, hw.chipset), facts, rows, warnings, cpu_gen: plan.cpu_gen, isos })
}

fn short_cpu(n: &str) -> String {
    n.replace("Intel(R) Core(TM) ", "").replace("(R)", "").replace("(TM)", "").replace(" CPU", "").split('@').next().unwrap_or(n).trim().to_string()
}
