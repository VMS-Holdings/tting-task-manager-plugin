// Drawn for this plugin: 24x24, one line.
const ICONS = {
  eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12Z"/><circle cx="12" cy="12" r="2.8"/>', link: '<path d="M9.5 14.5 14.5 9.500M8 11l-2.5 2.500a3.9 3.9 0 0 0 5.5 5.500L13.5 16.500M16 13l2.5-2.500A3.9 3.9 0 0 0 13 5L10.5 7.5"/>', lock: '<rect x="5" y="10.5" width="14" height="10" rx="2"/><path d="M8 10.500V8a4 4 0 0 1 8 0v2.5"/>',
  check: '<path d="M5 3h9l5 5v5"/><path d="M5 3v18h6"/><path d="M8.5 9h4M8.5 13h2.5"/><circle cx="15.5" cy="16.5" r="3.5"/><path d="m18.2 19.2 2.8 2.8"/>',
  spend: '<path d="M6 2.5v19l2.2-1.6 2.3 1.6 2.3-1.6 2.3 1.6 2.4-1.6V2.5"/><path d="M9 7.5h6M9 11.5h6M12.5 15.5H15"/><path d="M4 2.5h15.5"/>',
  bulk: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9.5h18M3 14.7h18M9 4v16"/>',
  budget: '<path d="M4 20V9M10 20V4M16 20v-8M21 20H3"/><path d="M20 7.5 16 4l-3 2"/>',
  fix: '<path d="M4 5h16v11H10l-4.5 4V16H4z"/><path d="m9 10.5 2.2 2.2L15.5 8.5"/>',
  report: '<path d="M5 3h14v18H5z"/><path d="M8.5 7.5h7M8.5 11.5h2M13.5 11.5h2M8.5 15.5h2M13.5 15.5h2"/>',
  rules: '<path d="M4 6h9M17 6h3M4 12h3M11 12h9M4 18h11M19 18h1"/><circle cx="15" cy="6" r="2"/><circle cx="9" cy="12" r="2"/><circle cx="17" cy="18" r="2"/>',
  dup: '<rect x="3.5" y="7.5" width="11" height="13" rx="1.5"/><path d="M9.5 7.5v-4h11v13h-6"/>',
  missing: '<path d="M6 3h8l4 4v4M6 3v18h5"/><path d="M15 16.5h5M17.5 14v5" transform="rotate(45 17.5 16.5)"/>',
  period: '<rect x="3.5" y="5" width="17" height="15.5" rx="2"/><path d="M3.5 10h17M8 2.8V7M16 2.8V7M9 15h6"/>',
  money: '<circle cx="12" cy="12" r="8.7"/><path d="m7.5 9 2.2 6.5L12 9.5l2.3 6L16.5 9M6.8 12h10.4"/>',
  vendor: '<path d="M4 10v10h16V10"/><path d="M3 10 5 4h14l2 6a3 3 0 0 1-6 0 3 3 0 0 1-6 0 3 3 0 0 1-6 0Z"/>',
  warn: '<path d="M12 3.8 2.8 19.500h18.400z"/><path d="M12 10v4.500M12 17v.2"/>',
  stop: '<circle cx="12" cy="12" r="8.7"/><path d="M12 7.500v5.500M12 16.300v.2"/>',
  ask: '<circle cx="12" cy="12" r="8.7"/><path d="M9.7 9.500a2.4 2.4 0 1 1 3.4 2.200c-.8.4-1.1.9-1.1 1.800M12 16.500v.2"/>',
  ok: '<circle cx="12" cy="12" r="8.7"/><path d="m8.3 12.2 2.6 2.6 4.9-5.2"/>',
  down: '<path d="m6 9.5 6 6 6-6"/>', right: '<path d="m9.5 6 6 6-6 6"/>', left: '<path d="m14.5 6-6 6 6 6"/>',
  x: '<path d="M6 6l12 12M18 6 6 18"/>', plus: '<path d="M12 5v14M5 12h14"/>', tick: '<path d="m5 12.5 4.5 4.500L19 7.5"/>',
  search: '<circle cx="10.5" cy="10.5" r="6.5"/><path d="m15.5 15.5 5 5"/>', filter: '<path d="M4 6h16M7 12h10M10 18h4"/>',
  save: '<path d="M12 4v11M7.5 11 12 15.5 16.5 11M4.5 19.500h15"/>', up: '<path d="M12 16V5M7.5 9 12 4.5 16.5 9M4.5 19.500h15"/>',
  clip: '<path d="m20 11.5-8 8a5 5 0 0 1-7.1-7.100l8.3-8.300a3.3 3.3 0 0 1 4.7 4.700l-8.2 8.200a1.7 1.7 0 0 1-2.4-2.400l7.3-7.3"/>',
  spark: '<path d="M11 4c.8 4.6 2.4 6.2 7 7-4.6.8-6.2 2.4-7 7-.8-4.6-2.4-6.2-7-7 4.6-.8 6.2-2.4 7-7Z"/><path d="M19 16.500v4M17 18.500h4"/>',
  tax: '<path d="M5 3h14v18H5z"/><path d="M5 8h14M9 12h6M9 16h4"/>', card: '<rect x="2.5" y="5.5" width="19" height="13" rx="2"/><path d="M2.5 10h19M6 15h4"/>', paper: '<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/>',
  trash: '<path d="M4.5 7h15M9 7V4.500h6V7M6.5 7l1 13h9l1-13M10 11v5.500M14 11v5.5"/>', back: '<path d="M9 7 4 12l5 5"/><path d="M4 12h10a5.5 5.5 0 0 1 5.5 5.500V19"/>', list: '<path d="M4 6h16M4 12h16M4 18h10"/>',
}
function svg(name, size = 18, weight = 1.7) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${weight}" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const drawn = (code) => { const span = h('span', { class: 'ico', 'aria-hidden': 'true' }); span.innerHTML = code; return span }
const MARK = `<svg width="26" height="30" viewBox="0 0 26 30" aria-hidden="true"><path d="M2 1.500h17v24l-2.8-2-2.9 2-2.8-2-2.9 2-2.8-2-2.8 2z" fill="#f7f2e4"/><path d="M5.5 7h10M5.5 11h6" stroke="#0f3b39" stroke-width="1.8" stroke-linecap="round"/><circle cx="17" cy="18" r="6" fill="#dc8f12"/><path d="m14.3 18.2 2 2 3.6-4" stroke="#fff" stroke-width="1.9" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>`
const RECEIPT = `<svg width="150" height="120" viewBox="0 0 150 120" aria-hidden="true"><path d="M34 104h84" stroke="var(--line)" stroke-width="3" stroke-linecap="round"/><path d="M40 8h52v92l-6.5-5-6.5 5-6.5-5-6.5 5-6.5-5-6.5 5-6.5-5-6.5 5z" fill="var(--panel)" stroke="var(--brand)" stroke-width="2.5" stroke-linejoin="round"/><path d="M50 22h32M50 33h20" stroke="var(--brand-line)" stroke-width="4" stroke-linecap="round"/><path d="M50 48h14M74 48h8M50 60h18M74 60h8" stroke="var(--ink3)" stroke-width="3" stroke-linecap="round"/><path d="M50 75h32" stroke="var(--need-mark)" stroke-width="4" stroke-linecap="round" stroke-dasharray="1 7"/><circle cx="95" cy="66" r="21" fill="var(--need-soft)" stroke="var(--need-mark)" stroke-width="4"/><path d="M95 56v12M95 75v.3" stroke="var(--need)" stroke-width="4.5" stroke-linecap="round"/><path d="m111 82 16 16" stroke="var(--need-mark)" stroke-width="7" stroke-linecap="round"/></svg>`
