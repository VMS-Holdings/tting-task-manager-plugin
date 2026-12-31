// What the screens share: pictures of buttons, messages, menus, windows over the screen, slides as pictures, files and long work.
/** The answer of `start`. main.js reads it before any screen opens. */
let START = null
/** The screens by the first word of their place. main.js says what each one has. */
const SCREENS = {}
/** Where the person is, and whether the app shows the plugin. */
const U = { place: null, active: true }

// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14M12 5v14"/>', minus: '<path d="M5 12h14"/>', x: '<path d="M18 6 6 18M6 6l12 12"/>', check: '<path d="M20 6 9 17l-5-5"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/>', more: '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>',
  star: '<path d="m12 3 2.700 5.800 6.300.8-4.600 4.300 1.200 6.200L12 17l-5.600 3.100 1.200-6.200L3 9.600l6.300-.8z"/>', starred: '<path fill="currentColor" d="m12 3 2.700 5.800 6.300.8-4.600 4.300 1.200 6.200L12 17l-5.600 3.100 1.200-6.200L3 9.600l6.300-.8z"/>',
  grid: '<rect x="4" y="4" width="7" height="7" rx="1"/><rect x="13" y="4" width="7" height="7" rx="1"/><rect x="4" y="13" width="7" height="7" rx="1"/><rect x="13" y="13" width="7" height="7" rx="1"/>',
  list: '<path d="M9 6h11M9 12h11M9 18h11M4 6h.01M4 12h.01M4 18h.01"/>', numbered: '<path d="M10 6h10M10 12h10M10 18h10M4 4h1v5M4 9h2M4 14h2l-2 4h2"/>', todo: '<rect x="3" y="5" width="6" height="6" rx="1"/><path d="m3 17 2 2 4-4M13 6h8M13 12h8M13 18h8"/>',
  back: '<path d="m15 18-6-6 6-6"/>', next: '<path d="m9 18 6-6-6-6"/>', down: '<path d="m6 9 6 6 6-6"/>', up: '<path d="m18 15-6-6-6 6"/>', arrowup: '<path d="M12 19V5M6 11l6-6 6 6"/>', arrowdown: '<path d="M12 5v14M6 13l6 6 6-6"/>',
  undo: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>', redo: '<path d="m15 14 5-5-5-5"/><path d="M20 9H10a6 6 0 0 0 0 12h3"/>',
  spark: '<path d="M12 4l1.800 5.200L19 11l-5.200 1.800L12 18l-1.800-5.200L5 11l5.200-1.800z"/>', theme: '<path d="M12 3a9 9 0 1 0 0 18c1.500 0 2-1 1.500-2.200-.6-1.500.3-2.800 2-2.800H18a3 3 0 0 0 3-3c0-5.500-4-10-9-10z"/><path d="M7.500 11h.01M10.500 7.500h.01M15 7.500h.01"/>',
  out: '<path d="M12 4v11m0 0 4-4m-4 4-4-4M5 20h14"/>', in: '<path d="M12 15V4m0 0 4 4m-4-4L8 8M5 20h14"/>', play: '<path d="M7 5v14l11-7z"/>', stop: '<rect x="6" y="6" width="12" height="12" rx="2"/>',
  bulb: '<path d="M9 18h6M10 21h4M12 3a6 6 0 0 0-4 10.500c.7.7 1 1.500 1 2.500h6c0-1 .3-1.800 1-2.500A6 6 0 0 0 12 3z"/>', shuffle: '<path d="M3 7h4l10 10h4M3 17h4l3-3M14 10l3-3h4M18 4l3 3-3 3M18 14l3 3-3 3"/>',
  grip: '<circle cx="9" cy="6" r="1"/><circle cx="15" cy="6" r="1"/><circle cx="9" cy="12" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="9" cy="18" r="1"/><circle cx="15" cy="18" r="1"/>',
  layout: '<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M12 5v14"/>', ground: '<rect x="4" y="5" width="16" height="14" rx="2"/><path d="m4 16 5-5 5 5 3-3 3 3"/>', slide: '<rect x="3" y="5" width="18" height="13" rx="2"/><path d="M9 21h6"/>',
  copy: '<rect x="8" y="8" width="13" height="13" rx="2"/><path d="M5 16H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h11a1 1 0 0 1 1 1v1"/>', paste: '<rect x="5" y="4" width="14" height="17" rx="2"/><path d="M9 4a3 3 0 0 1 6 0v2H9zM9 12h6M9 16h4"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3M6 7l1 14h10l1-14"/>', restore: '<path d="M3 12a9 9 0 1 0 3-6.700L3 8"/><path d="M3 3v5h5"/>', history: '<path d="M3 12a9 9 0 1 0 3-6.700L3 8"/><path d="M3 3v5h5M12 7v5l3 2"/>',
  pen: '<path d="M12 20h9"/><path d="M16.500 3.500a2.100 2.100 0 0 1 3 3L7 19l-4 1 1-4Z"/>', eye: '<path d="M2 12s3.500-7 10-7 10 7 10 7-3.500 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>', eyeoff: '<path d="M4 4l16 16M10 5.200A10 10 0 0 1 12 5c6.500 0 10 7 10 7a17 17 0 0 1-3 3.800M6.500 6.800A17 17 0 0 0 2 12s3.500 7 10 7a10 10 0 0 0 4.500-1M10 10a3 3 0 0 0 4 4"/>',
  split: '<path d="M4 4h16v5H4zM4 15h16v5H4zM2 12h3M8 12h3M13 12h3M19 12h3"/>', merge: '<path d="M4 4h16v16H4zM12 8v8M9 11l3-3 3 3"/>', doc: '<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z"/><path d="M14 2v6h6"/>',
  text: '<path d="M5 6V4h14v2M12 4v16M9 20h6"/>', title: '<path d="M6 4v16M18 4v16M6 12h12"/>', quote: '<path d="M10 7H5v6h5zM10 13c0 3-2 4-4 4M20 7h-5v6h5zM20 13c0 3-2 4-4 4"/>', image: '<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="2"/><path d="m4 18 5-4 3 2 4-4 5 5"/>',
  table: '<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M3 10h18M3 15h18M10 4v16"/>', chart: '<path d="M4 4v16h16M8 16v-5M12 16V8M16 16v-3"/>', group: '<rect x="3" y="6" width="5" height="12" rx="1"/><rect x="9.500" y="6" width="5" height="12" rx="1"/><rect x="16" y="6" width="5" height="12" rx="1"/>', fold: '<path d="m4 7 3 3 3-3M13 8h8M4 15h17M4 19h12"/>',
  bold: '<path d="M7 5h6a3.500 3.500 0 0 1 0 7H7ZM7 12h7a3.500 3.500 0 0 1 0 7H7Z"/>', italic: '<path d="M11 5h6M7 19h6M14 5l-4 14"/>', under: '<path d="M7 4v7a5 5 0 0 0 10 0V4M5 20h14"/>', strike: '<path d="M4 12h16M16 7c-.6-2-2.300-3-4.500-3C9 4 7 5.300 7 7.500M8 17c.6 2 2.300 3 4.500 3 2.500 0 4.500-1.300 4.500-3.500"/>',
  link: '<path d="M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1M14 10a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1"/>', mark: '<path d="m9 11 6 6M4 20h6l10-10-6-6L4 14z"/>', color: '<path d="M6 16 12 4l6 12M8.500 12h7M5 20h14"/>',
  alignl: '<path d="M4 6h16M4 12h10M4 18h13"/>', alignc: '<path d="M4 6h16M7 12h10M6 18h12"/>', alignr: '<path d="M4 6h16M10 12h10M7 18h13"/>', indent: '<path d="M4 5h16M11 10h9M11 15h9M4 20h16M4 9.500l3 3-3 3"/>', outdent: '<path d="M4 5h16M11 10h9M11 15h9M4 20h16M7 9.500l-3 3 3 3"/>',
  top: '<path d="M4 4h16M8 8h8v8H8z"/>', middle: '<path d="M3 12h4M17 12h4M8 7h8v10H8z"/>', bottom: '<path d="M4 20h16M8 8h8v8H8z"/>', header: '<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M7 7.500h4M7 16.500h2M16 16.500h1"/>', note: '<path d="M5 4h14v11l-5 5H5z"/><path d="M14 20v-5h5M8 8h8M8 12h5"/>',
  warn: '<path d="M12 4 2.500 20h19Z"/><path d="M12 10v4M12 17v.5"/>', info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8v.01"/>', refresh: '<path d="M20 11a8 8 0 1 0-2 6"/><path d="M20 5v6h-6"/>', web: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name] ?? ''}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** btn([svg('plus'), t('…')], onclick, 'accent big', { id, disabled }) */
