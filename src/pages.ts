// The pages. Each returns { title, sub, body, foot }; actions are registered in ACTIONS.
import { t, lang } from "./i18n";
import { ic } from "./icons";
import {
  S, invoke, isTauri, render, go, esc, art, opt, gb, shortCpu, pcName, pcSummary, pcArt, toast, confirmBox, openPath, openUrl, copyText, errText,
  type Plan, type BuildDone, type UsbDrive, type ScanResult, type MacOsOption, type CompatItem, type Status, type Page,
} from "./core";

export interface View { title: string; sub?: string; body: string; foot?: string; full?: boolean }
type Action = (el: HTMLElement, ev: Event) => unknown;
export const ACTIONS: Record<string, Action> = {};

const dot = (s: Status) => `<span class="dot ${s}">${s === "ok" ? ic("check") : s === "warn" ? "<b>!</b>" : s === "bad" ? ic("xmark") : "<b>–</b>"}</span>`;
const stText = (s: Status) => t(s === "ok" ? "st_works" : s === "warn" ? "st_limited" : s === "bad" ? "st_no" : "st_info");
const stCls = (s: Status) => s === "warn" ? "care" : s === "bad" ? "bad" : "";

// ================================================================ 1. Check
const CAT: Record<string, [string, string]> = {
  cpu: ["cpu", "cat_cpu"], board: ["board", "cat_board"], memory: ["ram", "cat_memory"], gpu: ["gpu", "cat_gpu"], igpu: ["gpu", "cat_gpu"],
  audio: ["sound", "cat_audio"], ethernet: ["net", "cat_ethernet"], wifi: ["wifi", "cat_wifi"], bluetooth: ["bt", "cat_bluetooth"],
  storage: ["drive", "cat_storage"], usb: ["usbp", "cat_usb"], bios: ["chip", "cat_bios"],
};
const catOf = (c: CompatItem) => CAT[c.category] ?? ["chip", ""];
const cleanName = (c: CompatItem) => c.category === "cpu" ? shortCpu(c.name) : c.name.replace(/\((R|TM)\)/gi, "");

export function viewCheck(): View {
  if (S.scanning) return { title: t("p_check"), sub: t("checking"), full: true, body: `<div class="center"><div class="bigspin"></div><h2>${t("scanning_t")}</h2><p>${t("scanning_p")}</p></div>` };
  if (S.scanError || !S.plan || !S.profile) {
    return { title: t("p_check"), sub: t("scan_err_t"), full: true, body: `<div class="center"><h2>${t("scan_err_t")}</h2><p>${esc(S.scanError)}</p>
      <div style="display:flex;gap:10px"><button class="btn p" data-act="rescan">${t("retry")}</button><button class="btn" data-act="loadprofile">${t("load_profile")}</button></div></div>` };
  }
  const p = S.plan;
  const items = p.compat;
  const n = (s: Status) => items.filter(c => c.status === s).length;
  const usable = p.macos_options.some(o => o.status !== "bad");
  const title = !usable ? t("title_no") : n("bad") === 0 && p.score >= 60 ? t("title_ok") : t("title_hard");
  const subParts = [t("sum_ok", { n: n("ok") })];
  if (n("warn")) subParts.push(t("sum_warn", { n: n("warn") }));
  if (n("bad")) subParts.push(t("sum_bad", { n: n("bad") }));
  subParts.push(t("sum_pick"));
  if (S.part < 0 || S.part >= items.length) { const i = items.findIndex(c => c.status === "bad"); S.part = i >= 0 ? i : items.findIndex(c => c.status === "warn"); }
  const rows = items.map((c, i) => {
    const [icn, lbl] = catOf(c);
    return `<button class="row ${i === S.part ? "sel" : ""}" data-act="part" data-i="${i}"><span class="ico">${ic(icn)}</span><div class="t"><b>${esc(lbl ? t(lbl) : c.category)}</b><small>${esc(cleanName(c))}</small></div><div class="r"><span class="${stCls(c.status)}">${stText(c.status)}</span>${dot(c.status)}</div></button>`;
  }).join("");
  const sel = items[S.part];
  const portsBtn = sel?.category === "usb" ? `<div style="margin-top:12px"><button class="btn sm" data-act="go" data-p="ports">${t("ports_open")}</button></div>` : "";
  const box = sel
    ? `<div class="info ${sel.status === "bad" ? "bad" : sel.status === "warn" ? "warn" : ""}">${ic(sel.status === "ok" ? "info" : "warn")}<div><b>${esc(t(catOf(sel)[1] || "cat_board"))}: ${esc(sel.badge)}</b><p>${esc(sel.detail)}</p>${portsBtn}</div></div>`
    : p.warnings.length ? `<div class="info warn">${ic("warn")}<div><b>${t("note")}</b><p>${esc(p.warnings[0])}</p></div></div>`
    : `<div class="info ok">${ic("circk")}<div><b>${t("all_good_t")}</b><p>${t("all_good_p")}</p></div></div>`;
  const body = `<div class="split"><div class="stage"><img class="hero" src="${pcArt()}" alt=""><div class="cap"><b>${esc(pcName())}</b><small>${esc(pcSummary())}</small></div></div>
    <div><h1>${esc(title)}</h1><div class="sub">${esc(subParts.join(" "))}</div>
    <div class="group" style="margin-top:22px">${rows}</div><div style="margin-top:14px">${box}</div></div></div>`;
  const foot = `<span class="msg">${t("n_checked", { n: items.length })}</span><button class="btn" data-act="rescan">${t("rescan")}</button><button class="btn p" data-act="go" data-p="choose" ${usable ? "" : "disabled"}>${t("continue")}</button>`;
  return { title: t("p_check"), sub: t("finished"), body, foot };
}

ACTIONS.part = el => { S.part = Number(el.dataset.i); render(); };
ACTIONS.rescan = () => doScan();
ACTIONS.loadprofile = async () => {
  if (!isTauri) return;
  const dlg = await import("@tauri-apps/plugin-dialog");
  const f = await dlg.open({ filters: [{ name: "JSON", extensions: ["json"] }] });
  if (typeof f !== "string") return;
  try { applyScan(await invoke<ScanResult>("load_profile", { path: f })); S.scanError = ""; render(); } catch (e) { toast(errText(e)); }
};

function applyScan(r: ScanResult) {
  S.profile = r.profile; S.plan = r.plan; S.recommended = r.plan.macos; S.built = null; S.part = -1;
  const disks = r.profile.storage.map((d, i) => ({ d, i })).filter(x => !x.d.removable);
  const empty = disks.filter(x => !x.d.has_windows).sort((a, b) => b.d.size_gb - a.d.size_gb)[0];
  S.disk = (empty ?? disks[0])?.i ?? -1;
}

export async function doScan() {
  S.scanning = true; S.scanError = ""; S.page = "check"; render();
  try { applyScan(await invoke<ScanResult>("scan_this_machine")); } catch (e) { S.scanError = errText(e); }
  S.scanning = false; render();
}

// ================================================================ 2. Choose macOS
const MAIN_MIN = 12;
function verStatus(o: MacOsOption): [string, string] {
  if (o.version === S.recommended) return [t("st_reco"), "#fff"];
  if (o.version === "26") return [t("st_exp"), "var(--care)"];
  if (o.root_patches.length) return [t("st_patch"), "var(--care)"];
  return [t("st_runs"), "var(--soft)"];
}
const vnum = (v: string) => parseFloat(v);

