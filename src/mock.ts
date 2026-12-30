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
    case "scan_this_machine": await sleep(Number(q.get("scanms") ?? 500)); cur = q.get("v") ?? "default"; return { profile: data.profile, plan: plans[cur] };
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
    case "cancel": cancelled = true; return null;
  }
  throw `mock: ${cmd}`;
}