const btn = (inside, onclick, cls = '', extra = {}) => h('button', { class: `btn ${cls}`.trim(), type: 'button', onclick, ...extra }, inside)
/** A button that is only a picture has its name in `label`. A class in `extra` comes on top: { class: 'small' }. */
const icoBtn = (icon, label, onclick, { class: cls = '', ...extra } = {}) => h('button', { class: `icon ${cls}`.trim(), type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))

let sayTimer
/** say(text, { act: [label, run], ms }) */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, error && svg('warn'), h('span', {}, text), act && btn(act[0], () => { close(); act[1]() })))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 7000 })

/** What is open over the screen, the last on top. Escape closes one, going to another place closes all. */
const LAYERS = []
function layer(node, from, onclose) {
  const back = from instanceof Element ? again(from) : () => null
  const one = {
    node,
    close() {
      const n = LAYERS.indexOf(one)
      if (n < 0) return
      LAYERS.splice(n, 1)
      const had = node.contains(document.activeElement) || document.activeElement === document.body
      node.remove()
      onclose?.()
      if (had) back()?.focus?.({ preventScroll: true })
    },
  }
  LAYERS.push(one)
  document.body.append(node)
  return one
}
const closeLayers = () => { while (LAYERS.length) LAYERS.at(-1).close() }
document.addEventListener('keydown', (e) => {
  const top = LAYERS.at(-1)
  if (!top || e.isComposing) return
  if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); return top.close() }
  const all = [...top.node.querySelectorAll('button, input, select, textarea, a[href], [contenteditable="true"], [tabindex="0"]')].filter((x) => !x.disabled && x.offsetParent)
  if (!all.length) return
  const at = all.indexOf(document.activeElement)
  const to = (n) => { e.preventDefault(); e.stopPropagation(); all[(n + all.length) % all.length].focus() }
  if (top.node.matches('.menu')) {
    if (e.key === 'ArrowDown' || (e.key === 'Tab' && !e.shiftKey)) to(at + 1)
    else if (e.key === 'ArrowUp' || e.key === 'Tab') to(at < 0 ? all.length - 1 : at - 1)
  } else if (e.key === 'Tab' && (at < 0 || (e.shiftKey ? at === 0 : at === all.length - 1))) to(e.shiftKey ? all.length - 1 : 0)
}, true)

