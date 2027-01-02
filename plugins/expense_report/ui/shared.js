// What more than one screen uses: the marks and pills, windows, menus and files.
/** What is saved (`state` of the server) and what only the screen knows. */
let S = null
const U = { tab: 'expenses', active: true, sheet: null, at: null, led: false }
/** Each tab puts its screen here: { draw(root), leave?() }. */
const SCREENS = {}

// ---------- what a person types ----------
/** What a person typed as an integer of the smallest unit; null when it is no number. Full-width digits, commas and signs of money are fine. */
function readMoney(text, currency = baseCurrency()) {
  let v = String(text ?? '').normalize('NFKC').replace(/[\s\p{Sc}]/gu, '')
  if (!v) return null
  const d = digitsOf(currency)
  const point = (1.1).toLocaleString(lang).includes(',') ? ',' : '.'
  v = v.split(point === ',' ? '.' : ',').join('')
  if (point === ',') v = v.replace(',', '.')
  if (!/^-?\d+(\.\d*)?$/.test(v)) return null
  const [whole, part = ''] = v.split('.')
  return part.length > d ? null : Number(whole + part.padEnd(d, '0'))
}
/** For a field: no commas are lost while it is typed in; it is written again when it is left. */
const moneyText = (n, currency) => (n == null ? '' : money(n, currency))
const size = (n) => (n < 1024 * 1024 ? `${comma(Math.max(1, Math.round(n / 1024)))} KB` : `${comma(Math.round(n / 104857.6) / 10)} MB`)

// ---------- finding ----------
const expenseOf = (id) => S.expenses.find((e) => e.id === id)
const reportOf = (id) => S.reports.find((r) => r.id === id)
const categoryOf = (id) => S.categories.find((c) => c.id === id)
const personOf = (id) => S.people.find((p) => p.id === id)
const me = () => S.people.find((p) => p.me)
const lineOf = (id) => S.lines.find((l) => l.id === id)

/** True while fields are taken out of the page to be drawn again. Chrome tells them they were left and changed, and nobody has. */
let drawing = false
function replaceIn(box, ...children) {
  drawing = true
  try { box.replaceChildren(...children) } finally { drawing = false }
}
addEventListener('change', (e) => { if (drawing) e.stopImmediatePropagation() }, true)

// ---------- marks and pills ----------
const statePill = (state, text = t(`state.${state}`)) => h('span', { class: `state ${state}` }, text)
/** A text of a table cell on two lines at most. */
const two = (text) => h('span', { class: 'two' }, text)
/** The name in a row that opens when it is pressed anywhere: a button for who does not see the row. The row itself takes the keys. */
const goBtn = (id, name, go) => h('button', { class: 'rowgo', type: 'button', id, tabindex: -1, onclick: go }, name)
const onRow = (go) => (e) => { if (!e.target.closest('button, input, label, textarea')) go() }
const tag = (text, cls = '') => h('span', { class: `tag ${cls}` }, text)
const CARD_COLORS = { personal_corp: '#2f7de1', corp: '#4b5d78', personal_card: '#d9771c', other_card: '#8a63c9', cash: '#24906c' }
function methodArt(method) {
  const c = CARD_COLORS[method]
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = method === 'cash'
    ? `<svg width="22" height="15" viewBox="0 0 22 15"><rect width="22" height="15" rx="2" fill="${c}"/><circle cx="11" cy="7.5" r="3.4" fill="none" stroke="#fff" stroke-width="1.5"/><path d="M3 3.5h2M17 11.5h2" stroke="#fff" stroke-width="1.5"/></svg>`
    : `<svg width="22" height="15" viewBox="0 0 22 15"><rect width="22" height="15" rx="2.5" fill="${c}"/><path d="M0 4.2h22" stroke="#fff" stroke-opacity=".75" stroke-width="2.5"/><path d="M3 10.7h6" stroke="#fff" stroke-width="1.5"/></svg>`
  return span
}
/** The picture of the way it was paid and the card's name or its last digits. */
const methodCell = (e) => h('span', { style: 'display:flex;align-items:center;gap:6px', title: t(`method.${e.method}`) }, methodArt(e.method),
  h('span', { class: 'two' }, (e.last4 && e.card_name) || t(`method.${e.method}`)), e.last4 && h('span', { class: 'num' }, e.last4))
