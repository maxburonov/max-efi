//! BIOS checklist (plan.bios is Uzbek) → the UI language for MaxEFI-BIOS.txt.

/// (plan text, en, ru, tr, de, uz in the new Latin alphabet)
const T: &[[&str; 6]] = &[
    ["Fast Boot — oʻchirish", "Fast Boot — disable", "Fast Boot — выключить", "Fast Boot — kapat", "Fast Boot — deaktivieren", "Fast Boot — öçiriş"],
    ["Secure Boot — oʻchirish", "Secure Boot — disable", "Secure Boot — выключить", "Secure Boot — kapat", "Secure Boot — deaktivieren", "Secure Boot — öçiriş"],
    ["CSM — oʻchirish (UEFI only)", "CSM — disable (UEFI only)", "CSM — выключить (только UEFI)", "CSM — kapat (yalnızca UEFI)", "CSM — deaktivieren (nur UEFI)", "CSM — öçiriş (faqat UEFI)"],
    ["VT-d — oʻchirish (yoki DisableIoMapper yoqilgan)", "VT-d — disable (or DisableIoMapper is on)", "VT-d — выключить (или включён DisableIoMapper)", "VT-d — kapat (veya DisableIoMapper açık)", "VT-d — deaktivieren (oder DisableIoMapper aktiv)", "VT-d — öçiriş (yoki DisableIoMapper yoqilgan)"],
    ["XHCI Hand-off — yoqish", "XHCI Hand-off — enable", "XHCI Hand-off — включить", "XHCI Hand-off — aç", "XHCI Hand-off — aktivieren", "XHCI Hand-off — yoqiş"],
    ["SATA rejimi — AHCI", "SATA mode — AHCI", "Режим SATA — AHCI", "SATA modu — AHCI", "SATA-Modus — AHCI", "SATA rejimi — AHCI"],
    ["Above 4G Decoding — yoqish (bor boʻlsa)", "Above 4G Decoding — enable (if present)", "Above 4G Decoding — включить (если есть)", "Above 4G Decoding — aç (varsa)", "Above 4G Decoding — aktivieren (falls vorhanden)", "Above 4G Decoding — yoqiş (bor bölsa)"],
    ["Serial/Parallel port — oʻchirish", "Serial/Parallel port — disable", "Serial/Parallel port — выключить", "Seri/Paralel port — kapat", "Serieller/Paralleler Port — deaktivieren", "Serial/Parallel port — öçiriş"],
    ["Intel SGX — oʻchirish (bor boʻlsa)", "Intel SGX — disable (if present)", "Intel SGX — выключить (если есть)", "Intel SGX — kapat (varsa)", "Intel SGX — deaktivieren (falls vorhanden)", "Intel SGX — öçiriş (bor bölsa)"],
    ["Intel Platform Trust (PTT/TPM) — oʻchirish", "Intel Platform Trust (PTT/TPM) — disable", "Intel Platform Trust (PTT/TPM) — выключить", "Intel Platform Trust (PTT/TPM) — kapat", "Intel Platform Trust (PTT/TPM) — deaktivieren", "Intel Platform Trust (PTT/TPM) — öçiriş"],
    ["CFG Lock — oʻchirish (bor boʻlsa)", "CFG Lock — disable (if present)", "CFG Lock — выключить (если есть)", "CFG Lock — kapat (varsa)", "CFG Lock — deaktivieren (falls vorhanden)", "CFG Lock — öçiriş (bor bölsa)"],
    ["iGPU Multi-Monitor — yoqish (headless iGPU)", "iGPU Multi-Monitor — enable (headless iGPU)", "iGPU Multi-Monitor — включить (headless iGPU)", "iGPU Multi-Monitor — aç (headless iGPU)", "iGPU Multi-Monitor — aktivieren (headless iGPU)", "iGPU Multi-Monitor — yoqiş (headless iGPU)"],
    ["Primary display — PCIe", "Primary display — PCIe", "Основной дисплей — PCIe", "Birincil ekran — PCIe", "Primäre Anzeige — PCIe", "Primary display — PCIe"],
    ["DVMT Pre-Allocated — 64 MB yoki undan koʻp", "DVMT Pre-Allocated — 64 MB or more", "DVMT Pre-Allocated — 64 МБ или больше", "DVMT Pre-Allocated — 64 MB veya üstü", "DVMT Pre-Allocated — 64 MB oder mehr", "DVMT Pre-Allocated — 64 MB yoki undan köp"],
    ["NVIDIA karta boʻlsa: iGPU'ni Primary qilish (karta macOS'da ishlamasa)", "With an NVIDIA card: make the iGPU primary (the card won't work in macOS)", "С картой NVIDIA: сделать iGPU основным (карта в macOS не работает)", "NVIDIA kart varsa: iGPU'yu birincil yapın (kart macOS'ta çalışmaz)", "Mit NVIDIA-Karte: iGPU als primär einstellen (die Karte läuft nicht unter macOS)", "NVIDIA karta bölsa: iGPUʼni Primary qiliş (karta macOSʼda işlamaydi)"],
];

const TITLE: [&str; 6] = [
    "Max EFI — BIOS sozlamalari (macOS oʻrnatishdan oldin)",
    "Max EFI — BIOS settings (before installing macOS)",
    "Max EFI — настройки BIOS (до установки macOS)",
    "Max EFI — BIOS ayarları (macOS kurulumundan önce)",
    "Max EFI — BIOS-Einstellungen (vor der macOS-Installation)",
    "Max EFI — BIOS sozlamalari (macOS örnatişdan oldin)",
];

fn idx(lang: &str) -> usize { match lang { "en" => 1, "ru" => 2, "tr" => 3, "de" => 4, _ => 5 } }

pub fn translate(line: &str, lang: &str) -> String {
    let i = idx(lang);
    T.iter().find(|r| r[0] == line).map(|r| r[i].to_string()).unwrap_or_else(|| line.to_string())
}

/// MaxEFI-BIOS.txt content with Windows line endings.
pub fn text(lines: &[String], lang: &str) -> String {
    let mut out = vec![TITLE[idx(lang)].to_string(), String::new()];
    out.extend(lines.iter().map(|l| format!("- {}", translate(l, lang))));
    out.push(String::new());
    out.join("\r\n")
}

#[cfg(test)]
mod tests {
    #[test]
    fn covers_plan_strings() {
        // every BIOS line plan.rs can emit has a translation
        let src = include_str!("plan.rs");
        let start = src.find("// -------- BIOS checklist").unwrap();
        let end = src[start..].find("plan.bios = bios;").unwrap() + start;
        for cap in src[start..end].split('"').skip(1).step_by(2) {
            if cap.contains(" — ") || cap.contains(": ") { assert!(super::T.iter().any(|r| r[0] == cap), "missing BIOS translation: {}", cap); }
        }
        assert_eq!(super::translate("SATA rejimi — AHCI", "ru"), "Режим SATA — AHCI");
    }
}
