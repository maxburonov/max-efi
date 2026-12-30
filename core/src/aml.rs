//! Small AML writer and the SSDTs Max EFI makes for the exact PC.
//!
//! Prebuilt SSDTs assume ACPI names such as \_SB.PCI0.LPCB or \_SB.PR00. Boards differ
//! (SBRG, LPC0, \_PR.CPU0, …), and a wrong name means the table does nothing. Windows tells
//! the real names (DEVPKEY_Device_BiosDeviceName), so the tables are written for them here.
//! Only the opcodes these tables need are implemented.

use crate::profile::HardwareProfile;

// ---------------------------------------------------------------- encoding

pub fn pkg_length(content: usize) -> Vec<u8> {
    for n in 1..=4usize {
        let total = content + n;
        if n == 1 {
            if total <= 0x3F { return vec![total as u8]; }
            continue;
        }
        if total < (1usize << (4 + 8 * (n - 1))) {
            let mut v = vec![(((n - 1) as u8) << 6) | (total & 0x0F) as u8];
            for i in 0..n - 1 { v.push(((total >> (4 + 8 * i)) & 0xFF) as u8); }
            return v;
        }
    }
    panic!("AML package too large");
}

fn seg(s: &str) -> [u8; 4] {
    let mut out = [b'_'; 4];
    for (i, b) in s.bytes().take(4).enumerate() { out[i] = b.to_ascii_uppercase(); }
    out
}

/// "\\_SB.PCI0.LPCB" → AML NameString
pub fn name_string(path: &str) -> Vec<u8> {
    let mut v = vec![];
    let mut rest = path;
    if let Some(r) = rest.strip_prefix('\\') { v.push(b'\\'); rest = r; }
    while let Some(r) = rest.strip_prefix('^') { v.push(b'^'); rest = r; }
    let segs: Vec<&str> = rest.split('.').filter(|s| !s.is_empty()).collect();
    match segs.len() {
        0 => v.push(0x00),
        1 => v.extend_from_slice(&seg(segs[0])),
        2 => { v.push(0x2E); v.extend_from_slice(&seg(segs[0])); v.extend_from_slice(&seg(segs[1])); }
        n => { v.push(0x2F); v.push(n as u8); for s in segs { v.extend_from_slice(&seg(s)); } }
    }
    v
}

pub fn int(n: u64) -> Vec<u8> {
    match n {
        0 => vec![0x00],
        1 => vec![0x01],
        2..=0xFF => vec![0x0A, n as u8],
        0x100..=0xFFFF => { let mut v = vec![0x0B]; v.extend_from_slice(&(n as u16).to_le_bytes()); v }
        0x1_0000..=0xFFFF_FFFF => { let mut v = vec![0x0C]; v.extend_from_slice(&(n as u32).to_le_bytes()); v }
        _ => { let mut v = vec![0x0E]; v.extend_from_slice(&n.to_le_bytes()); v }
    }
}

pub fn string(s: &str) -> Vec<u8> { let mut v = vec![0x0D]; v.extend_from_slice(s.as_bytes()); v.push(0); v }

/// EisaId("PNP0C09") as a DWord constant
pub fn eisa_id(id: &str) -> Vec<u8> {
    let b = id.as_bytes();
    let c = |i: usize| (b[i] - 0x40) & 0x1F;
    let hex = u16::from_str_radix(&id[3..7], 16).unwrap_or(0);
    let bytes = [(c(0) << 2) | (c(1) >> 3), ((c(1) & 0x07) << 5) | c(2), (hex >> 8) as u8, (hex & 0xFF) as u8];
    let mut v = vec![0x0C];
    v.extend_from_slice(&bytes);
    v
}

fn with_pkg(op: &[u8], body: Vec<u8>) -> Vec<u8> {
    let mut v = op.to_vec();
    v.extend(pkg_length(body.len()));
    v.extend(body);
    v
}
fn cat(parts: &[Vec<u8>]) -> Vec<u8> { parts.concat() }

