// What was read, to look over before it goes on the list. Rows are made once and filled in again, so that typing in them is never broken.
const R = new Map()
let shape = null
let previewTimer = null
const rowOf = (id) => U.preview.rows.find((r) => r.id === id)
const dishOf = (id) => U.preview.dishes.find((d) => d.id === id)

function usePreview(p) {
  clearTimeout(previewTimer)
  U.preview = p ?? null
  U.wrong = null
  D.preview = JSON.stringify(U.preview)
  D.saved = ++D.edit
  D.mark++
  drawFirst()
  drawCheck(true)
}
/** Something was changed by hand. */
function keepPreview(ms = 400) {
  D.edit++
  D.mark++
  clearTimeout(previewTimer)
  previewTimer = setTimeout(savePreview, ms)
  drawCheck()
}
function savePreview() {
  clearTimeout(previewTimer)
  return inLine(async () => {
    const edit = D.edit
    if (!U.preview || U.sorting || edit === D.saved) return
    const { preview } = await call('preview.save', { preview: U.preview })
    D.mark++
    if (edit !== D.edit) return
    U.preview = preview
    D.preview = JSON.stringify(preview)
    D.saved = edit
    drawCheck()
  }).catch(sayError)
}

// ---------- drawing ----------
/** `fill`: also the box the person is in, because the values come from elsewhere. */
function drawCheck(fill = false) {
  const p = U.preview, at = byId('preview')
  at.hidden = !p && !U.sorting
  at.inert = !!U.putting
  if (U.sorting || !p) {
    shape = null
    return put('preview', U.sorting && h('div', { class: 'wait', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')))
  }
  const now = JSON.stringify([lang, p.by, p.rows.map((r) => [r.id, r.dish, !!r.home]), p.dishes.map((d) => d.id), p.unused, U.unusedOpen])
  if (now !== shape) {
    shape = now
    build(p)
  }
  const n = p.rows.filter((r) => r.on).length
  byId('check-title').textContent = p.rows.length ? t('check.title', { n }) : t('check.nothing')
  if (byId('put')) {
    byId('put').textContent = t('check.put', { n })
    byId('put').disabled = !n || !!U.putting
  }
  for (const el of at.querySelectorAll('.meal')) showDish(el, dishOf(el.dataset.id))
  for (const r of p.rows) R.get(r.id).show(r, fill)
}
function build(p) {
  R.clear()
  const row = (r) => { R.set(r.id, makeRow(r.id)); return R.get(r.id).el }
  const heads = h('div', { class: 'line heads', 'aria-hidden': 'true' }, h('span'), ['name', 'qty', 'aisle', 'mark', 'note'].map((k) => h('span', {}, t('check.row_' + k))))
  const written = p.rows.filter((r) => !r.dish && !r.home), home = p.rows.filter((r) => r.home)
  put('preview',
    h('header', {}, h('h2', { id: 'check-title', role: 'status' })),
    p.by === 'rules' && h('p', { class: 'warned' }, t('check.by_rules')),
    p.rows.length > 0 && heads,
    written.length > 0 && h('section', {}, h('div', { class: 'grouphead' }, h('h3', {}, t('check.written'))), written.map(row)),
    p.dishes.map((d) => h('section', { class: 'meal', 'data-id': d.id }, dishHead(d), p.rows.filter((r) => r.dish === d.id && !r.home).map(row))),
    home.length > 0 && h('section', {}, h('div', { class: 'grouphead' }, h('h3', {}, t('check.home')), h('span', { class: 'hint' }, t('check.home_hint'))), home.map(row)),
    p.unused.length > 0 && h('section', { class: 'unused' }, folder('unused', t('check.unused', { n: p.unused.length }), !!U.unusedOpen, () => { U.unusedOpen = !U.unusedOpen; drawCheck(); byId('unused').focus() }),
      U.unusedOpen && h('ul', {}, p.unused.map((u) => h('li', {}, h('span', { class: 'what' }, u.text), link(t('check.use_line'), () => useLine(u.n), { 'aria-label': `${t('check.use_line')}: ${u.text}` }))))),
    h('div', { class: 'bar end' }, btn(t('check.discard'), discard, 'quiet', { id: 'discard' }), btn(t('check.again'), sortAgain, '', { id: 'again' }), p.rows.length > 0 && btn('', putPreview, 'accent', { id: 'put' })))
}
const folder = (id, text, open, onclick) => h('button', { class: 'folder', type: 'button', id, 'aria-expanded': String(open), onclick }, svg(open ? 'down' : 'right', 15), text)
const show = (el, on) => { el.hidden = !on }

function makeRow(id) {
  const edited = (change, ms) => (e) => {
    const r = rowOf(id)
    change(r, e.target.value)
    r.touched = true
    if (U.wrong?.id === id) U.wrong = null
    keepPreview(ms)
  }
  const text = (cls, max, change) => h('input', { type: 'text', class: cls, maxlength: String(max), autocomplete: 'off', placeholder: t('check.row_' + cls), 'aria-label': t('check.row_' + cls), oninput: edited(change) })
  const on = h('input', { type: 'checkbox', class: 'on', onchange: (e) => { rowOf(id).on = e.target.checked; if (U.wrong?.id === id) U.wrong = null; keepPreview() } })
  const name = text('name', 40, (r, v) => { r.name = v })
  const qty = text('qty', 60, (r, v) => { r.qty = v; r.mine = true; r.guess = false })
  const note = text('note', 60, (r, v) => { r.note = v })
  const aisle = h('select', { class: 'aisle', 'aria-label': t('check.row_aisle'), onchange: edited((r, v) => { r.aisle = v; r.aisle_by = 'user' }, 0) })
  const mark = select('', markOpts(), () => {}, { class: 'mark', 'aria-label': t('check.row_mark') })
  mark.addEventListener('change', edited((r, v) => { r.mark = v }, 0))
  const guess = h('span', { class: 'guess' }, t('check.guess'))
  const about = h('p', { class: 'about' }), bad = h('p', { class: 'bad', role: 'alert' })
  const el = h('div', { class: 'line', 'data-id': id }, on, name, h('span', { class: 'qtybox' }, qty, guess), aisle, mark, note, about, bad)
  el.addEventListener('focusout', () => setTimeout(() => widen(el)))
  return {
    el,
    show(r, fill) {
      const set = (control, v) => { if (control.value !== v && (fill || document.activeElement !== control)) control.value = v }
      el.classList.toggle('off', !r.on)
      on.checked = r.on
      on.setAttribute('aria-label', t('check.include', { name: r.name }))
      set(name, r.name)
      set(qty, r.qty)
      set(note, r.note)
      fillAisles(aisle, r.aisle)
      mark.value = r.mark
      show(guess, r.guess && r.qty)
      widen(el)
      const lines = aboutRow(r)
      about.textContent = lines.join(' · ')
      show(about, lines.length)
      const wrong = U.wrong?.id === id ? U.wrong : null
      bad.textContent = wrong ? t(wrong.key) : ''
      show(bad, wrong)
      for (const [k, control] of [['name', name], ['qty', qty]]) wrong?.field === k ? control.setAttribute('aria-invalid', 'true') : control.removeAttribute('aria-invalid')
    },
  }
}
/** A row whose words do not fit gets the layout of two lines, and keeps it: a row must not jump back while it is being edited. */
function widen(el) {
  if (el.contains(document.activeElement) || el.classList.contains('long')) return
  if ([...el.querySelectorAll('.name, .qty, .note')].some(cramped)) el.classList.add('long')
}
const pen = document.createElement('canvas').getContext('2d')
/** Measured by hand: in WebKit `scrollWidth` of a field does not count the words that are out of sight. */
function cramped(field) {
  if (!field.clientWidth) return false
  const s = getComputedStyle(field)
  pen.font = `${s.fontWeight} ${s.fontSize} ${s.fontFamily}`
  return pen.measureText(field.value).width > field.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight) - 2
}
function aboutRow(r) {
  const have = r.have && (r.have.long ? t('check.have_long', r.have) : r.have.qty && r.have.after ? t('check.have', r.have) : t('check.have_plain'))
  return [r.home && r.dish && dishOf(r.dish)?.name, r.home && t('check.' + r.home), have, r.ago != null && t('check.ago', { n: r.ago })].filter(Boolean)
}
const markOpts = () => [['', t('mark.none')], ['must', t('mark.must')], ['maybe', t('mark.maybe')]]
/** The aisles can change while a choice of them stands on the screen. */
function fillAisles(el, value) {
  const key = JSON.stringify(S.aisles)
  if (el.dataset.key !== key) {
    el.dataset.key = key
    el.replaceChildren(...S.aisles.map((a) => h('option', { value: a.id }, a.name)))
  }
  el.value = S.aisles.some((a) => a.id === value) ? value : 'other'
}

// ---------- a dish ----------
const MAX_SERVINGS = 50
function dishHead(d) {
  const step = (by) => () => {
    const dish = dishOf(d.id)
    dish.servings = Math.min(MAX_SERVINGS, Math.max(1, dish.servings + by))
    dish.guess = false
    keepPreview(150)
  }
  return h('div', { class: 'grouphead' }, h('h3', {}, d.name),
    h('span', { class: 'servings' },
      h('button', { class: 'less icon', type: 'button', 'aria-label': t('check.less', { dish: d.name }), onclick: step(-1) }, svg('minus', 14)),
      h('span', { class: 'n', 'aria-live': 'polite' }),
      h('button', { class: 'more icon', type: 'button', 'aria-label': t('check.more', { dish: d.name }), onclick: step(1) }, svg('plus', 14))),
    h('span', { class: 'guess' }, t('check.guess')), h('span', { class: 'gap' }),
    h('button', { class: 'none btn small quiet', type: 'button', onclick: () => {
      const rows = rowsOf(d.id), on = !rows.some((r) => r.on)
      for (const r of rows) r.on = on
      keepPreview()
    } }))
}
const rowsOf = (dish) => U.preview.rows.filter((r) => r.dish === dish && !r.home)
function showDish(el, d) {
  const rows = rowsOf(d.id), none = el.querySelector('.none')
  el.querySelector('.n').textContent = t('check.servings', { n: d.servings })
  el.querySelector('.less').disabled = d.servings <= 1
  el.querySelector('.more').disabled = d.servings >= MAX_SERVINGS
  show(el.querySelector('.grouphead > .guess'), d.guess)
  none.hidden = !rows.length
  none.textContent = t(rows.some((r) => r.on) ? 'check.none' : 'check.all')
}

// ---------- what to do with it ----------
async function useLine(n) {
  try {
    clearTimeout(previewTimer)
    const edit = ++D.edit
    const { preview } = await inLine(() => call('preview.line', { preview: U.preview, n }))
    if (edit !== D.edit) return keepPreview()
    usePreview(preview)
    byId('preview').querySelector('.name')?.focus()
  } catch (e) { sayError(e) }
}
async function discard() {
  usePreview(null)
  box.focus()
  try {
    await inLine(() => call('preview.discard'))
    say(t('check.discarded'))
  } catch (e) { sayError(e) }
}
async function sortAgain() {
  const p = U.preview
  if (p.rows.some((r) => r.touched) && !await confirmAsk(t('check.again_title'), t('check.again_body'), t('check.again'))) return
  if (!box.value.trim()) setText(p.text)
  sortText()
}
function showWrong(id, field, key) {
  U.wrong = { id, field, key }
  drawCheck()
  const control = byId('preview').querySelector(`[data-id="${CSS.escape(id)}"] .${field}`)
  control?.focus()
  control?.scrollIntoView({ block: 'center' })
}
async function putPreview() {
  if (U.putting) return
  const nameless = U.preview.rows.find((r) => r.on && !r.name.trim())
  if (nameless) return showWrong(nameless.id, 'name', 'check.name_needed')
  clearTimeout(previewTimer)
  U.putting = true
  drawCheck()
  let r
  try { r = await inLine(() => call('preview.put', { preview: U.preview })) } catch (e) { sayError(e) }
  U.putting = false
  if (!r || r.bad) {
    if (D.edit !== D.saved) keepPreview()
    drawCheck()
    if (r) showWrong(r.bad.row, r.bad.field, r.bad.key)
    return
  }
  clearTimeout(textTimer)
  textTimer = null
  D.text = ''
  setText('')
  usePreview(null)
  box.focus({ preventScroll: true })
  await showPut(r)
}
