//! Windows scanner. One PowerShell call collects everything as JSON
//! (CIM + PnP device properties); `parse()` turns that JSON into a
//! HardwareProfile. Parsing is plain Rust, so it is unit-tested on any OS.

use crate::profile::*;
use anyhow::{Context, Result};
use serde_json::Value;

/// PowerShell 5.1-compatible collector. Every field is cast explicitly so
/// enums/chars serialize the same way on every Windows build.
pub const SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$cpu  = Get-CimInstance Win32_Processor | Select-Object -First 1
$bb   = Get-CimInstance Win32_BaseBoard | Select-Object -First 1
$bios = Get-CimInstance Win32_BIOS | Select-Object -First 1
$cs   = Get-CimInstance Win32_ComputerSystem | Select-Object -First 1
$enc  = Get-CimInstance Win32_SystemEnclosure | Select-Object -First 1
$fw   = (Get-ItemProperty 'HKLM:\System\CurrentControlSet\Control' -Name PEFirmwareType).PEFirmwareType
$all  = @(Get-PnpDevice -PresentOnly)
$pciDevs = @($all | Where-Object { $_.InstanceId -like 'PCI\*' })
$props = @{}
foreach ($p in @($pciDevs | Get-PnpDeviceProperty -KeyName DEVPKEY_Device_LocationPaths,DEVPKEY_Device_CompatibleIds,DEVPKEY_Device_BusNumber,DEVPKEY_Device_Address,DEVPKEY_Device_BiosDeviceName)) {
  if (-not $props.ContainsKey($p.InstanceId)) { $props[$p.InstanceId] = @{} }
  $props[$p.InstanceId][$p.KeyName] = $p.Data
}
$pci = @()
foreach ($d in $pciDevs) {
  $h = $props[$d.InstanceId]; if (-not $h) { $h = @{} }
  $pci += [pscustomobject]@{
    id = [string]$d.InstanceId; name = [string]$d.FriendlyName; cls = [string]$d.Class
    loc = @($h['DEVPKEY_Device_LocationPaths'] | ForEach-Object { [string]$_ })
    compat = @($h['DEVPKEY_Device_CompatibleIds'] | ForEach-Object { [string]$_ })
    bus = [int64]$h['DEVPKEY_Device_BusNumber']; addr = [int64]$h['DEVPKEY_Device_Address']; acpi = [string]$h['DEVPKEY_Device_BiosDeviceName']
  }
}
$acpiDevs = @($all | Where-Object { $_.InstanceId -like 'ACPI\*' })
$aprops = @{}
foreach ($p in @($acpiDevs | Get-PnpDeviceProperty -KeyName DEVPKEY_Device_BiosDeviceName,DEVPKEY_Device_HardwareIds)) {
  if (-not $aprops.ContainsKey($p.InstanceId)) { $aprops[$p.InstanceId] = @{} }
  $aprops[$p.InstanceId][$p.KeyName] = $p.Data
}
$acpi = @($acpiDevs | ForEach-Object { $h = $aprops[$_.InstanceId]; if (-not $h) { $h = @{} }
  [pscustomobject]@{ id = [string]$_.InstanceId; cls = [string]$_.Class; path = [string]$h['DEVPKEY_Device_BiosDeviceName']; hw = @($h['DEVPKEY_Device_HardwareIds'] | ForEach-Object { [string]$_ }) } })
