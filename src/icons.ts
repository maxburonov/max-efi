// SVG sprite (original line icons). ic("cpu") → <svg><use href="#i-cpu"/></svg>
export const ic = (n: string, cls = "") => `<svg class="${cls}"><use href="#i-${n}"/></svg>`;

const L = 'fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"';
const W = 'fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"';

export const ICONS = `<svg width="0" height="0" style="position:absolute" aria-hidden="true"><defs>
<symbol id="i-scan" viewBox="0 0 24 24" ${L}><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></symbol>
<symbol id="i-mac" viewBox="0 0 24 24" ${L}><rect x="3" y="4" width="18" height="12" rx="2"/><path d="M9 20h6M12 16v4"/></symbol>
<symbol id="i-box" viewBox="0 0 24 24" ${L}><path d="M21 8l-9-5-9 5 9 5 9-5z"/><path d="M3 8v8l9 5 9-5V8M12 13v8"/></symbol>
<symbol id="i-usb" viewBox="0 0 24 24" ${L}><rect x="7" y="9" width="10" height="13" rx="2.5"/><path d="M9 9V3h6v6M11 6h.01M13 6h.01"/></symbol>
<symbol id="i-check" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="3.5" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7.5"/></symbol>
<symbol id="i-xmark" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="3.5" stroke-linecap="round"><path d="M7 7l10 10M17 7L7 17"/></symbol>
<symbol id="i-cpu" viewBox="0 0 24 24" ${W}><rect x="6" y="6" width="12" height="12" rx="2"/><rect x="9.5" y="9.5" width="5" height="5" rx="1"/><path d="M9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3"/></symbol>
<symbol id="i-gpu" viewBox="0 0 24 24" ${W}><rect x="2" y="6" width="20" height="11" rx="2"/><circle cx="9" cy="11.5" r="2.5"/><circle cx="16" cy="11.5" r="2.5"/><path d="M5 17v3"/></symbol>
<symbol id="i-sound" viewBox="0 0 24 24" ${W}><path d="M4 10v4h4l5 4V6L8 10H4z"/><path d="M16.5 8.5a5 5 0 0 1 0 7M19 6a8.5 8.5 0 0 1 0 12"/></symbol>
<symbol id="i-net" viewBox="0 0 24 24" ${W}><rect x="4" y="9" width="16" height="11" rx="2"/><path d="M8 9V5h8v4M9 13v3M12 13v3M15 13v3"/></symbol>
<symbol id="i-wifi" viewBox="0 0 24 24" ${W}><path d="M2.5 9a14 14 0 0 1 19 0M5.5 12.5a9.5 9.5 0 0 1 13 0M8.8 16a4.8 4.8 0 0 1 6.4 0"/><circle cx="12" cy="19.3" r="1" fill="#fff"/></symbol>
<symbol id="i-bt" viewBox="0 0 24 24" ${W}><path d="M7 7l10 10-5 4V3l5 4L7 17"/></symbol>
<symbol id="i-disk" viewBox="0 0 24 24" ${W}><rect x="3" y="5" width="18" height="14" rx="2.5"/><circle cx="16.5" cy="12" r="1.3" fill="#fff"/><path d="M6.5 9h5M6.5 12h5M6.5 15h5"/></symbol>
<symbol id="i-ram" viewBox="0 0 24 24" ${W}><rect x="2" y="7" width="20" height="9" rx="1.5"/><path d="M6 10v3M10 10v3M14 10v3M18 10v3M5 16v2M19 16v2"/></symbol>
<symbol id="i-board" viewBox="0 0 24 24" ${W}><rect x="3" y="3" width="18" height="18" rx="2.5"/><rect x="7" y="7" width="6" height="6" rx="1"/><path d="M16 7h2M16 10h2M7 16h10"/></symbol>
<symbol id="i-chip" viewBox="0 0 24 24" ${W}><rect x="5" y="5" width="14" height="14" rx="2"/><path d="M9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3"/></symbol>
<symbol id="i-folder" viewBox="0 0 24 24" fill="#5AC8FA"><path d="M3 6.5A1.5 1.5 0 0 1 4.5 5h4.2l2 2H19.5A1.5 1.5 0 0 1 21 8.5v9A1.5 1.5 0 0 1 19.5 19h-15A1.5 1.5 0 0 1 3 17.5z"/></symbol>
<symbol id="i-file" viewBox="0 0 24 24" fill="none" stroke="#A1A1A6" stroke-width="1.6"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/></symbol>
<symbol id="i-stick" viewBox="0 0 24 24" ${W}><rect x="7" y="9" width="10" height="13" rx="2.5"/><path d="M9 9V3h6v6"/><path d="M11 5.5h.01M13 5.5h.01"/></symbol>
<symbol id="i-wmin" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1"><path d="M0 5h10"/></symbol>
<symbol id="i-wmax" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1"><rect x=".5" y=".5" width="9" height="9"/></symbol>
<symbol id="i-wclose" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1"><path d="M0 0l10 10M10 0L0 10"/></symbol>
</defs></svg>`;
