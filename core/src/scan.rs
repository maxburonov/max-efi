//! Hardware scanner: Windows (main target, see winscan.rs), Linux (/sys) and
//! macOS (ioreg, for an already-running hackintosh).

use crate::profile::*;
use anyhow::Result;
use std::fs;
use std::path::Path;
use std::process::Command;

pub fn scan() -> Result<HardwareProfile> {
    #[allow(unused_mut)]
    let mut p = if cfg!(target_os = "linux") {
        scan_linux()?
    } else if cfg!(target_os = "macos") {
        scan_macos()?
    } else if cfg!(windows) {
        { let mut p = crate::winscan::scan()?; p.usb_hosts = crate::usbports::read(); p }
    } else {
        anyhow::bail!("Bu platformada skaner yoʻq");
    };
    p.schema = 1;
    p.generated_at = chrono::Utc::now().to_rfc3339();
    p.laptop = is_laptop(&p.board.chassis);
    if p.chipset.is_empty() {
        p.chipset = guess_chipset(&p.board.product, &p.all_pci);
    }
    Ok(p)
}

fn is_laptop(chassis: &str) -> bool {
    let c = chassis.to_lowercase();
    c.contains("laptop") || c.contains("notebook") || c.contains("portable") || c.contains("convertible") || c.contains("tablet") || c == "9" || c == "10" || c == "14" || c == "31"
}

fn read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_default().trim().to_string()
}

fn run(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
}

// ---------------------------------------------------------------- Linux