/** Choices at `from` (an element, or a place { x, y }): [{ icon, text, hint, off, danger, on, run }, null for a line]. Gives its close. */
function menu(from, items) {
  const open = LAYERS.at(-1)
  if (open?.node.matches('.menu')) { open.close(); if (open.from === from) return () => {} }
  const node = h('div', { class: 'menu', role: 'menu' }, items.map((x) => x === null ? h('hr') : x && h('button', {
    type: 'button', role: x.on == null ? 'menuitem' : 'menuitemradio', 'aria-checked': x.on == null ? null : !!x.on, class: x.danger ? 'danger' : null, disabled: x.off, onclick: () => { one.close(); x.run() },
  }, x.icon && svg(x.icon), h('span', {}, x.text), (x.hint || x.on) && h('span', { class: 'hint' }, x.on ? svg('check', 14) : x.hint))))
  const one = layer(node, from)
  one.from = from
  const r = from instanceof Element ? from.getBoundingClientRect() : { left: from.x, right: from.x, top: from.y, bottom: from.y }
  const { width, height } = node.getBoundingClientRect()
  const under = r.bottom + 4 + height <= innerHeight - 8
  node.style.left = `${Math.max(8, Math.min(r.right - width < 8 || r.left < innerWidth / 2 ? r.left : r.right - width, innerWidth - width - 8))}px`
  node.style.top = `${under ? r.bottom + 4 : Math.max(8, r.top - height - 4)}px`
  node.querySelector('[aria-checked="true"], button:not(:disabled)')?.focus({ preventScroll: true })
  return one.close
}
document.addEventListener('pointerdown', (e) => {
  const top = LAYERS.at(-1)
  if (top?.node.matches('.menu') && !top.node.contains(e.target) && !(top.from instanceof Element && top.from.contains(e.target))) top.close()
}, true)

