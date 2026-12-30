//! config.plist generator: Sample.plist (from the OpenCore release) + Plan → config.plist.

use crate::plan::Plan;
use crate::smbios::Smbios;
use crate::version;
use anyhow::{Context, Result};
use plist::{Dictionary, Value};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct KextEntry {
    pub bundle: String,     // "Lilu.kext" or "VoodooI2C.kext/Contents/PlugIns/X.kext"
    pub executable: String, // "Contents/MacOS/Lilu" or ""
    pub plist: String,      // "Contents/Info.plist"
    pub comment: String,
    pub min_kernel: String,
    pub max_kernel: String,
}

pub struct ConfigInput<'a> {
    pub plan: &'a Plan,
    pub smbios: &'a Smbios,
    pub kexts: Vec<KextEntry>,
    pub ssdts: Vec<String>,   // file names in EFI/OC/ACPI
    pub drivers: Vec<String>, // file names in EFI/OC/Drivers
    pub tools: Vec<String>,
    pub amd_patches: Option<Value>, // Kernel.Patch array from AMD_Vanilla, cores already applied
    pub debug: bool,
}

fn hex_data(s: &str) -> Value {
    let bytes = (0..s.len()).step_by(2).filter_map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect::<Vec<u8>>();
    Value::Data(bytes)
}

fn dict_mut<'a>(root: &'a mut Dictionary, path: &[&str]) -> &'a mut Dictionary {
    let mut cur = root;
    for k in path {
        if !cur.contains_key(*k) { cur.insert(k.to_string(), Value::Dictionary(Dictionary::new())); }
        cur = cur.get_mut(*k).unwrap().as_dictionary_mut().unwrap();
    }
    cur
}

fn set_bools(d: &mut Dictionary, m: &serde_json::Map<String, serde_json::Value>) {
    for (k, v) in m {
        match v {
            serde_json::Value::Bool(b) => { d.insert(k.clone(), Value::Boolean(*b)); }
            serde_json::Value::Number(n) => { if let Some(i) = n.as_i64() { d.insert(k.clone(), Value::Integer(i.into())); } }
            serde_json::Value::String(s) => { d.insert(k.clone(), Value::String(s.clone())); }
            _ => {}
        }
    }
}

/// Remove "#WARNING" style keys recursively (Sample.plist has them).
fn strip_hash_keys(v: &mut Value) {
    match v {
        Value::Dictionary(d) => {
            let keys: Vec<String> = d.keys().filter(|k| k.starts_with('#')).cloned().collect();
            for k in keys { d.remove(&k); }
            for (_, v) in d.iter_mut() { strip_hash_keys(v); }
        }
        Value::Array(a) => { for v in a.iter_mut() { strip_hash_keys(v); } }
        _ => {}
    }
}

