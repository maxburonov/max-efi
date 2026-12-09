//! MaxEFI-Report.html — what was chosen and why, BIOS checklist, next steps.

use crate::plan::{Plan, Status};
use crate::profile::HardwareProfile;
use crate::smbios::Smbios;
use anyhow::Result;
use std::path::Path;

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") }

pub fn write_html(out: &Path, hw: &HardwareProfile, plan: &Plan, sm: &Smbios, oc: &str, kexts: &[(String, String)], ssdts: &[String], ocv: &str, ocv_ok: bool, log: &[String]) -> Result<()> {
    let mut h = String::new();
    h.push_str("<!DOCTYPE html><html><head><meta charset='utf-8'><title>Max EFI hisobot</title><style>");
    h.push_str("body{font-family:-apple-system,Segoe UI,sans-serif;background:#0a0a0a;color:#eee;max-width:980px;margin:30px auto;padding:0 20px}h1{font-size:28px}h2{font-size:14px;letter-spacing:1px;text-transform:uppercase;color:#999;margin-top:28px}.card{background:#141414;border:1px solid #262626;border-radius:12px;padding:16px 18px;margin:10px 0}table{width:100%;border-collapse:collapse}td{padding:7px 4px;border-bottom:1px solid #1f1f1f;font-size:14px;vertical-align:top}.p{display:inline-block;padding:2px 9px;border-radius:999px;font-size:12px;font-weight:700}.ok{background:#153a2a;color:#4ade80}.warn{background:#3d2d10;color:#fbbf24}.bad{background:#3f1520;color:#fb7185}.info{background:#1f1f1f;color:#ddd}.score{font-size:44px;font-weight:900}pre{background:#0b0b0b;padding:12px;border-radius:8px;font-size:12px;overflow:auto;color:#c9c9d1}li{margin:4px 0}");
    h.push_str("</style></head><body>");
    h.push_str(&format!("<h1>Max EFI — {}</h1><div style='color:#999'>{} · {} · OpenCore {} · {}</div>", esc(&hw.cpu.name), esc(&format!("{} {}", hw.board.manufacturer, hw.board.product)), esc(&hw.chipset), esc(oc), esc(&hw.generated_at)));
    h.push_str(&format!("<div class='card' style='display:flex;gap:20px;align-items:center'><div class='score'>{}%</div><div><b>macOS {} uchun</b><br><span style='color:#999'>SMBIOS {} · Serial {} · {}</span></div></div>", plan.score, esc(&plan.macos), esc(&sm.model), esc(&sm.serial), if ocv_ok { "<span class='p ok'>ocvalidate OK</span>" } else { "<span class='p warn'>ocvalidate ogohlantirish</span>" }));

    h.push_str("<h2>Qurilma mosligi</h2><div class='card'><table>");
    for c in &plan.compat {
        let cls = match c.status { Status::Ok => "ok", Status::Warn => "warn", Status::Bad => "bad", Status::Info => "info" };
        h.push_str(&format!("<tr><td style='color:#999;width:110px'>{}</td><td>{}</td><td style='width:220px'><span class='p {}'>{}</span></td><td style='color:#999'>{}</td></tr>", esc(&c.category), esc(&c.name), cls, esc(&c.badge), esc(&c.detail)));
    }
    h.push_str("</table></div>");

    if !plan.warnings.is_empty() {
        h.push_str("<h2>Ogohlantirishlar</h2><div class='card'><ul>");
        for w in &plan.warnings { h.push_str(&format!("<li>⚠ {}</li>", esc(w))); }
        h.push_str("</ul></div>");
    }

    h.push_str("<h2>macOS versiyalari</h2><div class='card'><table>");
    for o in &plan.macos_options {
        let cls = match o.status { Status::Ok => "ok", Status::Warn => "warn", Status::Bad => "bad", Status::Info => "info" };
        h.push_str(&format!("<tr><td style='width:160px'><b>{} {}</b>{}</td><td><span class='p {}'>{}</span></td><td style='color:#999'>{}</td></tr>", esc(&o.version), esc(&o.name), if o.version == plan.macos { " ←" } else { "" }, cls, match o.status { Status::Ok => "Native", Status::Warn => "Patch bilan", Status::Bad => "Yoʻq", Status::Info => "" }, esc(&o.note)));
    }
    h.push_str("</table></div>");

    h.push_str("<h2>BIOS sozlamalari</h2><div class='card'><ul>");
    for b in &plan.bios { h.push_str(&format!("<li>{}</li>", esc(b))); }
    h.push_str("</ul></div>");

    h.push_str("<h2>Kext'lar</h2><div class='card'><table>");
    for (k, v) in kexts { let reason = plan.kexts.iter().find(|x| &x.name == k).map(|x| x.reason.clone()).unwrap_or_default(); h.push_str(&format!("<tr><td><b>{}</b></td><td style='color:#999'>{}</td><td style='color:#999;text-align:right'>{}</td></tr>", esc(k), esc(&reason), esc(v))); }
    h.push_str("</table></div>");

    h.push_str("<h2>ACPI</h2><div class='card'><table>");
    for s in ssdts { let reason = plan.ssdts.iter().find(|x| format!("{}.aml", x.name) == *s).map(|x| x.reason.clone()).unwrap_or_default(); h.push_str(&format!("<tr><td><b>{}</b></td><td style='color:#999'>{}</td></tr>", esc(s), esc(&reason))); }
    h.push_str("</table></div>");

    h.push_str(&format!("<h2>boot-args</h2><div class='card'><code>{}</code></div>", esc(&plan.boot_args.join(" "))));
    if !plan.device_properties.is_empty() {
        h.push_str("<h2>DeviceProperties</h2><div class='card'><table>");
        for (p, props) in &plan.device_properties { for (k, v) in props { h.push_str(&format!("<tr><td style='color:#999'>{}</td><td>{}</td><td><code>{}</code></td></tr>", esc(p), esc(k), esc(v))); } }
        h.push_str("</table></div>");
    }

    h.push_str("<h2>Keyingi qadamlar</h2><div class='card'><ol>");
    h.push_str("<li>BIOS'ni yuqoridagi roʻyxat boʻyicha sozlang</li>");
    h.push_str("<li>USB'ning EFI boʻlimiga <b>EFI</b> papkani koʻchiring (macOS recovery bilan birga)</li>");
    h.push_str("<li>USB'dan yuklang → OpenCore menyusi → macOS Recovery → Disk Utility'da diskni APFS (GUID) qilib → oʻrnating</li>");
    if !plan.root_patches.is_empty() { h.push_str(&format!("<li>macOS oʻrnatilgach Max EFI post-install: root patch ({})</li>", esc(&plan.root_patches.join(", ")))); }
    h.push_str("<li>Hammasi ishlagach: Max EFI → EFI'ni diskka koʻchirish; boot-args'dan <code>-v</code> ni olib tashlash</li>");
    h.push_str("</ol></div>");

    h.push_str(&format!("<h2>ocvalidate</h2><div class='card'><pre>{}</pre></div>", esc(ocv)));
    h.push_str(&format!("<h2>Jurnal</h2><div class='card'><pre>{}</pre></div>", esc(&log.join("\n"))));
    h.push_str("</body></html>");
    std::fs::write(out, h)?;
    Ok(())
}
