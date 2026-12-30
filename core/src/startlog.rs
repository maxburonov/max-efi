//! Reads what OpenCore wrote about a start (opencore-YYYY-MM-DD-HHMMSS.txt next to EFI on the
//! stick) and the macOS crash report (panic-….txt), says how far the start came and what most
//! likely stopped it, and which change can fix it.
//!
//! The approach follows Hackbook's start-log reader (BSD-3); the rule list was written anew for
//! Max EFI. The texts matched are OpenCore's and Apple's own log messages.

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage { Unknown, OpenCore, Settings, Menu, Chosen, AppleStarter, Kernel, HandedOver }

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Line { pub n: usize, pub ms: Option<u64>, pub text: String }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sure { Certain, Likely, Possible }

/// One found reason. `id` is translated in the UI (cause_<id>_t / cause_<id>_p); `fix` names an automatic change.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Cause { pub id: String, pub sure: Sure, pub fix: Option<String>, pub lines: Vec<Line> }

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Diagnosis {
    pub file: String,
    pub kind: String, // "start" | "crash"
    pub time: String,
    pub stage: Option<Stage>,
    pub opencore: Option<String>,
    pub chosen: Option<String>,
    pub debug: bool,
    pub causes: Vec<Cause>,
    pub last: Vec<Line>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LogFile { pub path: String, pub kind: String, pub time: String }

/// "opencore-2026-12-23-101500.txt" → ("start", "2026-12-23 10:15:00")
pub fn file_kind(name: &str) -> Option<(&'static str, String)> {
    let l = name.to_ascii_lowercase();
    let (kind, rest) = if let Some(r) = l.strip_prefix("opencore-") { ("start", r) } else if let Some(r) = l.strip_prefix("panic-") { ("crash", r) } else { return None };
    let t = rest.strip_suffix(".txt")?;
    let p: Vec<&str> = t.split('-').collect();
    if p.len() != 4 || p[0].len() != 4 || p[1].len() != 2 || p[2].len() != 2 || p[3].len() != 6 || !t.chars().all(|c| c.is_ascii_digit() || c == '-') { return None; }
    Some((kind, format!("{}-{}-{} {}:{}:{}", p[0], p[1], p[2], &p[3][..2], &p[3][2..4], &p[3][4..])))
}

/// Log files in the root of the given folders (every drive letter on Windows), newest first.
pub fn find(roots: &[PathBuf]) -> Vec<LogFile> {
    let mut out = vec![];
    for r in roots {
        let Ok(rd) = std::fs::read_dir(r) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if let Some((kind, time)) = file_kind(&name) {
                out.push(LogFile { path: e.path().display().to_string(), kind: kind.into(), time });
            }
        }
    }
    out.sort_by(|a, b| b.time.cmp(&a.time));
    out
}

/// Every drive root that exists (Windows: C:\ … Z:\).
pub fn drive_roots() -> Vec<PathBuf> {
    if cfg!(windows) {
        ('C'..='Z').map(|c| PathBuf::from(format!("{}:\\", c))).filter(|p| p.exists()).collect()
    } else {
        vec![]
    }
}

/// "12:345 00:001 OC: Text" → (12345 ms, "OC: Text")
fn split(line: &str) -> Option<(u64, &str)> {
    let time = |s: &str| -> Option<u64> {
        let (a, b) = s.split_once(':')?;
        if a.is_empty() || b.len() != 3 || !a.bytes().all(|c| c.is_ascii_digit()) || !b.bytes().all(|c| c.is_ascii_digit()) { return None; }
        Some(a.parse::<u64>().ok()? * 1000 + b.parse::<u64>().ok()?)
    };
    let (first, rest) = line.split_once(' ')?;
    let (second, rest) = rest.split_once(' ').unwrap_or((rest, ""));
    time(second)?;
    Some((time(first)?, rest))
}

fn lines_of(bytes: &[u8]) -> Vec<Line> {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    let text = String::from_utf8_lossy(&bytes[..end]);
    text.lines().take(20_000).enumerate().filter_map(|(i, l)| {
        let l = l.trim_end();
        if l.is_empty() { return None; }
        let (ms, t) = match split(l) { Some((m, t)) => (Some(m), t), None => (None, l) };
        Some(Line { n: i + 1, ms, text: t.to_string() })
    }).collect()
}

const STAGES: &[(Stage, &[&str])] = &[
    (Stage::OpenCore, &["OC: Starting OpenCore", "OC: Booter path"]),
    (Stage::Settings, &["OC: Loaded configuration of "]),
    (Stage::Menu, &["OCB: Showing menu"]),
    (Stage::Chosen, &["OCB: Should boot from "]),
    (Stage::AppleStarter, &["AAPL: ", "EBPF: "]),
    (Stage::Kernel, &["OC: Prelinked status - ", "OC: Mkext status - "]),
];

