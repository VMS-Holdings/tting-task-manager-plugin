// Pictures drawn for this plugin: signs for the menu and the states, and simple drawings of machines and parts.
const SIGNS = {
  requests: '<path d="M4 13V6a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v7"/><path d="M4 13h4l1.6 3h4.8L16 13h4v5a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2z"/><path d="M12 7v3.2"/>',
  work: '<path d="M9 5H6a1.6 1.6 0 0 0-1.6 1.6v12A1.6 1.6 0 0 0 6 20.200h12a1.600 1.600 0 0 0 1.600-1.600v-12A1.600 1.600 0 0 0 18 5h-3"/><rect x="9" y="3.200" width="6" height="3.600" rx="1"/><path d="m8.500 13.500 2.300 2.300 4.700-4.800"/>',
  assets: '<circle cx="9" cy="14" r="5"/><circle cx="9" cy="14" r="1.600"/><path d="M9 6.500V9M9 19v2M1.800 14H4M14 14h2.200M3.900 8.900l1.600 1.600M12.500 17.500l1.600 1.600"/><path d="M15 3.500h6v6"/><path d="M21 3.500 15.500 9"/>',
  parts: '<path d="M12 3 20 7.500v9L12 21l-8-4.500v-9z"/><path d="m4 7.500 8 4.500 8-4.500M12 12v9"/>',
  orders: '<path d="M3 4h2.400l2.300 11.200h10.200L20 8H6.300"/><circle cx="9.500" cy="19.300" r="1.400"/><circle cx="16.500" cy="19.300" r="1.400"/>',
  meters: '<path d="M4 17a8.500 8.500 0 1 1 16 0"/><path d="m12 14.500 4-5"/><circle cx="12" cy="15" r="1.500"/><path d="M4 20h16"/>',
  alerts: '<path d="M3 13h3.500l2.300-7 4 12 2.700-8 1.300 3H21"/>',
  reports: '<path d="M4 20V4M4 20h16"/><path d="M8.500 16v-5M12.500 16V7M16.500 16v-7"/>',
  manage: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
  open: '<rect x="5" y="10.500" width="14" height="9.500" rx="2"/><path d="M8 10.500V8a4 4 0 0 1 7.600-1.800"/>',
  hold: '<circle cx="12" cy="12" r="8.500"/><path d="M10 9v6M14 9v6"/>',
  doing: '<path d="M20 12a8 8 0 1 1-2.500-5.800"/><path d="M20 3.500V8h-4.500"/>',
  done: '<path d="m5 12.500 4.500 4.500L19 7.500"/>',
  pending: '<circle cx="12" cy="12" r="8.500"/><path d="M12 7.500V12l3 2"/>',
  late: '<circle cx="12" cy="12" r="8.500"/><path d="M12 7.500V12.500M12 16v.1"/>',
  plus: '<path d="M12 5v14M5 12h14"/>', minus: '<path d="M5 12h14"/>', x: '<path d="M18 6 6 18M6 6l12 12"/>',
  search: '<circle cx="11" cy="11" r="6.500"/><path d="m20 20-4.300-4.300"/>', down: '<path d="m6 9 6 6 6-6"/>', right: '<path d="m9 6 6 6-6 6"/>', left: '<path d="m15 6-6 6 6 6"/>',
  more: '<circle cx="12" cy="5.500" r=".9"/><circle cx="12" cy="12" r=".9"/><circle cx="12" cy="18.500" r=".9"/>',
  edit: '<path d="M4 20h4L19 9l-4-4L4 16z"/><path d="m13 7 4 4"/>', copy: '<rect x="8.500" y="8.500" width="11.500" height="11.500" rx="2"/><path d="M15.500 8.500V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v7.500a2 2 0 0 0 2 2h2.500"/>',
  trash: '<path d="M4 7h16M9.500 7V4.500h5V7M6 7l1 13h10l1-13M10 11v5.500M14 11v5.500"/>', comment: '<path d="M4 5h16v11.500h-8.500L7 20v-3.500H4z"/>',
  clip: '<path d="m19.500 11.500-7.800 7.800a4.700 4.700 0 0 1-6.600-6.600l8-8a3.100 3.100 0 0 1 4.400 4.400l-7.900 7.900a1.500 1.500 0 0 1-2.200-2.200l7-7"/>', ai: '<path d="M11 4l1.800 5.200L18 11l-5.200 1.800L11 18l-1.800-5.200L4 11l5.200-1.800z"/><path d="M18.500 15.500v4M16.500 17.500h4"/>',
  out: '<path d="M12 4v10.500M7.500 10.500 12 15l4.500-4.500M5 19.500h14"/>', in: '<path d="M12 15V4.500M7.500 9 12 4.500 16.500 9M5 19.500h14"/>', pin: '<path d="M12 21s-6.500-5.700-6.500-11a6.500 6.500 0 0 1 13 0c0 5.300-6.500 11-6.500 11z"/><circle cx="12" cy="10" r="2.300"/>',
  person: '<circle cx="12" cy="8" r="3.700"/><path d="M4.500 20a7.500 7.500 0 0 1 15 0"/>', clock: '<circle cx="12" cy="12" r="8.500"/><path d="M12 7v5l3.500 2"/>', calendar: '<rect x="4" y="5.500" width="16" height="14.500" rx="2"/><path d="M4 10h16M8.500 3.500v4M15.500 3.500v4"/>',
  list: '<rect x="3.500" y="4.500" width="7" height="15" rx="1.500"/><path d="M14 6.500h6.500M14 12h6.500M14 17.500h6.500"/>', table: '<rect x="3.500" y="5" width="17" height="14" rx="1.500"/><path d="M3.500 10h17M9.500 5v14"/>', filter: '<path d="M4 6h16M7 12h10M10 18h4"/>',
  low: '<path d="M12 5v13M6.500 12.500 12 18l5.500-5.500"/>', eye: '<path d="M2.500 12S6 5.500 12 5.500 21.500 12 21.500 12 18 18.500 12 18.500 2.500 12 2.500 12z"/><circle cx="12" cy="12" r="2.700"/>', warn: '<path d="M12 4 21 19.500H3z"/><path d="M12 10v4.500M12 17v.1"/>',
  qr: '<rect x="4" y="4" width="6" height="6" rx="1"/><rect x="14" y="4" width="6" height="6" rx="1"/><rect x="4" y="14" width="6" height="6" rx="1"/><path d="M14 14h2.500v2.500M20 14v2.500M14 20h2.500M20 20v-.1"/>', undo: '<path d="M4 9h10.500a5.500 5.500 0 0 1 0 11H8"/><path d="M8 5 4 9l4 4"/>', stop: '<circle cx="12" cy="12" r="8.500"/><rect x="9" y="9" width="6" height="6" rx="1"/>',
  zoom: '<circle cx="11" cy="11" r="6.500"/><path d="m20 20-4.300-4.300M8.500 11h5M11 8.500v5"/>', file: '<path d="M6 3.500h8l4.500 4.500v12.500H6z"/><path d="M14 3.500V8h4.500"/>', drag: '<path d="M9 6v.1M15 6v.1M9 12v.1M15 12v.1M9 18v.1M15 18v.1"/>',
}
/* `f` fills a face in the lighter colour. */
const tint = (d) => `<path d="${d}" fill="var(--art-fill)" stroke="none"/>`
const DRAWINGS = {
  motor: tint('M9 13h18v14H9z') + '<rect x="9" y="13" width="18" height="14" rx="2"/><path d="M13 13v14M17 13v14M21 13v14M27 17h3v6h-3M30 20h4M12 27v3h12v-3M14 13v-3h7v3"/>',
  pump: tint('M17 12a9 9 0 1 0 .1 0z') + '<circle cx="17" cy="21" r="9"/><path d="M17 12h15v6h-6.500"/><path d="M17 21c0-3 2-5 5-5M17 21c3 0 5 2 5 5M17 21c0 3-2 5-5 5M17 21c-3 0-5-2-5-5"/><path d="M10 32h14"/>',
  conveyor: tint('M10 18h20v8H10z') + '<rect x="5" y="18" width="30" height="8" rx="4"/><circle cx="9.500" cy="22" r="1.500"/><circle cx="20" cy="22" r="1.500"/><circle cx="30.500" cy="22" r="1.500"/><path d="M10 26v6M30 26v6"/><rect x="14" y="9" width="10" height="9" rx="1"/><path d="M19 9v3"/>',
  compressor: tint('M8 19h24v9H8z') + '<rect x="6" y="19" width="28" height="10" rx="5"/><path d="M11 29v3M29 29v3"/><rect x="10" y="10" width="9" height="9" rx="1.500"/><path d="M12.500 13h4M12.500 16h4M19 14h6v5"/><circle cx="28" cy="13" r="2.500"/><path d="M28 15.500V19"/>',
  forklift: tint('M8 19h13v8H8z') + '<path d="M8 27v-8h6l2-9h7l3 13v4"/><path d="M8 27h2M17 27h5"/><circle cx="13.500" cy="28" r="3"/><circle cx="24.500" cy="28.500" r="2.500"/><path d="M29 8v22h6"/>',
  press: tint('M12 15h16v6H12z') + '<path d="M9 33V7h22v26M7 33h26"/><path d="M17 7v8M23 7v8"/><rect x="12" y="15" width="16" height="6" rx="1"/><path d="M14 29h12M20 21v3"/>',
  tool: tint('m11 25 4 4 11-11-4-4z') + '<path d="M29 8.500a7 7 0 0 0-8.500 8.800L9.500 28.200a2.700 2.700 0 0 0 3.800 3.800l11-11A7 7 0 0 0 33 12.500l-4.500 4.300-4-1-1-4z"/>',
  belt: '<path d="M12 11h16a8.500 8.500 0 0 1 0 18H12a8.500 8.500 0 0 1 0-18z" fill="var(--art-fill)"/><path d="M12 15h16a4.500 4.500 0 0 1 0 10H12a4.500 4.500 0 0 1 0-10z" fill="var(--art)"/><path d="M14 11v4M19 11v4M24 11v4M14 25v4M19 25v4M24 25v4"/>',
  bolt: tint('M11 10h10l4 5-4 5H11l-4-5z') + '<path d="M11 9h10l4 5.500-4 5.500H11l-4-5.500z"/><circle cx="16" cy="14.500" r="2.500"/><path d="M20.500 20 30 31.500l3-2.500-8-9.500M24 24l3-2.500M27 27.500l3-2.500"/>',
  filter: tint('M12 11h16v18H12z') + '<rect x="12" y="11" width="16" height="18" rx="1.500"/><path d="M15.500 11v18M19 11v18M22.500 11v18M10 8h20v3H10zM10 29h20v3H10z"/>',
  bearing: '<circle cx="20" cy="20" r="12.500" fill="var(--art-fill)"/><circle cx="20" cy="20" r="5"  fill="var(--art)"/><circle cx="20" cy="11.300" r="2.200" fill="var(--art)"/><circle cx="28.300" cy="17.500" r="2.200" fill="var(--art)"/><circle cx="25.200" cy="27" r="2.200" fill="var(--art)"/><circle cx="14.800" cy="27" r="2.200" fill="var(--art)"/><circle cx="11.700" cy="17.500" r="2.200" fill="var(--art)"/>',
  oil: tint('M12 19h16v11H12z') + '<path d="M12 32V15l5-5h8v5l3 3v14z"/><path d="M17 10V7h6v3"/><path d="M20 19.500s-3.200 3.600-3.200 5.700a3.200 3.200 0 0 0 6.400 0c0-2.100-3.200-5.700-3.200-5.700z" fill="var(--art)"/>',
  sensor: tint('M11 13h13v14H11z') + '<rect x="11" y="13" width="13" height="14" rx="2"/><circle cx="17.500" cy="20" r="3.500"/><path d="M24 20h4c3 0 2 6 6 6M28 11a8 8 0 0 1 4 4M29.500 7.500a12 12 0 0 1 6 6"/>',
  request: '<path d="M10 11h20v14h-9l-6 5v-5h-5z" fill="var(--art-fill)"/><path d="M20 14.500v4.500M20 21.800v.1"/>',
  other: tint('M10 14h20v16H10z') + '<path d="M9 14h22v16H9z"/><path d="M9 14l4-5h14l4 5M17 14v5h6v-5"/>',
}
/** A sign in the colour of the text around it. */
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.700" stroke-linecap="round" stroke-linejoin="round">${SIGNS[name] ?? SIGNS.file}</svg>`
  return span
}
/** The drawing of a machine or a part. `shape`: round for a request, soft for a part. */
function art(name, shape = '') {
  const span = h('span', { class: 'art ' + shape, 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="100%" height="100%" viewBox="0 0 40 40" fill="none" stroke="currentColor" stroke-width="1.500" stroke-linecap="round" stroke-linejoin="round">${DRAWINGS[name] ?? DRAWINGS.other}</svg>`
  return span
}
