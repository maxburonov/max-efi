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

// ---------- state
type Screen = "home" | "scan" | "config" | "build" | "bios";
let screen: Screen = "home";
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
  const stepCls = (n: number) => { const idx = { home: 0, scan: 1, config: 2, build: 3, bios: 3 }[screen]; return n === idx ? "on" : n < idx ? "done" : ""; };
  const sub = profile ? `${esc(profile.cpu.name.replace(/\(R\)|\(TM\)|CPU|@.*$/g, "").trim())}` : `OpenCore · v0.1`;
  const navs: [Screen, string][] = [["scan", "nav_scan"], ["config", "nav_macos"], ["config", "nav_kext"], ["config", "nav_smbios"], ["build", "nav_efi"], ["bios", "nav_settings"]];
  return `
  <div class="tb"><div class="title">Max EFI</div>
    <div class="steps"><div class="step ${stepCls(1)}">${t("step1")}${screen !== "scan" && profile ? " ✓" : ""}</div><div class="step ${stepCls(2)}">${t("step2")}${screen === "build" || screen === "bios" ? " ✓" : ""}</div><div class="step ${stepCls(3)}">${t("step3")}</div></div></div>
  <div class="body">
    <div class="side">
      <div class="logo"><div class="ic">M</div><div class="t">Max EFI<small>${sub}</small></div></div>
      <ul class="nav">${navs.map(([s, k], i) => `<li class="${screen === s && (i !== 1 && i !== 2 && i !== 3 || screen === "config") ? "on" : ""}" data-nav="${s}"><i></i>${t(k)}</li>`).join("")}</ul>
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

// ---------- render + events
function render() {
  app.innerHTML = { home: homeScreen, scan: scanScreen, config: configScreen, build: buildScreen, bios: biosScreen }[screen]();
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

listen<{ step: number; total: number; message: string }>("build-progress", ev => {
  buildLog.push(ev.payload.message); buildPct = Math.round((ev.payload.step / ev.payload.total) * 100); if (screen === "build") render();
});

app.addEventListener("click", async ev => {
  const el = (ev.target as HTMLElement).closest("[data-act],[data-nav],[data-lang],[data-macos],[data-kext],[data-ssdt]") as HTMLElement | null;
  if (!el) return;
  if (el.dataset.lang) { setLang(el.dataset.lang as Lang); render(); return; }
  if (el.dataset.nav) { const s = el.dataset.nav as Screen; if (s === "scan" && !plan) { screen = "home"; } else if (plan) { screen = s === "bios" ? "bios" : s; } render(); return; }
  if (el.dataset.macos && plan) { const v = el.dataset.macos; const o = plan.macos_options.find(x => x.version === v); if (!o || o.status === "bad") return; plan = await invoke<Plan>("set_macos", { version: v }); render(); return; }
  if (el.dataset.kext !== undefined && plan) { if (!expert) { toast(t("expert")); return; } const k = plan.kexts[+el.dataset.kext]; k.enabled = !k.enabled; render(); return; }
  if (el.dataset.ssdt !== undefined && plan) { if (!expert) { toast(t("expert")); return; } const s = plan.ssdts[+el.dataset.ssdt]; s.enabled = !s.enabled; render(); return; }
  switch (el.dataset.act) {
    case "scan": case "rescan": await doScan(); break;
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

render();
