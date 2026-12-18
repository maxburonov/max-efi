import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/inter/700.css";
import "@fontsource/inter-tight/700.css";
import "@fontsource/inter-tight/800.css";
import "./style.css";
import { t, lang, setLang, LANG_NAMES, type Lang } from "./i18n";
import { ICONS, ic } from "./icons";

// ---------------------------------------------------------------- types (mirror core)
type Status = "ok" | "warn" | "bad" | "info";
interface CompatItem { category: string; name: string; status: Status; badge: string; detail: string }
interface MacOsOption { version: string; name: string; status: Status; note: string; root_patches: string[] }
interface KextChoice { name: string; reason: string; enabled: boolean; order: number }
interface SsdtChoice { name: string; reason: string; enabled: boolean; generate: boolean }
interface Plan {
  cpu_gen: string; cpu_gen_name: string; macos: string; macos_options: MacOsOption[]; smbios: string;
  kexts: KextChoice[]; ssdts: SsdtChoice[]; boot_args: string[]; root_patches: string[];
  compat: CompatItem[]; score: number; warnings: string[]; bios: string[]; [k: string]: unknown;
}
interface Profile { cpu: { name: string; cores: number; threads: number }; board: { manufacturer: string; product: string }; memory_gb: number; [k: string]: unknown }
interface ScanResult { profile: Profile; plan: Plan }
interface BuildDone { out_dir: string; efi_dir: string; report: string; opencore: string; ocvalidate_ok: boolean; ocvalidate: string; serial: string; model: string; kexts: number; ssdts: string[]; drivers: number }
interface UsbDrive { number: number; model: string; size: number; bus: string; style: string; letters: string[]; uid: string; esp: number | null; mac_installer: boolean }
interface UsbProgress { phase: "download" | "write" | "done"; message: string; done: number; total: number; speed: number }