export function viewChoose(): View {
  const p = S.plan!;
  const good = p.macos_options.filter(o => o.status !== "bad");
  const bad = p.macos_options.filter(o => o.status === "bad");
  const main = good.filter(o => vnum(o.version) >= MAIN_MIN).sort((a, b) => {
    const rank = (o: MacOsOption) => o.version === S.recommended ? -1 : o.version === "26" ? 1 : 0;
    return rank(a) - rank(b) || vnum(b.version) - vnum(a.version);
  }).slice(0, 5);
  const older = good.filter(o => !main.includes(o)).sort((a, b) => vnum(b.version) - vnum(a.version));
  const cards = main.map(o => {
    const [st, col] = verStatus(o);
    const pick = o.version === p.macos;
    const extra = o.version === "26" && o.root_patches.length ? `<br>${t("st_patch")}` : "";
    return `<button class="ver ${pick ? "pick" : ""}" data-act="macos" data-v="${o.version}" title="${esc(o.note)}"><div class="disc"><img src="${art(o.version)}" alt=""><div><small>macOS</small><b>${esc(o.name)}</b></div></div>
      <div class="meta"><div><b>macOS ${o.version}</b><small style="color:${col}">${esc(st)}${extra}</small></div><span class="radio ${pick ? "on" : ""}"></span></div></button>`;
  }).join("");
  const oldv = (o: MacOsOption, dis = false) => `<button class="oldv ${o.version === p.macos ? "pick" : ""}" data-act="macos" data-v="${o.version}" ${dis ? "disabled" : ""} title="${esc(o.note)}"><img src="${art(o.version)}" alt=""><span>${esc(o.name)}<small>macOS ${o.version}</small></span></button>`;
  const olds = older.length ? `<div class="olds"><div class="t"><b>${t("older_t")}</b><small>${t("older_p")}</small></div><div class="m">${older.map(o => oldv(o)).join("")}</div></div>` : "";
  const bads = bad.length ? `<div class="olds"><div class="t"><b>${t("unfit_t")}</b><small>${esc(bad[0].note)}</small></div><div class="m">${bad.map(o => oldv(o, true)).join("")}</div></div>` : "";

  const disks = (S.profile?.storage ?? []).map((d, i) => ({ d, i })).filter(x => !x.d.removable);
  const diskRows = disks.length ? disks.map(({ d, i }) => {
    const on = i === S.disk;
    const note = d.has_windows ? `<small class="care">${t("disk_win")}</small>` : `<small>${i === disks.find(x => !x.d.has_windows)?.i ? t("disk_reco") : t("disk_free")}</small>`;
    return `<button class="row" data-act="disk" data-i="${i}"><span class="radio ${on ? "on" : ""}"></span><span class="ico">${ic("drive")}</span><div class="t"><b>${esc(d.model || d.name)}, ${d.size_gb >= 1000 ? (d.size_gb / 1000).toFixed(1) + " TB" : Math.round(d.size_gb) + " GB"}${d.nvme ? " · NVMe" : ""}</b>${note}</div></button>`;
  }).join("") : `<div class="row"><div class="t"><small>${t("no_disks")}</small></div></div>`;

  const o = opt(p.macos)!;
  const kv = ["gpu", "igpu", "audio", "ethernet", "wifi", "bluetooth"].flatMap(c => p.compat.filter(x => x.category === c)).map(c => `<div class="kv"><span>${esc(t(catOf(c)[1]))}${c.category === "gpu" || c.category === "igpu" ? ` <small class="soft">· ${esc(cleanName(c).replace(/\s*\(.*\)$/, ""))}</small>` : ""}</span><span class="${stCls(c.status)}">${esc(stText(c.status))}</span></div>`).join("");
  const rp = o.root_patches.length ? `<div class="kv"><span>${t("root_t")}</span><span class="care">${esc(o.root_patches.join(", "))}</span></div>` : "";

  const manual = S.manual ? `
    <div class="cols" style="margin-top:14px">
      <div><div class="ttl">${t("kexts")}</div><div class="group">${p.kexts.map((k, i) => `<button class="row" data-act="kext" data-i="${i}" role="switch" aria-checked="${k.enabled}"><div class="t"><b class="n">${esc(k.name)}</b><small>${esc(k.reason)}</small></div><div class="r"><span class="sw ${k.enabled ? "on" : ""}"></span></div></button>`).join("")}</div></div>
      <div><div class="ttl">${t("acpi")}</div><div class="group">${p.ssdts.map((s, i) => `<button class="row" data-act="ssdt" data-i="${i}" role="switch" aria-checked="${s.enabled}"><div class="t"><b class="n">${esc(s.name)}</b><small>${esc(s.reason)}</small></div><div class="r"><span class="sw ${s.enabled ? "on" : ""}"></span></div></button>`).join("")}</div>
        <div class="group" style="margin-top:14px">
          <div class="row"><div class="t"><b class="n">${t("smbios_in")}</b></div><div class="r"><input class="txt" id="smbios" value="${esc(p.smbios)}" spellcheck="false" style="width:150px"></div></div>
          <div class="row"><div class="t"><b class="n">${t("bootargs")}</b></div><div class="r" style="flex:1"><input class="txt" id="bootargs" value="${esc(p.boot_args.join(" "))}" spellcheck="false" style="width:100%"></div></div>
          <button class="row" data-act="verbose" role="switch" aria-checked="${S.verbose}"><div class="t"><b class="n">${t("verbose")}</b><small>${t("verbose_s")}</small></div><div class="r"><span class="sw ${S.verbose ? "on" : ""}"></span></div></button>
        </div></div>
    </div>` : "";

  const body = `<h1>${t("choose_t")}</h1><div class="sub">${esc(t("choose_s", { name: opt(S.recommended)?.name ?? "" }))}</div>
    <div class="vers">${cards}</div>${olds}${bads}
    <div class="cols" style="margin-top:22px">
      <div><div class="ttl">${t("install_on")}</div><div class="group">${diskRows}</div></div>
      <div><div class="ttl">${esc(t("with_on_pc", { name: o.name }))}</div><div class="group">${kv}${rp}<div class="kv"><span>${t("mac_model")}</span><span>${esc(p.smbios)}</span></div></div></div>
    </div>
    <div class="group" style="margin-top:14px"><button class="row" data-act="manual" role="switch" aria-checked="${S.manual}"><span class="ico">${ic("gear")}</span><div class="t"><b class="n">${t("manual")}</b><small>${t("manual_s")}</small></div><div class="r"><span class="sw ${S.manual ? "on" : ""}"></span></div></button></div>
    ${manual}`;
  const foot = `<span class="msg">${t("choose_foot")}</span><button class="btn" data-act="go" data-p="check">${t("back")}</button><button class="btn p" data-act="tobuild">${t("continue")}</button>`;
  return { title: t("p_choose"), sub: pcName(), body, foot };
}