pub fn generate(sample: &Path, input: &ConfigInput, out: &Path) -> Result<()> {
    let mut root = Value::from_file(sample).with_context(|| format!("Sample.plist oʻqilmadi: {}", sample.display()))?;
    strip_hash_keys(&mut root);
    let r = root.as_dictionary_mut().context("Sample.plist dictionary emas")?;
    let p = input.plan;

    // ---------------- ACPI
    {
        let acpi = dict_mut(r, &["ACPI"]);
        let mut add = vec![];
        for s in &input.ssdts {
            let mut e = Dictionary::new();
            e.insert("Comment".into(), Value::String(s.trim_end_matches(".aml").into()));
            e.insert("Enabled".into(), Value::Boolean(true));
            e.insert("Path".into(), Value::String(s.clone()));
            add.push(Value::Dictionary(e));
        }
        acpi.insert("Add".into(), Value::Array(add));
        acpi.insert("Delete".into(), Value::Array(vec![]));
        let mut patches = vec![];
        if p.laptop && input.ssdts.iter().any(|s| s.contains("XOSI")) {
            let mut e = Dictionary::new();
            e.insert("Base".into(), Value::String(String::new()));
            e.insert("BaseSkip".into(), Value::Integer(0.into()));
            e.insert("Comment".into(), Value::String("_OSI to XOSI".into()));
            e.insert("Count".into(), Value::Integer(0.into()));
            e.insert("Enabled".into(), Value::Boolean(true));
            e.insert("Find".into(), hex_data("5F4F5349"));
            e.insert("Limit".into(), Value::Integer(0.into()));
            e.insert("Mask".into(), Value::Data(vec![]));
            e.insert("OemTableId".into(), Value::Data(vec![]));
            e.insert("Replace".into(), hex_data("584F5349"));
            e.insert("ReplaceMask".into(), Value::Data(vec![]));
            e.insert("Skip".into(), Value::Integer(0.into()));
            e.insert("TableLength".into(), Value::Integer(0.into()));
            e.insert("TableSignature".into(), Value::Data(vec![]));
            patches.push(Value::Dictionary(e));
        }
        acpi.insert("Patch".into(), Value::Array(patches));
        let q = dict_mut(acpi, &["Quirks"]);
        q.insert("FadtEnableReset".into(), Value::Boolean(false));
        q.insert("NormalizeHeaders".into(), Value::Boolean(false));
        q.insert("RebaseRegions".into(), Value::Boolean(false));
        q.insert("ResetHwSig".into(), Value::Boolean(false));
        q.insert("ResetLogoStatus".into(), Value::Boolean(true));
        q.insert("SyncTableIds".into(), Value::Boolean(false));
    }

    // ---------------- Booter
    {
        let b = dict_mut(r, &["Booter"]);
        b.insert("MmioWhitelist".into(), Value::Array(vec![]));
        b.insert("Patch".into(), Value::Array(vec![]));
        let q = dict_mut(b, &["Quirks"]);
        set_bools(q, &p.booter_quirks);
        if !q.contains_key("DevirtualiseMmio") { q.insert("DevirtualiseMmio".into(), Value::Boolean(false)); }
        q.insert("DisableSingleUser".into(), Value::Boolean(false));
        q.insert("DisableVariableWrite".into(), Value::Boolean(false));
        q.insert("DiscardHibernateMap".into(), Value::Boolean(false));
        q.insert("EnableSafeModeSlide".into(), Value::Boolean(true));
        q.insert("ForceExitBootServices".into(), Value::Boolean(false));
        q.insert("ProtectMemoryRegions".into(), Value::Boolean(false));
        q.insert("ProtectSecureBoot".into(), Value::Boolean(false));
        q.insert("ProvideCustomSlide".into(), Value::Boolean(true));
        q.insert("ProvideMaxSlide".into(), Value::Integer(0.into()));
        q.insert("SignalAppleOS".into(), Value::Boolean(false));
    }

    // ---------------- DeviceProperties
    {
        let dp = dict_mut(r, &["DeviceProperties"]);
        let mut add = Dictionary::new();
        for (path, props) in &p.device_properties {
            let mut d = Dictionary::new();
            for (k, v) in props { d.insert(k.clone(), hex_data(v)); }
            add.insert(path.clone(), Value::Dictionary(d));
        }
        dp.insert("Add".into(), Value::Dictionary(add));
        dp.insert("Delete".into(), Value::Dictionary(Dictionary::new()));
    }

    // ---------------- Kernel
    {
        let k = dict_mut(r, &["Kernel"]);
        let mut add = vec![];
        for kx in &input.kexts {
            let mut e = Dictionary::new();
            e.insert("Arch".into(), Value::String("Any".into()));
            e.insert("BundlePath".into(), Value::String(kx.bundle.clone()));
            e.insert("Comment".into(), Value::String(kx.comment.clone()));
            e.insert("Enabled".into(), Value::Boolean(true));
            e.insert("ExecutablePath".into(), Value::String(kx.executable.clone()));
            e.insert("MaxKernel".into(), Value::String(kx.max_kernel.clone()));
            e.insert("MinKernel".into(), Value::String(kx.min_kernel.clone()));
            e.insert("PlistPath".into(), Value::String(kx.plist.clone()));
            add.push(Value::Dictionary(e));
        }
        k.insert("Add".into(), Value::Array(add));
        k.insert("Block".into(), Value::Array(vec![]));
        k.insert("Force".into(), Value::Array(vec![]));
        k.insert("Patch".into(), input.amd_patches.clone().unwrap_or(Value::Array(vec![])));
        let em = dict_mut(k, &["Emulate"]);
        em.insert("Cpuid1Data".into(), Value::Data(vec![]));
        em.insert("Cpuid1Mask".into(), Value::Data(vec![]));
        em.insert("DummyPowerManagement".into(), Value::Boolean(false));
        em.insert("MaxKernel".into(), Value::String(String::new()));
        em.insert("MinKernel".into(), Value::String(String::new()));
        let q = dict_mut(k, &["Quirks"]);
        set_bools(q, &p.kernel_quirks);
        q.insert("CustomSMBIOSGuid".into(), Value::Boolean(false));
        q.insert("DisableLinkeditJettison".into(), Value::Boolean(true));
        q.insert("DisableRtcChecksum".into(), Value::Boolean(false));
        q.insert("ExtendBTFeatureFlags".into(), Value::Boolean(false));
        q.insert("ExternalDiskIcons".into(), Value::Boolean(false));
        q.insert("ForceAquantiaEthernet".into(), Value::Boolean(false));
        q.insert("ForceSecureBootScheme".into(), Value::Boolean(false));
        q.insert("IncreasePciBarSize".into(), Value::Boolean(false));
        q.insert("LapicKernelPanic".into(), Value::Boolean(false));
        q.insert("LegacyCommpage".into(), Value::Boolean(false));
        q.insert("SetApfsTrimTimeout".into(), Value::Integer((-1i64).into()));
        q.insert("ThirdPartyDrives".into(), Value::Boolean(false));
        q.insert("XhciPortLimit".into(), Value::Boolean(false));
        if !q.contains_key("AppleXcpmExtraMsrs") { q.insert("AppleXcpmExtraMsrs".into(), Value::Boolean(false)); }
        if !q.contains_key("AppleXcpmForceBoost") { q.insert("AppleXcpmForceBoost".into(), Value::Boolean(false)); }
        if !q.contains_key("ProvideCurrentCpuInfo") { q.insert("ProvideCurrentCpuInfo".into(), Value::Boolean(false)); }
        let s = dict_mut(k, &["Scheme"]);
        s.insert("CustomKernel".into(), Value::Boolean(false));
        s.insert("FuzzyMatch".into(), Value::Boolean(false));
        s.insert("KernelArch".into(), Value::String("x86_64".into()));
        s.insert("KernelCache".into(), Value::String("Auto".into()));
    }

    // ---------------- Misc
    {
        let m = dict_mut(r, &["Misc"]);
        let b = dict_mut(m, &["Boot"]);
        b.insert("HideAuxiliary".into(), Value::Boolean(true));
        b.insert("PickerAttributes".into(), Value::Integer(17.into()));
        b.insert("PickerMode".into(), Value::String("External".into()));
        b.insert("PickerVariant".into(), Value::String("Acidanthera\\GoldenGate".into()));
        b.insert("PollAppleHotKeys".into(), Value::Boolean(true));
        b.insert("ShowPicker".into(), Value::Boolean(true));
        b.insert("Timeout".into(), Value::Integer(5.into()));
        b.insert("LauncherOption".into(), Value::String("Disabled".into()));
        let d = dict_mut(m, &["Debug"]);
        d.insert("AppleDebug".into(), Value::Boolean(input.debug));
        d.insert("ApplePanic".into(), Value::Boolean(input.debug));
        d.insert("DisableWatchDog".into(), Value::Boolean(true));
        d.insert("Target".into(), Value::Integer((if input.debug { 67 } else { 3 }).into()));
        // Everything into the file on the stick while debugging (DEBUG + INFO + ERROR)
        d.insert("DisplayLevel".into(), Value::Integer((if input.debug { 2147483650u64 } else { 2147483648u64 }).into()));
        let s = dict_mut(m, &["Security"]);
        s.insert("AllowSetDefault".into(), Value::Boolean(true));
        s.insert("BlacklistAppleUpdate".into(), Value::Boolean(true));
        s.insert("ScanPolicy".into(), Value::Integer(0.into()));
        s.insert("SecureBootModel".into(), Value::String(p.secure_boot_model.clone()));
        s.insert("Vault".into(), Value::String("Optional".into()));
        s.insert("DmgLoading".into(), Value::String("Signed".into()));
        s.insert("ExposeSensitiveData".into(), Value::Integer(6.into()));
        m.insert("Entries".into(), Value::Array(vec![]));
        let mut tools = vec![];
        for t in &input.tools {
            let mut e = Dictionary::new();
            e.insert("Arguments".into(), Value::String(String::new()));
            e.insert("Auxiliary".into(), Value::Boolean(true));
            e.insert("Comment".into(), Value::String(t.clone()));
            e.insert("Enabled".into(), Value::Boolean(true));
            e.insert("Flavour".into(), Value::String("Auto".into()));
            e.insert("FullNvramAccess".into(), Value::Boolean(false));
            e.insert("Name".into(), Value::String(t.clone()));
            e.insert("Path".into(), Value::String(t.clone()));
            e.insert("RealPath".into(), Value::Boolean(false));
            e.insert("TextMode".into(), Value::Boolean(false));
            tools.push(Value::Dictionary(e));
        }
        m.insert("Tools".into(), Value::Array(tools));
    }

    // ---------------- NVRAM
    {
        let n = dict_mut(r, &["NVRAM"]);
        let add = dict_mut(n, &["Add"]);
        let apple = dict_mut(add, &["7C436110-AB2A-4BBB-A880-FE41995C9F82"]);
        apple.insert("boot-args".into(), Value::String(p.boot_args.join(" ")));
        apple.insert("csr-active-config".into(), hex_data(&p.csr_active_config));
        apple.insert("prev-lang:kbd".into(), Value::Data(b"en-US:0".to_vec()));
        apple.insert("run-efi-updater".into(), Value::String("No".into()));
        apple.insert("ForceDisplayRotationInEFI".into(), Value::Integer(0.into()));
        apple.insert("SystemAudioVolume".into(), Value::Data(vec![0x46]));
        let d = dict_mut(n, &["Delete"]);
        d.insert("7C436110-AB2A-4BBB-A880-FE41995C9F82".into(), Value::Array(vec![Value::String("boot-args".into()), Value::String("csr-active-config".into()), Value::String("prev-lang:kbd".into()), Value::String("run-efi-updater".into())]));
        n.insert("LegacyOverwrite".into(), Value::Boolean(false));
        n.insert("LegacySchema".into(), Value::Dictionary(Dictionary::new()));
        n.insert("WriteFlash".into(), Value::Boolean(true));
    }

    // ---------------- PlatformInfo
    {
        let pi = dict_mut(r, &["PlatformInfo"]);
        pi.insert("Automatic".into(), Value::Boolean(true));
        pi.insert("CustomMemory".into(), Value::Boolean(false));
        pi.insert("UpdateDataHub".into(), Value::Boolean(true));
        pi.insert("UpdateNVRAM".into(), Value::Boolean(true));
        pi.insert("UpdateSMBIOS".into(), Value::Boolean(true));
        pi.insert("UpdateSMBIOSMode".into(), Value::String("Create".into()));
        pi.insert("UseRawUuidEncoding".into(), Value::Boolean(false));
        let g = dict_mut(pi, &["Generic"]);
        g.insert("AdviseFeatures".into(), Value::Boolean(false));
        g.insert("MaxBIOSVersion".into(), Value::Boolean(false));
        g.insert("MLB".into(), Value::String(input.smbios.mlb.clone()));
        g.insert("ProcessorType".into(), Value::Integer(0.into()));
        g.insert("ROM".into(), hex_data(&input.smbios.rom));
        g.insert("SpoofVendor".into(), Value::Boolean(true));
        g.insert("SystemMemoryStatus".into(), Value::String("Auto".into()));
        g.insert("SystemProductName".into(), Value::String(input.smbios.model.clone()));
        g.insert("SystemSerialNumber".into(), Value::String(input.smbios.serial.clone()));
        g.insert("SystemUUID".into(), Value::String(input.smbios.uuid.clone()));
    }

    // ---------------- UEFI
    {
        let u = dict_mut(r, &["UEFI"]);
        let mut drivers = vec![];
        for d in &input.drivers {
            let mut e = Dictionary::new();
            e.insert("Arguments".into(), Value::String(String::new()));
            e.insert("Comment".into(), Value::String(d.clone()));
            e.insert("Enabled".into(), Value::Boolean(true));
            e.insert("LoadEarly".into(), Value::Boolean(false));
            e.insert("Path".into(), Value::String(d.clone()));
            drivers.push(Value::Dictionary(e));
        }
        u.insert("Drivers".into(), Value::Array(drivers));
        u.insert("ConnectDrivers".into(), Value::Boolean(true));
        u.insert("ReservedMemory".into(), Value::Array(vec![]));
        let apfs = dict_mut(u, &["APFS"]);
        apfs.insert("EnableJumpstart".into(), Value::Boolean(true));
        apfs.insert("GlobalConnect".into(), Value::Boolean(false));
        apfs.insert("HideVerbose".into(), Value::Boolean(true));
        apfs.insert("JumpstartHotPlug".into(), Value::Boolean(false));
        apfs.insert("MinDate".into(), Value::Integer((if version::le(&p.macos, "11") { -1 } else { 0 }).into()));
        apfs.insert("MinVersion".into(), Value::Integer((if version::le(&p.macos, "11") { -1 } else { 0 }).into()));
        let inp = dict_mut(u, &["Input"]);
        inp.insert("KeyFiltering".into(), Value::Boolean(false));
        inp.insert("KeyForgetThreshold".into(), Value::Integer(5.into()));
        inp.insert("KeySupport".into(), Value::Boolean(!p.legacy_bios));
        inp.insert("KeySupportMode".into(), Value::String("Auto".into()));
        inp.insert("KeySwap".into(), Value::Boolean(false));
        inp.insert("PointerSupport".into(), Value::Boolean(false));
        inp.insert("PointerSupportMode".into(), Value::String("ASUS".into()));
        inp.insert("TimerResolution".into(), Value::Integer(50000.into()));
        let out_ = dict_mut(u, &["Output"]);
        out_.insert("ProvideConsoleGop".into(), Value::Boolean(true));
        out_.insert("Resolution".into(), Value::String("Max".into()));
        out_.insert("TextRenderer".into(), Value::String("BuiltinGraphics".into()));
        out_.insert("UIScale".into(), Value::Integer((if p.laptop { 0 } else { -1 }).into()));
        out_.insert("DirectGopRendering".into(), Value::Boolean(false));
        let q = dict_mut(u, &["Quirks"]);
        set_bools(q, &p.uefi_quirks);
        q.insert("RequestBootVarRouting".into(), Value::Boolean(true));
        q.insert("UnblockFsConnect".into(), Value::Boolean(false));
        q.insert("IgnoreInvalidFlexRatio".into(), Value::Boolean(p.cpu_gen == "sandy" || p.cpu_gen == "ivy" || p.cpu_gen == "haswell" || p.cpu_gen == "broadwell"));
        q.insert("EnableVectorAcceleration".into(), Value::Boolean(true));
        q.insert("ReleaseUsbOwnership".into(), Value::Boolean(true));
        q.insert("ResizeGpuBars".into(), Value::Integer((-1i64).into()));
    }

    root.to_file_xml(out).with_context(|| format!("config.plist yozilmadi: {}", out.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generates_from_empty_sample() {
        let dir = std::env::temp_dir().join("maxefi-cfg-test");
        std::fs::create_dir_all(&dir).unwrap();
        let sample = dir.join("Sample.plist");
        plist::Value::Dictionary(Dictionary::new()).to_file_xml(&sample).unwrap();
        let hw: crate::HardwareProfile = serde_json::from_str(include_str!("../../tests/haswell.json")).unwrap();
        let rules = crate::rules::Rules::load(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../rules"))).unwrap();
        let plan = crate::plan::make_plan(&hw, &rules, Some("26")).unwrap();
        let sm = Smbios { model: plan.smbios.clone(), serial: "C02TEST".into(), mlb: "C02TESTMLB".into(), uuid: "0000".into(), rom: "1C1B0DAABBCC".into() };
        let input = ConfigInput { plan: &plan, smbios: &sm, kexts: vec![KextEntry { bundle: "Lilu.kext".into(), executable: "Contents/MacOS/Lilu".into(), plist: "Contents/Info.plist".into(), comment: "".into(), min_kernel: "".into(), max_kernel: "".into() }], ssdts: vec!["SSDT-PLUG.aml".into()], drivers: vec!["OpenRuntime.efi".into()], tools: vec!["OpenShell.efi".into()], amd_patches: None, debug: true };
        let out = dir.join("config.plist");
        generate(&sample, &input, &out).unwrap();
        let v = Value::from_file(&out).unwrap();
        let g = |path: &[&str]| -> Value { let mut cur = v.clone(); for k in path { cur = cur.as_dictionary().unwrap().get(*k).unwrap().clone(); } cur };
        assert_eq!(g(&["PlatformInfo", "Generic", "SystemProductName"]).as_string(), Some("MacPro7,1"));
        assert!(g(&["NVRAM", "Add", "7C436110-AB2A-4BBB-A880-FE41995C9F82", "boot-args"]).as_string().unwrap().contains("alcid=1"));
        assert_eq!(g(&["Kernel", "Quirks", "AppleXcpmCfgLock"]).as_boolean(), Some(true));
        assert!(g(&["DeviceProperties", "Add"]).as_dictionary().unwrap().contains_key("PciRoot(0x0)/Pci(0x1b,0x0)"));
    }
}
