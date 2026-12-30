// Line icons (own drawings). ic("cpu") → <svg class="i"><use href="#i-cpu"/></svg>
export const ic = (n: string, cls = "") => `<svg class="i ${cls}"><use href="#i-${n}"/></svg>`;

const S = 'fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"';
const sym = (id: string, body: string, vb = "0 0 24 24", attrs = S) => `<symbol id="i-${id}" viewBox="${vb}" ${attrs}>${body}</symbol>`;

export const ICONS = `<svg width="0" height="0" style="position:absolute" aria-hidden="true"><defs>
${sym("check", '<path d="M5 12.5l4.5 4.5L19 7.5"/>', "0 0 24 24", 'fill="none" stroke="currentColor" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"')}
${sym("xmark", '<path d="M7 7l10 10M17 7L7 17"/>', "0 0 24 24", 'fill="none" stroke="currentColor" stroke-width="3.2" stroke-linecap="round"')}
${sym("scan", '<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/>')}
${sym("layers", '<path d="M12 3l9 5-9 5-9-5z"/><path d="M3 13l9 5 9-5"/>')}
${sym("hammer", '<path d="M14 6l4 4M4 20l9-9M12 4l3-1 6 6-1 3-3-3-2 2-4-4 2-2z"/>')}
${sym("usb", '<rect x="7" y="9" width="10" height="13" rx="2.5"/><path d="M9 9V3h6v6M11 6h.01M13 6h.01"/>')}
${sym("down", '<path d="M12 4v11M7 10l5 5 5-5M4 20h16"/>')}
${sym("circk", '<circle cx="12" cy="12" r="9"/><path d="M8 12.5l3 3 5-6"/>')}
${sym("book", '<path d="M3 5c3-1 6-1 9 1 3-2 6-2 9-1v14c-3-1-6-1-9 1-3-2-6-2-9-1z"/><path d="M12 6v14"/>')}
${sym("doc", '<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5M9 13h6M9 17h6"/>')}
${sym("help", '<circle cx="12" cy="12" r="9"/><path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.6.3-1 .9-1 1.6V14"/><path d="M12 17.2v.3"/>')}
${sym("gear", '<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1"/>')}
${sym("back", '<path d="M15 5l-7 7 7 7"/>')}
${sym("fwd", '<path d="M9 5l7 7-7 7"/>')}
${sym("refresh", '<path d="M20 11a8 8 0 1 0-2.3 5.7"/><path d="M20 4v7h-7"/>')}
${sym("cpu", '<rect x="6" y="6" width="12" height="12" rx="2"/><rect x="9.5" y="9.5" width="5" height="5" rx="1"/><path d="M9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3"/>')}
${sym("gpu", '<rect x="2" y="6" width="20" height="11" rx="2"/><circle cx="9" cy="11.5" r="2.5"/><circle cx="16" cy="11.5" r="2.5"/><path d="M5 17v3"/>')}
${sym("drive", '<rect x="3" y="6" width="18" height="12" rx="3"/><path d="M3 12h18M7 15h.01"/>')}
${sym("sound", '<path d="M4 10v4h4l5 4V6L8 10H4z"/><path d="M16.5 8.5a5 5 0 0 1 0 7M19 6a8.5 8.5 0 0 1 0 12"/>')}
${sym("net", '<rect x="4" y="9" width="16" height="11" rx="2"/><path d="M8 9V5h8v4M9 13v3M12 13v3M15 13v3"/>')}
${sym("wifi", '<path d="M2.5 9a14 14 0 0 1 19 0M5.5 12.5a9.5 9.5 0 0 1 13 0M8.8 16a4.8 4.8 0 0 1 6.4 0"/><path d="M12 19.3h.01"/>')}
${sym("bt", '<path d="M7 7l10 10-5 4V3l5 4L7 17"/>')}
${sym("ram", '<rect x="2" y="7" width="20" height="9" rx="1.5"/><path d="M6 10v3M10 10v3M14 10v3M18 10v3M5 16v2M19 16v2"/>')}
${sym("board", '<rect x="3" y="3" width="18" height="18" rx="2.5"/><rect x="7" y="7" width="6" height="6" rx="1"/><path d="M16 7h2M16 10h2M7 16h10"/>')}
${sym("chip", '<rect x="5" y="5" width="14" height="14" rx="2"/><path d="M9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3"/>')}
${sym("usbp", '<path d="M12 3v14M8 7l4-4 4 4M7 12h3M14 10h3"/><circle cx="12" cy="19" r="2"/>')}
${sym("info", '<circle cx="12" cy="12" r="9"/><path d="M12 11v6M12 7.5v.5"/>')}
${sym("warn", '<path d="M12 3.5l9.5 16.5h-19z"/><path d="M12 10v4.5M12 17.2v.3"/>')}
${sym("shield", '<path d="M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z"/><path d="M8.5 12l2.5 2.5 4.5-5"/>')}
${sym("lock", '<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>')}
${sym("dl", '<circle cx="12" cy="12" r="9"/><path d="M12 7v9M8 12l4 4 4-4"/>')}
${sym("folder", '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>')}
${sym("copy", '<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/>')}
${sym("link", '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>')}
${sym("globe", '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3.5 3 14.5 0 18M12 3c-3 3.5-3 14.5 0 18"/>')}
${sym("image", '<rect x="3" y="5" width="18" height="14" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="M21 16l-5-5-8 8"/>')}
${sym("trash", '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>')}
${sym("key", '<circle cx="8" cy="14" r="4"/><path d="M11 11l9-9M16 6l3 3"/>')}
${sym("patch", '<rect x="4" y="4" width="16" height="16" rx="4" transform="rotate(45 12 12)"/><path d="M10 10h.01M14 14h.01M10 14h.01M14 10h.01"/>')}
${sym("wmin", '<path d="M0 5h10"/>', "0 0 10 10", 'fill="none" stroke="currentColor" stroke-width="1"')}
${sym("wmax", '<rect x=".5" y=".5" width="9" height="9"/>', "0 0 10 10", 'fill="none" stroke="currentColor" stroke-width="1"')}
${sym("wclose", '<path d="M0 0l10 10M10 0L0 10"/>', "0 0 10 10", 'fill="none" stroke="currentColor" stroke-width="1"')}
</defs></svg>`;
