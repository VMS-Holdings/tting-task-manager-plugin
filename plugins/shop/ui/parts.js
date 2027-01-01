// What every screen stands on: texts, money, elements, and the lists read from the plugin's server.
const toast = (text, level = 'ok') => post({ kind: 'toast', text, level })
const openTask = (ref) => post({ kind: 'open_task', ref })
/** Puts a file the server wrote into the person's downloads. The app tells where. */
const saveFile = (file) => request('save_file', { file })

// ---------- texts ----------
const has = (key) => typeof raw(key) === 'string'
const colon = () => ({ ko: ' : ', fr: ' : ', ja: '：', 'zh-Hans': '：' })[lang] ?? ': '
/** A server's `error.x|words of the other service`, for people. */
function said(text) {
  const m = /(error\.[a-z_]+)(?:\|([\s\S]*))?/.exec(String(text ?? ''))
  if (!m || !has(m[1])) return null
  const wrapped = m.index > 0 && text[m.index - 1] === '('
  const more = (m[2] ?? '').slice(0, wrapped && !m[2]?.includes('(') ? -1 : undefined).trim()
  return more ? t(m[1]) + colon() + more : t(m[1])
}
/** As `errorText`, with the words of the other service after it. */
function failText(e) {
  const text = said(e?.message ?? e)
  if (text) return text
  console.error(e)
  return t('error.failed')
}

// ---------- money and numbers ----------
const WHOLE = ['KRW', 'JPY', 'VND']
const per = (cur) => WHOLE.includes(cur) ? 100 : 1
/** The number in `14,200`, `1.234,56` or `1.299.000`, as `util::number` reads it. In these languages a comma begins the decimals, and `1.299` is a thousand unless it is a `rate`. */
function parse(v, rate = false) {
  const s = String(v ?? '').replace(/[^0-9.,-]/g, '').replace(/[.,-]+$/, ''), [head, tail] = [s.slice(0, Math.max(0, s.lastIndexOf(','))), s.slice(s.lastIndexOf(',') + 1)]
  const point = s.includes(',') && !tail.includes('.') && (head.includes('.') || (!head.includes(',') && (tail.length !== 3 || ['fr', 'es', 'pt-BR'].includes(lang))))
  const dots = !s.includes(',') && (s.split('.').length > 2 || (!rate && ['es', 'pt-BR'].includes(lang) && /^-?[1-9]\d{0,2}\.\d{3}$/.test(s)))
  return Number(point ? s.replaceAll('.', '').replace(',', '.') : dots ? s.replaceAll('.', '') : s.replaceAll(',', '')) || 0
}
function digits(v, cur) {
  const d = WHOLE.includes(cur) ? 0 : 2
  const shown = Math.abs(v) < 0.5 / 10 ** d ? 0 : v
  return [shown, { minimumFractionDigits: d, maximumFractionDigits: d }]
}
function money(v, cur = M.base) {
  if (v == null || !isFinite(v)) return '-'
  const [n, how] = digits(v, cur)
  if (cur !== M.base) return `${new Intl.NumberFormat(lang, how).format(n)} ${cur}`
  if (lang === 'ko' && cur === 'KRW') return `${new Intl.NumberFormat(lang, how).format(n)}원`
  return new Intl.NumberFormat(lang, { style: 'currency', currency: cur, ...how }).format(n)
}
/** For an input: no separators, only the digits the currency has. */
const typed = (v, cur) => v ? String(Number(v.toFixed(WHOLE.includes(cur) ? 0 : 2))) : ''
const unitOf = (cur) => lang === 'ko' && cur === 'KRW' && cur === M.base ? '원' : cur
const curName = (cur) => { try { return new Intl.DisplayNames(lang, { type: 'currency' }).of(cur) } catch { return cur } }
const rateOf = (cur) => cur === M.base ? 1 : M.fx.rates[cur] ?? null
const rateNum = (v) => new Intl.NumberFormat(lang, { minimumFractionDigits: 2, maximumFractionDigits: v >= 10 ? 2 : 4 }).format(v)
/** Today's rate as a rate box shows it. */
const rateTyped = (cur) => { const v = (rateOf(cur) ?? 0) * per(cur); return v ? v.toFixed(v >= 10 ? 2 : 4) : '' }
const rateText = (cur, rate = rateOf(cur)) => rate == null ? t('fx.none') : `${per(cur)} ${cur} = ${rateNum(rate * per(cur))}${lang === 'ko' && M.base === 'KRW' ? '원' : ' ' + M.base}`
const pct = (a, b) => b ? Math.round(a / b * 100) + '%' : '-'

