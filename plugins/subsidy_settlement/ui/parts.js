// Pieces that more than one page uses.
let S = null // what `state` said last
const FUNDS = ['national', 'metro', 'local', 'edu', 'school', 'own']
const KINDS = ['etax', 'einvoice', 'card', 'other']
const LABELS = ['approval', 'contract', 'quote', 'statement', 'purchase_request', 'inspection', 'sole_source', 'result', 'test', 'tax_invoice', 'receipt', 'withholding_receipt', 'income_report', 'biz_cert', 'etc']
const PAGES = {} // name -> { draw(outside) }: each page file adds its own

/** The project on the screen, named in what is sent: a tool may have opened another one before it arrives. */
const here = () => (S?.project ? { project: S.project.id } : {})
const fundsOf = () => (S?.project?.funds ?? []).map((f) => f.kind)
const sumOf = (o) => Object.values(o ?? {}).reduce((a, v) => a + (v || 0), 0)
/** `2026-05-12` as `05.12`; with the year when it is not the project's. */
const day = (iso) => !iso ? '' : (iso.slice(0, 4) === String(S?.project?.year) ? '' : iso.slice(2, 4) + '.') + iso.slice(5).replace('-', '.')
const orNone = (group, value) => t(`${group}.${value || 'none'}`)

// ---------- fields ----------
/** `under`: a line below the control. `f`: the path of the value, also what the scenario presses. */
function field(label, control, { w = '', must = false, under = null, over = false, f = null } = {}) {
  const el = h('div', { class: 'field ' + w, 'data-field': f })
  const id = control.id || (control.id = `c${++field.n}`)
  if (f && !control.dataset.f) control.dataset.f = f
  el.append(h('label', { for: id }, label, must && h('span', { class: 'must', title: t('ui.required') }, '*')), control)
  if (under != null) el.append(h('span', { class: 'under num' + (over ? ' over' : '') }, under))
  return el
}
field.n = 0
const textIn = (value, oninput, extra = {}) => h('input', { class: 'in', value: value ?? '', oninput: (e) => oninput(e.target.value), ...extra })
const areaIn = (value, oninput, extra = {}) => h('textarea', { class: 'in', rows: 3, value: value ?? '', oninput: (e) => oninput(e.target.value), ...extra })
/** Whole won. An empty field gives `null`. Commas are put in while typing. */
function moneyIn(value, oninput, extra = {}) {
  const show = (v) => (v == null || v === '' ? '' : new Intl.NumberFormat('en').format(v))
  const el = h('input', { class: 'in num', inputmode: 'numeric', autocomplete: 'off', value: show(value), ...extra })
  el.addEventListener('input', () => {
    const after = el.value.length - (el.selectionStart ?? el.value.length)
    const digits = el.value.replace(/[^\d]/g, '').slice(0, 12)
    const n = digits === '' ? null : Number(digits)
    el.value = show(n)
    const at = Math.max(0, el.value.length - after)
    el.setSelectionRange(at, at)
    oninput(n)
  })
  return el
}
const dateIn = (value, oninput, extra = {}) => h('input', { class: 'in', type: 'date', min: '1990-01-01', max: '2099-12-31', value: value ?? '', oninput: (e) => oninput(e.target.value), ...extra })
/** A computed value: grey, and not a control. */
const calc = (text, over = false) => h('output', { class: 'calc num' + (over ? ' over' : '') }, text)
const check = (label, on, onchange, extra = {}) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: on, onchange: (e) => onchange(e.target.checked), ...extra }), h('span', {}, label))
/** One of a few: `[[value, label, id?]]`. `role`: `tab` for pages, else a choice. */
const tabs = (value, options, onpick, { role = '', label = '' } = {}) => h('div', { class: 'tabs', role: role === 'tab' ? 'tablist' : 'group', 'aria-label': label || null },
  options.map(([v, text, id]) => h('button', { type: 'button', id, role: role === 'tab' ? 'tab' : null, [role === 'tab' ? 'aria-selected' : 'aria-pressed']: String(v === value), onclick: () => v !== value && onpick(v) }, text)))