$hda = @($all | Where-Object { $_.InstanceId -like 'HDAUDIO\FUNC_01*' -or $_.InstanceId -like 'INTELAUDIO\FUNC_01*' } | ForEach-Object { [string]$_.InstanceId })
$bt  = @($all | Where-Object { $_.Class -eq 'Bluetooth' -and $_.InstanceId -like 'USB\VID_*' } | ForEach-Object { [pscustomobject]@{ id = [string]$_.InstanceId; name = [string]$_.FriendlyName } })
$disks = @(Get-Disk | ForEach-Object { [pscustomobject]@{ number = [int]$_.Number; name = [string]$_.FriendlyName; size = [int64]$_.Size; bus = [string]$_.BusType; boot = [bool]$_.IsBoot; system = [bool]$_.IsSystem; style = [string]$_.PartitionStyle } })
$parts = @(Get-Partition | ForEach-Object { [pscustomobject]@{ disk = [int]$_.DiskNumber; number = [int]$_.PartitionNumber; gpt = [string]$_.GptType; type = [string]$_.Type; letter = $(if ([int][char]$_.DriveLetter -ge 65) { [string]$_.DriveLetter } else { '' }); size = [int64]$_.Size } })
$nics = @(Get-NetAdapter -Physical | Sort-Object ifIndex | ForEach-Object { [pscustomobject]@{ name = [string]$_.Name; mac = [string]$_.MacAddress; media = [string]$_.PhysicalMediaType; desc = [string]$_.InterfaceDescription } })
[pscustomobject]@{
  cpu = [pscustomobject]@{ name = [string]$cpu.Name; vendor = [string]$cpu.Manufacturer; caption = [string]$cpu.Caption; cores = [int]$cpu.NumberOfCores; threads = [int]$cpu.NumberOfLogicalProcessors }
  board = [pscustomobject]@{ manufacturer = [string]$bb.Manufacturer; product = [string]$bb.Product; bios_vendor = [string]$bios.Manufacturer; bios_version = [string]$bios.SMBIOSBIOSVersion; bios_date = $(if ($bios.ReleaseDate) { $bios.ReleaseDate.ToString('yyyy-MM-dd') } else { '' }); chassis = @($enc.ChassisTypes | ForEach-Object { [int]$_ }); fw = [int]$fw }
  memory = [int64]$cs.TotalPhysicalMemory
  dimms = [int64](@(Get-CimInstance Win32_PhysicalMemory | Measure-Object -Property Capacity -Sum)[0].Sum)
  pci = $pci; acpi = $acpi; hda = $hda; bt = $bt; disks = $disks; parts = $parts; nics = $nics
} | ConvertTo-Json -Depth 6 -Compress
"#;