/** The sentence of one broken rule. */
function ruleText(v) {
  const vars = { category: categoryOf(v.category)?.full ?? '', limit: v.limit == null ? '' : money(v.limit), from: v.from, to: v.to, person: personOf(v.person)?.name ?? '' }
  return t(v.kind === 'receipt' && v.limit ? 'rule.receipt_from' : `rule.${v.kind}`, vars)
}
const oddText = (o) => t(`odd.${o.kind}`, { limit: o.limit == null ? '' : money(o.limit) })
/** The red or yellow mark of an expense; `onrule(violation)` opens what a reason leads to. */
function markOf(e, onrule) {
  if (!e.violations.length && !e.odd.length) return null
  const odd = !e.violations.length
  const box = () => h('div', {}, h('h3', {}, t(odd ? 'mark.odd' : 'mark.bad')), h('ol', {},
    e.violations.map((v, n) => h('li', {}, `${n + 1}.`, onrule && ['duplicate', 'day', 'month', 'each'].includes(v.kind) ? h('button', { class: 'link', style: 'white-space:normal;text-align:left;font-size:13px', onclick: () => { hideTip(); onrule(v) } }, ruleText(v)) : h('span', {}, ruleText(v)))),
    e.odd.map((o) => h('li', {}, h('span', { class: 'mark odd', style: 'transform:scale(.8)' }, '?'), h('span', {}, oddText(o))))))
  const label = [...e.violations.map(ruleText), ...e.odd.map(oddText)].join('. ')
  const node = h('button', { class: 'mark' + (odd ? ' odd' : ''), type: 'button', 'aria-label': label, onclick: (ev) => { ev.stopPropagation(); tip(node, box()) } }, odd ? '?' : '!')
  node.addEventListener('mouseenter', () => tip(node, box()))
  node.addEventListener('mouseleave', () => laterHide())
  node.addEventListener('focus', () => tip(node, box()))
  node.addEventListener('blur', () => laterHide())
  return node
}

// ---------- what floats ----------
function place(node, anchor) {
  put('over', node)
  const a = anchor.getBoundingClientRect(), n = node.getBoundingClientRect()
  node.style.left = `${Math.max(8, Math.min(a.left, innerWidth - n.width - 8))}px`
  node.style.top = `${a.bottom + n.height + 6 > innerHeight && a.top > n.height + 6 ? a.top - n.height - 6 : Math.min(a.bottom + 6, Math.max(8, innerHeight - n.height - 8))}px`
}
let tipTimer
function tip(anchor, content) {
  clearTimeout(tipTimer)
  if (byId('over').querySelector('.menu')) return
  place(h('div', { class: 'tip', role: 'tooltip', onmouseenter: () => clearTimeout(tipTimer), onmouseleave: laterHide }, content), anchor)
}
const hideTip = () => { clearTimeout(tipTimer); if (byId('over').querySelector('.tip')) put('over') }
const laterHide = () => { clearTimeout(tipTimer); tipTimer = setTimeout(hideTip, 180) }
/** items: [{ text | node, sep, icon, cls, disabled, id, act }]. Arrow keys move, Escape closes. */
function menu(anchor, items) {
  const close = (back) => { put('over'); removeEventListener('pointerdown', outside, true); if (back) anchor.focus?.() }
  const outside = (e) => { if (!box.contains(e.target)) close() }
  const box = h('div', { class: 'menu', role: 'menu', onkeydown: (e) => {
    const all = [...box.querySelectorAll('button:not(:disabled)')], at = all.indexOf(document.activeElement)
    if (e.key === 'Escape') { e.stopPropagation(); close(true) }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); all[(at + (e.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length]?.focus() }
  } }, items.filter(Boolean).map((i) => i.sep ? h('div', { class: 'sep' }, i.sep) : h('button', { type: 'button', role: 'menuitem', id: i.id, class: i.cls, disabled: i.disabled, onclick: () => { close(true); i.act() } }, i.icon && svg(i.icon, 15), i.node ?? i.text)))
  place(box, anchor)
  addEventListener('pointerdown', outside, true)
  box.querySelector('button:not(:disabled)')?.focus()
  return { box, close }
}