// ---------- what things look like ----------
const STATE_TONE = { draft: '', ready: 'brand', submitted: 'fine' }
const pill = (text, tone = '', icon = null) => h('span', { class: 'pill ' + tone }, icon && svg(icon, 13, 2), text)
const statePill = (state, cancelled = false) => [pill(t(`state.${state}`), STATE_TONE[state]), cancelled && pill(t('state.cancelled'))]
const KIND_ICON = { etax: 'tax', einvoice: 'tax', card: 'card', other: 'paper' }
/** The evidence cell of a list: what kind and how many files, red without any, blue when it only says `etc`. */
function evidenceMark({ kind, subs = [], files = 0 }) {
  if (!kind || (kind === 'other' && !files)) return pill(t('spend.no_evidence'), 'bad')
  const unsure = kind === 'other' && subs.length === 1 && subs[0] === 'etc'
  return h('span', { class: 'evi' + (unsure ? ' unsure' : ''), title: t(`evidence.${kind}`) }, svg(KIND_ICON[kind], 16), h('span', { class: 'sr' }, t(`evidence.${kind}`)), unsure && t('spend.unsure'), files > 0 && h('span', { class: 'evi-n num' }, svg('clip', 13), comma(files)))
}
const meter = (rate) => rate == null ? h('span', { class: 'meter' }, t('report.rate_none'))
  : h('span', { class: 'meter' + (rate > 100 ? ' past' : '') }, h('i', { style: `--w:${Math.min(100, rate)}%` }), h('span', { class: 'num' + (rate > 100 ? ' over' : ''), style: 'min-width:48px;text-align:right' }, `${rate.toFixed(1)}%`))
const TONE_ICON = { need: 'warn', bad: 'stop', unsure: 'ask' }
/** Nothing found means something only for the rules the person confirmed. */
const cleanText = (key, { active } = S.counts) => t(active ? key : `${key}_unchecked`, { n: active })
/** Leaves the windows for a page of `home`: a window that stayed is about a project that may not be the one on the screen. */
async function goIn(home, page, arg = null) {
  if (!(await closePanels())) return
  if (home.id === S.project?.id || (await run(() => call('project.open', { id: home.id })))) go(page, arg)
}
const seeRules = (home) => btn(t('check.see_rules'), () => goIn(home, 'rules'), 'small', { id: 'see-rules' })
const note = (icon, text, tone = '', ...acts) => h('div', { class: 'note ' + tone }, svg(icon), h('span', {}, text), acts.length > 0 && h('span', { class: 'gap' }), acts)
const ghosts = (n = 3) => h('section', { class: 'card ghosts', 'aria-label': t('ui.loading') }, Array.from({ length: n }, (_, i) => h('div', { class: 'ghost', style: `width:${[55, 100, 80, 92][i % 4]}%` })))
const empty = (title, body, ...acts) => h('section', { class: 'card empty' }, drawn(RECEIPT), h('b', {}, title), body && h('p', {}, body), acts.length > 0 && h('div', { class: 'head' }, acts))
const pageHead = (title, ...rest) => h('div', { class: 'head' }, h('h1', {}, title), rest)
const gap = () => h('span', { class: 'gap' })
/** Who filled a draft in, and whether the text was too long. */
const madeBy = ({ by, cut }) => [note(by === 'model' ? 'spark' : 'warn', t(by === 'model' ? 'ui.by_model' : 'ui.by_rules'), by === 'model' ? 'calm' : ''), cut && note('warn', t('ui.cut', { n: 20000 }))]
const fundText = (o) => fundsOf().filter((k) => o?.[k]).map((k) => `${t(`fund_short.${k}`)} ${comma(o[k])}`).join(' · ')