fn stage(lines: &[Line]) -> Stage {
    let mut s = Stage::Unknown;
    for l in lines {
        if l.text.contains("LOG:EXITBS:START") { s = s.max(Stage::HandedOver); continue; }
        for (st, starts) in STAGES { if starts.iter().any(|p| l.text.starts_with(p)) { s = s.max(*st); } }
    }
    s
}

struct Rule { id: &'static str, sure: Sure, any: &'static [&'static [&'static str]], fix: Option<&'static str> }

/// All parts of one entry must appear in the line, in order.
fn hit(line: &str, parts: &[&str]) -> bool {
    let mut from = 0;
    for p in parts { match line[from..].find(p) { Some(i) => from += i + p.len(), None => return false } }
    true
}

const OC_RULES: &[Rule] = &[
    Rule { id: "settings_damaged", sure: Sure::Certain, any: &[&["OC: Failed to parse configuration"], &["OC: Failed to load configuration"]], fix: Some("rebuild") },
    Rule { id: "vault", sure: Sure::Certain, any: &[&["OC: Configuration requires vault"], &["OC: Invalid Vault mode"], &["OCST: Invalid vault signature"]], fix: Some("rebuild") },
    Rule { id: "secure_boot", sure: Sure::Certain, any: &[&["OC: Failed to find SB model"], &["OCB: Apple Secure Boot prohibits this boot entry"], &["OCSB: No suitable signature"], &["OCB: LoadImage failed - Security Violation"]], fix: Some("secure_boot_off") },
    Rule { id: "old_memory_driver", sure: Sure::Certain, any: &[&["OCABC: Found legacy AptioMemoryFix driver"]], fix: Some("rebuild") },
    Rule { id: "mixed_versions", sure: Sure::Certain, any: &[&["OCABC: Incompatible OpenRuntime"]], fix: Some("rebuild") },
    Rule { id: "driver_missing", sure: Sure::Certain, any: &[&["OC: Driver ", " cannot be found"], &["OC: Driver ", " cannot be loaded"], &["OC: Driver ", " cannot be started"]], fix: Some("rebuild") },
    Rule { id: "kext_missing", sure: Sure::Certain, any: &[&["OC: Image ", " is missing for "], &["OC: Plist ", " is missing for "]], fix: Some("rebuild") },
    Rule { id: "kext_refused", sure: Sure::Likely, any: &[&["Prelink inject prepare error"], &["OC: ", " insertion error"], &["Plist-only kext has "]], fix: Some("rebuild") },
    Rule { id: "settings_version", sure: Sure::Likely, any: &[&["OCS: No schema for "], &["OCS: Missing key "], &["OCS: No type match for "]], fix: Some("rebuild") },
    Rule { id: "installer_damaged", sure: Sure::Certain, any: &[&["OCB: Missing DMG signature"], &["OCB: DMG is not trusted"], &["OCB: DMG has been altered"]], fix: Some("rewrite_stick") },
    Rule { id: "nothing_to_start", sure: Sure::Certain, any: &[&["OCB: System has no boot entries"]], fix: Some("rebuild") },
    Rule { id: "no_memory", sure: Sure::Likely, any: &[&["OCABC: Memory pool allocation failure"], &["AAPL: ", "allocate runtime area"], &["AAPL: ", "Buffer Too Small"]], fix: Some("memory") },
    Rule { id: "no_slide", sure: Sure::Likely, any: &[&["OCABC: No slide values are usable"]], fix: Some("memory") },
    Rule { id: "wrong_mac", sure: Sure::Certain, any: &[&["AAPL: ", "is not supported"]], fix: None },
    Rule { id: "acpi_table", sure: Sure::Possible, any: &[&["OC: Failed to find ACPI "], &["OC: Failed to add ACPI "], &["OC: ACPI patch (", " is borked"]], fix: Some("rebuild") },
    Rule { id: "kernel_patch", sure: Sure::Possible, any: &[&["OCAK: [FAIL] "], &["OC: Kernel patch ", " is borked"]], fix: None },
    Rule { id: "hand_over", sure: Sure::Likely, any: &[&["OCABC: ExitBootServices failed twice"], &["OCABC: Failed to get MapKey for ExitBootServices"]], fix: Some("exit_boot") },
];