pub fn scope(path: &str, terms: Vec<u8>) -> Vec<u8> { with_pkg(&[0x10], cat(&[name_string(path), terms])) }
pub fn device(name: &str, terms: Vec<u8>) -> Vec<u8> { with_pkg(&[0x5B, 0x82], cat(&[name_string(name), terms])) }
pub fn name(n: &str, value: Vec<u8>) -> Vec<u8> { cat(&[vec![0x08], name_string(n), value]) }
pub fn method(n: &str, args: u8, terms: Vec<u8>) -> Vec<u8> { with_pkg(&[0x14], cat(&[name_string(n), vec![args & 7], terms])) }
pub fn if_(pred: Vec<u8>, terms: Vec<u8>) -> Vec<u8> { with_pkg(&[0xA0], cat(&[pred, terms])) }
pub fn else_(terms: Vec<u8>) -> Vec<u8> { with_pkg(&[0xA1], terms) }
pub fn ret(v: Vec<u8>) -> Vec<u8> { cat(&[vec![0xA4], v]) }
pub fn lequal(a: Vec<u8>, b: Vec<u8>) -> Vec<u8> { cat(&[vec![0x93], a, b]) }
pub fn store(src: Vec<u8>, dst: Vec<u8>) -> Vec<u8> { cat(&[vec![0x70], src, dst]) }
pub fn arg(n: u8) -> Vec<u8> { vec![0x68 + n] }
pub fn osi_darwin() -> Vec<u8> { cat(&[name_string("_OSI"), string("Darwin")]) }
pub fn buffer(data: &[u8]) -> Vec<u8> { with_pkg(&[0x11], cat(&[int(data.len() as u64), data.to_vec()])) }
pub fn package(items: Vec<Vec<u8>>) -> Vec<u8> { let n = items.len() as u8; with_pkg(&[0x12], cat(&[vec![n], items.concat()])) }
/// External (path, type) — 1 Integer, 6 Device, 8 Method, 0xC Processor
pub fn external(path: &str, ty: u8) -> Vec<u8> { cat(&[vec![0x15], name_string(path), vec![ty, 0]]) }

/// `If (_OSI ("Darwin")) { Return (on) } Else { Return (Zero) }` as a _STA method
pub fn sta_darwin(on: u64) -> Vec<u8> {
    method("_STA", 0, cat(&[if_(osi_darwin(), ret(int(on))), else_(ret(int(0)))]))
}

/// _DSM that answers function 0 with "1 function" and otherwise returns `props`
pub fn dsm(props: Vec<Vec<u8>>) -> Vec<u8> {
    method("_DSM", 4, cat(&[if_(lequal(arg(2), int(0)), ret(buffer(&[0x03]))), ret(package(props))]))
}

/// A complete SSDT with header and checksum.
pub fn table(table_id: &str, body: Vec<u8>) -> Vec<u8> {
    let len = 36 + body.len();
    let mut t = Vec::with_capacity(len);
    t.extend_from_slice(b"SSDT");
    t.extend_from_slice(&(len as u32).to_le_bytes());
    t.push(2); // revision
    t.push(0); // checksum, below
    t.extend_from_slice(b"MAXEFI");
    let mut id = [b' '; 8];
    for (i, b) in table_id.bytes().take(8).enumerate() { id[i] = b; }
    t.extend_from_slice(&id);
    t.extend_from_slice(&0x0000_3000u32.to_le_bytes());
    t.extend_from_slice(b"MAXE");
    t.extend_from_slice(&0x2026_1230u32.to_le_bytes());
    t.extend(body);
    let sum = t.iter().fold(0u8, |a, b| a.wrapping_add(*b));
    t[9] = 0u8.wrapping_sub(sum);
    t
}

// ---------------------------------------------------------------- the tables