// ---------- days ----------
const two = (n) => String(n).padStart(2, '0')
const dayText = (d) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`
function shift(n, from = M.today) { const [y, m, d] = from.split('-').map(Number); return dayText(new Date(y, m - 1, d + n)) }
const monthStart = (back = 0) => { const [y, m] = M.today.split('-').map(Number); return dayText(new Date(y, m - 1 - back, 1)) }
const longDay = (day) => { const [y, m, d] = day.split('-').map(Number); return new Intl.DateTimeFormat(lang, { dateStyle: 'full' }).format(new Date(y, m - 1, d)) }

// ---------- elements ----------
function svg(name, size = 14) {
  const node = h('span', { class: 'ico', 'aria-hidden': 'true' })
  node.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return node
}
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
/** A button whose work goes on for a while: it waits while `key` runs. */
const workBtn = (key, text, onclick, cls = '', extra = {}) => btn(BUSY.has(key) ? [h('span', { class: 'spin', 'aria-hidden': 'true' }), text] : text, onclick, cls, { ...extra, disabled: extra.disabled || BUSY.has(key), 'aria-busy': BUSY.has(key) ? 'true' : null })
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
/** A password is not for the assistant's eyes. */
const input = (value, oninput, extra = {}) => h('input', { value: value ?? '', oninput: (e) => oninput(e.target.value), 'data-tting-private': extra.type === 'password', ...extra })
/** An input saved when it is left. What is typed there stays through a redraw. */
const keepInput = (value, save, extra = {}) => { const was = String(value ?? ''); return h('input', { value: was, 'data-own': was, onblur: (e) => { if (e.target.value !== was) save(e.target.value) }, onkeydown: (e) => e.key === 'Enter' && !e.isComposing && e.target.blur(), ...extra }) }
const area = (value, oninput, extra = {}) => h('textarea', { value: value ?? '', oninput: (e) => oninput(e.target.value), ...extra })
/** What is chosen is kept at once, so the choice is not put back over what comes later. */
const select = (value, options, onchange, extra = {}) => h('select', { onchange: (e) => { TYPED.field = null; onchange(e.target.value) }, ...extra },
  options.map(([v, label]) => h('option', { value: v, selected: String(v) === String(value ?? '') }, label)))
const radios = (name, value, options, onpick, label = name) => h('span', { class: 'radios', role: 'radiogroup', 'aria-label': label },
  options.map(([v, text]) => h('label', {}, h('input', { type: 'radio', name, checked: v === value, onchange: () => onpick(v) }), text)))
const check = (on, onpick, text) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: on, onchange: (e) => onpick(e.target.checked) }), text)
const sw = (on, onclick, label) => h('button', { type: 'button', class: 'switch' + (on ? ' on' : ''), role: 'switch', 'aria-checked': String(!!on), 'aria-label': label, onclick })
const badge = (text, cls = '') => h('span', { class: 'badge ' + cls }, text)
const sub = (...x) => h('div', { class: 'sub' }, x)
const unit = (control, text) => h('span', { class: 'unit' }, control, h('em', {}, text))
/** Pictures already on the screen are moved into the next drawing instead of being read again. */
const PICTURES = { made: new Map(), used: new Map(), broken: new Set() }
function picture(src) {
  const made = PICTURES.made.get(src) ?? [], n = PICTURES.used.get(src) ?? 0
  PICTURES.used.set(src, n + 1)
  if (made[n]) return made[n]
  const img = h('img', { alt: '', loading: 'lazy', referrerpolicy: 'no-referrer', onerror: () => { PICTURES.broken.add(src); img.replaceWith(svg('package', 18)) }, src })
  PICTURES.made.set(src, [...made, img])
  return img
}
/** A picture of a product, or a box where there is none. */
const thumb = (src, cls = '') => h('span', { class: 'thumb ' + cls }, src && !PICTURES.broken.has(src) ? picture(src) : svg('package', 18))
const pictureOf = (p) => p?.images?.[0] ? p.images[0].thumb || p.images[0].url : null

function copyText(text, say = t('common.copied')) {
  const done = () => toast(say)
  const old = () => {
    const ta = h('textarea', { style: 'position:fixed;left:-9999px' })
    ta.value = text; document.body.append(ta); ta.select(); document.execCommand('copy'); ta.remove(); done()
  }
  navigator.clipboard?.writeText ? navigator.clipboard.writeText(text).then(done, old) : old()
}

// ---------- files ----------
/** Files the person picks, copied into the plugin's folder: `{path, name, file}`. */
function pickFiles(accept, multiple = false) {
  return new Promise((resolve, reject) => {
    const el = h('input', { type: 'file', accept, multiple, style: 'display:none' })
    el.addEventListener('cancel', () => { el.remove(); resolve([]) })
    el.addEventListener('change', () => {
      const files = [...el.files].slice(0, 20)
      el.remove()
      if (!files.length) return resolve([])
      request('import_files', { files, x: 0, y: 0 }).then((r) => resolve((r.items ?? []).map((x, i) => ({ ...x, file: files[i] }))), reject)
    })
    document.body.append(el)
    el.click()
  })
}
const SHEETS = '.xlsx,.xls,.xlsm,.csv,.tsv'
/** Reads a spreadsheet with `send(path, password)`. Asks for the password when the file has one. */
async function readSheet(key, send, path, password) {
  if (!path) {
    let picked
    try { [picked] = await pickFiles(SHEETS) } catch (e) { toast(failText(e), 'error'); return null }
    if (!picked) return null
    path = picked.path
  }
  let locked = false
  const r = await act(key, async () => {
    try { return await send(path, password) } catch (e) {
      if (!/error\.file_password/.test(e.message)) throw e
      locked = true
    }
  })
  return locked ? askPassword(password != null, (typedNow) => readSheet(key, send, path, typedNow)) : r
}
function askPassword(wrong, go) {
  return new Promise((resolve) => {
    let text = ''
    const run = async () => { if (!text) return toast(t('common.type_password'), 'info'); closePop(false); resolve(await go(text)) }
    popup(t('common.password_title'), () => [hint(wrong ? t('common.password_wrong') : t('common.password_hint')), formTable([[[t('common.password'), input(text, (v) => { text = v }, { type: 'password', class: 'long', 'data-k': 'filepw', 'aria-label': t('common.password'), onkeydown: (e) => e.key === 'Enter' && run() }), true]]])],
      { w: 460, onclose: () => resolve(null), foot: () => [btn(t('common.read_file'), run, 'accent'), btn(t('common.close'), () => closePop())] })
  })
}
/** A small picture of an image file, kept with the product so the list shows it. */
async function smallPicture(file) {
  try {
    const bmp = await createImageBitmap(file)
    const k = Math.min(1, 96 / Math.max(bmp.width, bmp.height))
    const c = h('canvas', { width: Math.max(1, Math.round(bmp.width * k)), height: Math.max(1, Math.round(bmp.height * k)) })
    c.getContext('2d').drawImage(bmp, 0, 0, c.width, c.height)
    return c.toDataURL('image/jpeg', 0.8)
  } catch { return '' }
}

// ---------- the server's lists ----------
/** Shops, suppliers, rates, counts: what every screen needs. */
const M = {}
/** The rows of each list, and the same rows by id. */
const L = {}
const X = {}
const LISTS = {
  home: 'base.home', finds: 'collect.finds', products: 'pool.products', listings: 'sell.listings', orders: 'sell.orders',
  buys: 'sell.buys', buyers: 'buyers.list', same: 'buyers.same', asks: 'inquiries.list',
}
let turn = 0
/** The reading that is shown now. */
let last = 0
const FAILED = { text: '' }
/** Lists that were asked for and are not shown yet, with the reading that asked. A later reading takes its place, so it reads these as well. */
const owed = new Map()
/** Those who wait until a reading or a later one is shown. */
let waits = []
function shown(mine, ok) {
  last = mine
  for (const [n, by] of owed) if (by <= mine) owed.delete(n)
  const over = waits.filter((w) => w.by <= mine)
  waits = waits.filter((w) => w.by > mine)
  for (const w of over) w.end(ok)
}
/** Orders older than what the server gives by itself are asked for by their first day. */
const listArgs = (name) => name === 'orders' ? { from: UI.since } : {}
/** Reads the lists and returns what shows them, or that they could not be read. Nothing when a later reading is on its way. */
async function readLists(names = needs()) {
  const mine = ++turn
  for (const n of names) owed.set(n, mine)
  names = [...owed.keys()]
  let show
  try {
    const [meta, ...lists] = await Promise.all([call('base.meta'), ...names.map((n) => call(LISTS[n], listArgs(n)))])
    show = () => {
      if (mine < last) return
      Object.assign(M, meta)
      // The ways that came with the plugin are named in the reader's language.
      M.ways.forEach((w) => { w.name ||= t('way.' + w.code) })
      names.forEach((n, i) => { L[n] = lists[i]; if (Array.isArray(lists[i])) X[n] = new Map(lists[i].map((r) => [r.id, r])) })
      FAILED.text = ''
      for (const p of UI.pops) p.follow?.()
      SCREENS.edit.follow()
      shown(mine, true)
      draw()
    }
  } catch (e) {
    show = () => {
      if (mine < last) return
      FAILED.text = failText(e)
      if (M.base) toast(FAILED.text, 'error')
      shown(mine, false)
      draw()
    }
  }
  return mine === turn ? show : undefined
}
/** Ends when this reading is shown, or a later one. False when it failed. */
async function load(names) {
  const read = readLists(names), by = turn
  const done = new Promise((end) => waits.push({ by, end }))
  ;(await read)?.()
  return done
}
const BUSY = new Set()
/** Does one thing: its button waits, a failure is told, and what the screen shows is read again. Null when it failed. */
async function act(key, fn) {
  if (BUSY.has(key)) return null
  BUSY.add(key)
  draw()
  let r = null
  try {
    r = await fn() ?? {}
    if (r.running) toast(t('common.running'), 'info')
  } catch (e) { toast(failText(e), 'error') }
  BUSY.delete(key)
  await load()
  return r
}
const send = (method, args) => act(method, () => call(method, args))
/** The same for one row, so the next row need not wait for this one. */
const sendRow = (id, method, args) => act(`${method}:${id}`, () => call(method, args))

const by = (list, id) => list?.find((x) => x.id === id)
const shop = (id) => by(M.channels, id)
const shopName = (id) => shop(id)?.name ?? '-'
const shops = () => M.channels.filter((c) => !c.gone)
const supplier = (id) => by(M.suppliers, id)
const supplierName = (id) => supplier(id)?.name ?? '-'
const supplierOpts = () => M.suppliers.map((v) => [v.id, v.name])
const shopOpts = () => shops().map((c) => [c.id, c.name])
const wayName = (id) => by(M.ways, id)?.name ?? '-'
const wayOpts = () => M.ways.map((w) => [w.id, w.name])
const carrierName = (c) => c === 'self' ? t('carrier.self') : c
/** The country's couriers, the ones our ways use, and bringing it ourselves. */
const carrierOpts = (now) => [...new Set([...M.carriers, ...M.ways.map((w) => w.carrier), now, 'self'])].filter(Boolean).map((c) => [c, carrierName(c)])
const product = (id) => X.products?.get(id)
const offerOf = (p) => by(p?.offers, p?.offer_id) ?? p?.offers?.[0]
const optionName = (name) => name || t('pool.basic')
