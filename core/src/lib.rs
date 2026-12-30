//! Max EFI core — hardware scan → rules → plan → EFI.
//!
//! Pipeline:
//!   scan::scan()            → HardwareProfile (JSON, portable)
//!   plan::make_plan()       → Plan (what to do, compat %, warnings)
//!   build::build_efi()      → EFI folder + config.plist + report

pub mod profile;
pub mod scan;
pub mod winscan;
pub mod recovery;
pub mod usb;
pub mod bios;
pub mod usbports;
pub mod aml;
pub mod startlog;
pub mod applog;
pub mod rules;
pub mod plan;
pub mod fetch;
pub mod config;
pub mod build;
pub mod smbios;
pub mod report;
pub mod version;

pub use profile::HardwareProfile;
pub use plan::{Plan, make_plan};
pub use build::{build_efi, BuildOptions, BuildProgress};

/// Directory with the rules JSON files. Resolved in this order:
/// 1. `MAXEFI_RULES` env var
/// 2. `rules/` next to the executable
/// 3. `../rules`, `../../rules` (dev tree)
pub fn rules_dir() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("MAXEFI_RULES") {
        return p.into();
    }
    let exe = std::env::current_exe().ok();
    let mut cands = vec![];
    if let Some(e) = exe {
        let d = e.parent().map(|p| p.to_path_buf());
        if let Some(d) = d {
            cands.push(d.join("rules"));
            cands.push(d.join("../rules"));
            cands.push(d.join("../../rules"));
            cands.push(d.join("../../../rules"));
            cands.push(d.join("../Resources/rules")); // macOS .app bundle
        }
    }
    cands.push("rules".into());
    for c in cands {
        if c.join("cpu.json").exists() {
            return c;
        }
    }
    "rules".into()
}

/// Cache dir for downloaded OpenCore / kext archives.
pub fn cache_dir() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("MAXEFI_CACHE") {
        return p.into();
    }
    dirs::cache_dir().unwrap_or_else(|| ".".into()).join("MaxEFI")
}

/// `Command` that never flashes a console window on Windows (GUI app).
pub fn quiet_cmd<S: AsRef<std::ffi::OsStr>>(program: S) -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// User-facing error with a stable code the UI translates: "[code] Uzbek text".
/// The text after the code is the fallback shown when the UI has no translation.
pub fn uerr(code: &str, text: impl std::fmt::Display) -> anyhow::Error {
    anyhow::anyhow!("[{}] {}", code, text)
}
