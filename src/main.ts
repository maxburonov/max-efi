import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/inter/700.css";
import "@fontsource/inter/800.css";
import "./style.css";
import { t, lang, setLang, LANG_NAMES, type Lang } from "./i18n";
import { ICONS, ic } from "./icons";
import { S, SETUP, bridge, invoke, listen, isTauri, setRender, setAccent, reachable, done, go, back, forward, esc, pcName, pcSummary, pcArt, openPath, type Page, type UsbProgress } from "./core";
import { PAGES, ACTIONS, PORTS, doScan, loadDrives, loadPorts, syncManual, loadJournal } from "./pages";

const app = document.getElementById("app")!;

const NAV: Record<Page, [string, string]> = {
  check: ["scan", "p_check"], choose: ["layers", "p_choose"], build: ["hammer", "p_build"], usb: ["usb", "p_usb"], install: ["down", "p_install"], after: ["circk", "p_after"],
  guide: ["book", "p_guide"], report: ["doc", "p_report"], help: ["help", "p_help"], settings: ["gear", "p_settings"], ports: ["usbp", "p_ports"], boot: ["warn", "p_boot"],
};

function navBtn(p: Page, quiet = false) {
  const [icon, key] = NAV[p];
  const cur = S.page === p ? ' aria-current="page"' : "";
  const ck = SETUP.includes(p) && done(p) && S.page !== p ? `<svg class="i ck"><use href="#i-check"/></svg>` : "";
  return `<button class="nav ${quiet ? "quiet" : ""}" data-act="go" data-p="${p}"${cur} ${reachable(p) ? "" : "disabled"}>${ic(icon)}${t(key)}${ck}</button>`;
}

function sidebar() {
  const pc = S.profile ? `<div class="pcid"><img src="${pcArt(true)}" alt=""><div><b>${esc(pcName())}</b><small>${esc(pcSummary())}</small></div></div>` : `<div class="pcid"><img src="/art/pc-small.webp" alt=""><div><b>${t("this_pc")}</b><small>${t("checking")}</small></div></div>`;
  return `<nav class="sb" data-tauri-drag-region>
    <div class="brand ${S.os === "macos" ? "mac" : ""}" data-tauri-drag-region>${S.os === "macos" ? "" : `<span class="logo">M</span>`}Max EFI</div>
    ${pc}
    <h2>${t("sb_setup")}</h2>${SETUP.map(p => navBtn(p)).join("")}
    <div class="gap"></div><h2>${t("sb_ref")}</h2>${navBtn("boot")}${navBtn("guide")}${navBtn("report")}${navBtn("help")}
    <div class="end"><div class="note">${t(S.page === "usb" ? "sb_note_usb" : "sb_note")}</div>${navBtn("settings", true)}</div>
  </nav>`;
}

function toolbar(title: string, sub: string) {
  const winc = S.os === "windows" && isTauri ? `<div class="winc"><button data-act="win" data-w="min" aria-label="minimize">${ic("wmin")}</button><button data-act="win" data-w="max" aria-label="maximize">${ic("wmax")}</button><button class="x" data-act="win" data-w="close" aria-label="close">${ic("wclose")}</button></div>` : `<span style="width:16px"></span>`;
  const busy = S.building || S.writing;
  return `<div class="tb" data-tauri-drag-region>
    <div class="capsule"><button data-act="hist_back" ${S.history.length && !busy ? "" : "disabled"} aria-label="${t("back")}">${ic("back")}</button><button data-act="hist_fwd" ${S.future.length && !busy ? "" : "disabled"} aria-label="${t("forward")}">${ic("fwd")}</button></div>
    <div class="title" data-tauri-drag-region><b>${esc(title)}</b><small>${esc(sub)}</small></div>
    <button class="tbtn" data-act="langmenu">${LANG_NAMES[lang()]} ▾</button>${winc}
  </div>`;
}

function menu() {
  if (S.menu !== "lang") return "";
  return `<div class="menu" style="top:46px;right:${S.os === "windows" && isTauri ? 150 : 16}px">${(Object.keys(LANG_NAMES) as Lang[]).map(l => `<button data-act="lang" data-l="${l}">${LANG_NAMES[l]}${l === lang() ? " ✓" : ""}</button>`).join("")}</div>`;
}