export function syncManual() {
  const p = S.plan; if (!p) return;
  const before = p.smbios + "|" + p.boot_args.join(" ");
  const sm = document.querySelector<HTMLInputElement>("#smbios"); if (sm && sm.value.trim()) p.smbios = sm.value.trim();
  const ba = document.querySelector<HTMLInputElement>("#bootargs"); if (ba) p.boot_args = ba.value.split(/\s+/).filter(Boolean);
  if (before !== p.smbios + "|" + p.boot_args.join(" ")) S.built = null;
}

ACTIONS.macos = async el => {
  const v = el.dataset.v!;
  const o = opt(v);
  if (!o || o.status === "bad" || !S.plan || S.plan.macos === v || S.building || S.writing) return;
  if (S.page === "usb" && S.built && !(await confirmBox(t("rebuild_q", { v: `${v} ${o.name}` })))) return;
  syncManual();
  const old = S.plan;
  try { S.plan = await invoke<Plan>("set_macos", { version: v }); } catch (e) { toast(errText(e)); return; }
  if (S.manual) {
    for (const k of S.plan.kexts) { const w = old.kexts.find(x => x.name === k.name); if (w) k.enabled = w.enabled; }
    for (const s of S.plan.ssdts) { const w = old.ssdts.find(x => x.name === s.name); if (w) s.enabled = w.enabled; }
  }
  const wasBuilt = !!S.built;
  S.built = null;
  if (S.page === "usb" && wasBuilt) { S.returnToUsb = true; S.usbPhase = ""; go("build"); return doBuild(); }
  render();
};
ACTIONS.disk = el => { S.disk = Number(el.dataset.i); render(); };
ACTIONS.manual = () => { syncManual(); S.manual = !S.manual; render(); };
ACTIONS.verbose = () => { syncManual(); S.verbose = !S.verbose; S.built = null; render(); };
ACTIONS.kext = el => { syncManual(); const k = S.plan!.kexts[Number(el.dataset.i)]; k.enabled = !k.enabled; S.built = null; render(); };
ACTIONS.ssdt = el => { syncManual(); const s = S.plan!.ssdts[Number(el.dataset.i)]; s.enabled = !s.enabled; S.built = null; render(); };
ACTIONS.tobuild = () => { syncManual(); go("build"); if (!S.built && !S.building) doBuild(); };

// ================================================================ 3. Build
const STEPS = ["s_oc", "s_bin", "s_kext", "s_acpi", "s_cpu", "s_smbios", "s_config", "s_validate", "s_report"];

export function viewBuild(): View {
  const b = S.built;
  const isDone = !!b && !S.building;
  const err = !!S.buildError && !S.building;
  const idle = !S.building && !b && !err;
  const cur = S.buildStep;
  const pct = isDone ? 100 : Math.max(0, Math.round(((cur - 1) / S.buildTotal) * 100));
  const meta = (k: string) => !b ? "" : ({ s_oc: b.opencore, s_kext: t("n_items", { n: b.kexts }), s_acpi: b.ssdts.map(s => s.replace(/\.aml$/, "")).join(", "), s_smbios: b.model, s_validate: b.ocvalidate_ok ? t("no_mistakes") : t("has_warnings") } as Record<string, string>)[k] ?? t("done_w");
  const rows = STEPS.map((k, i) => {
    const n = i + 1;
    let mark = `<span class="wait"></span>`, cls = "soft", r = "";
    if (isDone || n < cur) { mark = dot("ok"); cls = ""; r = meta(k); }
    else if (n === cur && S.building) { mark = `<span class="spin"></span>`; cls = ""; }
    else if (n === cur && err) { mark = dot("bad"); cls = "bad"; }
    return `<div class="row" style="min-height:50px">${mark}<div class="t"><b class="n ${cls}">${t(k)}</b></div><div class="r">${esc(r)}</div></div>`;
  }).join("");
  let eta = "";
  if (S.building && cur > 1) { const el = (Date.now() - S.buildStart) / 1000; const f = (cur - 1) / S.buildTotal; eta = t("left_s", { n: Math.max(1, Math.round(el / f - el)) }); }
  const title = isDone ? t("b_ok") : err ? t("b_err") : idle ? t("b_idle") : t("b_run");
  const sub = isDone ? (b!.ocvalidate_ok ? t("b_ok_s") : t("b_ok_warn")) : err ? t("b_err_s") : idle ? t("b_idle_s") : t("b_run_s");
  const result = b ? `<div><div class="ttl">${t("result")}</div><div class="group">
      <div class="kv"><span>OpenCore</span><span>${esc(b.opencore)}</span></div>
      <div class="kv"><span>${t("mac_model")}</span><span>${esc(b.model)}</span></div>
      <div class="kv"><span>${t("drivers")}</span><span>${t("n_items", { n: b.kexts })}</span></div>
      <div class="kv"><span>${t("acpi")}</span><span>${esc(b.ssdts.map(s => s.replace(/\.aml$/, "")).join(", ") || "—")}</span></div>
      <div class="kv"><span>${t("folder")}</span><span style="word-break:break-all">${esc(b.out_dir)}</span></div></div></div>` : "";
  const ocv = b && !b.ocvalidate_ok ? `<div class="info warn">${ic("warn")}<div><b>${t("validate_t")}</b><p>${t("validate_p")}</p><div class="mono" style="margin-top:8px">${esc(b.ocvalidate.trim().slice(0, 4000))}</div></div></div>` : "";
  const errbox = err ? `<div class="info bad">${ic("warn")}<div><b>${t("b_err")}</b><p style="white-space:pre-wrap;user-select:text">${esc(S.buildError)}</p></div></div>` : "";
  const body = `<div class="split"><div class="stage"><img class="hero" src="${pcArt()}" alt=""><div class="cap"><b>${esc(pcName())}</b><small>${esc(pcSummary())}</small></div></div>
    <div class="stack"><div><h1>${title}</h1><div class="sub">${sub}</div>
      ${idle ? "" : `<div class="prog"><i style="width:${pct}%"></i></div><div class="pl"><span>${t("pct_done", { n: pct })}</span><span>${isDone ? t("finished_w") : esc(eta)}</span></div>`}</div>
      <div class="group">${rows}</div>${errbox}${ocv}
      ${isDone ? result : `<div class="info">${ic("lock")}<div><b>${t("one_folder_t")}</b><p>${t("one_folder_p")}</p></div></div>`}</div></div>`;
  const foot = S.building
    ? `<span class="msg">${t("keep_using")}</span><button class="btn" disabled>${t("back")}</button><button class="btn p" disabled>${t("continue")}</button>`
    : `<span class="msg">${isDone ? "" : t("keep_using")}</span><button class="btn" data-act="go" data-p="choose">${t("back")}</button>
       ${isDone ? `<button class="btn" data-act="openefi">${t("open_folder")}</button><button class="btn" data-act="report_file">${t("report_open")}</button>` : ""}
       ${idle || err ? `<button class="btn p" data-act="build">${err ? t("retry") : t("build")}</button>` : `<button class="btn p" data-act="go" data-p="usb">${t("continue")}</button>`}`;
  return { title: t("p_build"), sub: `macOS ${S.plan!.macos} ${opt(S.plan!.macos)?.name ?? ""} · ${pcName()}`, body, foot };
}

