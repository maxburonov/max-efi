// Shared state, backend bridge and helpers.
import { t } from "./i18n";

// ---------------------------------------------------------------- types (mirror core/)
export type Status = "ok" | "warn" | "bad" | "info";
export interface CompatItem { category: string; name: string; status: Status; badge: string; detail: string }
export interface MacOsOption { version: string; name: string; status: Status; note: string; root_patches: string[] }
export interface KextChoice { name: string; reason: string; enabled: boolean; order: number }
export interface SsdtChoice { name: string; reason: string; enabled: boolean; generate: boolean }
export interface Plan {
  cpu_gen: string; cpu_gen_name: string; laptop: boolean; macos: string; macos_options: MacOsOption[]; smbios: string;
  kexts: KextChoice[]; ssdts: SsdtChoice[]; boot_args: string[]; root_patches: string[]; audio_layout: number | null;
  compat: CompatItem[]; score: number; warnings: string[]; bios: string[]; [k: string]: unknown;
}
export interface Pci { addr: string; vendor: string; device: string; class: string; name: string }
export interface Disk { name: string; model: string; size_gb: number; nvme: boolean; removable: boolean; has_windows: boolean; has_esp: boolean }
export interface Profile {
  cpu: { name: string; vendor: string; cores: number; threads: number };
  board: { manufacturer: string; product: string; bios_vendor: string; bios_version: string; uefi: boolean };
  memory_gb: number; laptop: boolean; gpus: Pci[]; storage: Disk[]; audio_codecs: string[]; ethernet: Pci[]; wifi: Pci[];
  bluetooth: { vendor: string; device: string; name: string }[]; usb_controllers: Pci[]; [k: string]: unknown;
}
export interface ScanResult { profile: Profile; plan: Plan }
export interface BuildDone { out_dir: string; efi_dir: string; report: string; opencore: string; ocvalidate_ok: boolean; ocvalidate: string; serial: string; model: string; kexts: number; ssdts: string[]; drivers: number }
export interface UsbDrive { number: number; model: string; size: number; bus: string; style: string; letters: string[]; uid: string; esp: number | null; mac_installer: boolean }
export interface UsbProgress { phase: "download" | "write" | "done"; message: string; done: number; total: number; speed: number }
export interface AppInfo { version: string; cache_dir: string; cache_mb: number; efi_dir: string; backgrounds_dir: string }

// ---------------------------------------------------------------- bridge (Tauri, or a browser preview with sample data)
export const isTauri = "__TAURI_INTERNALS__" in window;
type Invoke = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
type Listen = <T>(ev: string, cb: (p: T) => void) => void;
export let invoke!: Invoke;
export let listen!: Listen;
export async function bridge() {
  if (isTauri) {
    const core = await import("@tauri-apps/api/core");
    const event = await import("@tauri-apps/api/event");
    invoke = core.invoke as Invoke;
    listen = (ev, cb) => { event.listen(ev, e => cb(e.payload as never)); };
  } else {
    const m = await import("./mock");
    invoke = m.mockInvoke as Invoke;
    listen = m.mockListen as Listen;
  }
}

// ---------------------------------------------------------------- state
export type Page = "check" | "choose" | "build" | "usb" | "install" | "after" | "guide" | "report" | "help" | "settings" | "ports" | "boot";
export const SETUP: Page[] = ["check", "choose", "build", "usb", "install", "after"];

export const S = {
  page: "check" as Page,
  history: [] as Page[],
  future: [] as Page[],
  os: "windows",
  scanning: true,
  scanError: "",
  profile: null as Profile | null,
  plan: null as Plan | null,
  recommended: "",
  part: -1, // selected row on the check page
  disk: -1, // target disk index (profile.storage) for the install guide
  manual: false,
  verbose: true,
  building: false,
  buildStep: 0,
  buildTotal: 9,
  buildStart: 0,
  buildError: "",
  built: null as BuildDone | null,
  returnToUsb: false,
  drives: [] as UsbDrive[],
  drivesLoaded: false,
  drivesLoading: false,
  usbDisk: null as number | null,
  onlyEfi: false,
  writing: false,
  usbPhase: "" as "" | "download" | "write" | "done" | "error",
  usbMsg: "",
  usbDone: 0,
  usbTotal: 0,
  usbSpeed: 0,
  usbRoot: "",
  usbCancelled: false,
  bios: [] as string[],
  bg: { dir: "", images: {} as Record<string, string> },
  info: null as AppInfo | null,
  menu: "" as "" | "lang",
};

// ---------------------------------------------------------------- render hook (set by main.ts)
let renderFn = () => {};
export const setRender = (f: () => void) => { renderFn = f; };
export const render = () => renderFn();

