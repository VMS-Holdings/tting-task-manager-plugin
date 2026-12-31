// Icons drawn for this plugin on a 24 grid.
const ICONS = {
  box: '<path d="M4 9h16v10a1.500 1.500 0 0 1-1.500 1.500h-13A1.500 1.500 0 0 1 4 19z"/><path d="M4 9l2-5h12l2 5M9.500 13h5"/>',
  in: '<path d="M12 4v11M7.500 10.500 12 15l4.500-4.500M4.500 19.500h15"/>',
  out: '<path d="M12 15V4M7.500 8.500 12 4l4.500 4.500M4.500 19.500h15"/>',
  adjust: '<path d="M8 19V5M4.500 8.500 8 5l3.500 3.500M16 5v14M12.500 15.500 16 19l3.500-3.500"/>',
  history: '<path d="M4.500 12a7.500 7.500 0 1 0 2.300-5.400L4.500 9M4.500 4.500V9H9M12 8v4.500l3 1.700"/>',
  bell: '<path d="M6.500 16.500V11a5.500 5.500 0 0 1 11 0v5.500l1.500 1.500H5zM10 20.500h4"/>',
  chart: '<path d="M4.500 4.500v15h15M9 16v-5M13 16V8M17 16v-3"/>',
  data: '<rect x="4.500" y="4" width="15" height="16" rx="2"/><path d="M4.500 9.300h15M4.500 14.700h15M8 6.700h.01M8 12h.01M8 17.300h.01"/>',
  plus: '<path d="M12 5v14M5 12h14"/>', minus: '<path d="M5 12h14"/>',
  x: '<path d="M6.500 6.500l11 11M17.500 6.500l-11 11"/>',
  check: '<path d="M5 12.500l4.500 4.500L19 7.500"/>',
  left: '<path d="M14.500 6l-6 6 6 6"/>', right: '<path d="M9.500 6l6 6-6 6"/>',
  down: '<path d="M6 9.500l6 6 6-6"/>', up: '<path d="M6 14.500l6-6 6 6"/>',
  search: '<circle cx="11" cy="11" r="6"/><path d="M15.500 15.500 20 20"/>',
  sort: '<path d="M8 5v14M4.500 15.500 8 19l3.500-3.500M14 7h6M14 12h4.500M14 17h3"/>',
  more: '<path d="M6 12h.01M12 12h.01M18 12h.01" stroke-width="2.800"/>',
  edit: '<path d="M5 19l1-4L16 5l3 3L9 18zM14 7l3 3"/>',
  trash: '<path d="M5 7h14M9.500 7V4.500h5V7M7 7l.8 12.500h8.400L17 7M10.300 11v5M13.700 11v5"/>',
  calendar: '<rect x="4.500" y="6" width="15" height="13.500" rx="2"/><path d="M4.500 10.500h15M8.500 3.500V7M15.500 3.500V7"/>',
  list: '<path d="M9 6.500h10.500M9 12h10.500M9 17.500h10.500M4.800 6.500h.01M4.800 12h.01M4.800 17.500h.01" />',
  sheet: '<rect x="4.500" y="4.500" width="15" height="15" rx="2"/><path d="M4.500 9.500h15M4.500 14.500h15M10 9.500v10"/>',
  scan: '<path d="M4 8V5.500A1.500 1.500 0 0 1 5.500 4H8M16 4h2.500A1.500 1.500 0 0 1 20 5.500V8M20 16v2.500a1.500 1.500 0 0 1-1.500 1.500H16M8 20H5.500A1.500 1.500 0 0 1 4 18.500V16M8 9v6M11 9v6M13.500 9v6M16 9v6"/>',
  spark: '<path d="M11 4.500c.7 4.300 2.200 5.800 6.500 6.500-4.300.7-5.800 2.200-6.500 6.500-.7-4.300-2.200-5.800-6.500-6.500 4.300-.7 5.800-2.200 6.500-6.500zM18.500 15.500c.3 1.700.8 2.200 2.500 2.500-1.700.3-2.200.8-2.500 2.500-.3-1.700-.8-2.200-2.500-2.500 1.700-.3 2.200-.8 2.500-2.500z"/>',
  clip: '<path d="M18.500 11.500l-6.700 6.700a4 4 0 0 1-5.700-5.700l7-7a2.700 2.700 0 0 1 3.800 3.800l-6.900 6.900a1.300 1.300 0 0 1-1.900-1.900l6.200-6.200"/>',
  info: '<circle cx="12" cy="12" r="8"/><path d="M12 11v5M12 8h.01"/>',
  level: '<path d="M4.500 12h15M12 3.500v5M9.500 6 12 8.500 14.500 6M12 20.500v-5M9.500 18l2.500-2.500 2.500 2.500"/>',
  download: '<path d="M12 4v11M7.500 10.500 12 15l4.500-4.500M4.500 16v3.500h15V16"/>',
  upload: '<path d="M12 15V4M7.500 8.500 12 4l4.500 4.500M4.500 16v3.500h15V16"/>',
  grip: '<path d="M9 6h.01M9 12h.01M9 18h.01M15 6h.01M15 12h.01M15 18h.01" stroke-width="2.500"/>',
  filter: '<path d="M4.500 6h15M7.500 12h9M10.500 18h3"/>',
  columns: '<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M9.300 5v14M14.700 5v14"/>',
  user: '<circle cx="12" cy="8.500" r="3.500"/><path d="M5 19.500c.7-4 3.300-5.500 7-5.500s6.300 1.500 7 5.500"/>',
  tag: '<path d="M4.500 12.500v-8h8l7 7-8 8zM8.500 8.500h.01"/>',
  ask: '<path d="M8.500 9a3.500 3.500 0 1 1 5 3.200c-1 .5-1.500 1.100-1.500 2.300M12 18h.01" stroke-width="2.300"/>',
  risk: '<path d="M12 6.500v7M12 17.500h.01" stroke-width="2.500"/>',
  undo: '<path d="M8.500 5 4.500 9l4 4M4.500 9H14a5 5 0 0 1 0 10h-4"/>',
  photo: '<rect x="4" y="5" width="16" height="14" rx="2"/><circle cx="9" cy="10" r="1.500"/><path d="M4.500 17l5-4.500 3 2.500 3-3 4 4"/>',
}
/** Kinds of a record: which icon stands for it. The color comes from the class of the same name. */
const KINDS = ['in', 'out', 'adjust']
function svg(name, size = 18, weight = 1.7) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${weight}" stroke-linecap="round" stroke-linejoin="round">${ICONS[name] ?? ''}</svg>`
  return span
}
const kindIcon = (kind, off = false) => h('span', { class: `kind ${off ? 'off' : kind}` }, svg(kind, 18, 2))