export async function doBuild() {
  if (!S.plan) return;
  syncManual();
  const p = S.plan;
  p.boot_args = p.boot_args.filter(a => a !== "-v");
  if (S.verbose) p.boot_args.unshift("-v");
  S.building = true; S.buildError = ""; S.built = null; S.buildStep = 1; S.buildStart = Date.now(); render();
  try {
    await invoke("update_plan", { plan: p });
    S.built = await invoke<BuildDone>("build", { release: !S.verbose, smbios: p.smbios });
  } catch (e) { S.buildError = errText(e); }
  S.building = false;
  if (S.built) { try { S.bios = await invoke<string[]>("bios_list", { lang: lang() }); } catch { /* ignore */ } }
  if (S.built && S.returnToUsb) { S.page = "usb"; }
  S.returnToUsb = false;
  render();
}
ACTIONS.build = () => doBuild();
ACTIONS.openefi = () => openPath(S.built?.out_dir ?? "");
ACTIONS.report_file = () => openPath(S.built?.report ?? "");

// ================================================================ 4. USB stick
const REC_MB: Record<string, number> = { "10.15": 480, "11": 650, "12": 690, "13": 720, "14": 760, "15": 880, "26": 990 };
const fmtTime = (s: number) => s >= 90 ? `${Math.round(s / 60)} ${t("min")}` : `${Math.max(1, Math.round(s))} ${t("sec")}`;
const stickArt = (d: UsbDrive) => d.size > 300e9 ? "stick-hdd" : d.size > 130e9 ? "stick-ssd" : "stick-silver";

export function viewUsb(): View {
  const p = S.plan!;
  const o = opt(p.macos)!;
  const d = S.drives.find(x => x.number === S.usbDisk) ?? null;
  const canEfi = !!d && d.esp != null;
  const only = S.onlyEfi && canEfi;
  const rec = REC_MB[p.macos] ?? 800;
  const drives = !S.drivesLoaded ? `<div class="empty"><div class="spin" style="margin:0 auto 10px"></div>${t("looking")}</div>`
    : S.drives.length ? `<div class="drives">${S.drives.map(x => `<button class="drive ${x.number === S.usbDisk ? "sel" : ""}" data-act="stick" data-n="${x.number}" ${S.writing ? "disabled" : ""}>
        <div class="pic"><img src="/art/${stickArt(x)}.webp" alt=""></div>
        <div class="d"><div><b>${esc(x.model || "USB")}</b><small>${esc([gb(x.size), x.letters.join(" "), x.mac_installer ? t("installer_found") : ""].filter(Boolean).join(" · "))}</small><small>${x.mac_installer ? t("stick_mac") : t("stick_see")}</small></div><span class="radio ${x.number === S.usbDisk ? "on" : ""}"></span></div></button>`).join("")}</div>`
    : `<div class="empty"><b>${t("no_usb_t")}</b>${t("no_usb_p")}</div>`;
  let card = "";
  if (S.usbPhase === "download") {
    const pc = S.usbTotal ? (S.usbDone / S.usbTotal) * 100 : 0;
    const eta = S.usbSpeed > 0 && S.usbTotal ? " · " + t("left", { t: fmtTime((S.usbTotal - S.usbDone) / S.usbSpeed) }) : "";
    card = `<div class="info">${ic("dl")}<div style="flex:1"><b>${t("dl")}</b><div class="prog ${S.usbTotal ? "" : "ind"}" style="margin-top:10px"><i style="width:${pc}%"></i></div>
      <div class="pl"><span>${S.usbTotal ? `${Math.round(S.usbDone / 1e6)} / ${Math.round(S.usbTotal / 1e6)} MB` : esc(S.usbMsg)}</span><span>${S.usbSpeed ? (S.usbSpeed / 1e6).toFixed(1) + " MB/s" : ""}${eta}</span></div></div></div>`;
  } else if (S.usbPhase === "write") {
    card = `<div class="info">${ic("usb")}<div style="flex:1"><b>${t("writing")}</b><div class="prog ind" style="margin-top:10px"><i></i></div><div class="pl"><span>${esc(S.usbMsg)}</span></div></div></div>`;
  } else if (S.usbPhase === "done") {
    card = `<div class="info ok">${ic("circk")}<div><b>${t("usb_done")}</b><p>${esc(t("usb_done_s", { d: S.usbRoot }))}</p></div></div>`;
  } else if (S.usbPhase === "error") {
    card = `<div class="info bad">${ic("warn")}<div><b>${t("usb_err")}</b><p style="white-space:pre-wrap;user-select:text">${esc(S.usbMsg)}</p></div></div>`;
  }
  const right = `<div class="stack">
    ${only ? `<div class="info">${ic("shield")}<div><b>${t("efi_only_t")}</b><p>${t("efi_only_p")}</p></div></div>`
           : `<div class="info">${ic("dl")}<div><b>${esc(t("from_apple_t", { name: o.name }))}</b><p>${esc(t("from_apple_p", { mb: rec }))}</p></div></div>`}
    <div class="info">${ic("shield")}<div><b>${t("checked_t")}</b><p>${t("checked_p")}</p></div></div>
    <div class="group"><button class="row" data-act="onlyefi" role="switch" aria-checked="${only}" ${canEfi && !S.writing ? "" : "disabled"}><div class="t"><b class="n">${t("only_efi")}</b><small>${d && !canEfi ? t("only_efi_no") : t("only_efi_s")}</small></div><div class="r"><span class="sw ${only ? "on" : ""} ${canEfi ? "" : "dis"}"></span></div></button></div>
    ${card}</div>`;
  const body = `<h1>${t("usb_t")}</h1><div class="sub">${t("usb_s")}</div>
    <div class="cols" style="margin-top:22px;grid-template-columns:1.2fr 1fr"><div>${drives}<div class="pl" style="margin-top:12px"><span>${t("own_disks")}</span><button class="btn sm" data-act="drives" ${S.writing ? "disabled" : ""}>${S.drivesLoading ? "…" : t("refresh")}</button></div></div>${right}</div>`;
  const foot = S.writing
    ? `<span class="msg">${t("dont_unplug")}</span><button class="btn danger" data-act="cancel" ${S.usbPhase === "write" ? "disabled" : ""}>${t("cancel")}</button>`
    : `<span class="msg">${only || !d ? t("own_disks") : t("erase_warn")}</span><button class="btn" data-act="go" data-p="build">${t("back")}</button>
       ${S.usbPhase === "done" ? `<button class="btn" data-act="write">${t("again")}</button><button class="btn p" data-act="go" data-p="install">${t("continue")}</button>` : `<button class="btn p" data-act="write" ${d ? "" : "disabled"}>${t("make_stick")}</button>`}`;
  return { title: t("p_usb"), sub: `macOS ${p.macos} ${o.name} · ${pcName()}`, body, foot };
}

