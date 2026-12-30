// Browser preview only (npm run dev without Tauri): fake backend with a real Haswell plan.
import data from "./mock-data.json";

type Cb = (p: unknown) => void;
const subs: Record<string, Cb[]> = {};
const emit = (ev: string, p: unknown) => (subs[ev] ?? []).forEach(cb => cb(p));
const sleep = (ms: number) => new Promise(r => setTimeout(r, ms));
const q = new URLSearchParams(location.search);
const plans = data.plans as Record<string, unknown>;
let cur = "default";
let cancelled = false;

export function mockListen(ev: string, cb: Cb) { (subs[ev] ??= []).push(cb); }

export async function mockInvoke(cmd: string, a: Record<string, unknown> = {}): Promise<unknown> {
  switch (cmd) {
    case "platform": return "windows";
    case "backgrounds": return { dir: "C:\\Users\\Max\\AppData\\Roaming\\MaxEFI\\Backgrounds", images: {} };
    case "scan_this_machine": await sleep(Number(q.get("scanms") ?? 500)); cur = q.get("v") ?? "default"; const pl = JSON.parse(JSON.stringify(plans[cur])); pl.compat.push({ category: "usb", name: "21 ta port, 1 ta kontroller", status: "ok", badge: "Xarita tuziladi", detail: "Har bir rozetka va ichki qurilmalar (Bluetooth) shu kompyuter uchun xaritaga yoziladi." }); return { profile: data.profile, plan: pl };
    case "set_macos": cur = String(a.version); return plans[cur];
    case "update_plan": case "save_profile": case "save_text": case "clear_cache": return null;
    case "bios_list": return (plans[cur] as { bios: string[] }).bios;
    case "app_info": return { version: "1.0.0", cache_dir: "C:\\Users\\Max\\AppData\\Local\\MaxEFI\\cache", cache_mb: 412.6, efi_dir: "C:\\Users\\Max\\Documents\\Max EFI", backgrounds_dir: "C:\\Users\\Max\\AppData\\Roaming\\MaxEFI\\Backgrounds" };
    case "build": {
      const stop = Number(q.get("stopat") ?? 99);
      for (let s = 1; s <= 9; s++) { emit("build-progress", { step: s, total: 9, message: "" }); if (s >= stop) await new Promise(() => {}); await sleep(250); }
      return { out_dir: "C:\\Users\\Max\\Documents\\Max EFI\\Z97X-Gaming 5 - macOS 13", efi_dir: "", report: "", opencore: "1.0.6", ocvalidate_ok: true, ocvalidate: "", serial: "C02XXXXXXXXX", model: (plans[cur] as { smbios: string }).smbios, kexts: 12, ssdts: ["SSDT-PLUG.aml", "SSDT-EC.aml"], drivers: 3 };
    }
    case "list_usb": await sleep(200); return [
      { number: 1, model: "SanDisk Ultra", size: 30752636928, bus: "USB", style: "MBR", letters: ["E:"], uid: "A1", esp: null, mac_installer: false },
      { number: 2, model: "Kingston DataTraveler", size: 15502147584, bus: "USB", style: "GPT", letters: [], uid: "B2", esp: 1, mac_installer: true },
    ];
    case "write_usb": {
      cancelled = false;
      const total = 720_000_000; const stop = Number(q.get("dlstop") ?? 101);
      for (let i = 0; i <= 100; i += 4) {
        if (cancelled) throw "[cancelled] Bekor qilindi";
        emit("usb-progress", { phase: "download", message: "BaseSystem.dmg", done: total * i / 100, total, speed: 12.4e6 });
        if (i >= stop) await new Promise(() => {});
        await sleep(80);
      }
      emit("usb-progress", { phase: "write", message: "EFI yozilmoqda…", done: 0, total: 0, speed: 0 });
      await sleep(600);
      return "E:\\";
    }
    case "usb_ports": {
      const ports = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21].map(n => ({ number: n, usb2: n <= 14, usb3: n > 14, user: n !== 13, type_c: false, companion: 0, device: n === 14 ? { vendor: "8087", product: "07DC", class: 224, speed: 1 } : n === 3 && Date.now() % 4000 > 2000 ? { vendor: "0781", product: "5581", class: 0, speed: 2 } : null }));
      const map = [...ports.filter(p => p.usb3 || p.number === 14 || p.number <= 8).map((p, i) => ({ name: p.usb3 ? `SS0${p.number - 14}` : `HS${String(i + 1).padStart(2, "0")}`, port: p.number, connector: p.number === 14 ? 255 : 3, note: "" }))];
      return { map: { controllers: [{ acpi_name: "XHC", vendor: "8086", device: "8CB1", name: "Intel(R) USB 3.0 eXtensible Host Controller", ports: map, left_out: [{ name: "", port: 9, connector: 0, note: "" }, { name: "", port: 10, connector: 0, note: "" }] }] }, hosts: [{ vendor: "8086", device: "8CB1", name: "xHCI", kind: "xhci", acpi: "\\_SB_.PCI0.XHC_", ports }] };
    }
    case "cancel": cancelled = true; return null;
    case "log_note": case "open_log_folder": return null;
    case "app_log": return { path: "C:\\Users\\Max\\AppData\\Local\\MaxEFI Logs\\maxefi.log", text: [
      "2026-12-30 18:02:11Z [scan] Tekşiruv boşlandi",
      "2026-12-30 18:02:14Z [scan] ASUSTeK COMPUTER INC. ROG STRIX Z390-F GAMING · Intel(R) Core(TM) i7-9700K · 32 GB · GPU: AMD Radeon RX 580 · tavsiya: macOS 14 (iMac19,1) · USB portlar: 26 · ACPI: 212",
      "2026-12-30 18:03:40Z [build] EFI yiğiş: macOS 14 · iMac19,1 · DEBUG (jurnal yoqilgan) · kextlar: Lilu, VirtualSMC, WhateverGreen, AppleALC, IntelMausi, NVMeFix, USBMap",
      "2026-12-30 18:04:02Z [build] Tayyor: OpenCore 1.0.8 · ocvalidate OK",
      "2026-12-30 18:05:10Z [usb] Fleşkaga yoziş: disk 2 (31457280000 bayt) · EFI + Recovery · macOS 14",
      "2026-12-30 18:09:55Z [usb] XATO: [rec_net] Apple serveri javob bermadi",
    ].join("\n") };
    case "find_boot_logs": await sleep(400); return q.get("nolog") ? [] : [
      { path: "E:\\opencore-2026-12-30-181522.txt", kind: "start", time: "2026-12-30 18:15:22" },
      { path: "E:\\opencore-2026-12-30-180940.txt", kind: "start", time: "2026-12-30 18:09:40" },
    ];
    case "read_boot_log": return {
      file: String(a.path), kind: "start", time: "2026-12-30 18:15:22", stage: "apple_starter", opencore: "1.0.8", chosen: "Install macOS Sonoma", debug: true,
      causes: [{ id: "no_memory", sure: "likely", fix: "memory", lines: [{ n: 412, ms: 6843, text: "AAPL: #[EB|ERR] Failed to allocate runtime area - Buffer Too Small" }] },
               { id: "kernel_patch", sure: "possible", fix: null, lines: [{ n: 388, ms: 6210, text: "OCAK: [FAIL] Failed to apply patch com.apple.iokit.IOPCIFamily - Not Found" }] }],
      last: [{ n: 410, ms: 6801, text: "AAPL: #[EB.LD.LKC|-?] Loading kernel cache" }, { n: 411, ms: 6830, text: "AAPL: #[EB.BST.FBS|-] Failed to boot" }, { n: 412, ms: 6843, text: "AAPL: #[EB|ERR] Failed to allocate runtime area - Buffer Too Small" }],
    };
    case "apply_boot_fix": return plans[cur];
  }
  throw `mock: ${cmd}`;
}
