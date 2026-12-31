// The elements and icons every page is made of, files that come and go, and the line at the bottom of the screen.
// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>', x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>', left: '<path d="m15 18-6-6 6-6"/>', right: '<path d="m9 18 6-6-6-6"/>', up: '<path d="m18 15-6-6-6 6"/>', down: '<path d="m6 9 6 6 6-6"/>',
  asc: '<path d="M12 19V5"/><path d="m5 12 7-7 7 7"/>', desc: '<path d="M12 5v14"/><path d="m19 12-7 7-7-7"/>', check: '<path d="M20 6 9 17l-5-5"/>', search: '<circle cx="11" cy="11" r="8"/><path d="m21 21-4.300-4.300"/>', panel: '<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M9 3v18"/>',
  read: '<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z"/><path d="M14 2v6h6"/><path d="M16 13H8"/><path d="M16 17H8"/>', steps: '<rect x="8" y="3" width="13" height="13" rx="2"/><path d="M16 20a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2"/>', task: '<path d="M17 3a2.800 2.800 0 0 1 4 4L7.500 20.500 2 22l1.500-5.500Z"/><path d="m15 5 4 4"/>', test: '<path d="m3 17 2 2 4-4"/><path d="m3 7 2 2 4-4"/><path d="M13 6h8"/><path d="M13 12h8"/><path d="M13 18h8"/>', flag: '<path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1V3s-1 1-4 1-5-2-8-2-4 1-4 1Z"/><path d="M4 22v-7"/>',
  book: '<path d="M12 7v14"/><path d="M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3Z"/>', heart: '<path d="M19 14c1.500-1.500 3-3.200 3-5.500A5.500 5.500 0 0 0 16.500 3c-1.800 0-3 .5-4.500 2-1.500-1.500-2.700-2-4.500-2A5.500 5.500 0 0 0 2 8.500c0 2.300 1.500 4 3 5.500l7 7Z"/>',
  chat: '<path d="M7.900 20A9 9 0 1 0 4 16.100L2 22Z"/>', text: '<path d="M4 7V4h16v3"/><path d="M9 20h6"/><path d="M12 4v16"/>', upload: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>', download: '<path d="M12 15V3"/><path d="m7 10 5 5 5-5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>', copy: '<rect x="8" y="8" width="14" height="14" rx="2"/><path d="M4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2"/>', clip: '<path d="m21.400 11-9.200 9.200a6 6 0 0 1-8.500-8.500l8.600-8.500a4 4 0 0 1 5.700 5.700l-8.600 8.500a2 2 0 0 1-2.800-2.800l7.900-7.900"/>',
  lock: '<rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>', clock: '<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>', wait: '<path d="M5 22h14"/><path d="M5 2h14"/><path d="M17 22v-4.200a2 2 0 0 0-.6-1.400L12 12l-4.400 4.400a2 2 0 0 0-.6 1.400V22"/><path d="M7 2v4.200a2 2 0 0 0 .6 1.400L12 12l4.400-4.400a2 2 0 0 0 .6-1.400V2"/>',
  spark: '<path d="M12 3c1 6 2.500 7.500 9 9-6.500 1.500-8 3-9 9-1-6-2.500-7.500-9-9 6.500-1.500 8-3 9-9Z"/>', target: '<circle cx="12" cy="12" r="10"/><circle cx="12" cy="12" r="6"/><circle cx="12" cy="12" r="2"/>', bulb: '<path d="M15 14c.2-1 .7-1.700 1.500-2.500 1-.9 1.500-2.200 1.500-3.500A6 6 0 0 0 6 8c0 1 .2 2.200 1.500 3.500.7.7 1.300 1.500 1.500 2.500"/><path d="M9 18h6"/><path d="M10 22h4"/>', again: '<path d="M3 12a9 9 0 1 0 9-9 9.700 9.700 0 0 0-6.700 2.700L3 8"/><path d="M3 3v5h5"/>', bolt: '<path d="M13 2 4 14h8l-1 8 9-12h-8Z"/>', info: '<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>', alert: '<path d="m21.700 18-8-14a2 2 0 0 0-3.500 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.700-3Z"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
  gear: '<path d="M20 7h-9"/><path d="M14 17H5"/><circle cx="17" cy="17" r="3"/><circle cx="7" cy="7" r="3"/>', trash: '<path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>', user: '<circle cx="12" cy="8" r="5"/><path d="M20 21a8 8 0 0 0-16 0"/>', dice: '<rect x="3" y="3" width="18" height="18" rx="3"/><path d="M8 8h.01"/><path d="M16 8h.01"/><path d="M12 12h.01"/><path d="M8 16h.01"/><path d="M16 16h.01"/>', one: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="3.500" fill="currentColor"/>', many: '<rect x="3" y="3" width="18" height="18" rx="3"/><path d="m8 12 3 3 5-6"/>', match: '<path d="M3 7h6c6 0 6 10 12 10"/><path d="M3 17h6c1.500 0 2.600-.6 3.500-1.500"/><path d="M15.500 8.500C16.600 7.600 18 7 21 7"/>', order: '<path d="M10 6h11"/><path d="M10 12h11"/><path d="M10 18h11"/><path d="M4 6h1v4"/><path d="M4 10h2"/><path d="M6 18H4c0-1 2-2 2-3s-1-1.500-2-1"/>', blank: '<path d="M4 18h16"/><path d="M7 14 12 4l5 10"/><path d="M9 10h6"/>', send: '<path d="M22 2 11 13"/><path d="M22 2 15 22l-4-9-9-4Z"/>',
}
function svg(name, size = 18) { return drawn(`<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`, 'ico') }
/** Our own SVG text as an element. Never for words that a person or the model wrote. */
function drawn(markup, cls = '') {
  const span = h('span', { class: cls, 'aria-hidden': 'true' })
  span.innerHTML = markup
  return cls ? span : span.firstElementChild
}
/** `cls`: main, line, plain or stop, and `s` for a low one. `icon` goes before the words, `after` behind them. */
const btn = (text, onclick, cls = 'main', { icon, after, ...extra } = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, icon && svg(icon, cls.includes(' s') ? 16 : 18), text, after && svg(after))
const link = (text, onclick, extra = {}) => h('button', { type: 'button', onclick, ...extra, class: 'link ' + (extra.class ?? '') }, text)
const icoBtn = (icon, label, onclick, { small = false, ...extra } = {}) => h('button', { type: 'button', 'aria-label': label, title: label, onclick, ...extra, class: 'icon ' + (small ? 's ' : '') + (extra.class ?? '') }, svg(icon, small ? 16 : 20))
/** One of a few: `options` are [value, label]. With an `id` the focus stays on the pressed one after a drawing. */
const seg = (value, options, onpick, label, id) => h('div', { class: 'seg', role: 'group', 'aria-label': label }, options.map(([v, text]) => h('button', { type: 'button', id: id && `${id}-${v}`, 'aria-pressed': String(v === value), 'data-v': v, onclick: () => v !== value && onpick(v) }, text)))
const chip = (text, tone = '', icon) => h('span', { class: 'chip ' + tone }, icon && svg(icon, 13), text)
const mark = (status, pop = false) => h('span', { class: `mark ${{ done: 'good', failed: 'bad', wait: 'mid' }[status]}${pop ? ' pop' : ''}`, title: t(`status.${status}`) }, svg({ done: 'check', failed: 'x', wait: 'wait' }[status], 12))
const meter = (pct) => h('div', { class: 'meter' }, h('i', { style: `width:${pct}%` }))
const dots = () => h('span', { class: 'dots', role: 'status', 'aria-label': t('play.typing') }, h('i'), h('i'), h('i'))
const bone = (style) => h('div', { class: 'bone', style })
/** What went wrong and what can be done now, in the place where it happened. `acts` are buttons. */
const strip = (title, text, acts = [], tone = 'warn', icon = 'alert') => h('div', { class: `strip ${tone}`, role: tone === 'warn' ? 'alert' : null }, svg(icon), h('span', {}, h('b', {}, title), ' ', text), h('span', { class: 'gap' }), acts)