export async function loadDrives() {
  S.drivesLoading = true; render();
  try { S.drives = await invoke<UsbDrive[]>("list_usb"); } catch (e) { S.drives = []; toast(errText(e)); }
  S.drivesLoading = false; S.drivesLoaded = true;
  if (!S.drives.some(d => d.number === S.usbDisk)) S.usbDisk = S.drives[0]?.number ?? null;
  S.onlyEfi = !!S.drives.find(x => x.number === S.usbDisk)?.mac_installer;
  render();
}
ACTIONS.drives = () => loadDrives();
ACTIONS.stick = el => { S.usbDisk = Number(el.dataset.n); S.onlyEfi = !!S.drives.find(x => x.number === S.usbDisk)?.mac_installer; if (S.usbPhase !== "download" && S.usbPhase !== "write") S.usbPhase = ""; render(); };
ACTIONS.onlyefi = () => { const x = S.drives.find(y => y.number === S.usbDisk); if (x?.esp != null && !S.writing) { S.onlyEfi = !S.onlyEfi; S.usbPhase = ""; render(); } };
ACTIONS.cancel = async () => { S.usbCancelled = true; await invoke("cancel"); };
ACTIONS.write = async () => {
  const d = S.drives.find(x => x.number === S.usbDisk); if (!d) return;
  const only = S.onlyEfi && d.esp != null;
  if (!only && !(await confirmBox(t("confirm_erase", { d: `${d.model} (${gb(d.size)})` })))) return;
  S.writing = true; S.usbCancelled = false; S.usbPhase = only ? "write" : "download"; S.usbMsg = ""; S.usbDone = 0; S.usbTotal = 0; S.usbSpeed = 0; render();
  try {
    S.usbRoot = await invoke<string>("write_usb", { target: { number: d.number, uid: d.uid, size: d.size }, onlyEfi: only, lang: lang() });
    S.usbPhase = "done";
  } catch (e) {
    const c = S.usbCancelled || String(e).includes("[cancelled]");
    S.usbPhase = c ? "" : "error"; S.usbMsg = errText(e);
    if (c) toast(t("e_cancelled"));
  }
  S.writing = false; S.usbCancelled = false; render();
  if (S.usbPhase === "done") loadDrives();
};

// ================================================================ 5. Install
const BOOT_KEYS: [RegExp, string][] = [[/asus/i, "F8"], [/gigabyte|aorus/i, "F12"], [/msi|micro-star/i, "F11"], [/asrock/i, "F11"], [/dell|alienware/i, "F12"], [/hp|hewlett/i, "F9"], [/lenovo|thinkpad/i, "F12"], [/acer/i, "F12"], [/samsung/i, "F2"], [/toshiba|dynabook/i, "F12"], [/biostar/i, "F9"], [/intel/i, "F10"]];
function bootKey(): string { const m = `${S.profile?.board.manufacturer ?? ""} ${S.profile?.board.product ?? ""}`; return BOOT_KEYS.find(([r]) => r.test(m))?.[1] ?? "F12"; }

export function viewInstall(): View {
  const p = S.plan!;
  const o = opt(p.macos)!;
  const only = S.usbPhase === "done" && S.onlyEfi;
  const disk = S.profile?.storage[S.disk];
  const diskName = disk ? `${disk.model || disk.name}` : t("your_disk");
  const bios = (S.bios.length ? S.bios : p.bios).map(b => `<li>${esc(b)}</li>`).join("");
  const body = `<h1>${t("inst_t")}</h1><div class="sub">${esc(t("inst_s", { name: o.name }))}</div>
    ${disk?.has_windows ? `<div class="info warn" style="margin-top:18px">${ic("warn")}<div><b>${t("backup_t")}</b><p>${t("backup_p")}</p></div></div>` : ""}
    <div class="steps" style="margin-top:18px">
      <div class="stp"><div><b>${t("i1_t")}</b><p>${t("i1_p")}</p><ul>${bios}</ul></div></div>
      <div class="stp"><div><b>${t("i2_t")}</b><p>${t("i2_p", { key: `<kbd>${bootKey()}</kbd>` })}</p></div></div>
      <div class="stp"><div><b>${t("i3_t")}</b><p>${only ? t("i3_p_efi") : t("i3_p")}</p></div></div>
      <div class="stp"><div><b>${t("i4_t")}</b><p>${t("i4_p", { disk: `<b style="display:inline;color:var(--text)">${esc(diskName)}</b>` })}</p></div></div>
      <div class="stp"><div><b>${t("i5_t")}</b><p>${only ? t("i5_p_efi") : t("i5_p")}</p></div></div>
      <div class="stp"><div><b>${t("i6_t")}</b><p>${t("i6_p")}</p></div></div>
    </div>
    <button class="info row-like" style="margin-top:14px" data-act="go" data-p="boot">${ic("help")}<div><b>${t("stuck_t")}</b><p>${t("stuck_p2")}</p></div></button>`;
  const foot = `<span class="msg">${t("inst_foot")}</span><button class="btn" data-act="go" data-p="usb">${t("back")}</button><button class="btn p" data-act="go" data-p="after">${t("continue")}</button>`;
  return { title: t("p_install"), sub: t("inst_sub"), body, foot };
}

// ================================================================ 6. After installing
export function viewAfter(): View {
  const p = S.plan!;
  const o = opt(p.macos)!;
  const wifiItlwm = p.kexts.some(k => k.enabled && k.name === "itlwm");
  const items: string[] = [];
  items.push(`<div class="stp"><div><b>${t("a_efi_t")}</b><p>${t("a_efi_p")}</p></div></div>`);
  if (o.root_patches.length) items.push(`<div class="stp"><div><b>${t("a_oclp_t")}</b><p>${esc(t("a_oclp_p", { list: o.root_patches.join(", ") }))}</p><p style="margin-top:8px"><a data-act="url" data-u="https://github.com/dortania/OpenCore-Legacy-Patcher/releases">OpenCore Legacy Patcher</a></p></div></div>`);
  if (wifiItlwm) items.push(`<div class="stp"><div><b>${t("a_heli_t")}</b><p>${t("a_heli_p")}</p><p style="margin-top:8px"><a data-act="url" data-u="https://github.com/OpenIntelWireless/HeliPort/releases">HeliPort</a></p></div></div>`);
  items.push(`<div class="stp"><div><b>${t("a_quiet_t")}</b><p>${t("a_quiet_p")}</p></div></div>`);
  items.push(`<div class="stp"><div><b>${t("a_serial_t")}</b><p>${t("a_serial_p")}</p></div></div>`);
  const body = `<h1>${t("after_t")}</h1><div class="sub">${t("after_s")}</div><div class="steps" style="margin-top:20px">${items.join("")}</div>`;
  const foot = `<span class="msg">${t("after_foot")}</span><button class="btn" data-act="go" data-p="install">${t("back")}</button>`;
  return { title: t("p_after"), sub: `macOS ${p.macos} ${o.name}`, body, foot };
}
ACTIONS.url = el => openUrl(el.dataset.u!);

// ================================================================ Reference: guide
export function viewGuide(): View {
  const body = `<h1>${t("guide_t")}</h1><div class="sub">${t("guide_s")}</div>
    <div class="steps" style="margin-top:20px">
      <div class="stp"><div><b>${t("g1_t")}</b><p>${t("g1_p")}</p></div></div>
      <div class="stp"><div><b>${t("g2_t")}</b><p>${t("g2_p")}</p></div></div>
      <div class="stp"><div><b>${t("g3_t")}</b><p>${t("g3_p")}</p></div></div>
      <div class="stp"><div><b>${t("g4_t")}</b><p>${t("g4_p")}</p></div></div>
      <div class="stp"><div><b>${t("g5_t")}</b><p>${t("g5_p")}</p></div></div>
    </div>
    <div class="ttl" style="margin-top:24px">${t("words_t")}</div>
    <div class="group">${["opencore", "efi", "kext", "ssdt", "smbios", "recovery"].map(w => `<div class="kv"><span>${t("w_" + w)}</span><span style="max-width:70%">${t("w_" + w + "_d")}</span></div>`).join("")}</div>`;
  return { title: t("p_guide"), sub: t("guide_sub"), body, foot: `<span class="msg"></span><button class="btn" data-act="hist_back">${t("back")}</button>` };
}