const windows = []
/**
 * Opens a window over the screen. `draw(w)` gives { title, side (after the title), alerts, body, foot }; `w.draw()` draws it again and
 * keeps the focus by id and the scroll, `w.close()` closes it. `leave()` may refuse to close by giving false (asked for Escape and x).
 */
function openWindow({ id, width = 900, full = false, draw, leave, closed }) {
  const back = document.activeElement
  const shade = h('div', { class: 'shade' + (full ? ' full' : '') })
  const w = {
    id, shade,
    draw() {
      const kept = shade.contains(document.activeElement) ? document.activeElement.id : null
      const range = kept ? [document.activeElement.selectionStart, document.activeElement.selectionEnd] : null
      const top = shade.querySelector('.body')?.scrollTop ?? 0
      const d = draw(w)
      replaceIn(shade, h('section', { class: 'window', id, role: 'dialog', 'aria-modal': 'true', 'aria-label': d.label ?? (typeof d.title === 'string' ? d.title : ''), style: full ? null : `max-width:${width}px`, tabindex: -1 },
        h('header', {}, h('h2', {}, d.title), d.side, icoBtn('x', t('act.close'), () => w.ask(), { style: d.side ? null : 'margin-left:auto' })), d.alerts, h('div', { class: 'body' }, d.body), d.foot && h('footer', {}, d.foot)))
      if (w.drawn) shade.firstChild.style.animation = 'none'
      w.drawn = true
      shade.querySelector('.body').scrollTop = top
      const again = kept && byId(kept)
      if (again) { again.focus(); try { if (range[0] != null) again.setSelectionRange(...range) } catch { /* not a text field */ } }
    },
    async ask() { if (!leave || (await leave()) !== false) w.close() },
    close() {
      const n = windows.indexOf(w)
      if (n < 0) return
      windows.splice(n, 1)
      shade.remove()
      put('over')
      if (back?.isConnected) back.focus()
      closed?.()
    },
  }
  windows.push(w)
  byId('windows').append(shade)
  w.draw()
  ;(shade.querySelector('[data-first]') ?? shade.firstChild).focus()
  return w
}
addEventListener('keydown', (e) => {
  const w = windows.at(-1)
  if (e.isComposing) return
  if (e.key === 'Escape') { if (byId('over').firstChild) return put('over'); return w?.ask() }
  if (e.key !== 'Tab' || !w) return
  const all = [...w.shade.querySelectorAll('button, input, select, textarea, [tabindex="0"]')].filter((x) => !x.disabled && x.offsetParent)
  const [first, last] = [all[0], all.at(-1)]
  if (!w.shade.contains(document.activeElement) || (e.shiftKey ? document.activeElement === first || document.activeElement === w.shade.firstChild : document.activeElement === last)) { e.preventDefault(); (e.shiftKey ? last : first)?.focus() }
})
/** One labelled line of a window. `node` gets the id of its label. */
const field = (label, node, { need = false, apart = false, wrong = '' } = {}) => h('div', { class: 'field' + (apart ? ' apart' : '') },
  h('label', { class: need ? 'need' : '', for: node.id || null }, label), h('div', { style: 'min-width:0' }, node, wrong && h('p', { class: 'wrong', role: 'alert' }, wrong)))
const toggle = (on, label, act, extra = {}) => h('button', { class: 'switch', type: 'button', role: 'switch', 'aria-checked': String(!!on), 'aria-label': label, onclick: () => act(!on), ...extra })
const segment = (value, options, act, label) => h('div', { class: 'seg', role: 'group', 'aria-label': label }, options.map(([v, text]) => h('button', { type: 'button', 'aria-pressed': String(v === value), 'data-value': v, onclick: () => act(v) }, text)))