fn scan_linux() -> Result<HardwareProfile> {
    let mut p = HardwareProfile { source_os: "linux".into(), ..Default::default() };

    // CPU
    let cpuinfo = read("/proc/cpuinfo");
    let mut cores = std::collections::HashSet::new();
    let mut threads = 0u32;
    for line in cpuinfo.lines() {
        let (k, v) = match line.split_once(':') { Some(kv) => (kv.0.trim(), kv.1.trim()), None => continue };
        match k {
            "model name" if p.cpu.name.is_empty() => p.cpu.name = v.into(),
            "vendor_id" if p.cpu.vendor.is_empty() => p.cpu.vendor = v.into(),
            "cpu family" if p.cpu.family == 0 => p.cpu.family = v.parse().unwrap_or(0),
            "model" if p.cpu.model == 0 => p.cpu.model = v.parse().unwrap_or(0),
            "stepping" if p.cpu.stepping == 0 => p.cpu.stepping = v.parse().unwrap_or(0),
            "flags" if p.cpu.flags.is_empty() => p.cpu.flags = v.split_whitespace().map(String::from).collect(),
            "core id" => { cores.insert(v.to_string()); }
            "processor" => threads += 1,
            _ => {}
        }
    }
    p.cpu.cores = cores.len().max(1) as u32;
    p.cpu.threads = threads.max(1);

    // Board / BIOS (sysfs, no root)
    p.board.manufacturer = read("/sys/class/dmi/id/board_vendor");
    p.board.product = read("/sys/class/dmi/id/board_name");
    p.board.bios_vendor = read("/sys/class/dmi/id/bios_vendor");
    p.board.bios_version = read("/sys/class/dmi/id/bios_version");
    p.board.bios_date = read("/sys/class/dmi/id/bios_date");
    p.board.chassis = read("/sys/class/dmi/id/chassis_type");
    p.board.uefi = Path::new("/sys/firmware/efi").exists();

    // Memory
    for line in read("/proc/meminfo").lines() {
        if let Some(v) = line.strip_prefix("MemTotal:") {
            let kb: f64 = v.trim().trim_end_matches(" kB").trim().parse().unwrap_or(0.0);
            p.memory_gb = (kb / 1024.0 / 1024.0 * 10.0).round() / 10.0;
        }
    }

    // PCI from sysfs
    if let Ok(rd) = fs::read_dir("/sys/bus/pci/devices") {
        let names = lspci_names();
        for e in rd.flatten() {
            let dir = e.path();
            let addr_full = e.file_name().to_string_lossy().to_string(); // 0000:00:02.0
            let addr = addr_full.splitn(2, ':').nth(1).unwrap_or(&addr_full).to_string();
            let vendor = hex4(&read(&format!("{}/vendor", dir.display())));
            let device = hex4(&read(&format!("{}/device", dir.display())));
            let sv = hex4(&read(&format!("{}/subsystem_vendor", dir.display())));
            let sd = hex4(&read(&format!("{}/subsystem_device", dir.display())));
            let class_raw = read(&format!("{}/class", dir.display())); // 0x030000
            let class = class_raw.trim_start_matches("0x").chars().take(4).collect::<String>().to_uppercase();
            let name = names.get(&addr).cloned().unwrap_or_default();
            let path = sysfs_devpath(&dir);
            let d = PciDevice { addr, vendor, device, subsys_vendor: sv, subsys_device: sd, class, name, path, acpi: String::new() };
            match d.class.as_str() {
                "0300" | "0380" | "0302" => p.gpus.push(d.clone()),
                "0403" => p.audio_controllers.push(d.clone()),
                "0200" => p.ethernet.push(d.clone()),
                "0280" => p.wifi.push(d.clone()),
                "0C03" => p.usb_controllers.push(d.clone()),
                _ => {}
            }
            p.all_pci.push(d);
        }
    }
    p.all_pci.sort_by(|a, b| a.addr.cmp(&b.addr));

    // HDA codecs: /proc/asound/card*/codec#* → "Vendor Id: 0x10ec0900"
    if let Ok(rd) = fs::read_dir("/proc/asound") {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if !n.starts_with("card") { continue; }
            if let Ok(rd2) = fs::read_dir(e.path()) {
                for c in rd2.flatten() {
                    let cn = c.file_name().to_string_lossy().to_string();
                    if !cn.starts_with("codec#") { continue; }
                    let txt = fs::read_to_string(c.path()).unwrap_or_default();
                    for line in txt.lines() {
                        if let Some(v) = line.trim().strip_prefix("Vendor Id:") {
                            let v = v.trim().trim_start_matches("0x");
                            if v.len() >= 8 {
                                let id = format!("{}:{}", &v[..4].to_uppercase(), &v[4..8].to_uppercase());
                                if !p.audio_codecs.contains(&id) { p.audio_codecs.push(id); }
                            }
                        }
                    }
                }
            }
        }
    }

    // USB devices (bluetooth is usually USB, class e0/01/01)
    if let Ok(rd) = fs::read_dir("/sys/bus/usb/devices") {
        for e in rd.flatten() {
            let d = e.path();
            let vid = read(&format!("{}/idVendor", d.display())).to_uppercase();
            let pid = read(&format!("{}/idProduct", d.display())).to_uppercase();
            if vid.is_empty() { continue; }
            let cls = read(&format!("{}/bDeviceClass", d.display()));
            let mut is_bt = cls == "e0";
            // interface class check
            if !is_bt {
                if let Ok(rd2) = fs::read_dir(&d) {
                    for i in rd2.flatten() {
                        let ic = read(&format!("{}/bInterfaceClass", i.path().display()));
                        let isc = read(&format!("{}/bInterfaceSubClass", i.path().display()));
                        if ic == "e0" && isc == "01" { is_bt = true; }
                    }
                }
            }
            if is_bt {
                let name = format!("{} {}", read(&format!("{}/manufacturer", d.display())), read(&format!("{}/product", d.display()))).trim().to_string();
                p.bluetooth.push(UsbDevice { vendor: vid, device: pid, name });
            }
        }
    }

    // Disks
    if let Ok(rd) = fs::read_dir("/sys/block") {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("loop") || n.starts_with("ram") || n.starts_with("zram") || n.starts_with("sr") { continue; }
            let base = format!("/sys/block/{}", n);
            let sectors: f64 = read(&format!("{}/size", base)).parse().unwrap_or(0.0);
            let size_gb = (sectors * 512.0 / 1e9 * 10.0).round() / 10.0;
            if size_gb < 1.0 { continue; }
            let model = read(&format!("{}/device/model", base));
            let removable = read(&format!("{}/removable", base)) == "1";
            let (has_windows, has_esp) = disk_partitions(&n);
            p.storage.push(Disk { name: n.clone(), model, size_gb, nvme: n.starts_with("nvme"), removable, has_windows, has_esp });
        }
    }

    // NIC MACs
    if let Ok(rd) = fs::read_dir("/sys/class/net") {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n == "lo" { continue; }
            let mac = read(&format!("/sys/class/net/{}/address", n));
            if mac.is_empty() || mac == "00:00:00:00:00:00" { continue; }
            p.nics.push(Nic { iface: n, mac });
        }
    }
    p.nics.sort_by(|a, b| a.iface.cmp(&b.iface));
    Ok(p)
}