// ================================================================ Reference: PC report
export function reportText(): string {
  const pr = S.profile, p = S.plan;
  if (!pr || !p) return "";
  const L: string[] = [];
  L.push(`Max EFI — ${t("p_report")}`, "");
  L.push(`${t("cat_board")}: ${pr.board.manufacturer} ${pr.board.product} (BIOS ${pr.board.bios_version}, ${pr.board.uefi ? "UEFI" : "Legacy"})`);
  L.push(`${t("cat_cpu")}: ${pr.cpu.name.replace(/\s+/g, " ").trim()} — ${pr.cpu.cores}/${pr.cpu.threads}`);
  L.push(`${t("cat_memory")}: ${pr.memory_gb} GB`);
  for (const g of pr.gpus) L.push(`${t("cat_gpu")}: ${g.name} [${g.vendor}:${g.device}]`);
  if (pr.audio_codecs.length) L.push(`${t("cat_audio")}: ${pr.audio_codecs.join(", ")}`);
  for (const n of pr.ethernet) L.push(`${t("cat_ethernet")}: ${n.name} [${n.vendor}:${n.device}]`);
  for (const n of pr.wifi) L.push(`${t("cat_wifi")}: ${n.name} [${n.vendor}:${n.device}]`);
  for (const b of pr.bluetooth) L.push(`${t("cat_bluetooth")}: ${b.name} [${b.vendor}:${b.device}]`);
  for (const d of pr.storage) L.push(`${t("cat_storage")}: ${d.model} ${Math.round(d.size_gb)} GB${d.nvme ? " NVMe" : ""}${d.removable ? " USB" : ""}`);
  L.push("", `macOS: ${p.macos} ${opt(p.macos)?.name ?? ""} · SMBIOS ${p.smbios} · ${p.cpu_gen_name}`);
  L.push(`Kexts: ${p.kexts.filter(k => k.enabled).map(k => k.name).join(", ")}`);
  L.push(`SSDT: ${p.ssdts.filter(s => s.enabled).map(s => s.name).join(", ")}`);
  L.push(`boot-args: ${p.boot_args.join(" ")}`);
  L.push("", t("compat_t") + ":");
  for (const c of p.compat) L.push(`  [${c.status}] ${t(catOf(c)[1] || "cat_board")}: ${c.name} — ${c.badge}`);
  if (S.built) L.push("", `OpenCore ${S.built.opencore} · ocvalidate: ${S.built.ocvalidate_ok ? "OK" : "warnings"}`);
  L.push("", t("report_privacy"));
  return L.join("\n");
}
export function viewReport(): View {
  if (!S.plan) return { title: t("p_report"), body: `<div class="center"><p>${t("need_scan")}</p></div>`, full: true };
  const body = `<h1>${t("report_t")}</h1><div class="sub">${t("report_s")}</div><div class="mono" style="margin-top:18px;max-height:none">${esc(reportText())}</div>`;
  const foot = `<span class="msg">${t("report_privacy")}</span><button class="btn" data-act="saveprofile">${t("save_profile")}</button><button class="btn" data-act="savereport">${t("save_file")}</button><button class="btn p" data-act="copyreport">${ic("copy")}${t("copy")}</button>`;
  return { title: t("p_report"), sub: pcName(), body, foot };
}
ACTIONS.copyreport = () => copyText(reportText());
ACTIONS.savereport = async () => {
  if (!isTauri) return toast(t("saved"));
  const dlg = await import("@tauri-apps/plugin-dialog");
  const f = await dlg.save({ defaultPath: `MaxEFI-${pcName().replace(/[^\w-]+/g, "_")}.txt`, filters: [{ name: "Text", extensions: ["txt"] }] });
  if (f) { try { await invoke("save_text", { path: f, text: reportText().replace(/\n/g, "\r\n") }); toast(`${t("saved")}: ${f}`); } catch (e) { toast(errText(e)); } }
};
ACTIONS.saveprofile = async () => {
  if (!isTauri) return toast(t("saved"));
  const dlg = await import("@tauri-apps/plugin-dialog");
  const f = await dlg.save({ defaultPath: "MaxEFI-profile.json", filters: [{ name: "JSON", extensions: ["json"] }] });
  if (f) { try { await invoke("save_profile", { path: f }); toast(`${t("saved")}: ${f}`); } catch (e) { toast(errText(e)); } }
};

// ================================================================ Reference: help
export function viewHelp(): View {
  const links: [string, string, string][] = [
    ["book", "h_dortania", "https://dortania.github.io/OpenCore-Install-Guide/"],
    ["warn", "h_trouble", "https://dortania.github.io/OpenCore-Install-Guide/troubleshooting/troubleshooting.html"],
    ["doc", "h_ocdocs", "https://github.com/acidanthera/OpenCorePkg/blob/master/Docs/Configuration.pdf"],
    ["patch", "h_oclp", "https://dortania.github.io/OpenCore-Legacy-Patcher/"],
    ["globe", "h_maxefi", "https://github.com/maxburonov/max-efi/issues"],
  ];
  const faq = ["f1", "f2", "f3", "f4"].map(k => `<div class="stp"><div><b>${t(k + "_q")}</b><p>${t(k + "_a")}</p></div></div>`).join("");
  const body = `<h1>${t("help_t")}</h1><div class="sub">${t("help_s")}</div>
    <div class="group" style="margin-top:20px">${links.map(([i, k, u]) => `<button class="row" data-act="url" data-u="${u}"><span class="ico">${ic(i)}</span><div class="t"><b class="n">${t(k)}</b><small>${t(k + "_s")}</small></div><div class="r">${ic("link")}</div></button>`).join("")}</div>
    <div class="ttl" style="margin-top:24px">${t("log_t")}</div>
    <div class="info">${ic("doc")}<div><p>${t("log_s")}</p><div style="display:flex;gap:8px;margin-top:10px"><button class="btn sm" data-act="logcopy">${ic("copy")}${t("log_copy")}</button><button class="btn sm" data-act="logopen">${ic("folder")}${t("log_open")}</button></div></div></div>
    ${BOOT.journal ? `<div class="mono" style="margin-top:10px;max-height:260px">${esc(BOOT.journal.text.split("\n").slice(-60).join("\n") || t("log_empty"))}</div>` : ""}
    <div class="ttl" style="margin-top:24px">${t("faq_t")}</div><div class="steps">${faq}</div>`;
  return { title: t("p_help"), sub: "", body, foot: `<span class="msg"></span><button class="btn" data-act="hist_back">${t("back")}</button>` };
}