/**
 * A window over the screen: at the right, or in the middle with `mid`. `draw(close)` gives what is in it: a header, a `.in` and a
 * footer. Gives its close; `close.draw()` draws it anew and leaves the person where they were.
 */
function veil(draw, { mid = false, label = '', onclose } = {}) {
  const box = h('div', { class: mid ? 'sheet' : 'side', role: 'dialog', 'aria-modal': 'true', 'aria-label': label })
  const node = h('div', { class: 'veil' + (mid ? ' mid' : ''), onpointerdown: (e) => { if (e.target === node) { e.preventDefault(); one.close() } } }, box)
  const one = layer(node, document.activeElement, onclose)
  const close = () => one.close()
  const fill = () => box.replaceChildren(...[draw(close)].flat(Infinity).filter((c) => c != null && c !== false))
  close.draw = () => { if (node.isConnected) drawAround(fill) }
  fill()
  ;(box.querySelector('[autofocus]') ?? box.querySelector('.in input:not([type="file"]), .in textarea, .in button') ?? box.querySelector('button'))?.focus({ preventScroll: true })
  return close
}

/** A few choices side by side: segment(label, [[value, text or picture, name of a picture]], now, pick, { wide }) */
function segment(name, choices, now, pick, { wide = false, ids = {} } = {}) {
  const box = h('div', { class: 'seg' + (wide ? ' wide' : ''), role: 'group', 'aria-label': name }, choices.map(([value, text, label]) => h('button', {
    type: 'button', id: ids[value], 'aria-pressed': value === now, 'aria-label': label, title: label,
    onclick: (e) => {
      if (e.currentTarget.getAttribute('aria-pressed') === 'true') return
      for (const b of box.children) b.setAttribute('aria-pressed', String(b === e.currentTarget))
      pick(value)
    },
  }, text)))
  return box
}

/** Now, N minutes or hours ago, then the day, with its year when it is another one. */
function when(ms) {
  const ago = Date.now() - ms
  if (ago < 60_000) return t('common.now')
  if (ago < 3_600_000) return t('common.minutes', { n: Math.floor(ago / 60_000) })
  if (ago < 86_400_000) return t('common.hours', { n: Math.floor(ago / 3_600_000) })
  const day = new Date(ms)
  return new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric', year: day.getFullYear() === new Date().getFullYear() ? undefined : 'numeric' }).format(day)
}