/// /sys/devices/pci0000:00/0000:00:01.0/0000:01:00.0 → PciRoot(0x0)/Pci(0x1,0x0)/Pci(0x0,0x0)
fn sysfs_devpath(dir: &std::path::Path) -> String {
    let real = match fs::canonicalize(dir) { Ok(r) => r, Err(_) => return String::new() };
    let mut root = 0u32;
    let mut out = String::new();
    for comp in real.components() {
        let c = comp.as_os_str().to_string_lossy();
        if let Some(r) = c.strip_prefix("pci") {
            // pci0000:00 → root bus 00
            if let Some(bus) = r.split(':').nth(1) { root = u32::from_str_radix(bus, 16).unwrap_or(0); }
            out = format!("PciRoot(0x{:x})", root);
            continue;
        }
        // 0000:01:00.0
        let parts: Vec<&str> = c.split(|ch| ch == ':' || ch == '.').collect();
        if parts.len() == 4 && parts[0].len() == 4 && !out.is_empty() {
            let dev = u32::from_str_radix(parts[2], 16).unwrap_or(0);
            let func = u32::from_str_radix(parts[3], 16).unwrap_or(0);
            out.push_str(&format!("/Pci(0x{:x},0x{:x})", dev, func));
        }
    }
    out
}

fn hex4(s: &str) -> String {
    let s = s.trim().trim_start_matches("0x");
    format!("{:0>4}", s.to_uppercase())
}

/// Human names from `lspci -mm` if available (no root). Keyed by "00:02.0".
fn lspci_names() -> std::collections::HashMap<String, String> {
    let mut m = std::collections::HashMap::new();
    let out = run("lspci", &["-mm"]);
    for line in out.lines() {
        // 00:02.0 "VGA compatible controller" "Intel Corporation" "Xeon E3-1200 v3/4th Gen Core Processor Integrated Graphics Controller" -r06 "Gigabyte" "Device d000"
        let mut parts = line.splitn(2, ' ');
        let addr = parts.next().unwrap_or("").to_string();
        let rest = parts.next().unwrap_or("");
        let q: Vec<&str> = rest.split('"').filter(|s| !s.trim().is_empty() && !s.trim().starts_with("-r") && !s.trim().starts_with("-p")).collect();
        if q.len() >= 3 {
            m.insert(addr, format!("{} {}", q[1].trim(), q[2].trim()));
        }
    }
    m
}

/// (has_windows, has_esp) by partition type GUIDs via lsblk (no root).
fn disk_partitions(disk: &str) -> (bool, bool) {
    let out = run("lsblk", &["-rno", "NAME,PARTTYPE,FSTYPE", &format!("/dev/{}", disk)]);
    let mut win = false;
    let mut esp = false;
    for line in out.lines() {
        let l = line.to_lowercase();
        if l.contains("c12a7328-f81f-11d2-ba4b-00a0c93ec93b") { esp = true; }
        if l.contains("ebd0a0a2-b9e5-4433-87c0-68b6b72699c7") || l.contains("ntfs") { win = true; }
        if l.contains("de94bba4-06d1-4d40-a16a-bfd50179d6ac") { win = true; } // MS recovery
    }
    (win, esp)
}

// ---------------------------------------------------------------- macOS