const CRASH_RULES: &[Rule] = &[
    Rule { id: "crash_memory", sure: Sure::Likely, any: &[&["Invalid frame pointer"]], fix: Some("memory") },
    Rule { id: "crash_kexts", sure: Sure::Likely, any: &[&["annot perform kext summary"]], fix: Some("rebuild") },
    Rule { id: "crash_cores", sure: Sure::Likely, any: &[&["max_cpus_from_firmware not yet initialized"]], fix: Some("runtime_defrag") },
    Rule { id: "crash_clock", sure: Sure::Certain, any: &[&["Wrong CD clock frequency"], &["Wrong CD Clock Frequency"], &["Unsupported CD clock decimal frequency"]], fix: Some("arg:-igfxcdc") },
    Rule { id: "crash_dvmt", sure: Sure::Certain, any: &[&["Unsupported ICL SKU"]], fix: Some("arg:-igfxdvmt") },
    Rule { id: "crash_topology", sure: Sure::Likely, any: &[&["x86_validate_topology"]], fix: Some("rebuild") },
    Rule { id: "crash_tsc", sure: Sure::Likely, any: &[&["Non-monotonic time"]], fix: Some("kext:CpuTscSync") },
    Rule { id: "crash_initproc", sure: Sure::Possible, any: &[&["initproc failed to start"], &["initproc exited"]], fix: None },
    Rule { id: "crash_smc", sure: Sure::Likely, any: &[&["stall[", "AppleACPICPU"], &["busy timeout[", "AppleACPICPU"]], fix: Some("rebuild") },
    Rule { id: "crash_cpupm", sure: Sure::Likely, any: &[&["AppleIntelCPUPowerManagement"]], fix: Some("cfg_lock") },
    Rule { id: "crash_i225", sure: Sure::Likely, any: &[&["AppleIntelI210Ethernet"]], fix: None },
];

fn search(rules: &[Rule], lines: &[Line]) -> Vec<Cause> {
    let mut out: Vec<Cause> = vec![];
    for r in rules {
        let found: Vec<Line> = lines.iter().filter(|l| r.any.iter().any(|parts| hit(&l.text, parts))).take(3).cloned().collect();
        if !found.is_empty() { out.push(Cause { id: r.id.into(), sure: r.sure, fix: r.fix.map(String::from), lines: found }); }
    }
    out
}

pub fn diagnose_bytes(file: &str, bytes: &[u8]) -> Diagnosis {
    let name = Path::new(file).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let (kind, time) = file_kind(&name).map(|(k, t)| (k.to_string(), t)).unwrap_or(("start".into(), String::new()));
    let lines = lines_of(bytes);
    if kind == "crash" {
        let causes = search(CRASH_RULES, &lines);
        let last = lines.iter().take(40).cloned().collect();
        return Diagnosis { file: file.into(), kind, time, stage: None, opencore: None, chosen: None, debug: true, causes, last };
    }
    let st = stage(&lines);
    let opencore = lines.iter().rev().find_map(|l| l.text.strip_prefix("OC: OpenCore ")).and_then(|r| {
        // "DBG-108-2025-12-01 is loading…" → 1.0.8
        let d = r.split(' ').next()?.split('-').nth(1)?;
        (d.len() >= 3 && d.bytes().all(|c| c.is_ascii_digit())).then(|| format!("{}.{}.{}", &d[..1], &d[1..2], &d[2..]))
    });
    let debug = lines.iter().any(|l| l.text.contains("OpenCore DBG-"));
    let chosen = lines.iter().rev().find_map(|l| l.text.strip_prefix("OCB: Should boot from "))
        .and_then(|r| r.split_once(". ").map(|(_, x)| x.rsplit_once(" (T:").map(|(n, _)| n).unwrap_or(x).to_string()));
    let mut causes = search(OC_RULES, &lines);
    // A start that ends before the menu with no known message: the stick's EFI files or the BIOS
    if causes.is_empty() && st < Stage::Menu && st != Stage::Unknown {
        causes.push(Cause { id: "ends_early".into(), sure: Sure::Possible, fix: Some("rebuild".into()), lines: lines.iter().rev().take(3).cloned().collect() });
    }
    let last = lines.iter().rev().take(30).cloned().collect::<Vec<_>>().into_iter().rev().collect();
    Diagnosis { file: file.into(), kind, time, stage: Some(st), opencore, chosen, debug, causes, last }
}

