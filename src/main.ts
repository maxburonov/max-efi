import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import { t, lang, setLang, LANG_NAMES, type Lang } from "./i18n";

// ---------- types (mirror of core/src/plan.rs & profile.rs)
type Status = "ok" | "warn" | "bad" | "info";
interface CompatItem { category: string; name: string; status: Status; badge: string; detail: string }
interface MacOsOption { version: string; name: string; status: Status; note: string; root_patches: string[] }
interface KextChoice { name: string; reason: string; enabled: boolean; order: number }
interface SsdtChoice { name: string; reason: string; enabled: boolean; generate: boolean }
interface Plan {
  cpu_gen: string; cpu_gen_name: string; laptop: boolean; macos: string; macos_options: MacOsOption[]; smbios: string;
  kexts: KextChoice[]; ssdts: SsdtChoice[]; boot_args: string[]; device_properties: Record<string, Record<string, string>>;
  root_patches: string[]; compat: CompatItem[]; score: number; warnings: string[]; bios: string[]; legacy_bios: boolean; [k: string]: any;
}
interface Profile { cpu: { name: string; cores: number; threads: number }; board: { manufacturer: string; product: string; bios_version: string; uefi: boolean }; chipset: string; memory_gb: number; source_os: string; generated_at: string; [k: string]: any }
interface ScanResult { profile: Profile; plan: Plan }
interface BuildDone { efi_dir: string; report: string; opencore: string; ocvalidate_ok: boolean; ocvalidate: string; serial: string; model: string }
interface OsRow { kind: string; id: string; name: string; status: Status; badge: string; note: string; media: string | null; action: string }
interface WinEdition { index: number; name: string; description: string; arch: string; build: string; lang: string; size_gb: number }
interface WinIso { path: string; file_name: string; size_gb: number; family: string; family_name: string; editions: WinEdition[]; has_boot_wim: boolean }
interface Overview { title: string; subtitle: string; facts: [string, string][]; rows: OsRow[]; warnings: string[]; cpu_gen: string; isos: WinIso[] }
interface BlockDev { path: string; model: string; size_gb: number; removable: boolean; has_windows: boolean; has_esp: boolean; is_live_media: boolean }
const ISO_DIR = "/media/MAXDATA/ISO"; const DRV_DIR = "/media/MAXDATA/Drivers";

// ---------- state
type Screen = "home" | "scan" | "config" | "build" | "bios" | "overview" | "windows" | "soon";
let screen: Screen = "home";
let live = false; // Linux live mode
let ov: Overview | null = null;
let isos: WinIso[] = [];
let bdisks: BlockDev[] = [];
let oemKey: string | null = null;
let win = { iso: "", edition: 0, disk: "", mode: "wipe", user: "Max", pc: "MAX-PC", locale: "ru-RU", kbd: ["0419:00000419", "0409:00000409", "0443:00010443"], local: true, oem: true, debloat: true, tele: true, drv: true, defer: false };
let winLog: string[] = []; let winPct = 0; let winBusy = false; let winDone = false;
let profile: Profile | null = null;
let plan: Plan | null = null;
let expert = false;
let building = false;
let buildLog: string[] = [];
let buildPct = 0;
let buildDone: BuildDone | null = null;
let outDir = "";
let offline = false;
let release = false;
let errorMsg = "";
let busy = "";