function render() {
  if (S.page === "choose" && S.manual && document.querySelector("#smbios")) syncManual();
  setAccent();
  const sameScreen = app.dataset.page === S.page;
  const scroll = document.querySelector(".main")?.scrollTop ?? 0;
  const v = PAGES[S.page]();
  app.innerHTML = `${sidebar()}<div class="body">${toolbar(v.title, v.sub ?? "")}
    <div class="main"${v.full ? ' style="padding:0"' : ""}><div class="${sameScreen ? "" : "fade"}" style="${v.full ? "height:100%" : ""}">${v.body}</div></div>
    ${v.foot ? `<div class="foot">${v.foot}</div>` : ""}</div>${menu()}`;
  if (sameScreen) { const m = document.querySelector(".main"); if (m) m.scrollTop = scroll; }
  app.dataset.page = S.page;
}
setRender(render);

// ---------------------------------------------------------------- shell actions
ACTIONS.go = el => {
  const p = el.dataset.p as Page;
  if (!reachable(p)) return;
  if (S.page === "choose") syncManual();
  go(p);
  if (p === "usb" && !S.drivesLoaded) loadDrives();
  if (p === "help") loadJournal();
  if (p === "ports") { loadPorts(); clearInterval(PORTS.timer); PORTS.timer = window.setInterval(() => { if (S.page === "ports") loadPorts(); else clearInterval(PORTS.timer); }, 2000); }
  if (p === "settings") invoke("app_info").then(i => { S.info = i as never; render(); }).catch(() => {});
};
ACTIONS.hist_back = () => { if (S.page === "choose") syncManual(); back(); };
ACTIONS.hist_fwd = () => { if (S.page === "choose") syncManual(); forward(); };
ACTIONS.langmenu = () => { S.menu = S.menu ? "" : "lang"; render(); };
ACTIONS.lang = async el => {
  setLang(el.dataset.l as Lang); S.menu = "";
  if (S.built) { try { S.bios = await invoke<string[]>("bios_list", { lang: lang() }); } catch { /* ignore */ } }
  render();
};
ACTIONS.bgdir = () => openPath(S.bg.dir);
ACTIONS.win = async el => {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const w = getCurrentWindow();
  const a = el.dataset.w;
  if (a === "min") w.minimize(); else if (a === "max") w.toggleMaximize(); else w.close();
};

app.addEventListener("click", ev => {
  const el = (ev.target as HTMLElement).closest<HTMLElement>("[data-act]");
  if (!el) { if (S.menu) { S.menu = ""; render(); } return; }
  if ((el as HTMLButtonElement).disabled) return;
  const a = el.dataset.act!;
  if (a !== "langmenu" && a !== "lang" && S.menu) S.menu = "";
  ACTIONS[a]?.(el, ev);
});
app.addEventListener("keydown", ev => {
  if (ev.key === "Escape" && S.menu) { S.menu = ""; render(); }
  if (ev.altKey && ev.key === "ArrowLeft") ACTIONS.hist_back(app, ev);
  if (ev.altKey && ev.key === "ArrowRight") ACTIONS.hist_fwd(app, ev);
});

// ---------------------------------------------------------------- boot
(async () => {
  document.body.insertAdjacentHTML("afterbegin", ICONS);
  document.documentElement.lang = lang();
  await bridge();
  // Window-side failures go into the same journal as the backend's
  const note = (text: string) => { void invoke("log_note", { what: "ui", text }).catch(() => {}); };
  window.addEventListener("error", e => note(`${e.message} @ ${e.filename}:${e.lineno}`));
  window.addEventListener("unhandledrejection", e => note(`unhandled: ${String(e.reason)}`));
  try { S.os = await invoke<string>("platform"); } catch { /* ignore */ }
  if (isTauri && (screen.availWidth < 1460 || screen.availHeight < 920)) { try { const { getCurrentWindow } = await import("@tauri-apps/api/window"); await getCurrentWindow().maximize(); } catch { /* ignore */ } }
  try { S.bg = await invoke("backgrounds"); } catch { /* ignore */ }
  listen<{ step: number; total: number; message: string }>("build-progress", p => { S.buildStep = Math.min(p.step, p.total); S.buildTotal = p.total; if (S.page === "build") render(); });
  listen<UsbProgress>("usb-progress", p => {
    if (p.phase === "done") return;
    S.usbPhase = p.phase; S.usbMsg = p.message; S.usbDone = p.done; S.usbTotal = p.total; S.usbSpeed = p.speed;
    if (S.page === "usb") render();
  });
  doScan();
})();