/** Asks every second how a job is, and calls `changed(job)` when it is another answer, the last time when it is over (null: not known any more). Gives its stop. */
function watchJob(key, changed) {
  let timer, over = false, last = '', failed = 0
  const look = async () => {
    let job
    try { job = await call('job', { key }); failed = 0 } catch (e) {
      if (++failed > 5) { over = true; sayError(e); return changed(null) }
    }
    if (over) return
    if (job !== undefined) {
      if (job?.state !== 'running') over = true
      const now = JSON.stringify(job)
      if (now !== last || over) { last = now; changed(job) }
    }
    if (!over) timer = setTimeout(look, 1000)
  }
  timer = setTimeout(look, 300)
  return () => { over = true; clearTimeout(timer) }
}

const PICS = new Map()
/** The address of a picture kept by the plugin. Empty when it is gone. */
function picUrl(id, small = false) {
  const key = `${id}${small ? 's' : ''}`
  if (!PICS.has(key)) PICS.set(key, call('picture.get', { id, small }).then((r) => r.url, (e) => { console.error(e); PICS.delete(key); return '' }))
  return PICS.get(key)
}
let papers = 0
/** A slide as the server drew it: `scene` or a cover. `small` takes small pictures. */
function paperOf({ w, h: high, svg: drawn }, { small = false } = {}) {
  const box = h('div', { class: 'paper' })
  box.style.aspectRatio = `${w} / ${high}`
  // Names inside a drawing hold for the whole page, so each paper gets its own.
  const own = `p${++papers}-`
  box.innerHTML = String(drawn ?? '').replace(/(?:xlink:)?href="pic:(\d+)"/g, 'data-pic="$1"').replace(/ id="/g, ` id="${own}`).replace(/url\(#/g, `url(#${own}`).replace(/href="#/g, `href="#${own}`)
  box.firstElementChild?.setAttribute('aria-hidden', 'true')
  for (const image of box.querySelectorAll('[data-pic]')) picUrl(Number(image.dataset.pic), small).then((url) => url && image.setAttribute('href', url))
  return box
}
/** A theme to choose: a small slide in its colors and its name. */
function themeCard(theme, on, onclick) {
  const paper = h('span', { class: 'mini' }, h('b', {}, t('outline.theme_title')), h('span', {}, t('outline.theme_body'), ' ', h('u', {}, t('outline.theme_link'))))
  Object.assign(paper.style, { background: theme.paper, color: theme.pale, borderRadius: `${theme.round}px` })
  Object.assign(paper.firstChild.style, { color: theme.ink, fontFamily: START.families[theme.face] })
  paper.querySelector('u').style.color = theme.accent
  const look = h('span', { class: 'look', 'aria-hidden': 'true' }, paper)
  look.style.background = theme.desk
  return h('button', { class: 'theme', type: 'button', 'data-theme-id': theme.id, 'aria-pressed': !!on, onclick }, look, h('span', { class: 'nm' }, t(`theme.${theme.id}`), on && svg('check', 14)))
}

const PART = 1024 * 1024
const base64 = (blob) => new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(String(r.result).split(',')[1] ?? ''); r.onerror = () => no(r.error); r.readAsDataURL(blob) })
/** Gives one File to the plugin in parts. `along(0 to 1)` hears how far it is and stops it by answering false. */
async function sendFile(file, along) {
  const id = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 10)}`
  const parts = Math.max(1, Math.ceil(file.size / PART))
  for (let part = 0; part < parts; part++) {
    await call('upload', { id, part, last: part === parts - 1, data: await base64(file.slice(part * PART, (part + 1) * PART)) })
    if (along?.((part + 1) / parts) === false) return null
  }
  return { upload: id }
}
/** The app puts a file of the plugin among the person's downloads. Gives { name }, or null when nobody answered: the preview does not. */
const saveFile = (file) => Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(() => r(null), 8000))])
/** Enter, but not the one that ends a Korean, Japanese or Chinese letter. */
const entered = (e) => e.key === 'Enter' && !e.isComposing && e.keyCode !== 229