/** Text the model wrote, in the blocks it may use. Everything goes in as plain words. */
const blocks = (list) => (list ?? []).map((b) => b.t === 'h' ? h('h2', {}, b.text)
  : b.t === 'list' ? h('ul', { class: 'bullets' }, b.items.map((x) => h('li', {}, x)))
    : b.t === 'table' ? h('div', { class: 'tablebox' }, h('table', {}, h('thead', {}, h('tr', {}, b.rows[0].map((x) => h('th', {}, x)))), h('tbody', {}, b.rows.slice(1).map((r) => h('tr', {}, r.map((x) => h('td', {}, x)))))))
      : b.t === 'prompt' ? h('div', { class: 'prompt' }, h('p', {}, holes(b.text)), copyBtn(b.text)) : h('p', {}, b.text))
/** `[words]` in a prompt are the places to change: they are underlined. */
const holes = (text) => text.split(/(\[[^\]\n]{1,80}\])/).map((x, i) => (i % 2 ? h('u', {}, x) : x))
const copyBtn = (text) => btn(t('act.copy'), () => copyText(text), 'plain s', { icon: 'copy' })
function copyText(text) {
  const done = () => say(t('act.copied'))
  const fallback = () => {
    const box = h('textarea', { class: 'sr', value: text })
    document.body.append(box)
    box.select()
    try { document.execCommand('copy'); done() } catch (e) { sayError(e) }
    box.remove()
  }
  if (navigator.clipboard?.writeText) navigator.clipboard.writeText(text).then(done, fallback)
  else fallback()
}

/** Has the plugin make a file (`make` answers `{ file }`), puts it into the downloads folder and says how that went. */
async function keepFile(make) {
  say(t('act.saving'), { ms: 20_000 })
  try {
    const { file } = await make()
    const kept = await Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(r, 8000))])
    if (kept) say(t('act.saved_file', { name: kept.name }), { ms: 7000 })
    else say(t('act.save_lost'), { error: true, ms: 9000 })
  } catch (e) {
    const why = errorText(e)
    say(t('act.save_failed', { why: why === t('error.failed') && e?.message ? e.message : why }), { error: true, ms: 9000 })
  }
}
/** Hands one picked or dropped File to the plugin. Without the app a small file goes as text. */
async function takeFile(file, use) {
  const alone = new Promise((r) => setTimeout(() => r(null), file.size > 5e6 ? 60000 : 4000))
  const got = await Promise.race([request('import_files', { files: [file], x: 0, y: 0 }), alone])
  const item = got?.items?.[0]
  if (item) return call('file.take', { path: item.path, name: file.name, use })
  if (file.size > 5e6) throw new Error('error.file_wait')
  const data = await new Promise((resolve, reject) => {
    const r = new FileReader()
    r.onload = () => resolve(String(r.result).split(',')[1] ?? '')
    r.onerror = () => reject(new Error('error.file_wait'))
    r.readAsDataURL(file)
  })
  return call('file.put', { name: file.name, data, use })
}

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('toast')
  put('toast', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain s')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