// ---------------------------------------------------------------- helpers
export const esc = (s: unknown) => String(s ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
export const vkey = (v: string) => v.replace(".", "");
export const art = (v: string) => S.bg.images[vkey(v)] || `/art/${vkey(v)}.jpg`;
export const opt = (v: string) => S.plan?.macos_options.find(o => o.version === v);
export const gb = (bytes: number) => { const g = bytes / 1e9; return `${g >= 10 ? Math.round(g) : g.toFixed(1)} GB`; };
export const shortCpu = (n: string) => n.replace(/\((R|TM)\)/gi, "").replace(/\bCPU\b/, "").replace(/@.*$/, "").replace(/\s+/g, " ").replace(/^(Intel|AMD)\s+/, "").replace(/\s*\d+-Core Processor/i, "").trim();
export const pcName = () => S.profile ? (S.profile.board.product || S.profile.board.manufacturer || "PC").trim() : "PC";
export const pcSummary = () => {
  if (!S.profile) return "";
  const g = S.profile.gpus.map(x => x.name.replace(/\(R\)|\(TM\)/g, "").replace(/^(NVIDIA|AMD|Intel)\s+/, "").replace(/ Series$/, "")).filter(Boolean);
  const dgpu = g.find(x => !/UHD|HD Graphics|Iris/i.test(x)) ?? g[0];
  return [shortCpu(S.profile.cpu.name), dgpu].filter(Boolean).join(", ");
};
export const pcArt = (small = false) => `/art/${S.profile?.laptop ? "laptop" : "pc"}${small ? "-small" : ""}.webp`;

export const ACC: Record<string, [string, string, string, string, string]> = {
  // acc, acc2, ink, rgb, text
  "10.15": ["#2E9BF0", "#7FD4F5", "#04182b", "46,155,240", "#6CC3F7"],
  "11": ["#FF7A4D", "#FFC08A", "#2a0d02", "255,122,77", "#FF9C77"],
  "12": ["#F0507A", "#FF9AA8", "#2b0610", "240,80,122", "#FF86A3"],
  "13": ["#FF7A1F", "#FFB347", "#2a0f02", "255,122,31", "#FFA04D"],
  "14": ["#2FBF71", "#8BEA9F", "#04200f", "47,191,113", "#6FDB98"],
  "15": ["#2F7CF6", "#7DC2FF", "#041631", "47,124,246", "#6FAEFF"],
  "26": ["#1FC7B8", "#8FF2E6", "#03221f", "31,199,184", "#62E0D2"],
};
export function setAccent() {
  const [a, a2, ink, rgb, txt] = ACC[S.plan?.macos ?? "13"] ?? ACC["13"];
  const st = document.documentElement.style;
  st.setProperty("--acc", a); st.setProperty("--acc2", a2); st.setProperty("--accInk", ink); st.setProperty("--accRGB", rgb); st.setProperty("--accText", txt);
}

export function toast(msg: string) {
  let el = document.querySelector<HTMLElement>(".toast");
  if (!el) { el = document.createElement("div"); el.className = "toast"; document.body.appendChild(el); }
  el.textContent = msg; el.classList.add("show");
  clearTimeout((el as unknown as { _t: number })._t);
  (el as unknown as { _t: number })._t = window.setTimeout(() => el!.classList.remove("show"), 2800);
}
export async function confirmBox(msg: string): Promise<boolean> {
  if (isTauri) { const d = await import("@tauri-apps/plugin-dialog"); return d.ask(msg, { title: "Max EFI", kind: "warning", okLabel: t("yes"), cancelLabel: t("no") }); }
  return window.confirm(msg);
}
export async function openPath(p: string) {
  if (!p) return;
  if (isTauri) { const o = await import("@tauri-apps/plugin-opener"); await o.openPath(p).catch(e => toast(String(e))); } else toast(p);
}
export async function openUrl(u: string) {
  if (isTauri) { const o = await import("@tauri-apps/plugin-opener"); await o.openUrl(u).catch(e => toast(String(e))); } else window.open(u, "_blank");
}
export async function copyText(s: string) {
  try { await navigator.clipboard.writeText(s); toast(t("copied")); } catch { toast(t("copy_fail")); }
}

/** "[code] detail" from the backend → translated text (+ technical detail where useful) */
export function errText(e: unknown): string {
  const raw = String(e).replace(/^Error:\s*/, "");
  const m = raw.match(/^\[(\w+)\]\s*([\s\S]*)$/);
  if (!m) return raw;
  const k = "e_" + m[1];
  const tr = t(k);
  if (tr === k) return m[2];
  return ["diskpart", "rec_net", "scan_fail", "esp_mount"].includes(m[1]) && m[2] ? `${tr}\n\n${m[2]}` : tr;
}

/** Which setup pages can be opened right now */
export function reachable(p: Page): boolean {
  if (!SETUP.includes(p)) return true;
  if (S.building || S.writing) return p === S.page;
  if (p === "check") return true;
  if (!S.plan) return false;
  if (p === "choose" || p === "build") return true;
  return !!S.built || p === "install" || p === "after";
}
export function done(p: Page): boolean {
  switch (p) {
    case "check": return !!S.plan;
    case "choose": return !!S.built || S.page === "build" || S.page === "usb" || S.page === "install" || S.page === "after";
    case "build": return !!S.built;
    case "usb": return S.usbPhase === "done";
    default: return false;
  }
}

export function go(p: Page, push = true) {
  if (p === S.page) return;
  if (push) { S.history.push(S.page); S.future = []; }
  S.page = p;
  S.menu = "";
  render();
  document.querySelector(".main")?.scrollTo(0, 0);
}
export function back() { const p = S.history.pop(); if (p) { S.future.push(S.page); S.page = p; S.menu = ""; render(); } }
export function forward() { const p = S.future.pop(); if (p) { S.history.push(S.page); S.page = p; S.menu = ""; render(); } }
