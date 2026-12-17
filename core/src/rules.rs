//! Loads the rules JSON files. Kept as serde_json::Value so the rules can grow
//! without code changes; typed accessors live here.

use anyhow::{Context, Result};
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Rules {
    pub cpu: Value,
    pub gpu: Value,
    pub audio: Value,
    pub net: Value,
    pub ssdt: Value,
    pub kexts: Value,
    pub os: Value,
}

impl Rules {
    pub fn load(dir: &Path) -> Result<Self> {
        let rd = |n: &str| -> Result<Value> {
            let p = dir.join(n);
            let s = std::fs::read_to_string(&p).with_context(|| format!("qoida fayli topilmadi: {}", p.display()))?;
            Ok(serde_json::from_str(&s).with_context(|| format!("JSON xato: {}", p.display()))?)
        };
        Ok(Rules { cpu: rd("cpu.json")?, gpu: rd("gpu.json")?, audio: rd("audio.json")?, net: rd("net.json")?, ssdt: rd("ssdt.json")?, kexts: rd("kexts.json")?, os: rd("os.json").unwrap_or(Value::Null) })
    }

    /// Find CPU generation rule. Disambiguates 0x9E/0x8E (Kaby vs Coffee) by stepping.
    pub fn cpu_gen(&self, vendor: &str, model: u32, stepping: u32, chipset: &str) -> Option<Value> {
        let gens = self.cpu["generations"].as_array()?;
        if vendor.contains("AMD") {
            return gens.iter().find(|g| g["vendor"].as_str() == Some("AMD")).cloned();
        }
        let hex = format!("0x{:02X}", model);
        let matches: Vec<&Value> = gens.iter().filter(|g| g["vendor"].is_null() && g["models"].as_array().map(|a| a.iter().any(|m| m.as_str().map(|s| s.eq_ignore_ascii_case(&hex)).unwrap_or(false))).unwrap_or(false)).collect();
        if matches.is_empty() { return None; }
        if matches.len() == 1 { return Some(matches[0].clone()); }
        // Kaby Lake (0x9E/0x8E stepping 9) vs Coffee Lake (stepping 10..13)
        let up = chipset.to_uppercase();
        if matches.iter().any(|g| g["id"] == "coffeelake") {
            let coffee_chip = ["Z370", "Z390", "B360", "B365", "H310", "H370", "Q370", "300-SERIES"].iter().any(|c| up.contains(c));
            if stepping >= 10 || coffee_chip {
                return matches.iter().find(|g| g["id"] == "coffeelake").cloned().cloned();
            }
            return matches.iter().find(|g| g["id"] == "kabylake").cloned().cloned();
        }
        // Haswell (0x3F) vs Haswell-E: hedt_only when chipset X99
        if matches.iter().any(|g| g["hedt_only"] == true) {
            if up.contains("X99") || up.contains("X79") {
                return matches.iter().find(|g| g["hedt_only"] == true).cloned().cloned();
            }
            return matches.iter().find(|g| g["hedt_only"] != true).cloned().cloned();
        }
        Some(matches[0].clone())
    }

    pub fn unsupported_cpu_note(&self, model: u32) -> Option<String> {
        let hex = format!("0x{:02X}", model);
        self.cpu["unsupported_models"].as_object()?.iter().find(|(k, _)| k.eq_ignore_ascii_case(&hex)).map(|(_, v)| v.as_str().unwrap_or("").to_string())
    }

    pub fn intel_igpu(&self, device: &str) -> Option<Value> {
        self.gpu["intel_igpu"].as_array()?.iter().find(|g| g["ids"].as_array().map(|a| a.iter().any(|x| x.as_str().map(|s| s.eq_ignore_ascii_case(device)).unwrap_or(false))).unwrap_or(false)).cloned()
    }

    pub fn amd_gpu(&self, device: &str) -> Option<Value> {
        self.gpu["amd"].as_array()?.iter().find(|g| g["device_ids"].as_array().map(|a| a.iter().any(|x| x.as_str().map(|s| s.eq_ignore_ascii_case(device)).unwrap_or(false))).unwrap_or(false)).cloned()
    }

    pub fn nvidia_gpu(&self, device: &str) -> Option<Value> {
        let arr = self.gpu["nvidia"].as_array()?;
        if let Some(g) = arr.iter().find(|g| g["device_ids"].as_array().map(|a| a.iter().any(|x| x.as_str().map(|s| s.eq_ignore_ascii_case(device)).unwrap_or(false))).unwrap_or(false)) {
            return Some(g.clone());
        }
        let pre = device.chars().take(2).collect::<String>().to_uppercase();
        arr.iter().find(|g| g["prefix"].as_array().map(|a| a.iter().any(|x| x.as_str() == Some(pre.as_str()))).unwrap_or(false)).cloned()
    }

    pub fn codec(&self, id: &str) -> Option<Value> {
        self.audio["codecs"].as_array()?.iter().find(|c| c["id"].as_str().map(|s| s.eq_ignore_ascii_case(id)).unwrap_or(false)).cloned()
    }

    fn net_match(list: &Value, vendor: &str, device: &str) -> Option<Value> {
        list.as_array()?.iter().find(|e| {
            e["match"]["vendor"].as_str().map(|v| v.eq_ignore_ascii_case(vendor)).unwrap_or(false)
                && e["match"]["devices"].as_array().map(|a| a.iter().any(|x| x.as_str().map(|s| s.eq_ignore_ascii_case(device)).unwrap_or(false))).unwrap_or(false)
        }).cloned()
    }
    pub fn ethernet(&self, vendor: &str, device: &str) -> Option<Value> { Self::net_match(&self.net["ethernet"], vendor, device) }
    pub fn wifi(&self, vendor: &str, device: &str) -> Option<Value> { Self::net_match(&self.net["wifi"], vendor, device) }
    pub fn bluetooth(&self, vendor: &str, device: &str) -> Option<Value> { Self::net_match(&self.net["bluetooth"], vendor, device) }

    pub fn kext(&self, name: &str) -> Option<Value> { self.kexts["kexts"].get(name).cloned() }
    pub fn ssdt(&self, name: &str) -> Option<Value> { self.ssdt["ssdts"].get(name).cloned() }
}

pub fn strs(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}