/// Run PowerShell without flashing a console window.
#[cfg(windows)]
pub fn powershell(script: &str) -> Result<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    use base64::Engine;
    // -EncodedCommand (UTF-16LE base64): no quoting/escaping issues with multi-line scripts
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let enc = base64::engine::general_purpose::STANDARD.encode(utf16);
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let exe = std::path::Path::new(&root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let out = std::process::Command::new(exe)
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &enc])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("PowerShell ishga tushmadi")?;
    if !out.status.success() {
        return Err(crate::uerr("scan_fail", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim_start_matches('\u{feff}').to_string())
}

#[cfg(not(windows))]
pub fn powershell(_script: &str) -> Result<String> {
    anyhow::bail!("PowerShell faqat Windows'da")
}

pub fn scan() -> Result<HardwareProfile> {
    let out = powershell(SCRIPT)?;
    let v: Value = parse_json_out(&out).context("Skaner natijasini oʻqib boʻlmadi")?;
    let mut p = parse(&v);
    p.cpu.flags = local_cpu_flags();
    Ok(p)
}

/// PowerShell may print stray lines; the JSON object starts at the first '{'.
pub fn parse_json_out(out: &str) -> Result<Value> {
    let i = out.find('{').context("JSON yoʻq")?;
    Ok(serde_json::from_str(out[i..].trim())?)
}

/// The scanner runs on the machine being scanned, so CPUID of this process is the answer.
fn local_cpu_flags() -> Vec<String> {
    let mut f = vec![];
    #[cfg(any(target_arch = "x86_64", target_arch = "x86"))]
    {
        macro_rules! chk { ($($feat:tt => $name:expr),*) => { $( if std::is_x86_feature_detected!($feat) { f.push($name.to_string()); } )* } }
        chk!("sse4.1" => "sse4_1", "sse4.2" => "sse4_2", "ssse3" => "ssse3", "avx" => "avx", "avx2" => "avx2", "avx512f" => "avx512f", "bmi2" => "bmi2", "fma" => "fma");
    }
    f
}

fn s(v: &Value) -> String { v.as_str().unwrap_or("").trim_matches(|c: char| c.is_whitespace() || c == '\0').to_string() }
fn arr(v: &Value) -> Vec<Value> {
    match v { Value::Array(a) => a.clone(), Value::Null => vec![], other => vec![other.clone()] }
}

/// "Intel64 Family 6 Model 60 Stepping 3" → (6, 60, 3)
pub fn parse_caption(c: &str) -> (u32, u32, u32) {
    let w: Vec<&str> = c.split_whitespace().collect();
    let get = |k: &str| w.iter().position(|x| x.eq_ignore_ascii_case(k)).and_then(|i| w.get(i + 1)).and_then(|x| x.parse().ok()).unwrap_or(0);
    (get("Family"), get("Model"), get("Stepping"))
}

/// "PCIROOT(0)#PCI(1C04)#PCI(0000)" → "PciRoot(0x0)/Pci(0x1c,0x4)/Pci(0x0,0x0)"
pub fn location_to_devpath(loc: &str) -> Option<String> {
    let mut out = String::new();
    for part in loc.split('#') {
        let up = part.to_uppercase();
        if let Some(r) = up.strip_prefix("PCIROOT(").and_then(|x| x.strip_suffix(')')) {
            let n = u32::from_str_radix(r, 16).ok()?;
            out = format!("PciRoot(0x{:x})", n);
        } else if let Some(r) = up.strip_prefix("PCI(").and_then(|x| x.strip_suffix(')')) {
            if r.len() != 4 || out.is_empty() { return None; }
            let dev = u32::from_str_radix(&r[..2], 16).ok()?;
            let func = u32::from_str_radix(&r[2..], 16).ok()?;
            out.push_str(&format!("/Pci(0x{:x},0x{:x})", dev, func));
        } else {
            return None; // ACPI(...) style path — not usable
        }
    }
    if out.contains("/Pci(") { Some(out) } else { None }
}

/// Value of `KEY_xxxx` inside a PnP instance id, e.g. id_field("PCI\\VEN_8086&DEV_0412", "DEV_") = "0412".
fn id_field(id: &str, key: &str) -> String {
    let up = id.to_uppercase();
    up.split(|c| c == '\\' || c == '&')
        .find_map(|t| t.strip_prefix(key).map(|v| v.to_string()))
        .unwrap_or_default()
}

pub fn parse(v: &Value) -> HardwareProfile {
    let mut p = HardwareProfile { source_os: "windows".into(), ..Default::default() };

    let c = &v["cpu"];
    p.cpu.name = s(&c["name"]);
    p.cpu.vendor = s(&c["vendor"]);
    let (fam, model, step) = parse_caption(&s(&c["caption"]));
    p.cpu.family = fam;
    p.cpu.model = model;
    p.cpu.stepping = step;
    p.cpu.cores = c["cores"].as_u64().unwrap_or(1).max(1) as u32;
    p.cpu.threads = c["threads"].as_u64().unwrap_or(1).max(1) as u32;

    let b = &v["board"];
    p.board.manufacturer = s(&b["manufacturer"]);
    p.board.product = s(&b["product"]);
    p.board.bios_vendor = s(&b["bios_vendor"]);
    p.board.bios_version = s(&b["bios_version"]);
    p.board.bios_date = s(&b["bios_date"]);
    p.board.uefi = b["fw"].as_i64() == Some(2);
    p.board.chassis = arr(&b["chassis"]).first().and_then(|x| x.as_i64()).map(|n| n.to_string()).unwrap_or_default();

    // Installed DIMMs (8 GB = 8 GB); TotalPhysicalMemory shows ~7.8 GB
    let mem = v["dimms"].as_f64().filter(|x| *x > 0.0).or_else(|| v["memory"].as_f64()).unwrap_or(0.0);
    p.memory_gb = (mem / 1024f64.powi(3) * 10.0).round() / 10.0;

    for d in arr(&v["pci"]) {
        let id = s(&d["id"]);
        let vendor = id_field(&id, "VEN_");
        let device = id_field(&id, "DEV_");
        if vendor.is_empty() || device.is_empty() { continue; }
        let subsys = id_field(&id, "SUBSYS_");
        let (sd, sv) = if subsys.len() == 8 { (subsys[..4].to_string(), subsys[4..].to_string()) } else { (String::new(), String::new()) };
        let class = arr(&d["compat"]).iter().map(s).find_map(|x| {
            let x = x.to_uppercase();
            x.split(|c| c == '\\' || c == '&').find_map(|t| t.strip_prefix("CC_").map(|cc| cc.chars().take(4).collect::<String>()))
        }).unwrap_or_default();
        let path = arr(&d["loc"]).iter().map(s).find_map(|l| location_to_devpath(&l)).unwrap_or_default();
        let bus = d["bus"].as_u64().unwrap_or(0);
        let a = d["addr"].as_u64().unwrap_or(0);
        let addr = format!("{:02x}:{:02x}.{:x}", bus, a >> 16, a & 0xffff);
        let pd = PciDevice { addr, vendor: vendor.chars().take(4).collect(), device: device.chars().take(4).collect(), subsys_vendor: sv, subsys_device: sd, class, name: s(&d["name"]), path, acpi: s(&d["acpi"]) };
        match pd.class.as_str() {
            "0300" | "0380" | "0302" => p.gpus.push(pd.clone()),
            "0403" => p.audio_controllers.push(pd.clone()),
            "0200" => p.ethernet.push(pd.clone()),
            "0280" => p.wifi.push(pd.clone()),
            "0C03" => p.usb_controllers.push(pd.clone()),
            _ => {}
        }
        if !p.all_pci.iter().any(|x| x.addr == pd.addr && x.vendor == pd.vendor) { p.all_pci.push(pd); }
    }
    p.all_pci.sort_by(|a, b| a.addr.cmp(&b.addr));

    for a in arr(&v["acpi"]) {
        let path = s(&a["path"]);
        // "ACPI\PNP0C09" / "ACPI\GenuineIntel_-_Intel64…" — hardware ids first, then the instance id
        let hw = arr(&a["hw"]).iter().map(s).chain(std::iter::once(s(&a["id"])))
            .find_map(|x| x.strip_prefix("ACPI\\").map(|r| r.split('\\').next().unwrap_or("").to_string()))
            .unwrap_or_default();
        let class = s(&a["cls"]);
        let hid = if class.eq_ignore_ascii_case("Processor") && !hw.starts_with("ACPI0007") { "ACPI0007".to_string() } else { hw.to_uppercase() };
        if !hid.is_empty() && !p.acpi.iter().any(|x| x.path == path && x.hid == hid) {
            p.acpi.push(AcpiDevice { hid, path, class });
        }
    }

    for h in arr(&v["hda"]) {
        let id = s(&h);
        let (ven, dev) = (id_field(&id, "VEN_"), id_field(&id, "DEV_"));
        if ven.len() == 4 && dev.len() == 4 {
            let codec = format!("{}:{}", ven, dev);
            if !p.audio_codecs.contains(&codec) { p.audio_codecs.push(codec); }
        }
    }

    for d in arr(&v["bt"]) {
        let id = s(&d["id"]);
        let (vid, pid) = (id_field(&id, "VID_"), id_field(&id, "PID_"));
        if vid.is_empty() || p.bluetooth.iter().any(|x| x.vendor == vid && x.device == pid) { continue; }
        p.bluetooth.push(UsbDevice { vendor: vid, device: pid, name: s(&d["name"]) });
    }

    let parts = arr(&v["parts"]);
    for d in arr(&v["disks"]) {
        let n = d["number"].as_i64().unwrap_or(-1);
        let bus = bus_name(&d["bus"]);
        let mut has_windows = false;
        let mut has_esp = false;
        for pt in parts.iter().filter(|x| x["disk"].as_i64() == Some(n)) {
            let g = s(&pt["gpt"]).to_lowercase();
            let t = s(&pt["type"]).to_lowercase();
            if g.contains("c12a7328-f81f-11d2-ba4b-00a0c93ec93b") || t == "system" { has_esp = true; }
            if g.contains("ebd0a0a2-b9e5-4433-87c0-68b6b72699c7") || g.contains("e3c9e316-0b5c-4db8-817d-f92df00215ae") || t == "basic" || t == "ifs" { has_windows = true; }
        }
        let size = d["size"].as_f64().unwrap_or(0.0) / 1e9;
        p.storage.push(Disk {
            name: format!("Disk {}", n),
            model: s(&d["name"]),
            size_gb: (size * 10.0).round() / 10.0,
            nvme: bus == "NVMe",
            removable: bus == "USB" || bus == "SD" || bus == "MMC",
            has_windows,
            has_esp,
        });
    }

    let (mut en, mut wl) = (0, 0);
    for n in arr(&v["nics"]) {
        let mac = s(&n["mac"]).replace('-', ":").to_lowercase();
        if mac.len() != 17 || mac == "00:00:00:00:00:00" { continue; }
        let media = s(&n["media"]).to_lowercase();
        if media.contains("bluetooth") || s(&n["desc"]).to_lowercase().contains("bluetooth") { continue; }
        let wifi = media.contains("802.11") || s(&n["desc"]).to_lowercase().contains("wireless") || s(&n["desc"]).to_lowercase().contains("wi-fi");
        let iface = if wifi { wl += 1; format!("wl{}", wl - 1) } else { en += 1; format!("en{}", en - 1) };
        p.nics.push(Nic { iface, mac });
    }
    p.nics.sort_by(|a, b| a.iface.cmp(&b.iface));
    p
}

/// Get-Disk BusType comes as a name ("USB") or, on some builds, as the raw number.
pub fn bus_name(v: &Value) -> String {
    if let Some(n) = v.as_i64() { return bus_from_num(n).into(); }
    let t = s(v);
    if let Ok(n) = t.parse::<i64>() { return bus_from_num(n).into(); }
    t
}
fn bus_from_num(n: i64) -> &'static str {
    match n { 1 => "SCSI", 2 => "ATAPI", 3 => "ATA", 7 => "USB", 8 => "RAID", 10 => "SAS", 11 => "SATA", 12 => "SD", 13 => "MMC", 17 => "NVMe", _ => "Other" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devpath() {
        assert_eq!(location_to_devpath("PCIROOT(0)#PCI(1C04)#PCI(0000)").unwrap(), "PciRoot(0x0)/Pci(0x1c,0x4)/Pci(0x0,0x0)");
        assert_eq!(location_to_devpath("PCIROOT(0)#PCI(0200)").unwrap(), "PciRoot(0x0)/Pci(0x2,0x0)");
        assert!(location_to_devpath("ACPI(_SB_)#ACPI(PCI0)#ACPI(GFX0)").is_none());
    }

    #[test]
    fn caption() {
        assert_eq!(parse_caption("Intel64 Family 6 Model 60 Stepping 3"), (6, 60, 3));
        assert_eq!(parse_caption("AMD64 Family 23 Model 113 Stepping 0"), (23, 113, 0));
    }

    #[test]
    fn parse_sample() {
        let j = serde_json::json!({
            "cpu": {"name": "Intel(R) Core(TM) i7-4790K CPU @ 4.00GHz", "vendor": "GenuineIntel", "caption": "Intel64 Family 6 Model 60 Stepping 3", "cores": 4, "threads": 8},
            "board": {"manufacturer": "Gigabyte Technology Co., Ltd.", "product": "Z97X-Gaming 5", "bios_vendor": "American Megatrends Inc.", "bios_version": "F9", "bios_date": "", "chassis": 3, "fw": 2},
            "memory": 17101000000i64, "dimms": 17179869184i64,
            "pci": [
                {"id": "PCI\\VEN_8086&DEV_0412&SUBSYS_D0001458&REV_06\\3&11583659&0&10", "name": "Intel(R) HD Graphics 4600", "cls": "Display",
                 "loc": ["PCIROOT(0)#PCI(0200)", "ACPI(_SB_)#ACPI(PCI0)#ACPI(GFX0)"], "compat": ["PCI\\VEN_8086&DEV_0412&REV_06", "PCI\\CC_030000", "PCI\\CC_0300"], "bus": 0, "addr": 131072},
                {"id": "PCI\\VEN_1002&DEV_67DF&SUBSYS_E3531DA2&REV_E7\\4&2", "name": "Radeon RX 580 Series", "cls": "Display",
                 "loc": "PCIROOT(0)#PCI(0100)#PCI(0000)", "compat": ["PCI\\CC_030000"], "bus": 1, "addr": 0},
                {"id": "PCI\\VEN_8086&DEV_8CA0&SUBSYS_A1821458&REV_00\\3&1", "name": "High Definition Audio Controller", "cls": "System",
                 "loc": ["PCIROOT(0)#PCI(1B00)"], "compat": ["PCI\\CC_040300"], "bus": 0, "addr": 1769472},
                {"id": "PCI\\VEN_10EC&DEV_8168&SUBSYS_E0001458&REV_0C\\01", "name": "Realtek PCIe GbE Family Controller", "cls": "Net",
                 "loc": ["PCIROOT(0)#PCI(1C02)#PCI(0000)"], "compat": ["PCI\\CC_020000"], "bus": 3, "addr": 0}
            ],
            "acpi": [
                {"id": "ACPI\\PNP0C09\\0", "cls": "System", "path": "\\_SB.PCI0.LPCB.EC0", "hw": ["ACPI\\PNP0C09", "*PNP0C09"]},
                {"id": "ACPI\\GENUINEINTEL_-_INTEL64_FAMILY_6_MODEL_60\\_0", "cls": "Processor", "path": "\\_PR_.CPU0", "hw": ["ACPI\\GenuineIntel_-_Intel64_Family_6_Model_60", "*GenuineIntel_-_Intel64_Family_6"]},
                {"id": "ACPI\\PNP0B00\\4&1", "cls": "System", "path": "\\_SB.PCI0.LPCB.RTC", "hw": "ACPI\\PNP0B00"}
            ],
            "hda": ["HDAUDIO\\FUNC_01&VEN_10EC&DEV_0900&SUBSYS_1458A182&REV_1000\\4&1", "HDAUDIO\\FUNC_01&VEN_8086&DEV_2807&SUBSYS_80860101&REV_1000\\4&2"],
            "bt": {"id": "USB\\VID_8087&PID_07DC\\5&1", "name": "Intel(R) Wireless Bluetooth(R)"},
            "disks": [{"number": 0, "name": "Samsung SSD 860 EVO 500GB", "size": 500107862016i64, "bus": "SATA", "boot": true, "system": true, "style": "GPT"},
                      {"number": 1, "name": "SanDisk Ultra", "size": 30752636928i64, "bus": 7, "boot": false, "system": false, "style": "MBR"}],
            "parts": [{"disk": 0, "number": 1, "gpt": "{c12a7328-f81f-11d2-ba4b-00a0c93ec93b}", "type": "System", "letter": "", "size": 104857600},
                      {"disk": 0, "number": 3, "gpt": "{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}", "type": "Basic", "letter": "C", "size": 499000000000i64}],
            "nics": [{"name": "Bluetooth Network Connection", "mac": "AA-BB-CC-00-11-22", "media": "BlueTooth", "desc": "Bluetooth Device (Personal Area Network)"}, {"name": "Ethernet", "mac": "1C-1B-0D-AA-BB-CC", "media": "802.3", "desc": "Realtek PCIe GbE Family Controller"}]
        });
        let p = parse(&j);
        assert_eq!(p.cpu.model, 60);
        assert_eq!(p.cpu.threads, 8);
        assert!(p.board.uefi);
        assert_eq!(p.memory_gb, 16.0);
        assert_eq!(p.gpus.len(), 2);
        assert_eq!(p.gpus[0].class, "0300");
        assert_eq!(p.gpus[0].addr, "00:02.0");
        assert_eq!(p.gpus[0].subsys_vendor, "1458");
        assert_eq!(p.gpus[0].subsys_device, "D000");
        assert_eq!(p.gpus[1].path, "PciRoot(0x0)/Pci(0x1,0x0)/Pci(0x0,0x0)");
        assert_eq!(p.audio_controllers[0].addr, "00:1b.0");
        assert_eq!(p.ethernet[0].device, "8168");
        assert_eq!(p.audio_codecs, vec!["10EC:0900", "8086:2807"]);
        assert_eq!(p.bluetooth[0].device, "07DC");
        assert!(p.storage[0].has_esp && p.storage[0].has_windows && !p.storage[0].removable);
        assert!(p.storage[1].removable);
        assert_eq!(p.primary_mac().unwrap(), "1c:1b:0d:aa:bb:cc");
        assert_eq!(p.acpi_path("PNP0C09"), Some("\\_SB.PCI0.LPCB.EC0"));
        assert_eq!(p.acpi_path("ACPI0007"), Some("\\_PR_.CPU0"));
        assert_eq!(p.acpi_path("PNP0B00"), Some("\\_SB.PCI0.LPCB.RTC"));
    }
}