/** Two values of the same thing changed in two places. Gives 'now', 'mine' or null. rows: [[label, now, mine]] */
function askConflict(gone, rows) {
  return new Promise((done) => {
    let answer = null
    const pick = (v) => () => { answer = v; w.close() }
    const texts = { trash: ['conflict.trash', 'conflict.restore_save'], purged: ['conflict.purged', 'conflict.save_new'], approved: ['conflict.approved', null] }[gone]
    const w = openWindow({ id: 'window-conflict', width: 560, closed: () => done(answer), draw: () => ({
      title: t(texts ? texts[0] : 'conflict.title'),
      body: texts ? null : [h('p', { class: 'hint', style: 'margin-bottom:12px' }, t('conflict.body')), h('div', { class: 'versus' }, h('span'), h('span', { class: 'top' }, t('conflict.now')), h('span', { class: 'top' }, t('conflict.mine')), rows.map(([a, b, c]) => [h('span', { class: 'hint' }, a), h('span', {}, b || t('act.none')), h('b', {}, c || t('act.none'))]))],
      foot: [h('span', { class: 'gap' }), btn(t('conflict.take_now'), pick('now'), '', { disabled: gone === 'purged' }), (!texts || texts[1]) && btn(t(texts ? texts[1] : 'conflict.keep_mine'), pick('mine'), 'fill')],
    }) })
  })
}

/**
 * What a window saves when the same thing changed since it was opened: `mine` with what only changed elsewhere, 'now' when the person
 * keeps what is saved, null when they go back. `labels` names the fields, `show` writes a value.
 */
async function overChanges(was, now, mine, labels, show = (k, v) => v) {
  const other = was && now ? Object.keys(labels).filter((k) => !same(was[k], now[k])) : []
  const both = other.filter((k) => !same(mine[k], was[k]) && !same(mine[k], now[k]))
  const answer = both.length ? await askConflict('', both.map((k) => [labels[k], show(k, now[k]), show(k, mine[k])])) : 'mine'
  return answer === 'mine' ? { ...mine, ...Object.fromEntries(other.filter((k) => !both.includes(k)).map((k) => [k, now[k]])) } : answer
}

// ---------- files ----------
const readFile = (f) => new Promise((resolve, reject) => {
  const r = new FileReader()
  r.onload = () => resolve({ name: f.name, size: f.size, b64: String(r.result).split(',')[1] ?? '' })
  r.onerror = () => reject(new Error('error.file_type'))
  r.readAsDataURL(f)
})
/** A button that lets the person choose files; `act` gets [{ name, size, b64 }]. The input stays in the page so it can be given files. */
function fileButton(label, accept, act, { many = false, cls = 'line', id, icon = 'file' } = {}) {
  const input = h('input', { type: 'file', accept, multiple: many, hidden: true, 'aria-label': typeof label === 'string' ? label : '', onchange: async () => {
    const files = [...input.files]
    input.value = ''
    if (files.length) try { await act(await Promise.all(files.map(readFile))) } catch (e) { sayError(e) }
  } })
  return h('span', { style: 'display:inline-flex' }, btn([icon && svg(icon, 15), label], () => input.click(), cls, { id }), input)
}
/** Puts a file of the plugin's folder into the downloads, or throws. Outside the app nobody answers. */
async function saveFile(file, name = file.split('/').pop()) {
  const told = await Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(() => r(null), 8000))])
  say(t('said.saved_file', { name: told?.name ?? name }))
  return true
}
/** A whole file. A receipt kept as words (the sample's) comes as a drawing of its expense. */
async function wholeFile(id) {
  const f = await call('file.get', { id })
  const e = f.type === 'text/plain' && S.expenses.find((x) => x.receipts.includes(id))
  if (!e) return f
  const bytes = new TextEncoder().encode(new XMLSerializer().serializeToString(expensePicture(e)))
  return { ...f, name: t('sample.receipt'), type: 'image/svg+xml', b64: btoa(String.fromCharCode(...bytes)) }
}
const thumbs = new Map()
const RECEIPT_ART = '<path d="M8 7h12M10 11h8M7 16h5M17 16h4M7 19h6M18 19h3M7 24h5M16 24h5"/>'
const NO_RECEIPT_ART = '<path d="M14 12v8M10 16h8"/>'
/** The small picture of a receipt; a drawn one until it is there, a plus when there is none. */
function receiptThumb(file) {
  const drawn = h('span', { class: 'ico' })
  drawn.innerHTML = `<svg class="thumb" viewBox="0 0 28 32" fill="none" stroke="currentColor" stroke-width="1.2" ${file ? '' : 'opacity=".5"'}>${file ? RECEIPT_ART : NO_RECEIPT_ART}</svg>`
  if (!file) return drawn
  const show = (b64) => { if (b64) drawn.replaceChildren(h('img', { class: 'thumb', alt: '', src: `data:image/jpeg;base64,${b64}` })) }
  if (!thumbs.has(file)) thumbs.set(file, makeThumb(file).catch(() => ''))
  thumbs.get(file).then(show)
  return drawn
}
async function makeThumb(id) {
  const { b64 } = await call('file.thumb', { id })
  if (b64) return b64
  const f = await wholeFile(id)
  if (!f.type.startsWith('image/')) return ''
  const img = new Image()
  img.src = `data:${f.type};base64,${f.b64}`
  await img.decode()
  const c = document.createElement('canvas'), k = Math.max(56 / img.width, 64 / img.height)
  c.width = 56; c.height = 64
  const g = c.getContext('2d')
  g.fillStyle = '#eef0f3'
  g.fillRect(0, 0, 56, 64)
  g.drawImage(img, (56 - img.width * k) / 2, 0, img.width * k, img.height * k)
  const small = c.toDataURL('image/jpeg', .8).split(',')[1]
  await call('file.thumb', { id, b64: small })
  return small
}