/// Normalise a firmware path: "\\_SB_.PCI0.LPCB" style, segments trimmed of padding for names
pub fn clean_path(p: &str) -> String {
    let p = p.trim();
    if p.is_empty() { return String::new(); }
    let body = p.trim_start_matches('\\');
    format!("\\{}", body.split('.').map(|s| s.trim_end_matches('_')).map(|s| if s.is_empty() { "_" } else { s }).collect::<Vec<_>>().join("."))
}

/// LPC/eSPI bridge path: PCI 00:1f.0 (Intel) or 00:14.3 (AMD)
pub fn lpc_path(hw: &HardwareProfile) -> Option<String> {
    hw.all_pci.iter()
        .find(|d| (d.addr == "00:1f.0" || d.addr == "00:14.3") && d.class.starts_with("06") && !d.acpi.is_empty())
        .or_else(|| hw.all_pci.iter().find(|d| d.class == "0601" && !d.acpi.is_empty()))
        .map(|d| clean_path(&d.acpi))
}

/// First processor object path
pub fn cpu_path(hw: &HardwareProfile) -> Option<String> {
    let mut cpus: Vec<&str> = hw.acpi.iter().filter(|d| d.hid == "ACPI0007" && !d.path.is_empty()).map(|d| d.path.as_str()).collect();
    cpus.sort_by_key(|p| (p.len(), p.to_string()));
    cpus.first().map(|p| clean_path(p))
}

fn has_device_named(hw: &HardwareProfile, leaf: &str) -> bool {
    hw.acpi.iter().any(|d| crate::usbports::acpi_leaf(&d.path).eq_ignore_ascii_case(leaf))
        || hw.all_pci.iter().any(|d| crate::usbports::acpi_leaf(&d.acpi).eq_ignore_ascii_case(leaf))
}

pub fn ssdt_plug(hw: &HardwareProfile) -> Option<Vec<u8>> {
    let cpu = cpu_path(hw)?;
    let ty = if cpu.to_uppercase().starts_with("\\_PR") { 0x0C } else { 0x06 };
    let dsm = dsm(vec![string("plugin-type"), int(1)]);
    Some(table("CpuPlug", cat(&[external(&cpu, ty), scope(&cpu, if_(osi_darwin(), dsm))])))
}

/// Fake EC (named EC, macOS 10.15+ needs one) and USBX power properties (Skylake and newer).
pub fn ssdt_ec(hw: &HardwareProfile, usbx: bool) -> Option<Vec<u8>> {
    let lpc = lpc_path(hw)?;
    let mut body = vec![external(&lpc, 0x06)];
    if !has_device_named(hw, "EC") {
        body.push(scope(&lpc, device("EC", cat(&[name("_HID", string("ACID0001")), sta_darwin(0x0F)]))));
    }
    if usbx {
        let props = vec![
            string("kUSBSleepPowerSupply"), int(0x13EC), string("kUSBSleepPortCurrentLimit"), int(0x0834),
            string("kUSBWakePowerSupply"), int(0x13EC), string("kUSBWakePortCurrentLimit"), int(0x0834),
        ];
        body.push(scope("\\_SB", device("USBX", cat(&[name("_ADR", int(0)), dsm(props), sta_darwin(0x0F)]))));
    }
    if body.len() == 1 { return None; }
    Some(table(if usbx { "EcUsbx" } else { "Ec" }, body.concat()))
}

/// 300-series+ boards with an AWAC clock: switch it off for macOS so the old RTC answers.
pub fn ssdt_awac(hw: &HardwareProfile) -> Option<Vec<u8>> {
    hw.acpi_path("ACPI000E")?;
    Some(table("Awac", cat(&[external("\\STAS", 1), scope("\\", if_(osi_darwin(), store(int(1), name_string("\\STAS"))))])))
}

