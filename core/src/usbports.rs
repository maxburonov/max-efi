//! USB ports: read the root ports of every USB controller (Windows), and turn them into a
//! USB map for macOS — a codeless USBMap.kext. macOS uses at most 15 ports per controller,
//! so the map must name the right ones: the sockets on the case, plus internal devices
//! such as Bluetooth.
//!
//! Windows reports for each root-hub port: which USB versions it speaks, whether a person
//! can plug into it (`PortIsUserConnectable`), whether it is Type-C, and its companion
//! (the USB 2 half and the USB 3 half of one socket). The xHCI port index Windows uses is
//! the same number macOS expects in the map.

use crate::profile::{HardwareProfile, UsbHost, UsbPlugged, UsbPort};
use plist::{Dictionary, Value};
use serde::Serialize;

pub const MAX_PORTS: usize = 15;

// ---------------------------------------------------------------- raw IOCTL answers (packed structs)

fn u16_at(b: &[u8], at: usize) -> Option<u16> { b.get(at..at + 2).map(|x| u16::from_le_bytes([x[0], x[1]])) }
fn u32_at(b: &[u8], at: usize) -> Option<u32> { b.get(at..at + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])) }

/// USB_HUB_INFORMATION_EX → HighestPortNumber
pub fn highest_port(b: &[u8]) -> Option<u16> { u16_at(b, 4).filter(|n| *n > 0) }
/// USB_NODE_INFORMATION → HubDescriptor.bNumberOfPorts
pub fn number_of_ports(b: &[u8]) -> Option<u16> { b.get(6).map(|n| *n as u16).filter(|n| *n > 0) }

/// USB_NODE_CONNECTION_INFORMATION_EX → what is plugged in (ConnectionStatus 1 = DeviceConnected)
pub fn connection(b: &[u8]) -> Option<UsbPlugged> {
    let status = u32_at(b, 31)?;
    if status != 1 { return None; }
    Some(UsbPlugged {
        vendor: format!("{:04X}", u16_at(b, 12)?),
        product: format!("{:04X}", u16_at(b, 14)?),
        class: *b.get(8)?,
        speed: *b.get(23)?,
        hub: b.get(24).map(|x| *x != 0).unwrap_or(false),
    })
}

/// USB_NODE_CONNECTION_INFORMATION_EX_V2 → (usb2, usb3) — Usb110 = 1, Usb200 = 2, Usb300 = 4
pub fn protocols(b: &[u8]) -> Option<(bool, bool)> {
    let p = u32_at(b, 8)?;
    Some((p & 0b011 != 0, p & 0b100 != 0))
}

/// USB_PORT_CONNECTOR_PROPERTIES → (user connectable, type-c, companion port)
pub fn connector(b: &[u8]) -> Option<(bool, bool, u16)> {
    let props = u32_at(b, 8)?;
    let companion_index = u16_at(b, 12)?;
    let companion_port = u16_at(b, 14)?;
    Some((props & 1 != 0, props & 0b1000 != 0, if companion_index > 0 || companion_port > 0 { companion_port } else { 0 }))
}