// ================================================================ Settings
export function viewSettings(): View {
  const i = S.info;
  const langs = (["uz", "en", "ru", "tr", "de"] as const).map(l => `<button class="row" data-act="lang" data-l="${l}"><span class="radio ${l === lang() ? "on" : ""}"></span><div class="t"><b class="n">${t("lang_" + l)}</b></div></button>`).join("");
  const body = `<h1>${t("p_settings")}</h1>
    <div class="cols" style="margin-top:20px">
      <div><div class="ttl">${t("lang")}</div><div class="group">${langs}</div></div>
      <div class="stack">
        <div><div class="ttl">${t("look")}</div><div class="group">
          <button class="row" data-act="bgdir"><span class="ico">${ic("image")}</span><div class="t"><b class="n">${t("own_bg")}</b><small>${t("own_bg_s")}</small></div><div class="r">${ic("fwd")}</div></button>
        </div></div>
        <div><div class="ttl">${t("files")}</div><div class="group">
          <button class="row" data-act="openpath" data-path="${esc(i?.efi_dir ?? "")}"><span class="ico">${ic("folder")}</span><div class="t"><b class="n">${t("efi_folder")}</b><small>${esc(i?.efi_dir ?? "")}</small></div><div class="r">${ic("fwd")}</div></button>
          <div class="row"><span class="ico">${ic("dl")}</span><div class="t"><b class="n">${t("cache")}</b><small>${esc(t("cache_s", { mb: i?.cache_mb ?? 0 }))}</small></div><div class="r"><button class="btn sm" data-act="clearcache">${t("clear")}</button></div></div>
        </div></div>
        <div><div class="ttl">${t("about")}</div><div class="group">
          <div class="kv"><span>Max EFI</span><span>${esc(i?.version ?? "")}</span></div>
          <div class="kv"><span>${t("licenses")}</span><span><a data-act="url" data-u="https://github.com/maxburonov/max-efi/blob/main/THIRD_PARTY.md">THIRD_PARTY.md</a></span></div>
        </div><div class="small soft" style="font-size:12px;line-height:1.5;margin:8px 4px 0">${t("credits")}</div></div>
      </div>
    </div>`;
  return { title: t("p_settings"), sub: "", body, foot: `<span class="msg"></span><button class="btn" data-act="hist_back">${t("back")}</button>` };
}
ACTIONS.openpath = el => openPath(el.dataset.path ?? "");
ACTIONS.clearcache = async () => {
  if (!(await confirmBox(t("clear_q")))) return;
  try { await invoke("clear_cache"); S.info = await invoke("app_info"); toast(t("cleared")); render(); } catch (e) { toast(errText(e)); }
};

// ================================================================ USB ports (from the check page)
interface MapPort { name: string; port: number; connector: number; note: string }
interface MapCtl { acpi_name: string; vendor: string; device: string; name: string; ports: MapPort[]; left_out: MapPort[] }
interface Host { vendor: string; device: string; name: string; kind: string; acpi: string; ports: { number: number; usb2: boolean; usb3: boolean; user: boolean; type_c: boolean; companion: number; device: { vendor: string; product: string; class: number; speed: number } | null }[] }
export const PORTS = { map: null as { controllers: MapCtl[] } | null, hosts: [] as Host[], timer: 0 };

const connName = (c: number) => t(c === 255 ? "pc_internal" : c === 9 || c === 10 ? "pc_typec" : c === 3 ? "pc_usb3" : "pc_usb2");
export function viewPorts(): View {
  const m = PORTS.map;
  if (!m) return { title: t("p_ports"), body: `<div class="center"><div class="bigspin"></div></div>`, full: true };
  const blocks = m.controllers.map(c => {
    const host = PORTS.hosts.find(h => h.vendor === c.vendor && h.device === c.device) ?? PORTS.hosts.find(h => h.kind === "xhci");
    const live = (n: number) => host?.ports.find(p => p.number === n)?.device ?? null;
    const row = (p: MapPort, inMap: boolean) => {
      const d = live(p.port);
      return `<div class="row"><span class="ico">${ic(p.connector === 255 ? "bt" : "usbp")}</span><div class="t"><b class="n">${esc(p.name || "—")} · ${t("port_n", { n: p.port })}</b><small>${esc(connName(p.connector))}${d ? ` · <span class="good">${t("port_now", { id: `${d.vendor}:${d.product}` })}</span>` : ""}</small></div>
        <div class="r">${inMap ? `<span>${t("in_map")}</span>${dot("ok")}` : `<span class="care">${t("not_in_map")}</span>${dot("warn")}`}</div></div>`;
    };
    return `<div class="ttl" style="margin-top:20px">${esc(c.name || "USB")} <span class="soft" style="font-weight:400">· ${esc(c.acpi_name)} · ${t("n_ports", { n: c.ports.length })}</span></div>
      <div class="group">${c.ports.map(p => row(p, true)).join("")}${c.left_out.map(p => row(p, false)).join("")}</div>`;
  }).join("");
  const body = `<h1>${t("ports_t")}</h1><div class="sub">${t("ports_s")}</div>
    <div class="info" style="margin-top:18px">${ic("usb")}<div><b>${t("ports_try_t")}</b><p>${t("ports_try_p")}</p></div></div>
    ${blocks || `<div class="empty" style="margin-top:18px"><b>${t("ports_none_t")}</b>${t("ports_none_p")}</div>`}`;
  return { title: t("p_ports"), sub: pcName(), body, foot: `<span class="msg">${t("ports_foot")}</span><button class="btn" data-act="hist_back">${t("back")}</button>` };
}
export async function loadPorts() {
  try { const v = await invoke<{ map: { controllers: MapCtl[] }; hosts: Host[] }>("usb_ports"); PORTS.map = v.map; PORTS.hosts = v.hosts; } catch (e) { toast(errText(e)); PORTS.map = { controllers: [] }; }
  if (S.page === "ports") render();
}

// ================================================================ Why didn't it start? (OpenCore start log)
interface LogFile { path: string; kind: "start" | "crash"; time: string }
interface LogLine { n: number; ms: number | null; text: string }
interface Cause { id: string; sure: "certain" | "likely" | "possible"; fix: string | null; lines: LogLine[] }
interface Diagnosis { file: string; kind: string; time: string; stage: string | null; opencore: string | null; chosen: string | null; debug: boolean; causes: Cause[]; last: LogLine[] }
export const BOOT = { files: [] as LogFile[], diag: null as Diagnosis | null, busy: false, searched: false, fixed: "", sym: 0, journal: null as { path: string; text: string } | null };
const STAGES = ["open_core", "settings", "menu", "chosen", "apple_starter", "kernel", "handed_over"];
const SYM_FIX: Record<number, string> = { 3: "memory", 4: "memory", 7: "rewrite_stick", 2: "secure_boot_off" };

function fixLabel(f: string) {
  if (f.startsWith("arg:")) return t("fx_arg", { a: f.slice(4) });
  if (f.startsWith("kext:")) return t("fx_kext", { k: f.slice(5) });
  return t("fx_" + f);
}
const lineText = (l: LogLine) => (l.ms != null ? `${(l.ms / 1000).toFixed(3).padStart(8)}  ` : "") + l.text;
function fixButton(f: string | null) {
  if (!f) return "";
  if (f === "rebuild") return `<button class="btn" data-act="go" data-p="build">${t("fx_rebuild")}</button>`;
  if (f === "rewrite_stick") return `<button class="btn" data-act="go" data-p="usb">${t("fx_rewrite_stick")}</button>`;
  return `<button class="btn p" data-act="bootfix" data-f="${esc(f)}">${esc(fixLabel(f))}</button>`;
}