fn scan_macos() -> Result<HardwareProfile> {
    let mut p = HardwareProfile { source_os: "macos".into(), ..Default::default() };
    p.cpu.name = run("sysctl", &["-n", "machdep.cpu.brand_string"]).trim().into();
    p.cpu.vendor = run("sysctl", &["-n", "machdep.cpu.vendor"]).trim().into();
    p.cpu.family = run("sysctl", &["-n", "machdep.cpu.family"]).trim().parse().unwrap_or(0);
    p.cpu.model = run("sysctl", &["-n", "machdep.cpu.model"]).trim().parse().unwrap_or(0);
    p.cpu.stepping = run("sysctl", &["-n", "machdep.cpu.stepping"]).trim().parse().unwrap_or(0);
    p.cpu.cores = run("sysctl", &["-n", "hw.physicalcpu"]).trim().parse().unwrap_or(1);
    p.cpu.threads = run("sysctl", &["-n", "hw.logicalcpu"]).trim().parse().unwrap_or(1);
    p.cpu.flags = run("sysctl", &["-n", "machdep.cpu.features"]).to_lowercase().split_whitespace().map(|s| s.replace('.', "_")).collect();
    let leaf7 = run("sysctl", &["-n", "machdep.cpu.leaf7_features"]).to_lowercase();
    for f in leaf7.split_whitespace() { p.cpu.flags.push(f.into()); }
    let mem: f64 = run("sysctl", &["-n", "hw.memsize"]).trim().parse().unwrap_or(0.0);
    p.memory_gb = (mem / 1e9 * 10.0).round() / 10.0;
    p.board.uefi = true;
    p.board.product = run("sysctl", &["-n", "hw.model"]).trim().into();
    p.board.chassis = if p.board.product.contains("Book") { "Laptop".into() } else { "Desktop".into() };

    // PCI via ioreg: vendor-id/device-id are little-endian <data>
    let out = run("ioreg", &["-r", "-c", "IOPCIDevice", "-k", "vendor-id", "-d", "1"]);
    let mut cur = PciDevice::default();
    let mut have = false;
    for line in out.lines() {
        let t = line.trim();
        if t.contains("<class IOPCIDevice") {
            if have { push_pci(&mut p, cur.clone()); }
            cur = PciDevice::default();
            have = true;
            // +-o pci8086,8c31@14  <class ...
            if let Some(a) = t.split('@').nth(1) {
                let a = a.split_whitespace().next().unwrap_or("");
                let (dev, func) = match a.split_once(',') { Some((d, f)) => (d, f), None => (a, "0") };
                cur.addr = format!("00:{:0>2}.{}", dev.to_lowercase(), func);
            }
        } else if let Some(v) = kv(t, "\"vendor-id\"") { cur.vendor = le_hex(&v); }
        else if let Some(v) = kv(t, "\"device-id\"") { cur.device = le_hex(&v); }
        else if let Some(v) = kv(t, "\"subsystem-vendor-id\"") { cur.subsys_vendor = le_hex(&v); }
        else if let Some(v) = kv(t, "\"subsystem-id\"") { cur.subsys_device = le_hex(&v); }
        else if let Some(v) = kv(t, "\"class-code\"") { let c = le_hex6(&v); cur.class = c.chars().take(4).collect(); }
        else if let Some(v) = kv(t, "\"model\"") { cur.name = v.trim_matches(|c| c == '"' || c == '<' || c == '>').to_string(); }
    }
    if have { push_pci(&mut p, cur); }

    // NIC MACs
    let ifc = run("ifconfig", &[]);
    let mut iface = String::new();
    for line in ifc.lines() {
        if !line.starts_with('\t') && !line.starts_with(' ') { iface = line.split(':').next().unwrap_or("").to_string(); }
        if let Some(m) = line.trim().strip_prefix("ether ") {
            if iface.starts_with("en") { p.nics.push(Nic { iface: iface.clone(), mac: m.trim().into() }); }
        }
    }
    // Disks
    let dl = run("diskutil", &["list", "-plist", "physical"]);
    if let Ok(v) = plist::Value::from_reader_xml(dl.as_bytes()) {
        if let Some(arr) = v.as_dictionary().and_then(|d| d.get("AllDisksAndPartitions")).and_then(|a| a.as_array()) {
            for d in arr {
                let d = match d.as_dictionary() { Some(d) => d, None => continue };
                let name = d.get("DeviceIdentifier").and_then(|s| s.as_string()).unwrap_or("").to_string();
                let size = d.get("Size").and_then(|s| s.as_unsigned_integer()).unwrap_or(0) as f64 / 1e9;
                let mut has_windows = false; let mut has_esp = false;
                if let Some(parts) = d.get("Partitions").and_then(|a| a.as_array()) {
                    for pt in parts {
                        let c = pt.as_dictionary().and_then(|x| x.get("Content")).and_then(|s| s.as_string()).unwrap_or("");
                        if c == "EFI" { has_esp = true; }
                        if c.contains("Microsoft") { has_windows = true; }
                    }
                }
                p.storage.push(Disk { name: name.clone(), model: String::new(), size_gb: (size * 10.0).round() / 10.0, nvme: false, removable: false, has_windows, has_esp });
            }
        }
    }
    Ok(p)
}