// ---------------------------------------------------------------- bridge (Tauri or browser preview)
const isTauri = "__TAURI_INTERNALS__" in window;
type Invoke = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
type Listen = <T>(ev: string, cb: (p: T) => void) => void;
let invoke!: Invoke;
let listen!: Listen;
async function bridge() {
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
type Screen = "scan" | "macos" | "efi" | "usb";
const S = {
  screen: "scan" as Screen,
  os: "windows",
  scanning: true,
  scanError: "",
  profile: null as Profile | null,
  plan: null as Plan | null,
  recommended: "",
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
  drivesLoading: false,
  disk: null as number | null,
  onlyEfi: false,
  writing: false,
  usbPhase: "" as "" | "download" | "write" | "done" | "error",
  usbMsg: "",
  usbDone: 0,
  usbTotal: 0,
  usbSpeed: 0,
  usbRoot: "",
  menu: false,
  bg: { dir: "", images: {} as Record<string, string> },
};

const ACC: Record<string, [string, string, string, string]> = {
  // acc, acc2, ink, rgb
  "10.15": ["#2E9BF0", "#7FD4F5", "#04182b", "46,155,240"],
  "11": ["#FF7A4D", "#FFC08A", "#2a0d02", "255,122,77"],
  "12": ["#F0507A", "#FF9AA8", "#2b0610", "240,80,122"],
  "13": ["#FF7A1F", "#FFB347", "#2a0f02", "255,122,31"],
  "14": ["#2FBF71", "#8BEA9F", "#04200f", "47,191,113"],
  "15": ["#2F7CF6", "#7DC2FF", "#041631", "47,124,246"],
  "26": ["#1FC7B8", "#8FF2E6", "#03221f", "31,199,184"],
};
const REC_MB: Record<string, number> = { "10.15": 480, "11": 650, "12": 690, "13": 720, "14": 760, "15": 880, "26": 990 };

const app = document.getElementById("app")!;
let cancelled = false;
const esc = (s: unknown) => String(s ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const key = (v: string) => v.replace(".", "");
const art = (v: string) => S.bg.images[key(v)] || `/art/${key(v)}.jpg`;
const opt = (v: string) => S.plan?.macos_options.find(o => o.version === v);
const vname = (v: string) => opt(v)?.name ?? "";
const gb = (b: number) => (b / 1e9).toFixed(b >= 1e10 ? 0 : 1).replace(".", lang() === "en" ? "." : ",") + " GB";
const mb = (b: number) => Math.round(b / 1e6);
const shortCpu = (n: string) => n.replace(/\((R|TM)\)/g, "").replace(/\bCPU\b/, "").replace(/@.*$/, "").replace(/\s+/g, " ").replace(/^(Intel|AMD)\s+/, "").trim();

/** "[code] detail" from the backend → translated text (+ technical detail where useful) */
function errText(e: unknown): string {
  const raw = String(e).replace(/^Error:\s*/, "");
  const m = raw.match(/^\[(\w+)\]\s*([\s\S]*)$/);
  if (!m) return raw;
  const k = "e_" + m[1];
  const tr = t(k);
  if (tr === k) return m[2];
  return ["diskpart", "rec_net", "scan_fail", "esp_mount"].includes(m[1]) && m[2] ? `${tr}\n\n${m[2]}` : tr;
}

function toast(msg: string) {
  let el = document.querySelector<HTMLElement>(".toast");
  if (!el) { el = document.createElement("div"); el.className = "toast"; document.body.appendChild(el); }
  el.textContent = msg; el.classList.add("show");
  setTimeout(() => el!.classList.remove("show"), 2600);
}
async function confirmBox(msg: string): Promise<boolean> {
  if (isTauri) { const d = await import("@tauri-apps/plugin-dialog"); return d.ask(msg, { title: "Max EFI", kind: "warning", okLabel: t("yes"), cancelLabel: t("no") }); }
  return window.confirm(msg);
}
async function openPath(p: string) {
  if (isTauri) { const o = await import("@tauri-apps/plugin-opener"); await o.openPath(p); } else toast(p);
}

// ---------------------------------------------------------------- shell
function stepper(): string {
  const order: Screen[] = ["scan", "macos", "efi", "usb"];
  const icons: Record<Screen, string> = { scan: "scan", macos: "mac", efi: "box", usb: "usb" };
  const idx = order.indexOf(S.screen);
  const reach = (s: Screen) => !!S.plan && !S.building && !S.writing && (s !== "usb" || !!S.built);
  return `<div class="stp">${order.map((s, i) => {
    const cls = i === idx ? "on" : i < idx ? "done" : "";
    const lead = i < idx ? `<span class="ck">${ic("check")}</span>` : ic(icons[s], "i");
    return `<button class="${cls}" data-go="${s}" ${reach(s) && i !== idx ? "" : "disabled"}>${lead}${t(s)}</button>`;
  }).join("")}</div>`;
}

function titlebar(): string {
  const mac = S.os === "macos";
  const who = S.profile ? `<span class="who" data-tauri-drag-region><b>${esc(S.profile.board.product || S.profile.board.manufacturer)}</b> · ${esc(shortCpu(S.profile.cpu.name))}</span>` : "";
  const winc = S.os === "windows" && isTauri ? `<div class="winc"><button data-win="min">${ic("wmin")}</button><button data-win="max">${ic("wmax")}</button><button class="x" data-win="close">${ic("wclose")}</button></div>` : `<span style="width:18px"></span>`;
  return `<div class="bar0 ${mac ? "mac" : ""}" data-tauri-drag-region>
    <div class="l" data-tauri-drag-region>${mac ? "" : `<span class="logo">M</span>`}Max EFI</div>
    ${stepper()}
    <div class="r" data-tauri-drag-region>${who}<button class="langbtn" data-act="menu">${LANG_NAMES[lang()]} ▾</button>${winc}</div>
  </div>`;
}

function menu(): string {
  if (!S.menu) return "";
  return `<div class="menu">${(Object.keys(LANG_NAMES) as Lang[]).map(l => `<button data-lang="${l}">${LANG_NAMES[l]}${l === lang() ? " ✓" : ""}</button>`).join("")}
    <div class="sep"></div><button data-act="bgdir">${t("own_bg")}</button><div class="hint">${t("own_bg_s")}</div></div>`;
}

function frame(content: string, foot: string): string {
  return `${titlebar()}<div class="main"><div class="scroll"><div class="fade">${content}</div></div>${foot ? `<div class="foot">${foot}</div>` : ""}</div>${menu()}`;
}

function setAccent() {
  const v = S.plan?.macos ?? "13";
  const [a, a2, ink, rgb] = ACC[v] ?? ACC["13"];
  const st = document.documentElement.style;
  st.setProperty("--acc", a); st.setProperty("--acc2", a2); st.setProperty("--accInk", ink); st.setProperty("--accRGB", rgb);
}

// ---------------------------------------------------------------- tiles (approved design)
function statusOf(o: MacOsOption): [string, string] {
  if (o.status === "bad") return [t("st_bad"), "var(--red)"];
  if (o.version === S.recommended) return [t("st_reco"), "var(--green)"];
  if (o.root_patches.length) return [t("st_warn"), "var(--orange)"];
  return [t("st_ok"), "var(--green)"];
}
function tile(o: MacOsOption, mini = false): string {
  const [st, col] = statusOf(o);
  const pick = S.plan?.macos === o.version ? "pick" : "";
  const off = o.status === "bad" ? "off" : "";
  return `<button class="tile ${pick} ${off}" data-macos="${o.version}" title="${esc(o.note)}"><img class="art" src="${art(o.version)}" alt="">
    ${mini ? "" : `<span class="st"><i style="background:${col}"></i>${esc(st)}</span>`}<div class="num">${o.version}</div><div class="nm">${esc(o.name)}</div></button>`;
}

// ---------------------------------------------------------------- 1. scan
const HW_ICON: Record<string, [string, string]> = {
  cpu: ["cpu", "#0A84FF"], board: ["board", "#AC8E68"], memory: ["ram", "#64D2FF"], gpu: ["gpu", "#FF375F"], audio: ["sound", "#FF9F0A"],
  ethernet: ["net", "#30D158"], wifi: ["wifi", "#0A84FF"], bluetooth: ["bt", "#40C8E0"], storage: ["disk", "#8E8E93"], bios: ["chip", "#636366"],
};
function chipText(s: Status) { return s === "ok" ? t("st_ok") : s === "warn" ? t("st_warn_chip") : s === "bad" ? t("st_bad") : "—"; }

function screenScan(): string {
  if (S.scanning) return `${titlebar()}<div class="main"><div class="center"><div class="spinner"></div><h2>${t("scanning_t")}</h2><p>${t("scanning_p")}</p></div></div>${menu()}`;
  if (S.scanError || !S.plan || !S.profile) {
    return `${titlebar()}<div class="main"><div class="center"><h2>${t("scan_err_t")}</h2><p>${esc(S.scanError)}</p>
      <div style="display:flex;gap:10px"><button class="btn p lg" data-act="rescan">${t("retry")}</button><button class="btn lg" data-act="loadprofile">${t("load_profile")}</button></div></div></div>${menu()}`;
  }
  const p = S.plan;
  const ok = p.macos_options.filter(o => o.status !== "bad");
  const title = ok.length === 0 ? t("title_no") : p.score >= 60 ? t("title_ok") : t("title_hard");
  const sub = ok.length ? t("sub_range", { a: `${ok[0].name}`, b: `${ok[ok.length - 1].name}` }) : t("sub_none");
  const cur = opt(p.macos);
  const hw = p.compat.map(c => {
    const [icon, bg] = HW_ICON[c.category] ?? ["chip", "#636366"];
    const sub = c.detail && c.detail.length < 90 ? c.detail : c.badge;
    return `<div class="hw" title="${esc(c.detail)}"><div class="ico" style="background:${bg}">${ic(icon)}</div><div class="t"><span>${esc(c.category === "cpu" ? shortCpu(c.name) : c.name)}</span><small>${esc(sub)}</small></div><span class="chip ${c.status}">${esc(chipText(c.status))}</span></div>`;
  }).join("");
  const recoTitle = p.macos === S.recommended ? t("reco_t", { name: cur?.name ?? "" }) : t("picked_t", { v: p.macos, name: cur?.name ?? "" });
  const lis = [
    ...(cur?.root_patches.length ? [`<div class="li"><span class="dot warn"></span>${esc(t("root_t"))}: ${esc(cur.root_patches.join(", "))}</div>`] : []),
    ...p.warnings.slice(0, 4).map(w => `<div class="li"><span class="dot warn"></span>${esc(w)}</div>`),
  ].join("");
  const content = `<h1>${esc(title)}</h1><div class="subt">${esc(sub)}</div>
    <div class="tiles">${p.macos_options.map(o => tile(o)).join("")}</div>
    <div class="scan-grid">
      <div><div class="gtitle">${t("devices")}</div><div class="hwgrid">${hw}</div></div>
      <div style="padding-top:26px"><div class="reco"><h3>${esc(recoTitle)}</h3><p>${esc(cur?.note ?? "")}</p>${lis}</div></div>
    </div>`;
  const foot = `<button class="btn" data-act="rescan">${t("rescan")}</button><button class="btn" data-act="saveprofile">${t("save_profile")}</button><span class="sp"></span>
    <button class="btn p lg" data-go="macos" ${cur && cur.status !== "bad" ? "" : "disabled"}>${esc(t("continue_with", { v: p.macos, name: cur?.name ?? "" }))}</button>`;
  return frame(content, foot);
}

// ---------------------------------------------------------------- 2. macOS
function kextGroup(n: string): string {
  if (/WhateverGreen|Noot|Radeon|NVMeFix/i.test(n) && !/NVMe/i.test(n)) return "g_gfx";
  if (/AppleALC|VoodooHDA/i.test(n)) return "g_audio";
  if (/USB|XHCI/i.test(n)) return "g_usb";
  if (/RTL|Realtek|Lucy|Mausi|IGB|IGC|Atheros|E2200|82576|itlwm|Airport|Bluetooth|BT|Brcm|ATH9K|Ethernet|Heli/i.test(n)) return "g_net";
  return "g_sys";
}
function screenMacos(): string {
  const p = S.plan!;
  const o = opt(p.macos)!;
  const [st] = statusOf(o);
  const enabled = p.kexts.filter(k => k.enabled);
  const groups = ["g_gfx", "g_audio", "g_net", "g_sys", "g_usb"].map(g => [g, enabled.filter(k => kextGroup(k.name) === g)] as const).filter(([, ks]) => ks.length);
  const layout = (p.audio_layout as number | null) ?? null;
  const drv = groups.map(([g, ks]) => `<div class="row"><div class="t">${t(g)}<small>${esc(ks.map(k => k.name).join(" · "))}${g === "g_audio" && layout != null ? ` · layout ${layout}` : ""}</small></div><div class="r"><span class="dot ok"></span>${t("added")}</div></div>`).join("");
  const root = o.root_patches.length ? `<div class="warnbox"><b>${t("root_t")}</b><br>${esc(t("root_s", { list: o.root_patches.join(", ") }))}</div>` : "";
  const manual = S.manual ? `
    <div><div class="gtitle">${t("kexts")}</div><div class="group klist">${p.kexts.map((k, i) => `<div class="row click" tabindex="0" role="switch" data-kext="${i}" title="${esc(k.reason)}"><div class="t">${esc(k.name)}<small>${esc(k.reason)}</small></div><div class="r"><span class="sw ${k.enabled ? "on" : ""}"></span></div></div>`).join("")}</div></div>
    <div><div class="gtitle">${t("acpi")}</div><div class="group klist">${p.ssdts.map((s, i) => `<div class="row click" tabindex="0" role="switch" data-ssdt="${i}"><div class="t">${esc(s.name)}<small>${esc(s.reason)}</small></div><div class="r"><span class="sw ${s.enabled ? "on" : ""}"></span></div></div>`).join("")}</div></div>
    <div class="group">
      <div class="row"><div class="t">${t("smbios_in")}</div><div class="r"><input class="txt" id="smbios" value="${esc(p.smbios)}" spellcheck="false"></div></div>
      <div class="row"><div class="t">${t("bootargs")}</div><div class="r"><input class="txt wide" id="bootargs" value="${esc(p.boot_args.join(" "))}" spellcheck="false"></div></div>
      <div class="row click" tabindex="0" role="switch" data-act="verbose"><div class="t">${t("verbose")}<small>${t("verbose_s")}</small></div><div class="r"><span class="sw ${S.verbose ? "on" : ""}"></span></div></div>
    </div>` : "";
  const content = `<h1>macOS ${esc(p.macos)} ${esc(o.name)}</h1><div class="subt">${t("auto_sub")}</div>
    <div class="cfg">
      <div class="bigtile"><img class="art" src="${art(p.macos)}" alt=""><span class="st">${esc(st)}</span><div class="num">${esc(p.macos)}</div><div class="nm">${esc(o.name)}</div></div>
      <div class="col">
        <div><div class="gtitle">${t("as_mac")}</div><div class="group">
          <div class="row"><div class="t">${t("mac_model")}<small>${t("mac_model_s")}</small></div><div class="r">${esc(p.smbios)}</div></div>
          <div class="row"><div class="t">${t("serial")}<small>${t("serial_s")}</small></div><div class="r">${t("auto")}</div></div>
        </div></div>
        <div><div class="gtitle">${t("drivers")}</div><div class="group">${drv}</div></div>
        ${root}
        <div class="group"><div class="row click" tabindex="0" role="switch" data-act="manual"><div class="t">${t("manual")}<small>${t("manual_s")}</small></div><div class="r"><span class="sw ${S.manual ? "on" : ""}"></span></div></div></div>
        ${manual}
      </div>
    </div>`;
  const foot = `<button class="btn" data-go="scan">${t("back")}</button><span class="sp"></span><button class="btn p lg" data-act="build">${t("build")}</button>`;
  return frame(content, foot);
}

// ---------------------------------------------------------------- 3. EFI
const STEPS = ["s_oc", "s_bin", "s_kext", "s_acpi", "s_cpu", "s_smbios", "s_config", "s_validate", "s_report"];
function screenEfi(): string {
  const b = S.built;
  const done = !!b && !S.building;
  const err = !!S.buildError && !S.building;
  const cur = S.buildStep; // 1-based step currently running
  const pct = done ? 100 : Math.max(0, Math.round(((cur - 1) / S.buildTotal) * 100));
  const meta = (k: string) => {
    if (!b) return "";
    return ({ s_oc: b.opencore, s_kext: t("n_items", { n: b.kexts }), s_acpi: b.ssdts.map(s => s.replace(/\.aml$/, "")).join(", "), s_smbios: b.model, s_validate: b.ocvalidate_ok ? "✓" : "!" } as Record<string, string>)[k] ?? "";
  };
  const steps = STEPS.map((k, i) => {
    const n = i + 1;
    let cls = "w", c = "";
    if (done || n < cur) { cls = "d"; c = ic("check"); }
    else if (n === cur && S.building) cls = "r";
    else if (n === cur && err) { cls = "x"; c = ic("xmark"); }
    return `<div class="step ${cls}"><span class="c">${c}</span>${t(k)}<span class="m">${esc(meta(k))}</span></div>`;
  }).join("");
  let eta = "";
  if (S.building && cur > 1) {
    const el = (Date.now() - S.buildStart) / 1000; const f = (cur - 1) / S.buildTotal;
    eta = t("left_s", { n: Math.max(1, Math.round(el / f - el)) });
  }
  const ringLbl = done ? t("ready_ring") : err ? "" : S.building ? t(STEPS[Math.min(cur, 9) - 1] ?? "s_oc") : "";
  const ring = `<div class="ring" style="background:conic-gradient(var(--acc2),var(--acc) ${pct}%,rgba(255,255,255,.08) ${pct}% 100%)"><div><b>${err ? "!" : pct + "%"}</b><small>${esc(ringLbl)}</small></div></div>`;
  const tree = b ? `<div><div class="gtitle">${t("result")}</div><div class="group" style="padding:12px 16px"><div class="tree">
      <div class="f">${ic("folder")}EFI<span class="m">${esc(b.out_dir)}</span></div>
      <div class="f" style="padding-left:22px">${ic("folder")}BOOT<span class="m">BOOTx64.efi</span></div>
      <div class="f" style="padding-left:22px">${ic("folder")}OC</div>
      <div class="f" style="padding-left:44px">${ic("file")}config.plist<span class="m">${esc(b.model)}</span></div>
      <div class="f" style="padding-left:44px">${ic("folder")}ACPI<span class="m">${t("n_items", { n: b.ssdts.length })}</span></div>
      <div class="f" style="padding-left:44px">${ic("folder")}Kexts<span class="m">${t("n_items", { n: b.kexts })}</span></div>
      <div class="f" style="padding-left:44px">${ic("folder")}Drivers<span class="m">${t("n_items", { n: b.drivers })}</span></div>
    </div></div></div>` : "";
  const ocv = b && !b.ocvalidate_ok ? `<div class="warnbox">${t("validate_warn")}<pre>${esc(b.ocvalidate.trim().slice(0, 4000))}</pre></div>` : "";
  const errbox = err ? `<div class="errbox">${esc(S.buildError)}</div>` : "";
  const idle = !S.building && !b && !err;
  const title = done ? t("b_ok") : err ? t("b_err") : idle ? t("build") : t("b_run");
  const sub = done ? t("b_ok_s") : err ? t("b_err_s") : idle ? t("auto_sub") : t("b_run_s");
  const content = `<h1>${title}</h1><div class="subt">${sub}</div>
    <div class="build">
      <div class="ringwrap">${ring}<div class="ringnote">${esc(eta)}</div></div>
      <div style="display:flex;flex-direction:column;gap:18px;min-width:0"><div class="group" style="padding:4px 16px">${steps}</div>${errbox}${ocv}${tree}</div>
    </div>`;
  const foot = S.building
    ? `<span class="sp"></span><button class="btn" disabled>${t("open_folder")}</button><button class="btn p lg" disabled>${t("to_usb")}</button>`
    : `<button class="btn" data-go="macos">${t("back")}</button>${err ? `<button class="btn" data-act="build">${t("retry")}</button>` : ""}<span class="sp"></span>
       ${idle ? `<button class="btn p lg" data-act="build">${t("build")}</button>` : ""}
       ${b ? `<button class="btn" data-act="report">${t("report")}</button><button class="btn" data-act="openefi">${t("open_folder")}</button>` : ""}
       ${idle ? "" : `<button class="btn p lg" data-go="usb" ${done ? "" : "disabled"}>${t("to_usb")}</button>`}`;
  return frame(content, foot);
}

// ---------------------------------------------------------------- 4. USB
function fmtTime(s: number) { return s >= 90 ? `${Math.round(s / 60)} ${t("min")}` : `${Math.max(1, Math.round(s))} ${t("sec")}`; }
function screenUsb(): string {
  const p = S.plan!;
  const d = S.drives.find(x => x.number === S.disk) ?? null;
  const canEfi = !!d && d.esp != null;
  const only = S.onlyEfi && canEfi;
  const drives = S.drives.length
    ? S.drives.map(x => `<button class="drive ${x.number === S.disk ? "sel" : ""}" data-disk="${x.number}" ${S.writing ? "disabled" : ""}><div class="pic">${ic("stick")}</div>
        <div><b>${esc(x.model || "USB")} · ${gb(x.size)}</b><small>${esc([x.letters.join(" "), x.bus, x.style, x.mac_installer ? t("installer_found") : ""].filter(Boolean).join(" · "))}</small></div><span class="radio"></span></button>`).join("")
    : `<div class="empty"><b>${t("no_usb_t")}</b>${t("no_usb_p")}</div>`;
  const rec = REC_MB[p.macos] ?? 800;
  let bar = "";
  if (d) {
    if (only) bar = `<div class="bar"><div class="efi" style="width:28%">EFI<small>200 MB</small></div><div class="free" style="flex:1">${t("installer")}<small>${t("kept")}</small></div></div>`;
    else {
      const free = Math.max(0, d.size / 1e6 - 4096);
      bar = `<div class="bar"><div class="efi" style="width:22%">EFI<small>≈ 40 MB</small></div><div class="rec">macOS Recovery ${esc(p.macos)}<small>≈ ${rec} MB</small></div>${free > 500 ? `<div class="free" style="width:26%">${t("free")}<small>${gb(free * 1e6)}</small></div>` : ""}</div>`;
    }
  }
  let card = "";
  if (S.usbPhase === "download") {
    const pc = S.usbTotal ? (S.usbDone / S.usbTotal) * 100 : 0;
    const eta = S.usbSpeed > 0 && S.usbTotal ? t("left", { t: fmtTime((S.usbTotal - S.usbDone) / S.usbSpeed) }) : "";
    card = `<div class="group pcard"><div class="h">${t("dl")}<span>${S.usbTotal ? `${mb(S.usbDone)} / ${mb(S.usbTotal)} MB` : ""}</span></div><div class="prog ${S.usbTotal ? "" : "ind"}"><i style="width:${pc}%"></i></div><div class="s">${S.usbSpeed ? `${(S.usbSpeed / 1e6).toFixed(1)} MB/s` : esc(S.usbMsg)}${eta ? " · " + eta : ""}</div></div>`;
  } else if (S.usbPhase === "write") {
    card = `<div class="group pcard"><div class="h">${t("writing")}</div><div class="prog ind"><i></i></div><div class="s">${esc(S.usbMsg)}</div></div>`;
  } else if (S.usbPhase === "done") {
    card = `<div class="group pcard done"><div class="h">✓ ${t("usb_done")}</div><div class="s">${esc(t("usb_done_s", { d: S.usbRoot }))}</div></div>`;
  } else if (S.usbPhase === "error") {
    card = `<div class="errbox" style="margin-top:0"><b>${t("usb_err")}</b>\n${esc(S.usbMsg)}</div>`;
  } else if (d) {
    card = `<div class="group pcard"><div class="h">${t("ready")}</div><div class="s">${only ? t("ready_s_efi") : t("ready_s", { mb: rec })}</div></div>`;
  }
  const content = `<h1>${t("usb_t")}</h1><div class="subt">${only ? t("usb_s_efi") : t("usb_s")}</div>
    <div class="usb">
      <div class="col">
        <div style="display:flex;align-items:center"><div class="gtitle" style="margin-bottom:0">${t("stick")}</div><span style="flex:1"></span><button class="btn" style="height:30px;font-size:12.5px" data-act="drives" ${S.writing ? "disabled" : ""}>${S.drivesLoading ? "…" : t("refresh")}</button></div>
        ${drives}
        <div class="small">${t("own_disks")}</div>
        ${d ? `<div class="gtitle" style="margin-top:18px">${t("what_on")}</div>${bar}` : ""}
        <div class="steps3" style="margin-top:22px"><div class="gtitle">${t("after")}</div><ol><li>${t("a1")}</li><li>${only ? t("a2_efi") : t("a2")}</li><li>${only ? t("a3_efi") : t("a3")}</li></ol></div>
      </div>
      <div class="col">
        <div class="gtitle">${t("recovery")}</div>
        <div class="mini">${p.macos_options.map(o => tile(o, true)).join("")}</div>
        <div class="group" style="margin-top:10px"><div class="row ${canEfi && !S.writing ? "click" : ""}" tabindex="0" role="switch" data-act="onlyefi"><div class="t">${t("only_efi")}<small>${d && !canEfi ? t("only_efi_no") : t("only_efi_s")}</small></div><div class="r"><span class="sw ${only ? "on" : ""} ${canEfi ? "" : "dis"}"></span></div></div></div>
        ${card}
      </div>
    </div>`;
  const foot = S.writing
    ? `<span class="sp"></span><button class="btn lg danger" data-act="cancel" ${S.usbPhase === "write" ? "disabled" : ""}>${t("cancel")}</button>`
    : `<button class="btn" data-go="efi">${t("back")}</button><span class="sp"></span>${only || !d ? "" : `<span class="note">${t("erase_warn")}</span>`}
       <button class="btn p lg" data-act="write" ${d ? "" : "disabled"}>${S.usbPhase === "done" ? t("again") : t("start")}</button>`;
  return frame(content, foot);
}

// ---------------------------------------------------------------- render
function render() {
  if (S.screen === "macos" && S.manual && document.querySelector("#smbios")) syncManual();
  setAccent();
  const scroll = document.querySelector(".scroll")?.scrollTop ?? 0;
  const same = app.dataset.screen === S.screen;
  app.className = "app";
  app.innerHTML = S.screen === "scan" ? screenScan() : S.screen === "macos" ? screenMacos() : S.screen === "efi" ? screenEfi() : screenUsb();
  if (same) { const sc = document.querySelector(".scroll"); if (sc) sc.scrollTop = scroll; document.querySelector(".fade")?.classList.remove("fade"); }
  app.dataset.screen = S.screen;
}

// ---------------------------------------------------------------- actions
async function doScan() {
  S.scanning = true; S.scanError = ""; S.screen = "scan"; render();
  try {
    const r = await invoke<ScanResult>("scan_this_machine");
    S.profile = r.profile; S.plan = r.plan; S.recommended = r.plan.macos; S.built = null;
  } catch (e) { S.scanError = errText(e); }
  S.scanning = false; render();
}

async function pickMacos(v: string) {
  const o = opt(v);
  if (!o || o.status === "bad" || !S.plan || S.plan.macos === v || S.building || S.writing) return;
  if (S.screen === "usb" && !(await confirmBox(t("rebuild_q", { v: `${v} ${o.name}` })))) return;
  const old = S.plan;
  try { S.plan = await invoke<Plan>("set_macos", { version: v }); }
  catch (e) { toast(errText(e)); return; }
  if (S.manual) {
    // keep the user's kext / SSDT on-off choices by name
    for (const k of S.plan.kexts) { const was = old.kexts.find(x => x.name === k.name); if (was) k.enabled = was.enabled; }
    for (const s of S.plan.ssdts) { const was = old.ssdts.find(x => x.name === s.name); if (was) s.enabled = was.enabled; }
  }
  S.built = null;
  if (S.screen === "usb") { S.returnToUsb = true; S.usbPhase = ""; return doBuild(); }
  render();
}

function syncManual() {
  const p = S.plan; if (!p) return;
  const before = p.smbios + "|" + p.boot_args.join(" ");
  const sm = document.querySelector<HTMLInputElement>("#smbios"); if (sm && sm.value.trim()) p.smbios = sm.value.trim();
  const ba = document.querySelector<HTMLInputElement>("#bootargs"); if (ba) p.boot_args = ba.value.split(/\s+/).filter(Boolean);
  if (before !== p.smbios + "|" + p.boot_args.join(" ")) S.built = null;
}

async function doBuild() {
  if (!S.plan) return;
  if (S.manual) syncManual();
  const p = S.plan;
  p.boot_args = p.boot_args.filter(a => a !== "-v");
  if (S.verbose) p.boot_args.unshift("-v");
  S.screen = "efi"; S.building = true; S.buildError = ""; S.built = null; S.buildStep = 1; S.buildStart = Date.now(); render();
  try {
    await invoke("update_plan", { plan: p });
    S.built = await invoke<BuildDone>("build", { release: !S.verbose, smbios: p.smbios });
  } catch (e) { S.buildError = errText(e); }
  S.building = false;
  if (S.built && S.returnToUsb) S.screen = "usb";
  S.returnToUsb = false;
  render();
}

async function loadDrives() {
  S.drivesLoading = true; render();
  try { S.drives = await invoke<UsbDrive[]>("list_usb"); } catch (e) { S.drives = []; toast(errText(e)); }
  S.drivesLoading = false;
  if (!S.drives.some(d => d.number === S.disk)) S.disk = S.drives[0]?.number ?? null;
  const d = S.drives.find(x => x.number === S.disk);
  S.onlyEfi = !!d?.mac_installer;
  render();
}

async function doWrite() {
  const d = S.drives.find(x => x.number === S.disk); if (!d) return;
  const only = S.onlyEfi && d.esp != null;
  if (!only && !(await confirmBox(t("confirm_erase", { d: `${d.model} (${gb(d.size)})` })))) return;
  S.writing = true; S.usbPhase = only ? "write" : "download"; S.usbMsg = ""; S.usbDone = 0; S.usbTotal = 0; S.usbSpeed = 0; render();
  try {
    S.usbRoot = await invoke<string>("write_usb", { target: { number: d.number, uid: d.uid, size: d.size }, onlyEfi: only, lang: lang() });
    S.usbPhase = "done";
  } catch (e) { const c = cancelled || String(e).includes("[cancelled]"); S.usbPhase = c ? "" : "error"; S.usbMsg = errText(e); if (c) toast(t("e_cancelled")); }
  cancelled = false;
  S.writing = false; render();
  if (S.usbPhase === "done") loadDrives();
}

async function winAction(a: string) {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const w = getCurrentWindow();
  if (a === "min") w.minimize(); else if (a === "max") w.toggleMaximize(); else w.close();
}

app.addEventListener("click", async ev => {
  const el = (ev.target as HTMLElement).closest<HTMLElement>("[data-act],[data-go],[data-macos],[data-lang],[data-disk],[data-kext],[data-ssdt],[data-win]");
  if (!el) { if (S.menu) { S.menu = false; render(); } return; }
  if ((el as HTMLButtonElement).disabled) return;
  const d = el.dataset;
  if (d.win) return winAction(d.win);
  if (d.lang) { setLang(d.lang as Lang); S.menu = false; return render(); }
  if (d.act !== "menu" && S.menu) S.menu = false;
  if (d.macos) return pickMacos(d.macos);
  if (d.go) {
    if (S.screen === "macos" && S.manual) syncManual();
    S.screen = d.go as Screen;
    if (S.screen === "usb" && !S.drives.length) { render(); return loadDrives(); }
    return render();
  }
  if (d.disk) { S.disk = Number(d.disk); const x = S.drives.find(y => y.number === S.disk); S.onlyEfi = !!x?.mac_installer; if (S.usbPhase !== "download" && S.usbPhase !== "write") S.usbPhase = ""; return render(); }
  if (d.kext && S.plan) { syncManual(); const k = S.plan.kexts[Number(d.kext)]; k.enabled = !k.enabled; S.built = null; return render(); }
  if (d.ssdt && S.plan) { syncManual(); const s = S.plan.ssdts[Number(d.ssdt)]; s.enabled = !s.enabled; S.built = null; return render(); }
  switch (d.act) {
    case "menu": S.menu = !S.menu; return render();
    case "rescan": return doScan();
    case "build": return doBuild();
    case "manual": syncManual(); S.manual = !S.manual; return render();
    case "verbose": syncManual(); S.verbose = !S.verbose; S.built = null; return render();
    case "drives": return loadDrives();
    case "onlyefi": { const x = S.drives.find(y => y.number === S.disk); if (x?.esp != null && !S.writing) { S.onlyEfi = !S.onlyEfi; S.usbPhase = ""; render(); } return; }
    case "write": return doWrite();
    case "cancel": cancelled = true; await invoke("cancel"); return;
    case "openefi": if (S.built) openPath(S.built.out_dir); return;
    case "report": if (S.built) openPath(S.built.report); return;
    case "bgdir": S.menu = false; render(); return openPath(S.bg.dir);
    case "saveprofile": {
      if (!isTauri) return toast(t("saved"));
      const dlg = await import("@tauri-apps/plugin-dialog");
      const f = await dlg.save({ defaultPath: "MaxEFI-profile.json", filters: [{ name: "JSON", extensions: ["json"] }] });
      if (f) { await invoke("save_profile", { path: f }); toast(`${t("saved")}: ${f}`); }
      return;
    }
    case "loadprofile": {
      if (!isTauri) return;
      const dlg = await import("@tauri-apps/plugin-dialog");
      const f = await dlg.open({ filters: [{ name: "JSON", extensions: ["json"] }] });
      if (typeof f === "string") {
        try { const r = await invoke<ScanResult>("load_profile", { path: f }); S.profile = r.profile; S.plan = r.plan; S.recommended = r.plan.macos; S.scanError = ""; S.built = null; render(); }
        catch (e) { toast(errText(e)); }
      }
      return;
    }
  }
});

// keyboard: Enter / Space on switch rows
app.addEventListener("keydown", ev => {
  const el = ev.target as HTMLElement;
  if ((ev.key === "Enter" || ev.key === " ") && el.matches("div[data-act],div[data-kext],div[data-ssdt]")) { ev.preventDefault(); el.click(); }
});

// ---------------------------------------------------------------- boot
(async () => {
  await bridge();
  document.body.insertAdjacentHTML("afterbegin", ICONS);
  document.documentElement.lang = lang();
  try { S.os = await invoke<string>("platform"); } catch { /* ignore */ }
  if (isTauri && (screen.availWidth < 1460 || screen.availHeight < 920)) { try { const { getCurrentWindow } = await import("@tauri-apps/api/window"); await getCurrentWindow().maximize(); } catch { /* ignore */ } }
  try { S.bg = await invoke("backgrounds"); } catch { /* ignore */ }
  listen<{ step: number; total: number; message: string }>("build-progress", p => { S.buildStep = Math.min(p.step, p.total); S.buildTotal = p.total; if (S.screen === "efi") render(); });
  listen<UsbProgress>("usb-progress", p => {
    if (p.phase === "done") return;
    S.usbPhase = p.phase; S.usbMsg = p.message; S.usbDone = p.done; S.usbTotal = p.total; S.usbSpeed = p.speed;
    if (S.screen === "usb") render();
  });
  doScan();
})();