export function viewBoot(): View {
  const d = BOOT.diag;
  let main = "";
  if (BOOT.busy) main = `<div class="empty" style="margin-top:18px"><div class="bigspin" style="margin:0 auto 10px"></div>${t("bl_searching")}</div>`;
  else if (BOOT.searched && !BOOT.files.length) main = `<div class="info warn" style="margin-top:18px">${ic("warn")}<div><b>${t("bl_none_t")}</b><p>${t("bl_none_p")}</p></div></div>`;
  if (BOOT.files.length) {
    main += `<div class="ttl" style="margin-top:20px">${t("bl_files")}</div><div class="group">${BOOT.files.slice(0, 8).map(f => `<button class="row" data-act="bootread" data-path="${esc(f.path)}"><span class="ico">${ic(f.kind === "crash" ? "warn" : "doc")}</span><div class="t"><b class="n">${t(f.kind === "crash" ? "k_crash" : "k_start")} · ${esc(f.time)}</b><small>${esc(f.path)}</small></div><div class="r">${d?.file === f.path ? dot("ok") : ic("fwd")}</div></button>`).join("")}</div>`;
  }
  if (d) {
    if (d.stage) {
      const at = STAGES.indexOf(d.stage);
      const bar = STAGES.map((s, i) => `<div class="${i < at ? "on" : i === at ? (s === "handed_over" ? "on" : "stop") : ""}"><i></i><small>${t("st_" + s)}</small></div>`).join("");
      const meta = [d.opencore ? t("bl_oc", { v: d.opencore }) : "", d.chosen ? t("bl_chosen", { name: d.chosen }) : ""].filter(Boolean).map(esc).join(" · ");
      main += `<div class="ttl" style="margin-top:20px">${t("bl_stage")}${meta ? ` <span class="soft" style="font-weight:400">· ${meta}</span>` : ""}</div>
        ${at < 0 ? `<p class="soft">${t("st_unknown")}</p>` : `<div class="stages">${bar}</div>`}`;
      if (!d.debug) main += `<div class="info" style="margin-top:12px">${ic("help")}<div><p>${t("bl_short")}</p></div></div>`;
    }
    main += `<div class="ttl" style="margin-top:20px">${t("bl_causes")}</div>`;
    main += d.causes.length ? d.causes.map(c => `<div class="cause"><div class="h"><b>${t("cause_" + c.id + "_t")}</b><span class="${c.sure}">${t("sure_" + c.sure)}</span></div>
        <p>${t("cause_" + c.id + "_p")}</p><pre>${esc(c.lines.map(lineText).join("\n"))}</pre><div class="act">${fixButton(c.fix)}</div></div>`).join("")
      : `<div class="cause"><div class="h"><b>${t("bl_no_cause_t")}</b></div><p>${t("bl_no_cause_p")}</p></div>`;
    if (d.last.length) main += `<details style="margin-top:12px"><summary class="soft" style="cursor:pointer">${t("bl_last")}</summary><div class="mono" style="margin-top:8px">${esc(d.last.map(lineText).join("\n"))}</div></details>`;
  }
  if (BOOT.fixed) main += `<div class="info" style="margin-top:14px">${ic("check")}<div><b>${esc(BOOT.fixed)}</b><p>${t("bl_fixed")}</p></div><button class="btn p" style="align-self:center" data-act="go" data-p="build">${t("bl_rebuild_now")}</button></div>`;
  const sym = [1, 2, 3, 4, 5, 6, 7, 8].map(i => `<button data-act="bootsym" data-i="${i}" aria-pressed="${BOOT.sym === i}">${t(`sym${i}_t`)}</button>`).join("");
  const symHelp = BOOT.sym ? `<div class="cause"><div class="h"><b>${t(`sym${BOOT.sym}_t`)}</b></div><p>${t(`sym${BOOT.sym}_p`)}</p>${SYM_FIX[BOOT.sym] ? `<div class="act">${fixButton(SYM_FIX[BOOT.sym])}</div>` : ""}</div>` : "";
  const body = `<h1>${t("bl_t")}</h1><div class="sub">${t("bl_s")}</div>
    <div style="display:flex;gap:8px;margin-top:18px"><button class="btn p" data-act="bootfind" ${BOOT.busy ? "disabled" : ""}>${ic("usb")}${t("bl_find")}</button><button class="btn" data-act="bootpick" ${BOOT.busy ? "disabled" : ""}>${ic("folder")}${t("bl_pick")}</button></div>
    ${main}
    <div class="ttl" style="margin-top:26px">${t("sym_t")} <span class="soft" style="font-weight:400">· ${t("sym_s")}</span></div>
    <div class="sym">${sym}</div>${symHelp}`;
  return { title: t("p_boot"), sub: t("boot_sub"), body, foot: `<span class="msg"></span><button class="btn" data-act="hist_back">${t("back")}</button>` };
}
async function findLogs(folder: string | null) {
  BOOT.busy = true; BOOT.diag = null; render();
  try { BOOT.files = await invoke<LogFile[]>("find_boot_logs", { folder }); } catch (e) { toast(errText(e)); BOOT.files = []; }
  BOOT.busy = false; BOOT.searched = true;
  if (BOOT.files.length) await readLog(BOOT.files[0].path); else render();
}
async function readLog(path: string) {
  try { BOOT.diag = await invoke<Diagnosis>("read_boot_log", { path }); BOOT.fixed = ""; } catch (e) { toast(errText(e)); }
  render();
}
ACTIONS.bootfind = () => findLogs(null);
ACTIONS.bootpick = async () => {
  if (!isTauri) return findLogs("demo");
  const dlg = await import("@tauri-apps/plugin-dialog");
  const f = await dlg.open({ directory: true });
  if (typeof f === "string") findLogs(f);
};
ACTIONS.bootread = el => readLog(el.dataset.path!);
ACTIONS.bootsym = el => { const i = Number(el.dataset.i); BOOT.sym = BOOT.sym === i ? 0 : i; render(); };
ACTIONS.bootfix = async el => {
  if (!S.plan) return toast(t("bl_need_plan"));
  const f = el.dataset.f!;
  try {
    S.plan = await invoke<Plan>("apply_boot_fix", { fix: f });
    S.built = null; BOOT.fixed = fixLabel(f);
    if (f === "secure_boot_off" || f.startsWith("arg:") || f === "memory") S.verbose = true;
    void invoke("log_note", { what: "fix", text: `UI: ${f}` }).catch(() => {});
  } catch (e) { toast(errText(e)); }
  render();
};

// ================================================================ Max EFI's own journal (on the help page)
export async function loadJournal() {
  try { BOOT.journal = await invoke<{ path: string; text: string }>("app_log"); } catch { BOOT.journal = { path: "", text: "" }; }
  if (S.page === "help") render();
}
ACTIONS.logcopy = async () => { await loadJournal(); copyText(BOOT.journal?.text || ""); };
ACTIONS.logopen = () => invoke("open_log_folder").catch(e => toast(errText(e)));

export const PAGES: Record<Page, () => View> = {
  ports: viewPorts, boot: viewBoot,
  check: viewCheck, choose: viewChoose, build: viewBuild, usb: viewUsb, install: viewInstall, after: viewAfter,
  guide: viewGuide, report: viewReport, help: viewHelp, settings: viewSettings,
};