const wonText = (n) => t('ui.won_n', { n })
const sizeText = (n) => (n < 1024 ? `${n} B` : n < 1024 * 1024 ? `${Math.round(n / 1024)} KB` : `${(n / 1024 / 1024).toFixed(1)} MB`)
const shown = {}
/** A count that moves when it is not what it was the last time it was drawn. */
function bump(key, n) {
  const was = shown[key]
  shown[key] = n
  return h('span', { class: 'tally' + (was != null && was !== n ? ' moved' : '') }, comma(n))
}
/** A line that opens and closes what is under it. `sum`: what is inside, shown while it is closed. */
const fold = (label, open, onclick, sum = '', extra = {}) => h('button', { class: 'opener', type: 'button', 'aria-expanded': String(open), onclick, ...extra }, svg(open ? 'down' : 'right', 14), h('span', { class: 'opener-name' }, label), !open && sum && h('span', { class: 'hint one' }, sum))
/** The name of a field from its path: `lines.0.supply`. */
function fieldName(path) {
  const parts = path.split('.')
  if (parts.includes('funds') && parts.at(-1) !== 'funds') return t(`fund.${parts.at(-1)}`)
  const leaf = parts.at(-1).replace('line_id', 'line')
  return t(`f.${leaf}`)
}
/** What was refused, under the field it is about, with the focus there. False when that field is not on the screen. */
function refuse(p, e, path = errorField(e)) {
  p.el.querySelectorAll('.refused').forEach((x) => x.remove())
  p.el.querySelectorAll('[aria-invalid]').forEach((x) => x.removeAttribute('aria-invalid'))
  if (!path || !p.focus(path)) { sayError(e); return false }
  const at = p.el.querySelector(`[data-f="${CSS.escape(path)}"]`)
  const box = at?.closest('.field') ?? at?.parentElement
  const id = `why${++field.n}`
  at?.setAttribute('aria-invalid', 'true')
  at?.setAttribute('aria-describedby', id)
  box?.append(h('span', { class: 'under over refused', id, role: 'alert' }, errorText(e)))
  return true
}

// ---------- choosing and dropping files ----------
/** Everything below hands over files the plugin already keeps: `[{id, name, size, twin}]`. */
async function taken(files, ontaken, at) {
  if (!files.length) return
  try { ontaken(await takeFiles(files, at)) } catch (e) { sayError(e) }
}
/** Makes `el` take dropped files. */
function droppable(el, ontaken) {
  // A window is drawn with its own project, whichever is open when the files come.
  const at = here()
  el.addEventListener('dragover', (e) => { e.preventDefault(); e.stopPropagation(); el.classList.add('over') })
  el.addEventListener('dragleave', () => el.classList.remove('over'))
  el.addEventListener('drop', (e) => { e.preventDefault(); e.stopPropagation(); el.classList.remove('over'); taken([...e.dataTransfer.files], ontaken, at) })
  Object.assign(el, { takeItems: ontaken, takesFor: at })
  el.classList.add('takes')
  return el
}
/** A box to drop files on, with a file field over all of it. */
function dropBox(title, body, ontaken, { multiple = true, accept = null, id = null, cls = 'drop', icon = 'up' } = {}) {
  const at = here()
  const input = h('input', { type: 'file', class: 'file-in', multiple, accept, id, 'aria-label': title, onchange: () => { const files = [...input.files]; input.value = ''; taken(files, ontaken, at) } })
  return droppable(h('div', { class: cls }, svg(icon, 20), h('b', {}, title), body && h('span', { class: 'hint' }, body), input), ontaken)
}

// ---------- side windows ----------
const openPanels = []
/** Where the focus was, or the same thing after the page was drawn again. */
const backTo = (from) => (from?.isConnected ? from : (from?.dataset?.id && byId('page').querySelector(`[data-id="${CSS.escape(from.dataset.id)}"]`)) || (from?.id && byId(from.id)) || openPanels.at(-1)?.el)
/**
 * Opens a window at the right. `draw(p)` gives `{ title, marks, tabs, body, foot }` and is called again by `p.redraw()`.
 * `dirty()` true: closing asks first. The focus goes back to where it was. `expense()`: the expense it shows and its tab.
 * `home`: the project it is about, when that is not the one on the screen. `follows`: it stays when a tool opens another project. `p.onload` runs after every reading, `p.onoutside` instead of it when a tool changed something.
 */