/// Without any RTC device, macOS needs one: a fake RTC0 under the LPC bridge.
pub fn ssdt_rtc0(hw: &HardwareProfile) -> Option<Vec<u8>> {
    if hw.acpi_path("PNP0B00").is_some() { return None; }
    let lpc = lpc_path(hw)?;
    // IO (Decode16, 0x70, 0x70, 0x01, 0x08) + IRQNoFlags () {8} + EndTag
    let crs = [0x47, 0x01, 0x70, 0x00, 0x70, 0x00, 0x01, 0x08, 0x22, 0x00, 0x01, 0x79, 0x00];
    let dev = device("RTC0", cat(&[name("_HID", eisa_id("PNP0B00")), name("_CRS", buffer(&crs)), sta_darwin(0x0F)]));
    Some(table("Rtc0", cat(&[external(&lpc, 0x06), scope(&lpc, dev)])))
}

/// 300-series: PMC memory region so macOS keeps NVRAM.
pub fn ssdt_pmc(hw: &HardwareProfile) -> Option<Vec<u8>> {
    let lpc = lpc_path(hw)?;
    // Memory32Fixed (ReadWrite, 0xFE000000, 0x00010000) + EndTag
    let mut crs = vec![0x86, 0x09, 0x00, 0x01];
    crs.extend_from_slice(&0xFE00_0000u32.to_le_bytes());
    crs.extend_from_slice(&0x0001_0000u32.to_le_bytes());
    crs.extend_from_slice(&[0x79, 0x00]);
    let dev = device("PMCR", cat(&[name("_HID", eisa_id("APP9876")), sta_darwin(0x0B), name("_CRS", buffer(&crs))]));
    Some(table("Pmcr", cat(&[external(&lpc, 0x06), scope(&lpc, dev)])))
}

/// Laptop backlight device for WhateverGreen; _UID by GPU generation.
pub fn ssdt_pnlf(cpu_gen: &str) -> Vec<u8> {
    let uid = match cpu_gen {
        "sandy" | "ivy" => 14,
        "haswell" | "broadwell" => 15,
        "skylake" | "kabylake" => 16,
        _ => 19,
    };
    let dev = device("PNLF", cat(&[name("_HID", eisa_id("APP0002")), name("_CID", string("backlight")), name("_UID", int(uid)), sta_darwin(0x0B)]));
    table("Pnlf", scope("\\_SB", dev))
}