const app = document.getElementById("app")!;
const esc = (s: string) => String(s ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const pill = (st: Status, txt: string) => `<span class="pill ${st}">${esc(txt)}</span>`;

function toast(msg: string) {
  let el = document.querySelector(".toast") as HTMLElement | null;
  if (!el) { el = document.createElement("div"); el.className = "toast"; document.body.appendChild(el); }
  el.textContent = msg; el.classList.add("show"); setTimeout(() => el!.classList.remove("show"), 2600);
}

// ---------- layout
function layout(content: string, foot: string): string {
  const stepCls = (n: number) => { const idx = ({ home: 0, scan: 1, config: 2, build: 3, bios: 3, overview: 0, windows: 0, soon: 0 } as Record<Screen, number>)[screen]; return n === idx ? "on" : n < idx ? "done" : ""; };
  const sub = profile ? `${esc(profile.cpu.name.replace(/\(R\)|\(TM\)|CPU|@.*$/g, "").trim())}` : `OpenCore · v0.1`;
  const navOld: [Screen, string][] = [["scan", "nav_scan"], ["config", "nav_macos"], ["config", "nav_kext"], ["config", "nav_smbios"], ["build", "nav_efi"], ["bios", "nav_settings"]];
  const I: Record<string, string> = {
    pc: '<svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/></svg>',
    win: '<svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18M8 4v5"/></svg>',
    mac: '<svg viewBox="0 0 24 24"><rect x="4" y="5" width="16" height="11" rx="2"/><path d="M2 19h20"/></svg>',
    disk: '<svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="14" rx="2"/><circle cx="16.5" cy="12" r="1.5"/><path d="M6 9h5M6 12h5M6 15h5"/></svg>',
    rescue: '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="3.5"/><path d="M12 3v5.5M12 15.5V21M3 12h5.5M15.5 12H21"/></svg>',
    image: '<svg viewBox="0 0 24 24"><path d="M12 3l9 5-9 5-9-5 9-5z"/><path d="M3 13l9 5 9-5M3 17l9 5 9-5"/></svg>',
    chip: '<svg viewBox="0 0 24 24"><rect x="6" y="6" width="12" height="12" rx="2"/><rect x="9.5" y="9.5" width="5" height="5" rx="1"/><path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/></svg>',
    doc: '<svg viewBox="0 0 24 24"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8l-5-5z"/><path d="M14 3v5h5M9 13h6M9 17h6"/></svg>',
    restart: '<svg viewBox="0 0 24 24"><path d="M20 12a8 8 0 1 1-3-6.2"/><path d="M20 4v5h-5"/></svg>',
  };
  const li = (sc: Screen, key: string, ic: string, extra = "") => `<li class="${screen === sc && !extra ? "on" : ""}" data-nav="${sc}" ${extra}><i class="svg">${I[ic]}</i>${t(key)}</li>`;
  const navLive = `${li("overview", "nav_pc", "pc")}<li class="sec">${t("sec_install")}</li>${li("windows", "nav_win", "win")}${li("config", "nav_mac", "mac")}<li class="sec">${t("sec_tools")}</li>${li("soon", "nav_disks", "disk", 'data-soon="1"')}${li("soon", "nav_rescue", "rescue", 'data-soon="1"')}${li("soon", "nav_image", "image", 'data-soon="1"')}${li("bios", "nav_bios", "chip")}<li class="sec">${t("sec_system")}</li>${li("build", "nav_report", "doc")}<li data-act="reboot"><i class="svg">${I.restart}</i>${t("nav_reboot")}</li>`;
  const navHtml = live ? navLive : navOld.map(([sc, k], i) => `<li class="${screen === sc && (i !== 1 && i !== 2 && i !== 3 || screen === "config") ? "on" : ""}" data-nav="${sc}"><i></i>${t(k)}</li>`).join("");
  return `
  <div class="tb"><div class="title">Max Boot</div>
    <div class="steps" ${live ? 'style="display:none"' : ""}><div class="step ${stepCls(1)}">${t("step1")}${screen !== "scan" && profile ? " ✓" : ""}</div><div class="step ${stepCls(2)}">${t("step2")}${screen === "build" || screen === "bios" ? " ✓" : ""}</div><div class="step ${stepCls(3)}">${t("step3")}</div></div></div>
  <div class="body">
    <div class="side">
      <div class="logo"><div class="ic">M</div><div class="t">Max Boot<small>${sub}</small></div></div>
      <ul class="nav">${navHtml}</ul>
      <div class="lang">${t("lang")}: ${(Object.keys(LANG_NAMES) as Lang[]).map(l => l === lang() ? `<span class="pill info">${LANG_NAMES[l]}</span>` : `<span data-lang="${l}">${LANG_NAMES[l]}</span>`).join(" · ")}</div>
    </div>
    <div class="main"><div class="content">${content}</div></div>
  </div>
  <div class="foot">${foot}</div>`;
}

// ---------- screens
function homeScreen(): string {
  return layout(`
    <h1>${t("home_title")}</h1><div class="sub">${t("home_sub")}</div>
    <div class="home">
      <div class="opt" data-act="scan"><div class="ic">🔍</div><b>${t("home_scan")}</b><p>${t("home_scan_p")}</p></div>
      <div class="opt" data-act="load"><div class="ic">📄</div><b>${t("home_load")}</b><p>${t("home_load_p")}</p></div>
      <div class="opt" data-act="live"><div class="ic">💾</div><b>${t("home_live")}</b><p>${t("home_live_p")}</p></div>
    </div>
    <div class="drop" id="drop">${t("drop")}</div>
    ${errorMsg ? `<div class="warnbox">${esc(errorMsg)}</div>` : ""}
    ${busy ? `<div class="sub" style="margin-top:14px">${esc(busy)}</div>` : ""}
  `, `<span class="sp"></span>`);
}

function catRows(cat: string[]): string {
  if (!plan) return "";
  return plan.compat.filter(c => cat.includes(c.category)).map(c => `<div class="row"><span class="k">${esc(t(c.category) === c.category ? c.category : t(c.category))}</span><span class="v" title="${esc(c.detail)}">${esc(c.name)}</span>${pill(c.status, c.badge)}</div>`).join("");
}

function scanScreen(): string {
  if (!plan || !profile) return homeScreen();
  const p = plan; const h = profile;
  const verdict = p.score >= 85 ? t("great") : p.score >= 65 ? t("good") : p.score >= 35 ? t("meh") : t("nope");
  const best = p.macos_options.filter(o => o.status === "ok").slice(-1)[0];
  const bestP = p.macos_options.filter(o => o.status !== "bad").slice(-1)[0];
  const rec = best && bestP && best.version !== bestP.version ? `macOS ${bestP.version} ${bestP.name} (${t("patched").toLowerCase()}) ${lang() === "uz" ? "yoki" : "/"} macOS ${best.version} ${best.name} (${t("native").toLowerCase()})` : bestP ? `macOS ${bestP.version} ${bestP.name}` : "—";
  return layout(`
    <h1>${t("scan_title")}</h1><div class="sub">${h.source_os === "linux" ? "Linux" : h.source_os === "macos" ? "macOS" : t("scan_sub_profile")} · ${esc(h.board.manufacturer)} ${esc(h.board.product)} · ${t("scan_sub")}</div>
    <div class="grid2">
      <div>
        <div class="card"><h3>${t("main")}</h3>
          ${catRows(["cpu", "board", "memory", "storage"])}
        </div>
        <div class="card"><h3>${t("gfx")}</h3>${catRows(["gpu"]) || `<div class="row"><span class="v">—</span></div>`}</div>
      </div>
      <div>
        <div class="card"><h3>${t("net")}</h3>${catRows(["ethernet", "wifi", "bluetooth", "audio"]) || `<div class="row"><span class="v">—</span></div>`}</div>
        <div class="card" style="display:flex;align-items:center;gap:22px"><div class="score">${p.score}%</div>
          <div><div style="font-weight:700;font-size:16px;margin-bottom:4px">${verdict}</div><div style="color:var(--muted);font-size:13px">${t("recommend")}: ${esc(rec)}</div></div></div>
        ${p.warnings.length ? `<div class="card"><h3>${t("warnings")}</h3>${p.warnings.map(w => `<div class="warnbox">⚠ ${esc(w)}</div>`).join("")}</div>` : ""}
      </div>
    </div>`,
    `<button class="btn ghost" data-act="home">${t("back")}</button><button class="btn ghost" data-act="rescan">${t("rescan")}</button><button class="btn ghost" data-act="saveprofile">${t("save_report")}</button><span class="sp"></span><button class="btn primary" data-act="toconfig" ${p.score === 0 ? "disabled" : ""}>${t("cont")}</button>`);
}

function configScreen(): string {
  if (!plan) return homeScreen();
  const p = plan;
  const sel = p.macos_options.find(o => o.version === p.macos);
  return layout(`
    <h1>${t("cfg_title")}</h1><div class="sub">${t("cfg_sub")} &nbsp; <span class="pill ${expert ? "info" : "ok"}" data-act="toggle-expert" style="cursor:pointer">${t("mode")}: ${expert ? t("expert") : t("auto")}</span></div>
    <div class="card"><h3>${t("macos_ver")}</h3>
      <div class="ver">${p.macos_options.map(o => `<span class="vb ${o.version === p.macos ? "sel" : ""} ${o.status === "bad" ? "bad" : ""}" data-macos="${o.version}" title="${esc(o.note)}">${o.version} ${o.name}${o.status === "warn" ? " ⚠" : ""}</span>`).join("")}</div>
      ${sel && sel.status !== "ok" ? `<div class="warnbox">⚠ ${esc(sel.note)}</div>` : ""}
    </div>
    <div class="grid2">
      <div class="card"><h3>${t("kexts")} (${p.kexts.filter(k => k.enabled).length})</h3>
        ${p.kexts.map((k, i) => `<div class="chk" data-kext="${i}"><span class="box ${k.enabled ? "on" : ""}"></span>${esc(k.name)}<span class="d">${esc(k.reason)}</span></div>`).join("")}
      </div>
      <div>
        <div class="card"><h3>${t("acpi")}</h3>
          ${p.ssdts.map((s, i) => `<div class="chk" data-ssdt="${i}"><span class="box ${s.enabled ? "on" : ""}"></span>${esc(s.name)}<span class="d">${esc(s.reason)}</span></div>`).join("")}
        </div>
        <div class="card"><h3>${t("smbios")}</h3>
          <div class="row"><span class="k">${t("model")}</span><span class="v">${expert ? `<input type="text" id="smbios" value="${esc(p.smbios)}" style="width:160px">` : esc(p.smbios)}</span>${pill("ok", t("recommend"))}</div>
          <div class="row"><span class="k">${t("serial")}</span><span class="v">C02••••••••</span>${pill("info", t("generated"))}</div>
          <div class="row"><span class="k">${t("rom")}</span><span class="v">${t("from_mac")}</span>${pill("ok", "iMessage OK")}</div>
        </div>
        <div class="card"><h3>${t("view_config")}</h3>
          ${expert ? `<input type="text" id="bootargs" value="${esc(p.boot_args.join(" "))}" style="width:100%">` : `<code style="font-size:13px;color:var(--sub)">${esc(p.boot_args.join(" "))}</code>`}
        </div>
      </div>
    </div>`,
    `<button class="btn ghost" data-act="toscan">${t("back")}</button><button class="btn ghost" data-act="bios">${t("bios")}</button><span class="sp"></span>
     <label style="font-size:13px;color:var(--muted);display:flex;gap:6px;align-items:center"><input type="checkbox" id="offline" ${offline ? "checked" : ""}> ${t("offline")}</label>
     <label style="font-size:13px;color:var(--muted);display:flex;gap:6px;align-items:center"><input type="checkbox" id="release" ${release ? "checked" : ""}> ${t("release")}</label>
     <button class="btn primary" data-act="build">${t("build")}</button>`);
}

function buildScreen(): string {
  if (!plan) return homeScreen();
  const p = plan;
  const done = buildDone;
  const tree = done ? `EFI/
├─ BOOT/BOOTx64.efi
└─ OC/
   ├─ <span class="f">config.plist</span> ${done.ocvalidate_ok ? "✓ ocvalidate" : "⚠ ocvalidate"}
   ├─ ACPI/ ${p.ssdts.filter(s => s.enabled).map(s => s.name).join(", ")}
   ├─ Kexts/ ${p.kexts.filter(k => k.enabled).length} ta
   ├─ Drivers/ OpenRuntime, HfsPlus, OpenCanopy
   ├─ Tools/ OpenShell
   └─ Resources/
MaxEFI-Report.html · MaxEFI-BIOS.txt · MaxEFI-profile.json
OpenCore ${esc(done.opencore)} · SMBIOS ${esc(done.model)} ${esc(done.serial)}` : `EFI/ …`;
  return layout(`
    <h1>${done ? t("build_done") : t("build_title")}</h1><div class="sub">${done ? t("build_done_sub") : t("build_sub")}</div>
    <div class="card"><div style="display:flex;justify-content:space-between;font-size:13px"><span style="font-weight:700">${esc(buildLog[buildLog.length - 1] || t("building"))}</span><span style="color:var(--muted)">${buildPct}%</span></div><div class="bar"><i style="width:${buildPct}%"></i></div></div>
    <div class="grid2">
      <div class="card"><h3>${t("result")}</h3><div class="tree">${tree}</div></div>
      <div class="card"><h3>${t("log")}</h3><div class="log" id="log">${buildLog.map(l => `<span class="${l.startsWith("!") ? "y" : l.startsWith("✗") ? "r" : "g"}">${l.startsWith("!") ? "!" : l.startsWith("✗") ? "✗" : "✓"}</span> ${esc(l.replace(/^[!✗]\s*/, ""))}`).join("\n")}</div></div>
    </div>
    ${done && !done.ocvalidate_ok ? `<div class="warnbox">${esc(done.ocvalidate.slice(0, 1500))}</div>` : ""}
    ${errorMsg ? `<div class="warnbox">✗ ${esc(errorMsg)}</div>` : ""}`,
    `<button class="btn ghost" data-act="toconfig" ${building ? "disabled" : ""}>${t("back")}</button>
     <button class="btn ghost" data-act="openefi" ${done ? "" : "disabled"}>${t("open_efi")}</button>
     <button class="btn ghost" data-act="bios">${t("bios")}</button>
     <button class="btn ghost" data-act="report" ${done ? "" : "disabled"}>${t("report")}</button>
     <span class="sp"></span><button class="btn primary" data-act="usb" disabled title="v0.2">${t("usb")}</button>`);
}

function biosScreen(): string {
  if (!plan) return homeScreen();
  return layout(`<h1>${t("bios_title")}</h1><div class="sub">${t("bios_sub")}</div>
    <div class="card"><ul class="plain">${plan.bios.map(b => `<li>☐ ${esc(b)}</li>`).join("")}</ul></div>`,
    `<button class="btn ghost" data-act="${buildDone ? "tobuild" : "toconfig"}">${t("back")}</button><span class="sp"></span>`);
}


function overviewScreen(): string {
  if (!ov) return layout(`<h1>${t("ov_title")}</h1><div class="radar"><i></i><b></b></div><div class="scanning">${busy || t("scanning")}</div>${errorMsg ? `<div class="warnbox">${esc(errorMsg)}</div>` : ""}`, `<button class="btn ghost" data-act="rescan-live">${t("rescan")}</button><span class="sp"></span>`);
  const o = ov;
  const osIcon = (r: OsRow) => r.kind === "windows" ? `<i class="w">${r.id.replace("win", "")}</i>` : `<i class="m"><svg viewBox="0 0 24 24"><rect x="4" y="5" width="16" height="11" rx="2"/><path d="M2 19h20"/></svg></i>`;
  const rows = o.rows.map(r => `<tr><td class="os">${osIcon(r)}${esc(r.name)}</td><td>${pill(r.status, r.badge)}</td><td class="note">${esc(r.note)}</td><td style="text-align:right">${r.action === "install" ? `<span class="btn primary sm" data-win="${esc(r.id)}">${t("install")}</span>` : r.action === "efi" ? `<span class="btn primary sm" data-efi="${esc(r.id)}">${t("efi")}</span>` : `<span class="btn ghost sm dis">${r.kind === "windows" ? t("noiso") : t("efi")}</span>`}</td></tr>`).join("");
  return layout(`
    <h1>${esc(o.title)}</h1><div class="sub">${esc(o.subtitle)}</div>
    <div class="card" style="padding:12px 16px"><div class="hw">${o.facts.map(([k, v]) => `<div><small>${esc(k)}</small>${esc(v)}</div>`).join("")}</div></div>
    <div class="card"><h3>${t("ov_what")}</h3><table class="os">${rows}</table></div>
    ${o.warnings.map(w => `<div class="warnbox">⚠ ${esc(w)}</div>`).join("")}`,
    `<button class="btn ghost" data-act="rescan-live">${t("rescan")}</button><button class="btn ghost" data-act="saveprofile">${t("save_report")}</button><span class="sp"></span>`);
}

function windowsScreen(): string {
  const iso = isos.find(i => i.path === win.iso) || isos[0];
  if (iso && !win.iso) win.iso = iso.path;
  const ed = iso?.editions || [];
  if (ed.length && !ed.some(e => e.index === win.edition)) win.edition = (ed.find(e => /pro$/i.test(e.name)) || ed[0]).index;
  const disk = bdisks.find(d => d.path === win.disk) || bdisks.find(d => !d.is_live_media && !d.removable);
  if (disk && !win.disk) win.disk = disk.path;
  const chk = (k: keyof typeof win, label: string, d = "") => `<div class="chk" data-wopt="${k}"><span class="box ${(win as any)[k] ? "on" : ""}"></span>${label}<span class="d">${esc(d)}</span></div>`;
  const drvNote = win.drv ? DRV_DIR : "";
  if (winBusy || winDone) {
    return layout(`<h1>${winDone ? t("installed") : t("installing")}</h1><div class="sub">${esc(iso?.file_name || "")} → ${esc(win.disk)}</div>
      <div class="card"><div style="display:flex;justify-content:space-between;font-size:13px"><span style="font-weight:700">${esc(winLog[winLog.length - 1] || "")}</span><span style="color:var(--muted)">${winPct}%</span></div><div class="bar"><i style="width:${winPct}%"></i></div></div>
      <div class="card"><h3>${t("log")}</h3><div class="log" id="log">${winLog.map(l => esc(l)).join("\n")}</div></div>
      ${errorMsg ? `<div class="warnbox">✗ ${esc(errorMsg)}</div>` : ""}`,
      `<button class="btn ghost" data-nav="overview" ${winBusy ? "disabled" : ""}>${t("back")}</button><span class="sp"></span>${winDone ? `<button class="btn primary" data-act="reboot">${t("reboot_now")} →</button>` : ""}`);
  }
  return layout(`
    <h1>${t("win_title")}</h1><div class="sub">${t("win_sub")}</div>
    <div class="grid2">
      <div>
        <div class="card"><h3>${t("win_iso")}</h3>
          ${isos.length ? isos.map(i => `<div class="iso ${i.path === win.iso ? "sel" : ""}" data-iso="${esc(i.path)}"><i>${esc(i.family.replace("win", ""))}</i><div><b>${esc(i.file_name)}</b><div class="d">${i.size_gb} GB · ${i.editions.map(e => e.name.replace(/^Windows \d+ /, "")).slice(0, 5).join(" / ") || "…"}</div></div></div>`).join("") : `<div class="sub">${t("noiso")} — ${ISO_DIR}</div>`}
        </div>
        <div class="card"><h3>${t("win_edition")}</h3>
          <div style="display:flex;gap:10px;flex-wrap:wrap">
            <select id="w-ed">${ed.map(e => `<option value="${e.index}" ${e.index === win.edition ? "selected" : ""}>${esc(e.name)} · ${esc(e.build)} · ${e.size_gb} GB</option>`).join("")}</select>
            <select id="w-loc">${[["ru-RU", "Русский"], ["en-US", "English"], ["uz-Latn-UZ", "Oʻzbek"], ["tr-TR", "Türkçe"], ["de-DE", "Deutsch"]].map(([v, n]) => `<option value="${v}" ${v === win.locale ? "selected" : ""}>${t("lang_ui")}: ${n}</option>`).join("")}</select>
            <input type="text" id="w-user" value="${esc(win.user)}" placeholder="${t("user")}" style="width:120px"><input type="text" id="w-pc" value="${esc(win.pc)}" placeholder="${t("pcname")}" style="width:130px">
          </div>
        </div>
        <div class="card"><h3>${t("win_target")}</h3>
          ${bdisks.filter(d => !d.is_live_media).map(d => `<div class="disk ${d.path === win.disk ? "sel" : ""}" data-wdisk="${esc(d.path)}"><b>${esc(d.model || d.path)}</b><span class="sz">${d.size_gb} GB${d.has_windows ? " · Windows bor" : ""}${d.removable ? " · USB" : ""}</span></div>`).join("") || `<div class="sub">—</div>`}
          <div style="display:flex;gap:10px;margin-top:8px"><span class="btn ${win.mode === "wipe" ? "primary" : "ghost"} sm" data-wmode="wipe">${t("wipe")}</span><span class="btn ${win.mode === "dualboot" ? "primary" : "ghost"} sm" data-wmode="dualboot" ${disk?.has_esp ? "" : 'style="opacity:.4"'}>${t("dual")}</span></div>
        </div>
      </div>
      <div>
        <div class="card"><h3>${t("win_opts")}</h3>
          ${chk("local", t("opt_local"), win.user)}${chk("oem", t("opt_oem"), oemKey ? "MSDM: " + oemKey.slice(0, 5) + "-…" : "MSDM: yoʻq")}${chk("debloat", t("opt_debloat"), "Xbox, Teams, Copilot…")}${chk("tele", t("opt_tele"))}${chk("drv", t("opt_drv"), drvNote)}${chk("defer", t("opt_defer"))}
        </div>
        <div class="card"><h3>${t("win_plan")}</h3>
          <div style="font-size:13px;color:var(--sub);line-height:1.9">1. ${win.mode === "wipe" ? "GPT: EFI 1 GB · MSR 16 MB · Windows (qolgan)" : "Boʻsh joyda yangi NTFS boʻlim, mavjud EFI"}<br>2. install.wim → indeks ${win.edition}, wimlib apply<br>3. unattend.xml + driverlar + SetupComplete.cmd<br>4. ESP: bootx64.efi + boot.wim (1 martalik WinPE: bcdboot, dism)<br>5. Qayta yuklash → 3 daqiqada ish stoli</div>
        </div>
      </div>
    </div>`,
    `<button class="btn ghost" data-nav="overview">${t("back")}</button><span class="sp"></span><span style="color:#fb7185;font-size:13px">${win.mode === "wipe" ? "⚠ " + t("wipe_warn") : ""}</span><button class="btn primary" data-act="win-start" ${iso && win.disk ? "" : "disabled"}>${t("start_install")}</button>`);
}

function soonScreen(): string {
  return layout(`<h1>${t("soon")}</h1><div class="sub">v0.2</div>`, `<button class="btn ghost" data-nav="overview">${t("back")}</button><span class="sp"></span>`);
}

// ---------- render + events
function render() {
  app.innerHTML = { home: homeScreen, scan: scanScreen, config: configScreen, build: buildScreen, bios: biosScreen, overview: overviewScreen, windows: windowsScreen, soon: soonScreen }[screen]();
  const logEl = document.getElementById("log"); if (logEl) logEl.scrollTop = logEl.scrollHeight;
}

async function doScan() {
  busy = t("scanning"); errorMsg = ""; render();
  try { const r = await invoke<ScanResult>("scan_this_machine"); profile = r.profile; plan = r.plan; buildDone = null; screen = "scan"; }
  catch (e) { errorMsg = String(e); }
  busy = ""; render();
}
async function doLoad(path?: string) {
  errorMsg = "";
  try {
    if (!path) { const f = await open({ multiple: false, filters: [{ name: "Max EFI profile", extensions: ["json"] }], title: t("select_profile") }); if (!f) return; path = f as string; }
    const r = await invoke<ScanResult>("load_profile", { path }); profile = r.profile; plan = r.plan; buildDone = null; screen = "scan";
  } catch (e) { errorMsg = String(e); }
  render();
}
async function doBuild() {
  if (!plan) return;
  try {
    if (expert) {
      const sm = (document.getElementById("smbios") as HTMLInputElement | null)?.value?.trim(); if (sm) plan.smbios = sm;
      const ba = (document.getElementById("bootargs") as HTMLInputElement | null)?.value; if (ba !== undefined) plan.boot_args = ba.split(/\s+/).filter(Boolean);
    }
    await invoke("update_plan", { plan });
    const dir = await open({ directory: true, multiple: false, title: t("choose_out") }); if (!dir) return;
    outDir = dir as string;
    building = true; buildDone = null; buildLog = []; buildPct = 0; errorMsg = ""; screen = "build"; render();
    const r = await invoke<BuildDone>("build", { outDir, offline, release, smbios: plan.smbios });
    buildDone = r; buildPct = 100; buildLog.push(r.ocvalidate_ok ? "ocvalidate: 0 xato" : "! ocvalidate ogohlantirish — hisobotga qarang"); buildLog.push(`EFI: ${r.efi_dir}`);
  } catch (e) { errorMsg = String(e); buildLog.push("✗ " + String(e)); }
  building = false; render();
}


async function loadOverview() {
  busy = t("scanning"); errorMsg = ""; render();
  try {
    const inst = await invoke<string[]>("macos_installers");
    ov = await invoke<Overview>("overview", { isoDir: ISO_DIR, macosInstallers: inst });
    // keep profile/plan in sync for the EFI screens
    const r = await invoke<ScanResult>("scan_this_machine"); profile = r.profile; plan = r.plan;
  } catch (e) { errorMsg = String(e); }
  busy = ""; render();
}
async function openWindows(family?: string) {
  errorMsg = "";
  try { isos = await invoke<WinIso[]>("isos", { isoDir: ISO_DIR }); bdisks = await invoke<BlockDev[]>("disks"); oemKey = await invoke<string | null>("oem_key"); } catch (e) { errorMsg = String(e); }
  if (family) { const i = isos.find(x => x.family === family); if (i) win.iso = i.path; }
  winDone = false; winLog = []; winPct = 0; screen = "windows"; render();
}
async function startWindows() {
  const iso = isos.find(i => i.path === win.iso); if (!iso) return;
  win.user = (document.getElementById("w-user") as HTMLInputElement)?.value || win.user;
  win.pc = (document.getElementById("w-pc") as HTMLInputElement)?.value || win.pc;
  win.locale = (document.getElementById("w-loc") as HTMLSelectElement)?.value || win.locale;
  win.edition = +((document.getElementById("w-ed") as HTMLSelectElement)?.value || win.edition);
  if (!confirm(`${t("start_install")}?\n${iso.file_name} → ${win.disk}\n${win.mode === "wipe" ? t("wipe_warn") : ""}`)) return;
  winBusy = true; winDone = false; winLog = []; winPct = 0; errorMsg = ""; render();
  try {
    await invoke("win_install", { options: { iso: win.iso, edition_index: win.edition, target_disk: win.disk, mode: win.mode, user_name: win.user, computer_name: win.pc, locale: win.locale, keyboard_layouts: win.kbd, timezone: "West Asia Standard Time", local_account: win.local, use_oem_key: win.oem, debloat: win.debloat, minimal_telemetry: win.tele, drivers_dir: win.drv ? DRV_DIR : null, defer_updates: win.defer, ui_language: (iso.editions.find(e => e.index === win.edition)?.lang) || "en-US" } });
    winDone = true; winPct = 100;
  } catch (e) { errorMsg = String(e); winLog.push("✗ " + String(e)); }
  winBusy = false; render();
}
listen<{ step: number; total: number; title: string; log: string }>("win-progress", ev => {
  winLog.push(`${ev.payload.title} — ${ev.payload.log}`); winPct = Math.round((ev.payload.step / ev.payload.total) * 100); if (screen === "windows") render();
});

listen<{ step: number; total: number; message: string }>("build-progress", ev => {
  buildLog.push(ev.payload.message); buildPct = Math.round((ev.payload.step / ev.payload.total) * 100); if (screen === "build") render();
});

app.addEventListener("click", async ev => {
  const el = (ev.target as HTMLElement).closest("[data-act],[data-nav],[data-lang],[data-macos],[data-kext],[data-ssdt],[data-win],[data-efi],[data-iso],[data-wdisk],[data-wmode],[data-wopt]") as HTMLElement | null;
  if (!el) return;
  if (el.dataset.win) { await openWindows(el.dataset.win); return; }
  if (el.dataset.efi && plan) { plan = await invoke<Plan>("set_macos", { version: el.dataset.efi }); screen = "config"; render(); return; }
  if (el.dataset.iso) { win.iso = el.dataset.iso; win.edition = 0; render(); return; }
  if (el.dataset.wdisk) { win.disk = el.dataset.wdisk; render(); return; }
  if (el.dataset.wmode) { win.mode = el.dataset.wmode; render(); return; }
  if (el.dataset.wopt) { const k = el.dataset.wopt as keyof typeof win; (win as any)[k] = !(win as any)[k]; render(); return; }
  if (el.dataset.soon !== undefined) { screen = "soon"; render(); return; }
  if (el.dataset.lang) { setLang(el.dataset.lang as Lang); render(); return; }
  if (el.dataset.nav) { const s = el.dataset.nav as Screen; if (s === "overview") { screen = "overview"; render(); return; } if (s === "windows") { await openWindows(); return; } if (s === "scan" && !plan) { screen = live ? "overview" : "home"; } else if (plan) { screen = s === "bios" ? "bios" : s; } render(); return; }
  if (el.dataset.macos && plan) { const v = el.dataset.macos; const o = plan.macos_options.find(x => x.version === v); if (!o || o.status === "bad") return; plan = await invoke<Plan>("set_macos", { version: v }); render(); return; }
  if (el.dataset.kext !== undefined && plan) { if (!expert) { toast(t("expert")); return; } const k = plan.kexts[+el.dataset.kext]; k.enabled = !k.enabled; render(); return; }
  if (el.dataset.ssdt !== undefined && plan) { if (!expert) { toast(t("expert")); return; } const s = plan.ssdts[+el.dataset.ssdt]; s.enabled = !s.enabled; render(); return; }
  switch (el.dataset.act) {
    case "scan": case "rescan": await doScan(); break;
    case "rescan-live": ov = null; await loadOverview(); break;
    case "win-start": await startWindows(); break;
    case "reboot": if (confirm(t("nav_reboot") + "?")) await invoke("reboot"); break;
    case "load": await doLoad(); break;
    case "live": errorMsg = t("live_soon"); render(); break;
    case "home": screen = "home"; errorMsg = ""; render(); break;
    case "toscan": screen = "scan"; render(); break;
    case "toconfig": screen = "config"; render(); break;
    case "tobuild": screen = "build"; render(); break;
    case "bios": screen = "bios"; render(); break;
    case "toggle-expert": expert = !expert; render(); break;
    case "build": await doBuild(); break;
    case "openefi": if (buildDone) await revealItemInDir(buildDone.efi_dir); break;
    case "report": if (buildDone) await openPath(buildDone.report); break;
    case "saveprofile": { const f = await save({ defaultPath: "MaxEFI-profile.json", filters: [{ name: "JSON", extensions: ["json"] }] }); if (f) { await invoke("save_profile", { path: f }); toast("✓ " + f); } break; }
  }
});
app.addEventListener("change", ev => {
  const el = ev.target as HTMLInputElement;
  if (el.id === "offline") offline = el.checked;
  if (el.id === "release") release = el.checked;
});

// drag & drop profile JSON (reads file content in webview; works in Tauri via dataTransfer)
app.addEventListener("dragover", ev => { ev.preventDefault(); document.getElementById("drop")?.classList.add("over"); });
app.addEventListener("dragleave", () => document.getElementById("drop")?.classList.remove("over"));
app.addEventListener("drop", async ev => {
  ev.preventDefault(); document.getElementById("drop")?.classList.remove("over");
  const f = ev.dataTransfer?.files?.[0]; if (!f) return;
  try { const json = await f.text(); const r = await invoke<ScanResult>("load_profile_json", { json }); profile = r.profile; plan = r.plan; buildDone = null; screen = "scan"; }
  catch (e) { errorMsg = String(e); }
  render();
});

(async () => {
  try { const os = await invoke<string>("platform"); live = os === "linux"; } catch {}
  if (live) { screen = "overview"; await loadOverview(); } else { render(); }
})();
