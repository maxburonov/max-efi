//! Portable hardware profile (JSON). Produced by `scan`, consumed by `plan`.
//! Can be saved on the Live USB and loaded on a Mac.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Cpu {
    pub name: String,
    pub vendor: String, // "GenuineIntel" | "AuthenticAMD"
    pub family: u32,
    pub model: u32, // display model, e.g. 0x3C
    pub stepping: u32,
    pub cores: u32,
    pub threads: u32,
    pub flags: Vec<String>, // avx2, sse4_2, ...
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Board {
    pub manufacturer: String,
    pub product: String,
    pub bios_vendor: String,
    pub bios_version: String,
    pub bios_date: String,
    pub uefi: bool,
    pub chassis: String, // "Desktop" | "Laptop" | "Notebook" | ...
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct PciDevice {
    /// "00:02.0"
    pub addr: String,
    pub vendor: String, // "8086" upper-case hex, 4 chars
    pub device: String,
    pub subsys_vendor: String,
    pub subsys_device: String,
    pub class: String, // "0300" display, "0403" audio, "0200" ethernet, "0280" wifi
    pub name: String,
    /// Full OpenCore DevicePath through bridges, e.g. PciRoot(0x0)/Pci(0x1,0x0)/Pci(0x0,0x0). Empty = unknown.
    #[serde(default)]
    pub path: String,
    /// ACPI path from the firmware, e.g. \_SB.PCI0.LPCB (Windows: DEVPKEY_Device_BiosDeviceName). Empty = unknown.
    #[serde(default)]
    pub acpi: String,
}

impl PciDevice {
    /// OpenCore DevicePath, e.g. PciRoot(0x0)/Pci(0x1f,0x3)
    pub fn device_path(&self) -> String {
        if !self.path.is_empty() { return self.path.clone(); }
        let parts: Vec<&str> = self.addr.split(|c| c == ':' || c == '.').collect();
        if parts.len() == 3 {
            let dev = u32::from_str_radix(parts[1], 16).unwrap_or(0);
            let func = u32::from_str_radix(parts[2], 16).unwrap_or(0);
            format!("PciRoot(0x0)/Pci(0x{:x},0x{:x})", dev, func)
        } else {
            "PciRoot(0x0)/Pci(0x0,0x0)".into()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct UsbDevice {
    pub vendor: String,
    pub device: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Disk {
    pub name: String,
    pub model: String,
    pub size_gb: f64,
    pub nvme: bool,
    pub removable: bool,
    pub has_windows: bool,
    pub has_esp: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Nic {
    pub iface: String,
    pub mac: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct HardwareProfile {
    pub schema: u32,
    pub generated_at: String,
    pub source_os: String, // linux | macos | manual
    pub cpu: Cpu,
    pub board: Board,
    pub chipset: String, // "Z97", "B360"... best effort from board name / PCI bridge
    pub memory_gb: f64,
    pub gpus: Vec<PciDevice>,
    pub audio_controllers: Vec<PciDevice>,
    pub audio_codecs: Vec<String>, // "10EC:0900"
    pub ethernet: Vec<PciDevice>,
    pub wifi: Vec<PciDevice>,
    pub bluetooth: Vec<UsbDevice>,
    pub usb_controllers: Vec<PciDevice>,
    pub storage: Vec<Disk>,
    pub nics: Vec<Nic>,
    pub all_pci: Vec<PciDevice>,
    pub laptop: bool,
    /// ACPI devices with their firmware paths (EC, RTC, AWAC, processors…), for generated SSDTs
    #[serde(default)]
    pub acpi: Vec<AcpiDevice>,
    /// USB host controllers and their root ports, for the USB map
    #[serde(default)]
    pub usb_hosts: Vec<UsbHost>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct AcpiDevice {
    /// "PNP0C09", "ACPI000E", "ACPI0007", "PNP0B00" … (first hardware id without the ACPI\ prefix)
    pub hid: String,
    /// "\_SB.PCI0.LPCB.EC0"
    pub path: String,
    /// Windows device class, e.g. "Processor"
    #[serde(default)]
    pub class: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct UsbHost {
    pub vendor: String,
    pub device: String,
    pub name: String,
    /// "xhci" | "ehci" | "ohci" | "uhci"
    pub kind: String,
    /// OpenCore DevicePath
    pub path: String,
    /// ACPI path, e.g. \_SB.PCI0.XHC
    pub acpi: String,
    pub ports: Vec<UsbPort>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct UsbPort {
    /// Root hub port number (= xHCI port index = macOS "port" value)
    pub number: u16,
    pub usb2: bool,
    pub usb3: bool,
    /// Firmware says a person can plug something in (a socket); false = internal or unused
    pub user: bool,
    pub type_c: bool,
    /// Companion port on the same controller (USB2 ↔ USB3 of one socket), 0 = none
    pub companion: u16,
    /// What is plugged in right now
    pub device: Option<UsbPlugged>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct UsbPlugged {
    pub vendor: String,
    pub product: String,
    pub class: u8,
    /// 0 low, 1 full, 2 high, 3 super
    pub speed: u8,
    pub hub: bool,
}

impl HardwareProfile {
    /// ACPI path of the first device with this hardware id
    pub fn acpi_path(&self, hid: &str) -> Option<&str> {
        self.acpi.iter().find(|d| d.hid.eq_ignore_ascii_case(hid) && !d.path.is_empty()).map(|d| d.path.as_str())
    }
}

impl HardwareProfile {
    pub fn load(path: &std::path::Path) -> anyhow::Result<Self> {
        let s = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&s)?)
    }
    pub fn save(&self, path: &std::path::Path) -> anyhow::Result<()> {
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
    /// First Ethernet MAC (for ROM) — falls back to Wi-Fi.
    pub fn primary_mac(&self) -> Option<String> {
        self.nics
            .iter()
            .find(|n| n.iface.starts_with("en") || n.iface.starts_with("eth"))
            .or_else(|| self.nics.first())
            .map(|n| n.mac.clone())
    }
    pub fn has_avx2(&self) -> bool {
        self.cpu.flags.iter().any(|f| f == "avx2")
    }
    pub fn has_nvme(&self) -> bool {
        self.storage.iter().any(|d| d.nvme)
    }
}