function openPanel({ draw, dirty = () => false, onclose = null, label = '', expense = null, follows = false, home = S.project }) {
  const from = document.activeElement
  const el = h('aside', { class: 'panel', role: 'dialog', 'aria-modal': 'true', 'aria-label': label, tabindex: '-1' })
  const veil = h('div', { class: 'veil', onclick: () => p.close() })
  let closing = false
  const p = {
    el, dirty, expense, follows, home: follows ? null : home?.id === S.project?.id ? S.project : home,
    redraw() {
      if (TYPED.composing && el.contains(document.activeElement)) return settled(() => el.isConnected && p.redraw())
      const body = el.querySelector('.body')
      const top = body?.scrollTop ?? 0
      const at = el.contains(document.activeElement) ? document.activeElement : null
      const focus = at && (at.dataset.f || at.id)
      const range = focus && 'selectionStart' in at ? [at.selectionStart, at.selectionEnd] : null
      const { title, marks = [], tabs = null, body: inside, foot = null } = atHome(p.home, () => draw(p))
      el.setAttribute('aria-label', label || title)
      const nodes = [h('header', {}, h('h2', { class: 'one' }, title), marks, gap(), tabs, icoBtn('x', t('ui.close'), () => p.close(), { class: 'icon close', id: 'close' })), h('div', { class: 'body' }, inside), foot && h('footer', {}, foot)]
      el.replaceChildren(...nodes.filter(Boolean))
      el.querySelector('.body').scrollTop = top
      marked()
      if (!at) return
      const next = focus && (el.querySelector(`[data-f="${CSS.escape(focus)}"]`) ?? el.querySelector(`#${CSS.escape(focus)}`))
      ;(next || el).focus({ preventScroll: true })
      if (range?.[0] != null) try { next?.setSelectionRange(...range) } catch { /* not a text field */ }
    },
    async close(force = false) {
      if (closing) return false
      closing = true
      if (!force && dirty() && !(await confirmAsk(t('ui.discard_title'), t('ui.discard_body'), t('ui.discard'), true))) return (closing = false)
      openPanels.splice(openPanels.indexOf(p), 1)
      el.remove()
      veil.remove()
      onclose?.()
      backTo(from)?.focus?.({ preventScroll: true })
      marked()
      return true
    },
    /** Puts the focus in the field of `path` and brings it in view. */
    focus(path) {
      const at = el.querySelector(`[data-f="${CSS.escape(path)}"]`) ?? el.querySelector(`[data-field="${CSS.escape(path)}"]`)
      at?.scrollIntoView({ block: 'center' })
      at?.focus?.({ preventScroll: true })
      return !!at
    },
  }
  openPanels.push(p)
  byId('panels').append(veil, el)
  p.redraw()
  if (!el.contains(document.activeElement)) el.focus({ preventScroll: true })
  return p
}
/** A window with something typed stays when a tool opens another project, and is drawn with its own. */
function atHome(home, draw) {
  const now = S
  if (home && home.id !== S.project?.id) S = { ...S, project: home }
  try { return draw() } finally { S = now }
}
/** What a window shows was deleted elsewhere. */
function goneAway(p) {
  p.close(true)
  say(t('error.gone'), { error: true })
}
/** Closes every window, the last one first, or only those over `below`. False when one of them stays open. */
async function closePanels(below = undefined) {
  while (openPanels.at(-1) !== below) if (!(await openPanels.at(-1).close())) return false
  return true
}
addEventListener('keydown', (e) => {
  const p = openPanels.at(-1)
  if (!p || e.isComposing) return
  if (e.key === 'Escape') { e.preventDefault(); p.close() }
  if (e.key !== 'Tab') return
  const all = [...p.el.querySelectorAll('button, input, select, textarea, a[href], [tabindex="0"]')].filter((x) => !x.disabled && x.offsetParent)
  const [first, last] = [all[0], all.at(-1)]
  if (e.shiftKey && (document.activeElement === first || document.activeElement === p.el)) { e.preventDefault(); last?.focus() }
  else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first?.focus() }
})