fn push_pci(p: &mut HardwareProfile, d: PciDevice) {
    match d.class.as_str() {
        "0300" | "0380" | "0302" => p.gpus.push(d.clone()),
        "0403" => p.audio_controllers.push(d.clone()),
        "0200" => p.ethernet.push(d.clone()),
        "0280" => p.wifi.push(d.clone()),
        "0C03" => p.usb_controllers.push(d.clone()),
        _ => {}
    }
    p.all_pci.push(d);
}

fn kv(line: &str, key: &str) -> Option<String> {
    let t = line.trim();
    if t.starts_with(key) { t.split_once('=').map(|(_, v)| v.trim().to_string()) } else { None }
}
/// "<86 80 00 00>" → "8086"
fn le_hex(v: &str) -> String {
    let b: Vec<&str> = v.trim_matches(|c| c == '<' || c == '>').split_whitespace().collect();
    if b.len() >= 2 { format!("{}{}", b[1], b[0]).to_uppercase() } else { String::new() }
}
fn le_hex6(v: &str) -> String {
    let b: Vec<&str> = v.trim_matches(|c| c == '<' || c == '>').split_whitespace().collect();
    if b.len() >= 3 { format!("{}{}{}", b[2], b[1], b[0]).to_uppercase() } else { String::new() }
}

// ---------------------------------------------------------------- chipset

fn guess_chipset(board: &str, pci: &[PciDevice]) -> String {
    let b = board.to_uppercase();
    for c in ["Z97", "Z87", "H97", "H87", "B85", "H81", "Z77", "H77", "B75", "Z75", "Z68", "P67", "H67", "H61", "Q67", "X79", "X99", "X299",
              "Z170", "H170", "B150", "H110", "Z270", "H270", "B250", "Z370", "Z390", "B360", "B365", "H310", "H370", "Q370",
              "Z490", "B460", "H410", "H470", "W480", "Z590", "B560", "H510", "Z690", "B660", "H610", "Z790", "B760",
              "X570", "B550", "A520", "X470", "B450", "A320", "B350", "X370", "X670", "B650"] {
        if b.contains(c) { return c.into(); }
    }
    // Fallback: LPC/ISA bridge device id → chipset family
    if let Some(lpc) = pci.iter().find(|d| d.class == "0601" && d.vendor == "8086") {
        let id = u32::from_str_radix(&lpc.device, 16).unwrap_or(0);
        return match id {
            0x1C40..=0x1C5F => "6-series".into(),
            0x1E40..=0x1E5F => "7-series".into(),
            0x8C40..=0x8C5F => "8-series".into(),
            0x8CC0..=0x8CDF => "9-series".into(),
            0xA140..=0xA15F => "100-series".into(),
            0xA2C0..=0xA2DF => "200-series".into(),
            0xA300..=0xA31F => "300-series".into(),
            0x0680..=0x069F => "400-series".into(),
            0x4380..=0x439F => "500-series".into(),
            0x7A80..=0x7A9F => "600-series".into(),
            _ => String::new(),
        };
    }
    String::new()
}