pub fn diagnose_file(path: &str) -> anyhow::Result<Diagnosis> {
    let meta = std::fs::metadata(path)?;
    if meta.len() > 4 << 20 { anyhow::bail!("Fayl juda katta"); }
    Ok(diagnose_bytes(path, &std::fs::read(path)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "00:000 00:000 OC: Starting OpenCore...\n00:010 00:010 OC: OpenCore DBG-108-2025-12-01 is loading in Optional mode (0/0)...\n00:120 00:110 OC: Loaded configuration of 12345 bytes\n00:300 00:180 OC: Driver HfsPlus.efi at 3 cannot be found!\n01:200 00:900 OCB: Showing menu...\n05:000 03:800 OCB: Should boot from 2. Install macOS Ventura (T:2|F:0|G:0|E:1|DEF:0)\n";

    #[test]
    fn names() {
        assert_eq!(file_kind("opencore-2026-12-23-101500.txt"), Some(("start", "2026-12-23 10:15:00".into())));
        assert_eq!(file_kind("panic-2026-12-23-101500.txt").unwrap().0, "crash");
        assert!(file_kind("opencore.txt").is_none());
    }

    #[test]
    fn reads_a_start() {
        let d = diagnose_bytes("E:\\opencore-2026-12-23-101500.txt", LOG.as_bytes());
        assert_eq!(d.stage, Some(Stage::Chosen));
        assert_eq!(d.opencore.as_deref(), Some("1.0.8"));
        assert_eq!(d.chosen.as_deref(), Some("Install macOS Ventura"));
        assert!(d.debug);
        assert_eq!(d.causes[0].id, "driver_missing");
        assert_eq!(d.causes[0].fix.as_deref(), Some("rebuild"));
        assert_eq!(d.causes[0].lines[0].ms, Some(300));
    }

    #[test]
    fn reads_a_crash() {
        let d = diagnose_bytes("panic-2026-12-23-101500.txt", b"panic(cpu 0 caller 0xffffff): Wrong CD clock frequency\n");
        assert_eq!(d.causes[0].id, "crash_clock");
        assert_eq!(d.causes[0].fix.as_deref(), Some("arg:-igfxcdc"));
    }

    #[test]
    fn ordered_parts() {
        assert!(hit("OC: Driver X.efi at 1 cannot be found!", &["OC: Driver ", " cannot be found"]));
        assert!(!hit("cannot be found OC: Driver ", &["OC: Driver ", " cannot be found"]));
    }
}

/// Apply an automatic fix to the plan. `memory_try` picks the next memory setting to try.
/// Returns false when the fix needs no change in the plan (only a rebuild or a new stick).
pub fn apply_fix(plan: &mut crate::plan::Plan, rules: &crate::rules::Rules, fix: &str, base_booter: &serde_json::Map<String, serde_json::Value>, memory_try: usize) -> anyhow::Result<bool> {
    use serde_json::Value as J;
    let set = |m: &mut serde_json::Map<String, J>, k: &str, v: bool| { m.insert(k.into(), J::Bool(v)); };
    match fix {
        "rebuild" | "rewrite_stick" => Ok(false),
        "secure_boot_off" => { plan.secure_boot_model = "Disabled".into(); Ok(true) }
        "exit_boot" => { set(&mut plan.booter_quirks, "ForceExitBootServices", true); Ok(true) }
        "runtime_defrag" => { set(&mut plan.booter_quirks, "AvoidRuntimeDefrag", true); Ok(true) }
        "cfg_lock" => { set(&mut plan.kernel_quirks, "AppleCpuPmCfgLock", true); set(&mut plan.kernel_quirks, "AppleXcpmCfgLock", true); Ok(true) }
        "memory" => {
            // Each try starts from the built plan's own values and changes one group
            let mut b = base_booter.clone();
            let flip = |b: &mut serde_json::Map<String, J>, k: &str| { let v = b.get(k).and_then(|x| x.as_bool()).unwrap_or(false); b.insert(k.into(), J::Bool(!v)); };
            match memory_try % 4 {
                0 => flip(&mut b, "SetupVirtualMap"),
                1 => flip(&mut b, "DevirtualiseMmio"),
                2 => { set(&mut b, "RebuildAppleMemoryMap", true); set(&mut b, "SyncRuntimePermissions", true); set(&mut b, "EnableWriteUnprotector", false); }
                _ => { set(&mut b, "ProvideCustomSlide", true); set(&mut b, "AvoidRuntimeDefrag", true); }
            }
            plan.booter_quirks = b;
            Ok(true)
        }
        f if f.starts_with("arg:") => {
            let a = &f[4..];
            if !plan.boot_args.iter().any(|x| x == a) { plan.boot_args.push(a.into()); }
            Ok(true)
        }
        f if f.starts_with("kext:") => {
            let k = &f[5..];
            if rules.kext(k).is_none() { anyhow::bail!("{} uçun qoida yöq", k); }
            if !plan.kexts.iter().any(|x| x.name == k) {
                let order = rules.kext(k).and_then(|r| r["order"].as_i64()).unwrap_or(50);
                plan.kexts.push(crate::plan::KextChoice { name: k.into(), reason: "Yuklaniş jurnali böyiça".into(), enabled: true, order });
                plan.kexts.sort_by_key(|x| x.order);
            }
            Ok(true)
        }
        _ => anyhow::bail!("Nomaʼlum tuzatiş: {}", fix),
    }
}
