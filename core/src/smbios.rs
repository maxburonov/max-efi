//! SMBIOS generation via OpenCore's bundled `macserial` (Utilities/macserial).
//! ROM is derived from the primary Ethernet MAC; SystemUUID is random v4.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Smbios {
    pub model: String,
    pub serial: String,
    pub mlb: String,
    pub uuid: String,
    pub rom: String, // 12 hex chars
}

pub fn generate(opencore_dir: &Path, model: &str, mac: Option<&str>) -> Result<Smbios> {
    let bin = macserial_path(opencore_dir).context("macserial topilmadi (OpenCore Utilities)")?;
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)); }
    let out = crate::quiet_cmd(&bin).args(["--model", model, "--num", "1"]).output().context("macserial ishga tushmadi")?;
    let s = String::from_utf8_lossy(&out.stdout);
    // "C02XXXXXXXXX | C02XXXXXXXXXXXXXX"
    let line = s.lines().find(|l| l.contains('|')).context("macserial natija bermadi")?;
    let mut parts = line.split('|').map(|x| x.trim().to_string());
    let serial = parts.next().unwrap_or_default();
    let mlb = parts.next().unwrap_or_default();
    let rom = match mac {
        Some(m) => m.replace(':', "").replace('-', "").to_uppercase(),
        None => random_rom(),
    };
    Ok(Smbios { model: model.into(), serial, mlb, uuid: uuid::Uuid::new_v4().to_string().to_uppercase(), rom })
}

/// Used only when macserial is unavailable: NOT valid for iMessage, replace later.
pub fn placeholder(model: &str, mac: Option<&str>) -> Smbios {
    let u = uuid::Uuid::new_v4().simple().to_string().to_uppercase();
    Smbios { model: model.into(), serial: format!("C02{}", &u[..9]), mlb: format!("C02{}", &u[..14]), uuid: uuid::Uuid::new_v4().to_string().to_uppercase(), rom: mac.map(|m| m.chars().filter(|c| c.is_ascii_hexdigit()).collect::<String>().to_uppercase()).unwrap_or_else(random_rom) }
}

fn random_rom() -> String {
    // Apple OUI prefix + random
    let u = uuid::Uuid::new_v4();
    let b = u.as_bytes();
    format!("D4619D{:02X}{:02X}{:02X}", b[0], b[1], b[2])
}

pub fn macserial_path(oc: &Path) -> Option<std::path::PathBuf> {
    let names: &[&str] = if cfg!(target_os = "macos") { &["macserial"] } else if cfg!(windows) { &["macserial.exe"] } else { &["macserial.linux", "macserial"] };
    for n in names {
        let p = oc.join("Utilities").join("macserial").join(n);
        if p.exists() { return Some(p); }
    }
    None
}

pub fn ocvalidate_path(oc: &Path) -> Option<std::path::PathBuf> {
    let names: &[&str] = if cfg!(target_os = "macos") { &["ocvalidate"] } else if cfg!(windows) { &["ocvalidate.exe"] } else { &["ocvalidate.linux", "ocvalidate"] };
    for n in names {
        let p = oc.join("Utilities").join("ocvalidate").join(n);
        if p.exists() { return Some(p); }
    }
    None
}