/// Which SSDT names Max EFI can write itself, given what Windows told about ACPI.
/// Returns (file name, bytes) or None to fall back to the prebuilt download.
pub fn generate(name: &str, hw: &HardwareProfile, cpu_gen: &str) -> Option<(String, Vec<u8>)> {
    if hw.acpi.is_empty() && hw.all_pci.iter().all(|d| d.acpi.is_empty()) { return None; }
    let usbx_gen = !matches!(cpu_gen, "sandy" | "ivy" | "haswell" | "broadwell" | "haswell-e");
    let t = match name {
        "SSDT-PLUG" => ssdt_plug(hw),
        "SSDT-EC-USBX" => ssdt_ec(hw, usbx_gen),
        "SSDT-EC" => ssdt_ec(hw, false),
        "SSDT-AWAC" => ssdt_awac(hw).or_else(|| ssdt_rtc0(hw)),
        "SSDT-RTC0" => ssdt_rtc0(hw),
        "SSDT-PMC" => ssdt_pmc(hw),
        "SSDT-PNLF" => Some(ssdt_pnlf(cpu_gen)),
        _ => None,
    }?;
    Some((format!("{}.aml", name), t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{AcpiDevice, PciDevice};

    fn pc() -> HardwareProfile {
        HardwareProfile {
            all_pci: vec![PciDevice { addr: "00:1f.0".into(), class: "0601".into(), acpi: "\\_SB_.PCI0.SBRG".into(), ..Default::default() }],
            acpi: vec![
                AcpiDevice { hid: "ACPI0007".into(), path: "\\_SB_.PR00".into(), class: "Processor".into() },
                AcpiDevice { hid: "ACPI0007".into(), path: "\\_SB_.PR01".into(), class: "Processor".into() },
                AcpiDevice { hid: "ACPI000E".into(), path: "\\_SB_.AWAC".into(), class: "System".into() },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn encodings() {
        assert_eq!(pkg_length(10), vec![11]);
        assert_eq!(pkg_length(0x3E), vec![0x3F]);
        assert_eq!(pkg_length(0x3F), vec![0x41, 0x04]); // 0x41 total → 0x40|1, 0x04
        assert_eq!(name_string("\\_SB.PCI0.LPCB"), vec![b'\\', 0x2F, 3, b'_', b'S', b'B', b'_', b'P', b'C', b'I', b'0', b'L', b'P', b'C', b'B']);
        assert_eq!(name_string("EC"), b"EC__".to_vec());
        assert_eq!(eisa_id("PNP0C09"), vec![0x0C, 0x41, 0xD0, 0x0C, 0x09]);
        assert_eq!(eisa_id("APP0002"), vec![0x0C, 0x06, 0x10, 0x00, 0x02]);
        assert_eq!(clean_path("\\_SB_.PCI0.SBRG"), "\\_SB.PCI0.SBRG");
    }

    #[test]
    fn tables_have_valid_checksums_and_names() {
        let hw = pc();
        assert_eq!(lpc_path(&hw).as_deref(), Some("\\_SB.PCI0.SBRG"));
        assert_eq!(cpu_path(&hw).as_deref(), Some("\\_SB.PR00"));
        for n in ["SSDT-PLUG", "SSDT-EC-USBX", "SSDT-AWAC", "SSDT-PMC", "SSDT-PNLF"] {
            let (_, t) = generate(n, &hw, "coffeelake").unwrap();
            assert_eq!(&t[..4], b"SSDT");
            assert_eq!(u32::from_le_bytes(t[4..8].try_into().unwrap()) as usize, t.len());
            assert_eq!(t.iter().fold(0u8, |a, b| a.wrapping_add(*b)), 0, "{} checksum", n);
        }
        let ec = generate("SSDT-EC-USBX", &hw, "coffeelake").unwrap().1;
        assert!(ec.windows(4).any(|w| w == b"SBRG"));
        assert!(ec.windows(4).any(|w| w == b"USBX"));
        // without an RTC and AWAC → AWAC table, RTC0 only when AWAC is missing
        let mut no_awac = pc();
        no_awac.acpi.retain(|d| d.hid != "ACPI000E");
        assert!(generate("SSDT-AWAC", &no_awac, "coffeelake").unwrap().1.windows(4).any(|w| w == b"RTC0"));
        // no ACPI data → fall back to downloads
        assert!(generate("SSDT-PLUG", &HardwareProfile::default(), "haswell").is_none());
    }
}

#[cfg(test)]
mod dump {
    /// MAXEFI_AML_DUMP=/dir cargo test -p maxefi-core aml::dump — writes the tables for `iasl -d`
    #[test]
    fn dump() {
        let Ok(dir) = std::env::var("MAXEFI_AML_DUMP") else { return };
        let hw = super::tests_pc();
        for n in ["SSDT-PLUG", "SSDT-EC-USBX", "SSDT-AWAC", "SSDT-RTC0", "SSDT-PMC", "SSDT-PNLF"] {
            let mut h = hw.clone();
            if n == "SSDT-RTC0" { h.acpi.retain(|d| d.hid != "ACPI000E"); }
            if let Some((f, t)) = super::generate(n, &h, "coffeelake") { std::fs::write(format!("{}/{}", dir, f), t).unwrap(); }
        }
    }
}
#[cfg(test)]
pub(crate) fn tests_pc() -> HardwareProfile {
    use crate::profile::{AcpiDevice, PciDevice};
    HardwareProfile {
        all_pci: vec![PciDevice { addr: "00:1f.0".into(), class: "0601".into(), acpi: "\\_SB_.PCI0.LPCB".into(), ..Default::default() }],
        acpi: vec![
            AcpiDevice { hid: "ACPI0007".into(), path: "\\_PR_.CPU0".into(), class: "Processor".into() },
            AcpiDevice { hid: "ACPI000E".into(), path: "\\_SB_.AWAC".into(), class: "System".into() },
        ],
        ..Default::default()
    }
}