// ---------- keeping what the screen knows between openings ----------
const keep = (key, value) => { try { localStorage.setItem(`expense_report.${key}`, JSON.stringify(value)) } catch { /* no room to keep it */ } }
const kept = (key, otherwise) => { try { return JSON.parse(localStorage.getItem(`expense_report.${key}`)) ?? otherwise } catch { return otherwise } }

// ---------- sorting by a column ----------
/** A column head that sorts: up, down, as it was. `at` is [key, 1 | -1] or null. */
const sortHead = (label, key, at, act, cls = '') => h('th', { class: cls, 'aria-sort': at?.[0] === key ? (at[1] > 0 ? 'ascending' : 'descending') : 'none' },
  h('button', { type: 'button', onclick: () => act(at?.[0] !== key ? [key, 1] : at[1] > 0 ? [key, -1] : null) }, label, svg(at?.[0] === key ? (at[1] > 0 ? 'up' : 'down') : 'sort', 12)))
function sorted(rows, at, value) {
  if (!at) return rows
  const order = new Intl.Collator(lang, { numeric: true })
  return [...rows].sort((a, b) => { const x = value(a, at[0]) ?? '', y = value(b, at[0]) ?? ''; return at[1] * (typeof x === 'number' && typeof y === 'number' ? x - y : order.compare(String(x), String(y))) })
}
const EMPTY_ART = `<svg width="190" height="120" viewBox="0 0 190 120" fill="none" aria-hidden="true"><rect x="70" y="42" width="108" height="68" rx="9" fill="var(--blue-fill)" transform="rotate(-7 124 76)"/><rect x="70" y="56" width="108" height="13" fill="#0b2f5e" opacity=".55" transform="rotate(-7 124 76)"/><path d="M26 10l7 5 7-5 7 5 7-5 7 5 7-5 7 5 7-5v92l-7-5-7 5-7-5-7 5-7-5-7 5-7-5-7 5z" fill="var(--panel)" stroke="var(--ink2)" stroke-width="1.5"/><path d="M37 32h34M37 44h20M64 44h8M37 54h24M66 54h6M37 76h14M60 76h12" stroke="var(--ink2)" stroke-width="2.4" stroke-linecap="round"/><circle cx="150" cy="30" r="13" fill="var(--good-soft)" stroke="var(--good)" stroke-width="1.6"/><path d="m144 30 4 4 8-8" stroke="var(--good)" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>`
function blank(title, hint, ...buttons) {
  const art = h('div')
  art.innerHTML = EMPTY_ART
  return h('div', { class: 'blank' }, art, h('h2', {}, title), hint && h('p', { class: 'hint' }, hint), h('div', { class: 'row' }, buttons))
}
const sampleBanner = () => S.sample && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), h('span', { class: 'gap' }), link(t('sample.clear'), async () => {
  if (await confirmAsk(t('sample.clear_ask'), t('sample.clear_body'), t('sample.clear'), true)) run(() => call('sample.clear'))
}, { id: 'clear-sample' }))