// ---------------------------------------------------------------- the map

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MapPort {
    /// HS01, SS03, …
    pub name: String,
    pub port: u16,
    /// UsbConnector: 0 USB2 type A, 3 USB3 type A, 9 Type-C (switch), 10 Type-C, 255 internal
    pub connector: u8,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MapController {
    /// Personality name and ACPI name used for matching, e.g. "XHC"
    pub acpi_name: String,
    pub vendor: String,
    pub device: String,
    pub name: String,
    pub ports: Vec<MapPort>,
    /// Ports left out because of the 15-port limit (or nothing is ever plugged there)
    pub left_out: Vec<MapPort>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct UsbMap {
    pub controllers: Vec<MapController>,
}

impl UsbMap {
    pub fn is_empty(&self) -> bool { self.controllers.iter().all(|c| c.ports.is_empty()) }
    pub fn port_count(&self) -> usize { self.controllers.iter().map(|c| c.ports.len()).sum() }
}

/// Last segment of an ACPI path without padding: "\\_SB.PCI0.XHC_" → "XHC"
pub fn acpi_leaf(path: &str) -> String {
    path.rsplit('.').next().unwrap_or("").trim_start_matches('\\').trim_end_matches('_').to_string()
}

fn is_internal_device(d: &UsbPlugged) -> bool {
    // Bluetooth (wireless controller class E0) is soldered on the board or sits on an M.2 card
    d.class == 0xE0
}

/// Decide which ports go into the map.
pub fn make_map(hw: &HardwareProfile) -> UsbMap {
    let mut out = UsbMap::default();
    for host in hw.usb_hosts.iter().filter(|h| h.kind == "xhci" && !h.ports.is_empty()) {
        out.controllers.push(map_controller(host));
    }
    out
}

fn map_controller(host: &UsbHost) -> MapController {
    // Some firmware marks no port as user-connectable: then every port counts as a socket.
    let any_user = host.ports.iter().any(|p| p.user);
    let usb3_socket = |p: &UsbPort| -> bool {
        p.usb3 || (p.companion != 0 && host.ports.iter().any(|q| q.number == p.companion && q.usb3))
    };
    struct Cand { p: UsbPort, connector: u8, keep: u8, note: String }
    let mut cands: Vec<Cand> = vec![];
    for p in &host.ports {
        if !p.usb2 && !p.usb3 { continue; }
        let user = p.user || !any_user;
        let internal_dev = p.device.as_ref().map(is_internal_device).unwrap_or(false);
        if !user && p.device.is_none() { continue; } // nothing to reach there
        let connector = if !user || internal_dev { 255 } else if p.type_c { if usb3_socket(p) { 9 } else { 10 } } else if usb3_socket(p) { 3 } else { 0 };
        // keep priority: 0 = must keep (something plugged in / internal), 1 = USB3 half, 2 = USB2 half of a USB3 socket, 3 = USB2-only socket
        let keep = if p.device.is_some() { 0 } else if p.usb3 { 1 } else if usb3_socket(p) { 2 } else { 1 };
        let note = match (&p.device, connector) {
            (Some(d), 255) => format!("internal {}:{}", d.vendor, d.product),
            (Some(d), _) => format!("in use {}:{}", d.vendor, d.product),
            (None, 9) | (None, 10) => "Type-C".into(),
            (None, _) => if p.usb3 { "USB 3 socket".into() } else if usb3_socket(p) { "USB 2 half of a USB 3 socket".into() } else { "USB 2 socket".into() },
        };
        cands.push(Cand { p: p.clone(), connector, keep, note });
    }
    // Over the limit: drop USB2 halves of USB3 sockets first (the socket still works at USB3 speed), from the last port up.
    let mut left_out = vec![];
    while cands.len() > MAX_PORTS {
        let worst = cands.iter().enumerate().max_by_key(|(_, c)| (c.keep, c.p.number)).map(|(i, _)| i).unwrap();
        let c = cands.remove(worst);
        left_out.push(MapPort { name: String::new(), port: c.p.number, connector: c.connector, note: c.note });
    }
    cands.sort_by_key(|c| c.p.number);
    let (mut hs, mut ss) = (0, 0);
    let ports = cands.into_iter().map(|c| {
        let name = if c.p.usb3 { ss += 1; format!("SS{:02}", ss) } else { hs += 1; format!("HS{:02}", hs) };
        MapPort { name, port: c.p.number, connector: c.connector, note: c.note }
    }).collect();
    let mut acpi_name = acpi_leaf(&host.acpi);
    if acpi_name.is_empty() { acpi_name = "XHC".into(); }
    MapController { acpi_name, vendor: host.vendor.clone(), device: host.device.clone(), name: host.name.clone(), ports, left_out }
}

/// Info.plist of the codeless USBMap.kext (AppleUSBHostMergeProperties, macOS 10.15+).
pub fn info_plist(map: &UsbMap, model: &str) -> Value {
    let mut pers = Dictionary::new();
    for (i, c) in map.controllers.iter().enumerate() {
        if c.ports.is_empty() { continue; }
        let mut ports = Dictionary::new();
        let mut max = 0u32;
        for p in &c.ports {
            let mut d = Dictionary::new();
            d.insert("UsbConnector".into(), Value::Integer((p.connector as i64).into()));
            d.insert("port".into(), Value::Data((p.port as u32).to_le_bytes().to_vec()));
            d.insert("Comment".into(), Value::String(p.note.clone()));
            ports.insert(p.name.clone(), Value::Dictionary(d));
            max = max.max(p.port as u32);
        }
        let mut merge = Dictionary::new();
        merge.insert("port-count".into(), Value::Data(max.to_le_bytes().to_vec()));
        merge.insert("ports".into(), Value::Dictionary(ports));
        let mut p = Dictionary::new();
        p.insert("CFBundleIdentifier".into(), Value::String("com.apple.driver.AppleUSBHostMergeProperties".into()));
        p.insert("IOClass".into(), Value::String("AppleUSBHostMergeProperties".into()));
        // Match by PCI id (works whatever ACPI calls the controller); two identical controllers fall back to the ACPI name
        let same = map.controllers.iter().filter(|x| x.vendor == c.vendor && x.device == c.device).count();
        if same > 1 || c.vendor.is_empty() {
            p.insert("IONameMatch".into(), Value::String(c.acpi_name.clone()));
        } else {
            let id = u32::from_str_radix(&format!("{}{}", c.device, c.vendor), 16).unwrap_or(0);
            p.insert("IOPCIPrimaryMatch".into(), Value::String(format!("0x{:08x}", id)));
        }
        p.insert("IOProviderClass".into(), Value::String("AppleUSBXHCIPCI".into()));
        p.insert("IOProviderMergeProperties".into(), Value::Dictionary(merge));
        p.insert("model".into(), Value::String(model.into()));
        let key = if map.controllers.len() > 1 { format!("{}-{}", c.acpi_name, i + 1) } else { c.acpi_name.clone() };
        pers.insert(format!("{}-{}", model, key), Value::Dictionary(p));
    }
    let mut root = Dictionary::new();
    root.insert("CFBundleDevelopmentRegion".into(), Value::String("English".into()));
    root.insert("CFBundleGetInfoString".into(), Value::String("Max EFI USB map".into()));
    root.insert("CFBundleIdentifier".into(), Value::String("uz.max.efi.USBMap".into()));
    root.insert("CFBundleInfoDictionaryVersion".into(), Value::String("6.0".into()));
    root.insert("CFBundleName".into(), Value::String("USBMap".into()));
    root.insert("CFBundlePackageType".into(), Value::String("KEXT".into()));
    root.insert("CFBundleShortVersionString".into(), Value::String("1.0".into()));
    root.insert("CFBundleSignature".into(), Value::String("????".into()));
    root.insert("CFBundleVersion".into(), Value::String("1.0".into()));
    root.insert("IOKitPersonalities".into(), Value::Dictionary(pers));
    root.insert("OSBundleRequired".into(), Value::String("Root".into()));
    Value::Dictionary(root)
}

/// Write EFI/OC/Kexts/USBMap.kext. Returns false when there is nothing to map.
pub fn write_kext(map: &UsbMap, model: &str, kexts_dir: &std::path::Path) -> anyhow::Result<bool> {
    if map.is_empty() { return Ok(false); }
    let dir = kexts_dir.join("USBMap.kext").join("Contents");
    std::fs::create_dir_all(&dir)?;
    info_plist(map, model).to_file_xml(dir.join("Info.plist"))?;
    Ok(true)
}

// ---------------------------------------------------------------- Windows reader

#[cfg(windows)]
pub fn read() -> Vec<UsbHost> { win::read() }
#[cfg(not(windows))]
pub fn read() -> Vec<UsbHost> { vec![] }

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
    use windows_sys::Win32::Devices::Properties::*;
    use windows_sys::Win32::Devices::Usb::*;
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Storage::FileSystem::*;
    use windows_sys::Win32::System::IO::DeviceIoControl;

    struct Handle(HANDLE);
    impl Drop for Handle { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }
    impl Handle {
        fn open(path: &[u16]) -> Option<Handle> {
            let mut p = path.to_vec();
            if p.last() != Some(&0) { p.push(0); }
            let h = unsafe { CreateFileW(p.as_ptr(), GENERIC_WRITE, FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
            if h == INVALID_HANDLE_VALUE || h.is_null() { None } else { Some(Handle(h)) }
        }
        /// DeviceIoControl with `input` copied into the start of an output buffer of `len` bytes
        fn ask(&self, code: u32, input: &[u8], len: usize) -> Option<Vec<u8>> {
            let mut buf = vec![0u8; len.max(input.len())];
            buf[..input.len()].copy_from_slice(input);
            let mut got = 0u32;
            let ok = unsafe { DeviceIoControl(self.0, code, buf.as_ptr() as *const c_void, input.len() as u32, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut got, std::ptr::null_mut()) };
            if ok == 0 { return None; }
            buf.truncate(got as usize);
            Some(buf)
        }
    }

    fn wide_str(units: &[u16]) -> String {
        let end = units.iter().position(|c| *c == 0).unwrap_or(units.len());
        String::from_utf16_lossy(&units[..end])
    }
    fn wide_list(bytes: &[u8]) -> Vec<String> {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        units.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }

    fn property(set: HDEVINFO, info: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<Vec<u8>> {
        let mut ty: DEVPROPTYPE = 0;
        let mut need = 0u32;
        unsafe { SetupDiGetDevicePropertyW(set, info, key, &mut ty, std::ptr::null_mut(), 0, &mut need, 0) };
        if need == 0 { return None; }
        let mut buf = vec![0u8; need as usize];
        let ok = unsafe { SetupDiGetDevicePropertyW(set, info, key, &mut ty, buf.as_mut_ptr(), need, &mut need, 0) };
        if ok == 0 { None } else { Some(buf) }
    }

    pub fn read() -> Vec<UsbHost> {
        let mut hosts = vec![];
        let set = unsafe { SetupDiGetClassDevsW(&GUID_DEVINTERFACE_USB_HOST_CONTROLLER, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) };
        if set == INVALID_HANDLE_VALUE as HDEVINFO { return hosts; }
        let mut i = 0u32;
        loop {
            let mut iface: SP_DEVICE_INTERFACE_DATA = unsafe { std::mem::zeroed() };
            iface.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if unsafe { SetupDiEnumDeviceInterfaces(set, std::ptr::null(), &GUID_DEVINTERFACE_USB_HOST_CONTROLLER, i, &mut iface) } == 0 { break; }
            i += 1;
            let mut need = 0u32;
            unsafe { SetupDiGetDeviceInterfaceDetailW(set, &iface, std::ptr::null_mut(), 0, &mut need, std::ptr::null_mut()) };
            if need < 8 { continue; }
            // SP_DEVICE_INTERFACE_DETAIL_DATA_W: cbSize (u32) + DevicePath (wide string)
            let mut buf = vec![0u8; need as usize + 2];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            unsafe { (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32; }
            let mut info: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
            info.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
            if unsafe { SetupDiGetDeviceInterfaceDetailW(set, &iface, detail, need, &mut need, &mut info) } == 0 { continue; }
            let path: Vec<u16> = buf[4..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            let path: Vec<u16> = path.into_iter().take_while(|c| *c != 0).collect();

            let hw = property(set, &info, &DEVPKEY_Device_HardwareIds).map(|b| wide_list(&b)).unwrap_or_default();
            let first = hw.first().cloned().unwrap_or_default().to_uppercase();
            let field = |k: &str| first.split(|c| c == '\\' || c == '&').find_map(|t| t.strip_prefix(k).map(|v| v.chars().take(4).collect::<String>())).unwrap_or_default();
            let loc = property(set, &info, &DEVPKEY_Device_LocationPaths).map(|b| wide_list(&b)).unwrap_or_default();
            let bios = property(set, &info, &DEVPKEY_Device_BiosDeviceName).map(|b| wide_list(&b).into_iter().next().unwrap_or_default()).unwrap_or_default();
            let name = property(set, &info, &DEVPKEY_Device_FriendlyName).or_else(|| property(set, &info, &DEVPKEY_Device_DeviceDesc)).map(|b| wide_list(&b).into_iter().next().unwrap_or_default()).unwrap_or_default();
            let compat = property(set, &info, &DEVPKEY_Device_CompatibleIds).map(|b| wide_list(&b)).unwrap_or_default().join(" ").to_uppercase();
            let kind = if compat.contains("CC_0C0330") { "xhci" } else if compat.contains("CC_0C0320") { "ehci" } else if compat.contains("CC_0C0310") { "ohci" } else if compat.contains("CC_0C0300") { "uhci" } else { "xhci" };
            let mut host = UsbHost {
                vendor: field("VEN_"), device: field("DEV_"), name, kind: kind.into(),
                path: loc.iter().find_map(|l| crate::winscan::location_to_devpath(l)).unwrap_or_default(),
                acpi: bios, ports: vec![],
            };
            if let Some(ctl) = Handle::open(&path) {
                host.ports = root_ports(&ctl);
            }
            hosts.push(host);
        }
        unsafe { SetupDiDestroyDeviceInfoList(set) };
        hosts
    }

    fn root_ports(ctl: &Handle) -> Vec<UsbPort> {
        // USB_ROOT_HUB_NAME: ActualLength (u32) + RootHubName (wide)
        let Some(b) = ctl.ask(IOCTL_USB_GET_ROOT_HUB_NAME, &[], 1024) else { return vec![] };
        let units: Vec<u16> = b.get(4..).unwrap_or(&[]).chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let name = wide_str(&units);
        if name.is_empty() { return vec![]; }
        let full: Vec<u16> = format!("\\\\.\\{}", name).encode_utf16().collect();
        let Some(hub) = Handle::open(&full) else { return vec![] };
        let count = hub.ask(IOCTL_USB_GET_HUB_INFORMATION_EX, &[], 256).as_deref().and_then(highest_port)
            .or_else(|| hub.ask(IOCTL_USB_GET_NODE_INFORMATION, &[], 256).as_deref().and_then(number_of_ports))
            .unwrap_or(0);
        let mut ports = vec![];
        for n in 1..=count {
            let idx = (n as u32).to_le_bytes();
            let mut v2in = vec![];
            v2in.extend_from_slice(&idx);
            v2in.extend_from_slice(&16u32.to_le_bytes());
            v2in.extend_from_slice(&0b111u32.to_le_bytes());
            v2in.extend_from_slice(&0u32.to_le_bytes());
            let (usb2, usb3) = hub.ask(IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX_V2, &v2in, 16).as_deref().and_then(protocols).unwrap_or((true, false));
            let (user, type_c, companion) = hub.ask(IOCTL_USB_GET_PORT_CONNECTOR_PROPERTIES, &idx, 512).as_deref().and_then(connector).unwrap_or((true, false, 0));
            let device = hub.ask(IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX, &idx, 512).as_deref().and_then(connection);
            ports.push(UsbPort { number: n, usb2, usb3, user, type_c, companion, device });
        }
        ports
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(n: u16, usb3: bool, user: bool, comp: u16) -> UsbPort {
        UsbPort { number: n, usb2: !usb3, usb3, user, type_c: false, companion: comp, device: None }
    }

    #[test]
    fn raw_answers() {
        let mut c = vec![0u8; 40];
        c[8] = 0xE0; c[12..14].copy_from_slice(&0x8087u16.to_le_bytes()); c[14..16].copy_from_slice(&0x0A2Bu16.to_le_bytes());
        c[23] = 1; c[31..35].copy_from_slice(&1u32.to_le_bytes());
        let d = connection(&c).unwrap();
        assert_eq!((d.vendor.as_str(), d.product.as_str(), d.class, d.speed), ("8087", "0A2B", 0xE0, 1));
        c[31] = 0; assert!(connection(&c).is_none());
        let mut v2 = vec![0u8; 16]; v2[8] = 0b110; assert_eq!(protocols(&v2), Some((true, true)));
        let mut k = vec![0u8; 20]; k[8] = 0b1001; k[14..16].copy_from_slice(&17u16.to_le_bytes()); k[12] = 1;
        assert_eq!(connector(&k), Some((true, true, 17)));
        let mut h = vec![0u8; 8]; h[4] = 26; assert_eq!(highest_port(&h), Some(26));
    }

    #[test]
    fn z390_like_map_fits_15() {
        // 14 USB2 ports (1..14) + 10 USB3 ports (17..26), sockets 1..10 have USB3 companions 17..26
        let mut ports = vec![];
        for n in 1..=14u16 { ports.push(port(n, false, n <= 12, if n <= 10 { n + 16 } else { 0 })); }
        for n in 17..=26u16 { ports.push(port(n, true, true, n - 16)); }
        // Bluetooth on HS14 (internal)
        ports[13].device = Some(UsbPlugged { vendor: "8087".into(), product: "0AAA".into(), class: 0xE0, speed: 1, hub: false });
        let hw = HardwareProfile { usb_hosts: vec![UsbHost { vendor: "8086".into(), device: "A36D".into(), name: "xHCI".into(), kind: "xhci".into(), path: String::new(), acpi: "\\_SB.PCI0.XHC_".into(), ports }], ..Default::default() };
        let map = make_map(&hw);
        let c = &map.controllers[0];
        assert_eq!(c.acpi_name, "XHC");
        assert!(c.ports.len() <= MAX_PORTS);
        // all USB3 halves kept, Bluetooth kept as internal
        assert_eq!(c.ports.iter().filter(|p| p.name.starts_with("SS")).count(), 10);
        assert!(c.ports.iter().any(|p| p.port == 14 && p.connector == 255));
        // the 2 USB2-only sockets (11, 12) kept; USB2 halves dropped instead
        assert!(c.ports.iter().any(|p| p.port == 11) && c.ports.iter().any(|p| p.port == 12));
        assert_eq!(c.left_out.len(), 24 - 1 - 1 - 15 + 1); // 24 ports, port 13 unused internal → skipped, rest trimmed to 15
        let pl = info_plist(&map, "iMac19,1");
        let pers = pl.as_dictionary().unwrap()["IOKitPersonalities"].as_dictionary().unwrap();
        let p = pers.values().next().unwrap().as_dictionary().unwrap();
        assert_eq!(p["IOPCIPrimaryMatch"].as_string(), Some("0xa36d8086"));
        assert_eq!(p["model"].as_string(), Some("iMac19,1"));
        let merge = p["IOProviderMergeProperties"].as_dictionary().unwrap();
        assert_eq!(merge["port-count"].as_data(), Some(&26u32.to_le_bytes()[..]));
    }
}