// ---------- asking the model ----------
/** Runs one AI call at a time for `job` (`{ busy, turn }`), redraws around it, and can be given up with `job.stop()`. */
let asking = 0
async function think(job, redraw, method, args) {
  const mine = (job.turn = (job.turn ?? 0) + 1)
  job.busy = true
  job.stop = () => { job.turn++; job.busy = false; redraw() }
  redraw()
  asking++
  try {
    const answer = await call(method, args)
    return mine === job.turn ? answer : null
  } catch (e) {
    if (mine === job.turn) sayError(e)
    return null
  } finally {
    asking--
    if (mine === job.turn) { job.busy = false; redraw() }
  }
}
const busyLine = (text, job) => h('div', { class: 'busy', role: 'status' }, spin(), h('span', {}, text), gap(), btn(t('ui.stop'), () => job.stop(), 'small plain'))
/** A big text box with a file as another way in. `source` is `{ text, file_id, name }`; `go(args)` reads it. */
function readerBox({ source, job, busy, placeholder, go, id = 'text', rows = 9 }) {
  const args = () => (source.file_id ? { file_id: source.file_id } : { text: source.text ?? '' })
  const box = areaIn(source.text, (v) => { source.text = v; button.disabled = !v.trim() }, { id, rows, placeholder: placeholder ?? t('write.placeholder'), 'aria-label': placeholder ?? t('write.placeholder') })
  const button = btn([svg('spark', 16), t('write.read')], () => go(args()), 'accent', { id: 'read', disabled: job.busy || !(source.file_id || source.text?.trim()) })
  const take = ([f]) => { source.file_id = f.id; source.name = f.name; go(args()) }
  return h('div', { class: 'block' }, source.file_id
    ? h('div', { class: 'file' }, svg('paper'), h('span', { class: 'one gap' }, source.name), icoBtn('x', t('ui.clear'), () => { source.file_id = null; source.name = ''; job.redraw?.() }))
    : [box, dropBox(t('write.file'), null, take, { multiple: false, cls: 'drop slim' })],
  job.busy ? busyLine(busy, job) : h('div', { class: 'head' }, gap(), button))
}

// ---------- the same thing changed in two places ----------
/**
 * What differs between what is saved now and what was typed here, a row for each field. A field nobody touched here takes what is saved.
 * `base`, `mine`, `now`: flat objects of the same fields. `locked(path)`: only what is saved can be taken. `quiet`: taken as saved without a word.
 */
function sidesOf({ base, mine, now, name, show, locked = () => false, quiet = [] }) {
  const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null)
  const paths = [...new Set([...Object.keys(now), ...Object.keys(mine)])].filter((k) => k !== 'id' && k !== 'rev')
  const rows = paths.filter((k) => !quiet.includes(k) && !same(now[k], mine[k])).map((path) => ({ path, name: name(path), now: show(path, now[path]), mine: show(path, mine[path]), locked: locked(path), pick: locked(path) || same(base[path], mine[path]) ? 'now' : 'mine' }))
  return {
    rows,
    result() {
      const out = structuredClone({ ...mine, ...now })
      for (const r of rows) if (r.pick === 'mine') out[r.path] = structuredClone(mine[r.path])
      return out
    },
  }
}
const sidesTable = (sides) => [
  note('warn', t('panel.conflict')),
  h('div', { class: 'sides' }, sides.rows.map((r) => {
    const side = (which, label, text) => h('label', { class: 'side-pick' },
      h('input', { type: 'radio', name: `side-${r.path}`, checked: r.pick === which, disabled: which === 'mine' && r.locked, onchange: () => { r.pick = which } }),
      h('span', {}, h('span', { class: 'hint' }, label), h('span', { class: 'side-value' + (text ? '' : ' hint') }, text || t('panel.empty_value'))))
    return h('fieldset', {}, h('legend', {}, r.name, r.locked && svg('lock', 13)), side('now', t('panel.conflict_now'), r.now), side('mine', t('panel.conflict_mine'), r.mine))
  })),
]
