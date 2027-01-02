// The quote and invoice form. Every cell is drawn once and kept, so the caret and a half-composed letter are never lost.
let form = null
let lineSeq = 0
const TERMS = ['receipt', 'net15', 'net30', 'net45', 'net60', 'month_end', 'next_month_end', 'custom']
const MAX_LINES = 100
const composing = (e) => e.isComposing || e.keyCode === 229
const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches
const label = (c) => c?.company || c?.name || ''
const zero = (v) => !v || Number(v) === 0
const clone = (v) => JSON.parse(JSON.stringify(v))
/** Every digit that was written, in the person's own way of writing numbers. */
const shown = (v) => (v === '' || v == null ? '' : new Intl.NumberFormat(lang, { maximumFractionDigits: 12 }).format(v))
const symbol = (cur) => new Intl.NumberFormat(lang, { style: 'currency', currency: cur, currencyDisplay: 'narrowSymbol' }).formatToParts(0).find((p) => p.type === 'currency')?.value ?? cur
/** The usual taxes of some countries carry the rate in their name. */
const taxLabel = (x) => (x.name.includes('%') ? x.name : `${x.name} ${plain(x.rate)}%`)
const lineTax = (x) => ({ name: x.name, rate: x.rate, parts: x.parts.map((id) => S.taxes.find((y) => y.id === id)).filter(Boolean).map((y) => ({ name: y.name, rate: y.rate })) })
const newLine = (over = {}) => ({ kind: 'item', item_id: null, name: '', description: '', qty: '1', unit: '', rate: '0', disc: '0', disc_kind: 'pct', tax_id: null, tax: null, amount: '0', ...over })
const isBlank = (d) => !d.name.trim() && !(d.description ?? '').trim() && (d.kind === 'header' || (zero(d.rate) && zero(d.disc) && (zero(d.qty) || Number(d.qty) === 1)))

// ---------- shared by the windows of this part ----------
/** The name a person knows a saved field by; '' when it has none. */
const fieldName = (f) => [`form.field.${f}`, `col.${f}`, `sums.${f}`].map(raw).find((x) => typeof x === 'string') ?? ''
/** What the process refused, as [{ field, text }]. */
const problemTexts = (list) => list.map((p) => ({ field: p.field, text: say_(p.key, p.vars) }))
/** Asks about something changed elsewhere meanwhile. Gives 'load', 'mine', 'new', 'leave' or undefined to keep writing. */
function askConflict({ gone, fields = [] }) {
  const names = [...new Set(fields.map(fieldName).filter(Boolean))].join(', ')
  return dialog({
    title: t(gone ? 'conflict.gone' : 'conflict.title'), width: 480,
    body: h('div', { class: 'stack' }, gone ? h('p', {}, t('conflict.gone_body')) : [names && h('p', {}, t('conflict.body', { fields: names })), h('p', { class: 'dim' }, t('conflict.load_note'))]),
    buttons: gone
      ? [{ label: t('conflict.as_new'), run: () => 'new' }, { label: t('act.leave'), run: () => 'leave' }]
      : [{ label: t('conflict.load'), run: () => 'load' }, { label: t('conflict.mine'), run: () => 'mine' }, { label: t('act.stay'), run: () => undefined }],
  })
}

/** A number field. `set` gets decimal text, and `wrong(true)` runs while it is not a number. */
function numInput(name, value, set, { wrong = () => {}, empty = false, ...props } = {}) {
  const write = (v) => (empty && zero(v) ? '' : shown(v || '0'))
  const el = h('input', {
    class: 'num', inputmode: 'decimal', autocomplete: 'off', 'aria-label': name, value: write(value), ...props,
    onmousedown: (e) => { if (document.activeElement !== el) { e.preventDefault(); el.focus() } },
    onfocus: () => el.select(),
    oninput: () => { const v = parseNum(el.value); wrong(v === null); if (v !== null) set(v) },
    onblur: () => { const v = parseNum(el.value); if (v !== null) el.value = write(v); form?.flush?.() },
  })
  el.write = (v) => { el.value = write(v) }
  return el
}
const grow = (el) => { el.style.height = 'auto'; el.style.height = `${el.scrollHeight}px` }

/**
 * A list under `at` that is walked with the arrows while the typing stays in `input`. Without `input` it brings its own
 * search field. `rows(q)` gives [{ draw, run }], `foot(q)` the ones that always stay below them.
 */
function openList(at, { input = null, rows, foot = () => [], none = '', width = 0, name = '' }) {
  closeMenu()
  const own = !input
  input ??= h('input', { type: 'text', autocomplete: 'off', placeholder: t('form.find'), 'aria-label': t('form.find') })
  const list = h('div', { class: 'opts', role: 'listbox', id: 'opts', 'aria-label': name }), below = h('div', { class: 'opts-foot' })
  const box = h('div', { class: 'menu pick-menu', onmousedown: (e) => { if (e.target !== input) e.preventDefault() } }, own && h('div', { class: 'opts-find' }, svg('find', 14), input), list, below)
  let all = [], on = -1
  const mark = (n) => {
    all[on]?.el.classList.remove('on')
    on = n
    all[on]?.el.classList.add('on')
    all[on]?.el.scrollIntoView({ block: 'nearest' })
    if (on >= 0) input.setAttribute('aria-activedescendant', all[on].el.id); else input.removeAttribute('aria-activedescendant')
  }
  const paint = () => {
    const q = input.value.trim(), top = rows(q), end = foot(q).filter(Boolean)
    all = [...top, ...end].map((r, i) => ({ ...r, el: h('div', { class: 'opt', role: 'option', id: `opt-${i}`, onclick: () => take(i), onmousemove: () => on !== i && mark(i) }, r.draw) }))
    list.replaceChildren(...all.slice(0, top.length).map((r) => r.el))
    if (!top.length && none) list.append(h('p', { class: 'dim' }, none))
    below.replaceChildren(...all.slice(top.length).map((r) => r.el))
    below.hidden = !end.length
    list.hidden = !top.length && !none
    on = -1
    if (own && top.length) mark(0)
    place()
  }
  const place = () => {
    const r = at.getBoundingClientRect()
    box.style.width = `${Math.min(Math.max(r.width, width), innerWidth - 12)}px`
    const tall = box.offsetHeight, under = innerHeight - r.bottom - 10
    box.style.left = `${Math.max(6, Math.min(r.left, innerWidth - box.offsetWidth - 6))}px`
    box.style.top = `${tall > under && r.top - tall - 4 >= 6 ? r.top - tall - 4 : Math.min(r.bottom + 4, Math.max(6, innerHeight - tall - 6))}px`
  }
  const take = (i) => { const { run } = all[i]; closeMenu(); run() }
  const key = (e) => {
    if (composing(e) || !all.length) return false
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') mark((on + (e.key === 'ArrowDown' ? 1 : on < 0 ? 0 : -1) + all.length) % (all.length || 1))
    else if (e.key === 'Enter' && on >= 0) take(on)
    else if (e.key === 'Escape') closeMenu()
    else if (e.key === 'Tab' && own) { closeMenu(); return false }
    else return false
    e.preventDefault()
    e.stopPropagation()
    return true
  }
  if (own) { input.addEventListener('input', paint); input.addEventListener('keydown', key) }
  document.body.append(box)
  openMenu = { box, at }
  at.setAttribute('aria-expanded', 'true')
  paint()
  if (own) input.focus({ preventScroll: true })
  return { box, key, paint, place, open: () => openMenu?.box === box }
}
/** Puts the open list away and leaves the typing where it is. */
function dropMenu() {
  openMenu?.box.remove()
  openMenu?.at.removeAttribute('aria-expanded')
  openMenu = null
}

// ---------- the screen ----------
screens.form = async (route, root) => {
  form = null
  root.replaceChildren(grayLines(6))
  try {
    const { kind, id, from_quote, copy_of, contact_id, read } = route
    const doc = read?.doc ? clone(read.doc) : id ? await call('doc.edit', { id }) : await call('doc.new', { kind, from_quote, copy_of, contact_id })
    const kept = id || read ? null : await call('draft.get', { kind }).catch(() => null)
    if (!root.isConnected) return
    drawForm(root, doc, { read, kept: kept?.doc ? kept : null, from_quote, focus: route.focus })
    root.refresh = readForm
  } catch (e) {
    root.replaceChildren(failed(e, () => screens.form(route, root)))
  }
}

/** What changed elsewhere: a form nothing was written in follows, else the person is told and what they wrote stays. */
async function readForm() {
  const f = form
  if (!f || f.saving) return null
  const now = f.doc.id ? await call('doc.edit', { id: f.doc.id }).catch((e) => { if (String(e.message).includes('error.gone')) return null; throw e }) : undefined
  return () => {
    if (form !== f || f.saving) return
    for (const l of f.lines) if (l.el.tax && l.el.tax !== document.activeElement) paintTax(l)
    paintContact(false)
    if (now === undefined || now?.rev === f.doc.rev) return
    if (now && !isDirty() && !f.pasted.trim() && !f.reading) { TYPED.field = null; return drawForm(f.root, now, { kept: f.kept }) }
    f.newer = now ? 'conflict.title' : 'conflict.gone'
    paintTops()
  }
}
function loadNewer(f) {
  call('draft.drop', { kind: f.kind }).catch(() => {})
  return leaveTo(f, { at: 'form', kind: f.kind, id: f.doc.id })
}

function drawForm(root, doc, { read = null, kept = null, from_quote = null, focus = null, dirty = false } = {}) {
  clearInterval(form?.beat)
  form?.watch.disconnect()
  const f = form = {
    root, kind: doc.kind, doc: { ...doc, lines: undefined, files: doc.files ?? [] }, lines: [], el: {}, msg: {}, errs: {}, hints: {}, wrong: new Set(), problems: [],
    totals: null, asked: 0, dueAsked: 0, kept, wrote: false, newFiles: [], goneFiles: [], pasted: read?.text ?? '', newContact: read?.new_contact ?? '', reach: read?.reach ?? null, from_quote, open: false,
  }
  // A name that wraps differently in a narrower column needs another height.
  f.watch = new ResizeObserver((list) => requestAnimationFrame(() => { for (const { target, contentRect } of list) { const l = f.lines.find((x) => x.el.name === target); if (l && l.width !== contentRect.width) { l.width = contentRect.width; sizeLine(l) } } }))
  f.flush = () => { if (f.timer) recalc(true) }
  const quote = f.kind === 'quote', sent = !!doc.id && doc.status !== 'draft'
  const title = doc.id ? t('form.edit', { number: doc.number }) : t(`form.new_${f.kind}`)
  f.node = h('div', { class: 'form', id: 'form' },
    h('div', { class: 'hd' }, svg(f.kind, 22), h('h1', {}, title),
      h('label', { class: 'sw' }, h('input', { type: 'checkbox', role: 'switch', checked: S.settings.simple, onchange: (e) => setSimple(e.target.checked) }), h('span', {}, t('form.simple'))),
      h('span', { class: 'gap' }),
      h('button', { class: 'btn', type: 'button', id: 'fill', onclick: () => showPaste(true) }, h('span', { class: 'spark' }, svg('spark', 15)), t('form.fill')),
      icoBtn('x', t('act.close'), leaveForm)),
    h('div', { class: 'mid' },
      f.el.paste = h('aside', { class: 'paste', hidden: true, 'aria-label': t('form.pasted') }),
      f.el.sheet = h('div', { class: 'sheet', onscroll: () => { if (openMenu && f.el.lines.contains(openMenu.at)) dropMenu() } },
        f.el.tops = h('div', { class: 'tops' }),
        h('div', { class: 'zone gray' }, contactRow()),
        h('div', { class: 'zone' }, headRows(quote)),
        lineTable(),
        h('div', { class: 'under' },
          h('div', { class: 'left' },
            h('div', { class: 'bar' },
              h('span', { class: 'duo' },
                h('button', { class: 'btn', type: 'button', id: 'add-line', onclick: () => addLine(f.lines.length, {}, true) }, svg('plus', 14), t('form.add_line')),
                h('button', { class: 'btn', type: 'button', 'aria-label': t('form.add_kind'), title: t('form.add_kind'), onclick: (e) => menu(e.currentTarget, [{ label: t('form.add_line'), run: () => addLine(f.lines.length, {}, true) }, { label: t('form.add_header'), run: () => addLine(f.lines.length, { kind: 'header' }, true) }]) }, svg('down', 13))),
              h('button', { class: 'btn', type: 'button', id: 'add-many', onclick: () => addMany(f.lines.length) }, svg('box', 14), t('form.add_many'))),
            longText('note', t(quote ? 'form.note_quote' : 'form.note_invoice'), 3)),
          totalsBox()),
        h('div', { class: 'under last' }, longText('conditions', t('form.conditions'), 3), filesBox()))),
    h('div', { class: 'foot' },
      h('button', { class: 'btn', type: 'button', id: 'save-draft', onclick: () => saveForm(sent ? 'keep' : 'draft') }, t(sent ? 'act.save' : 'act.save_draft')),
      h('span', { class: 'duo' },
        h('button', { class: 'btn pri', type: 'button', id: 'save-send', onclick: () => saveForm('send') }, t('act.save_send')),
        h('button', { class: 'btn pri', type: 'button', id: 'save-more', 'aria-label': t('act.more'), onclick: (e) => menu(e.currentTarget, [{ label: t('act.save_print'), icon: 'pdf', act: 'save-print', run: () => saveForm('print') }]) }, svg('up', 13))),
      btn(t('act.cancel'), leaveForm, 'bare', { id: 'cancel' }),
      h('span', { class: 'gap' }),
      h('div', { class: 'sum num' }, f.el.footTotal = h('b', { 'aria-live': 'polite' }), f.el.footQty = h('small', {}))),
    f.el.live = h('span', { class: 'unseen', 'aria-live': 'polite' }))
  for (const l of doc.lines) f.lines.push(makeLine(l))
  if (!f.lines.length) f.lines.push(makeLine(newLine()))
  if (read) takeHints(read)
  f.el.lines.append(...f.lines.map((l) => l.node))
  root.replaceChildren(f.node)
  renumber()
  for (const l of f.lines) sizeLine(l)
  for (const k of ['note', 'conditions']) grow(f.el[k])
  paintContact(false)
  paintSimple()
  paintTops()
  paintFiles()
  paintPaste()
  recalc(true)
  f.start = dirty || read ? '' : snapshot()
  f.last = read ? '' : snapshot()
  leaveGuard = leaveCheck
  f.beat = setInterval(keepDraft, 2000)
  const first = focus === 'due' ? f.el.due : doc.contact_id ? f.lines[0].el.name : f.el.contact
  first?.focus({ preventScroll: focus !== 'due' })
  if (focus === 'due') f.el.due.scrollIntoView({ block: 'center' })
}

// ---------- what is written, as the process wants it ----------
/** The document without its empty lines, and which line each of those sent is. */
function payload() {
  const lines = form.lines.filter((l) => !isBlank(l.data))
  return { doc: { ...form.doc, lines: lines.map((l) => ({ ...l.data })) }, lines }
}
const snapshot = () => JSON.stringify(payload().doc)
const isDirty = () => !!form && (snapshot() !== form.start || form.wrong.size > 0)

/** Something was changed by hand: its mark and its complaint go away. */
function touched(key, { calc = true } = {}) {
  const f = form
  if (!f) return
  if (f.hints[key]) { delete f.hints[key]; paintField(key) }
  clearProblem(key)
  if (calc) recalc()
}
function recalc(now = false) {
  const f = form
  if (!f) return
  clearTimeout(f.timer)
  f.timer = setTimeout(async () => {
    f.timer = 0
    if (form !== f) return
    const mine = ++f.asked, { doc, lines } = payload()
    try {
      const out = await call('calc', { doc })
      if (form !== f || mine !== f.asked) return
      f.totals = { ...out, of: new Map(lines.map((l, i) => [l, out.lines[i] ?? '0'])) }
      liveProblems(out.problems ?? [], lines)
      paintTotals()
    } catch (e) { if (form === f && mine === f.asked) sayError(e) }
  }, now ? 0 : 200)
}
/** Numbers that cannot be are told while writing; what is only missing waits for the save. */
function liveProblems(list, lines) {
  const found = list.filter((p) => /^(lines\.\d+\.(qty|rate|disc)|disc|shipping|adjust|total)$/.test(p.field))
  for (const key of Object.keys(form.errs)) if (form.errs[key].live) { delete form.errs[key]; paintField(key) }
  for (const p of found) { const key = lineKey(p.field, lines); if (!form.errs[key]) { form.errs[key] = { text: say_(p.key, p.vars), live: true }; paintField(key) } }
}
/** "lines.2.rate" of what was sent → the key of that line on the screen. */
function lineKey(field, lines) {
  const m = /^lines\.(\d+)(?:\.(\w+))?$/.exec(field)
  return m && lines[m[1]] ? `${lines[m[1]].id}.${m[2] ?? 'name'}` : field
}
const lineOf = (key) => form.lines.find((l) => key.startsWith(l.id + '.'))
const elementOf = (key) => { const l = lineOf(key); return l ? l.el[key.split('.')[1]] ?? l.el.name : form.el[{ total: 'adjust', lines: 'addLine', due_before: 'due' }[key] ?? key] }

function paintField(key) {
  const f = form, el = elementOf(key), err = f.errs[key], hint = f.hints[key], line = lineOf(key)
  if (el) {
    el.classList.toggle('bad-in', !!err)
    if (err) el.setAttribute('aria-invalid', 'true'); else el.removeAttribute('aria-invalid')
    for (const level of ['ai', 'doubt', 'past']) el.classList.toggle(`by-${level}`, hint?.level === level)
    el.title = hint?.key ? say_(hint.key, hint.vars) : ''
  }
  if (line) paintLineNotes(line)
  else f.msg[key]?.replaceChildren(...[err && h('span', { class: 'bad-text' }, err.text), hint?.level === 'doubt' && doubtText(hint)].filter(Boolean))
}
const doubtText = (hint, name = '') => h('span', { class: 'doubt-text' }, h('i', { class: 'doubt' }), name && h('b', {}, name), hint.key ? say_(hint.key, hint.vars) : t('form.check'))
function setProblem(key, text) { form.errs[key] = { text }; paintField(key) }
function clearProblem(key) {
  const f = form
  const were = Object.keys(f.errs).filter((k) => k === key || (key.endsWith('.name') && k === 'lines') || (k === 'total' && !lineOf(key)))
  for (const k of were) { delete f.errs[k]; paintField(k) }
  const left = f.problems.filter((p) => p.key !== key && !were.includes(p.key))
  if (left.length !== f.problems.length) { f.problems = left; paintTops() }
}
function notNumber(key, bad) {
  const f = form
  if (bad === f.wrong.has(key)) return
  if (bad) { f.wrong.add(key); setProblem(key, t('bad.number')) } else { f.wrong.delete(key); delete f.errs[key]; paintField(key) }
}

// ---------- above the form: what to know first ----------
function paintTops() {
  const f = form
  f.el.tops.replaceChildren(...[
    f.newer && h('div', { class: 'top-note', id: 'form-newer', role: 'status' }, svg('refresh', 15), h('span', {}, `${t(f.newer)}. ${t(f.newer === 'conflict.gone' ? 'conflict.gone_body' : 'conflict.load_note')}`), h('span', { class: 'gap' }), f.newer !== 'conflict.gone' && btn(t('conflict.load'), () => loadNewer(f), 'sm', { id: 'form-load' })),
    f.kept && h('div', { class: 'top-note' }, svg('undo', 15), h('span', {}, t('form.kept', { when: f.kept.at ? when(f.kept.at) : '' }).trim()), h('span', { class: 'gap' }), btn(t('form.kept_open'), openKept, 'sm', { id: 'kept-open' }), btn(t('form.kept_drop'), dropKept, 'sm bare')),
    f.from_quote && h('div', { class: 'top-note blue' }, svg('quote', 15), h('span', {}, t('form.from_quote'))),
    ...(f.notices ?? []).map((n) => h('div', { class: 'top-note' }, svg('spark', 15), h('span', {}, say_(n.key, n.vars)), h('span', { class: 'gap' }), icoBtn('x', t('act.close'), () => { f.notices = f.notices.filter((x) => x !== n); paintTops() }, { class: 'icon sm' }))),
    f.problems.length > 0 && h('div', { class: 'probs', role: 'alert', id: 'problems' },
      h('ul', {}, f.problems.map((p) => h('li', {}, h('button', { type: 'button', onclick: () => showField(p.key) }, p.text)))),
      icoBtn('x', t('act.close'), () => { f.problems = []; paintTops() }, { class: 'icon sm' })),
  ].filter(Boolean))
}
function showField(key) {
  if (['disc', 'shipping', 'adjust', 'total'].includes(key)) openTotals()
  const el = elementOf(key)
  el?.focus({ preventScroll: true })
  el?.scrollIntoView({ block: 'center', behavior: calm() ? 'auto' : 'smooth' })
}
function showProblems(list) {
  const f = form
  for (const key of Object.keys(f.errs)) if (!f.wrong.has(key)) { delete f.errs[key]; paintField(key) }
  f.problems = list
  for (const p of list) if (!f.errs[p.key]) setProblem(p.key, p.text)
  paintTops()
  f.el.sheet.scrollTop = 0
  const first = list.map((p) => elementOf(p.key)).find(Boolean)
  first?.focus({ preventScroll: true })
  // The box stays in sight when the first field fits below it.
  if (first && first.getBoundingClientRect().bottom > f.el.sheet.getBoundingClientRect().bottom - 20) first.scrollIntoView({ block: 'center' })
}

async function openKept() {
  const f = form, kept = f.kept.doc
  if (isDirty() && !(await confirmAsk(t('form.replace'), t('form.replace_body'), t('form.kept_open')))) return
  drawForm(f.root, kept, { dirty: true })
  form.wrote = true
}
function dropKept() {
  form.kept = null
  paintTops()
  if (!form.wrote) call('draft.drop', { kind: form.kind }).catch(() => {})
}
/** What is being written is put aside every two seconds, so a closed app loses nothing. */
function keepDraft() {
  const f = form
  if (!f?.node.isConnected) { clearInterval(f?.beat); return }
  if (f.saving) return
  const now = snapshot()
  if (now === f.last || now === f.start) return
  f.last = now
  f.wrote = true
  call('draft.keep', { kind: f.kind, doc: payload().doc }).catch(() => { f.last = '' })
}

// ---------- the customer ----------
function row(key, name, control, { req = false } = {}) {
  form.msg[key] = h('div', { class: 'f-msg' })
  return h('div', { class: 'f' }, h('label', { class: req ? 'req' : null, for: `f-${key}` }, name + (req ? '*' : '')), h('div', { class: 'f-in' }, control, form.msg[key]))
}
function contactRow() {
  const f = form
  f.el.contact = h('button', { class: 'pick-in', type: 'button', id: 'f-contact', 'data-f': 'contact', 'aria-haspopup': 'listbox', onclick: pickContact, onkeydown: (e) => { if (e.key === 'ArrowDown') { e.preventDefault(); e.stopPropagation(); pickContact() } } })
  f.el.currency = select(f.doc.currency, currencies(f.doc.currency).map((c) => [c, c]), (v) => { f.doc.currency = v; touched('currency'); paintCurrency() }, { 'data-f': 'currency', 'aria-label': t('form.currency'), title: t('form.currency') })
  f.msg.currency = h('div', { class: 'f-msg' })
  f.el.who = h('div', { class: 'who' })
  return [row('contact', t('form.contact'), h('div', { class: 'f-line' }, f.el.contact, f.el.currency, f.el.addNew = h('span', {})), { req: true }), f.msg.currency, f.el.who]
}
function pickContact() {
  const at = form.el.contact
  openList(at, {
    width: 320, name: t('form.contact'), none: t('form.no_contact'),
    rows: (q) => S.contacts.filter((c) => !c.hidden && [c.name, c.company, ...c.emails].some((x) => x.toLowerCase().includes(q.toLowerCase()))).map((c) => ({
      draw: [h('i', { class: 'orb-letter', 'aria-hidden': 'true' }, [...label(c)][0]), h('span', {}, h('b', { class: 'cut' }, label(c)), c.company && c.name && h('small', { class: 'cut' }, c.name)), c.id === form.doc.contact_id && svg('check', 14)],
      run: () => setContact(c),
    })),
    foot: (q) => [{ draw: [svg('plus', 14), h('span', {}, q ? t('form.add_contact', { name: q }) : t('new.contact'))], run: () => addContact(q) }],
  })
}
async function addContact(name) {
  const mine = [S.settings.me.email, S.settings.me.phone], { emails = [], phone = '' } = form.reach ?? {}
  const c = await contactDialog(null, { name, emails: emails.filter((x) => !mine.includes(x)), phone: mine.includes(phone) ? '' : phone })
  if (c) setContact(c)
}
/** The customer's own terms, date and currency come along, but a date a person chose stays. */
function setContact(c) {
  const f = form, currency = c.currency || S.settings.currency
  f.doc.contact_id = c.id
  f.newContact = ''
  if (f.kind === 'invoice' && c.terms && f.doc.terms !== 'custom') { f.doc.terms = c.terms; f.el.terms.value = c.terms; askDue() }
  if (currency !== f.doc.currency) {
    f.doc.currency = currency
    f.el.currency.value = currency
    if (f.lines.some((l) => !zero(l.data.rate))) say(t('form.currency_now', { currency }))
    paintCurrency()
  }
  touched('contact')
  paintContact(true)
}
function paintContact(slide) {
  const f = form, c = S.contacts.find((x) => x.id === f.doc.contact_id)
  f.el.contact.replaceChildren(h('span', { class: c ? 'cut' : 'cut dim' }, c ? label(c) : t('form.pick_contact')), svg('down', 14))
  f.el.contact.setAttribute('aria-label', c ? `${t('form.contact')}: ${label(c)}` : t('form.pick_contact'))
  f.el.addNew.replaceChildren(...(f.newContact && !c ? [h('button', { class: 'btn', type: 'button', id: 'add-new-contact', onclick: () => addContact(f.newContact) }, svg('plus', 14), t('form.add_contact', { name: f.newContact }))] : []))
  const part = (name, text) => h('div', {}, h('small', {}, name), h('p', { class: text ? null : 'dim' }, text || t('form.none')))
  f.el.who.replaceChildren(...(c ? [h('div', {}, h('div', { class: 'who-in' }, part(t('form.billing'), c.billing), part(t('form.shipping'), c.shipping), c.note && part(t('form.remarks'), c.note), link(t('do.edit'), async () => { if (await contactDialog(c)) paintContact(false) })))] : []))
  f.el.who.classList.remove('open')
  if (c) { if (slide) f.el.who.getBoundingClientRect(); f.el.who.classList.add('open') }
}
function paintCurrency() {
  for (const l of form.lines) l.el.disc_kind?.options[1].replaceChildren(symbol(form.doc.currency))
  form.el.disc_kind.options[1].replaceChildren(symbol(form.doc.currency))
}

// ---------- number, dates ----------
function headRows(quote) {
  const f = form, d = f.doc
  f.el.number = h('input', { id: 'f-number', 'data-f': 'number', value: d.number, maxlength: 60, autocomplete: 'off', oninput: (e) => { d.number = e.target.value.trim(); d.auto_number = false; touched('number', { calc: false }) } })
  f.el.ref = h('input', { id: 'f-ref', 'data-f': 'ref', value: d.ref, maxlength: 60, autocomplete: 'off', oninput: (e) => { d.ref = e.target.value; touched('ref', { calc: false }) } })
  f.el.date = h('input', { type: 'date', id: 'f-date', 'data-f': 'date', value: d.date, max: '9999-12-31', onchange: (e) => { d.date = e.target.value; touched('date', { calc: false }); askDue() } })
  f.el.due = h('input', { type: 'date', id: 'f-due', 'data-f': 'due', value: d.due, max: '9999-12-31', onchange: (e) => { d.due = e.target.value; touched('due', { calc: false }); if (!quote) { d.terms = f.el.terms.value = 'custom'; paintDue() } } })
  f.el.terms = select(d.terms || 'receipt', TERMS.map((x) => [x, t(`terms.${x}`)]), (v) => { d.terms = v; touched('terms', { calc: false }); paintDue(); askDue() }, { id: 'f-terms', 'data-f': 'terms' })
  f.msg.due = h('div', { class: 'f-msg' })
  paintDue()
  const pair = (key, name, el) => h('div', { class: 'pair' }, h('label', { for: `f-${key}` }, name), el)
  f.el.refRow = row('ref', t(`col.ref_${f.kind}`), f.el.ref)
  return [
    row('number', t(`form.number_${f.kind}`), h('span', { class: 'in-with' }, f.el.number, icoBtn('gear', t('form.number_set'), setNumbers, { class: 'icon sm', id: 'number-set' })), { req: true }),
    f.el.refRow,
    row('date', t('col.date'), h('div', { class: 'f-line dates' }, f.el.date, !quote && pair('terms', t('terms.label'), f.el.terms), pair('due', t(quote ? 'col.expiry' : 'col.due'), f.el.due), f.msg.due), { req: true }),
  ]
}
const paintDue = () => form.el.due.classList.toggle('auto', form.kind === 'invoice' && form.doc.terms !== 'custom')
/** The due date follows the date and the terms; an older answer that comes late is dropped. */
async function askDue() {
  const f = form, { date, terms } = f.doc
  if (f.kind !== 'invoice' || terms === 'custom' || !date) return
  const mine = ++f.dueAsked
  try {
    const { due } = await call('due', { date, terms })
    if (form !== f || mine !== f.dueAsked || f.doc.terms === 'custom') return
    f.doc.due = f.el.due.value = due
    touched('due', { calc: false })
  } catch (e) { sayError(e) }
}
async function setNumbers() {
  const f = form, saved = await numberDialog(f.kind)
  if (!saved || form !== f) return
  const n = saved.numbers[f.kind]
  if (f.doc.id) return
  f.doc.auto_number = n.auto
  if (n.auto) f.doc.number = f.el.number.value = n.prefix + n.next
  touched('number', { calc: false })
  if (!n.auto) f.el.number.focus()
}

// ---------- lines ----------
function lineTable() {
  const f = form
  const inclusive = select(f.doc.inclusive ? '1' : '0', [['0', t('form.exclusive')], ['1', t('form.inclusive')]], (v) => { f.doc.inclusive = v === '1'; touched('inclusive') }, { 'data-f': 'inclusive', 'aria-label': t('form.tax_way') })
  f.el.inclusive = inclusive
  f.el.lines = h('div', { class: 'ln-body' })
  return h('div', { class: 'lines' },
    h('div', { class: 'ln-cap' }, h('h2', {}, t('form.items')), h('span', { class: 'gap' }), inclusive),
    h('div', { class: 'ln-head', 'aria-hidden': 'true' }, h('span', {}, t('form.item')), ['qty', 'rate', 'disc'].map((c) => h('span', { class: 'r' }, t(`col.${c}`))), h('span', {}, t('col.tax')), h('span', { class: 'r' }, t('col.amount'))),
    f.el.lines)
}
function taxOptions(d) {
  const one = S.taxes.filter((x) => !x.parts.length), many = S.taxes.filter((x) => x.parts.length)
  const kept = d.tax && !S.taxes.some((x) => x.id === d.tax_id && x.name === d.tax.name && Number(x.rate) === Number(d.tax.rate))
  const option = (v, text) => h('option', { value: v }, text)
  return [option('', t('form.no_tax')), kept && option('kept', taxLabel(d.tax)), one.map((x) => option(x.id, taxLabel(x))), many.length > 0 && h('optgroup', { label: t('form.tax_groups') }, many.map((x) => option(x.id, taxLabel(x)))), option('new', `+ ${t('new.tax')}`)].flat().filter(Boolean)
}
function paintTax(l) {
  const { data: d, el } = l
  el.tax.replaceChildren(...taxOptions(d))
  el.tax.value = !d.tax ? '' : el.tax.querySelector('[value=kept]') ? 'kept' : d.tax_id
  el.tax.classList.toggle('empty-pick', !d.tax)
  el.tax.title = d.tax ? taxLabel(d.tax) : ''
}
/** One line: what it holds and its cells. */
function makeLine(data) {
  const f = form, d = { ...newLine(), ...data }, l = { id: `l${++lineSeq}`, data: d, el: {} }, key = (k) => `${l.id}.${k}`
  const text = (k, props) => (l.el[k] = h('textarea', { rows: 1, 'data-f': k, value: d[k], autocomplete: 'off', ...props }))
  const number = (k, name, props) => (l.el[k] = numInput(name, d[k], (v) => { d[k] = v; touched(key(k)); wideCells() }, { 'data-f': k, wrong: (bad) => notNumber(key(k), bad), ...props }))
  const tools = h('div', { class: 'ln-tools' },
    h('button', { class: 'grab', type: 'button', 'aria-label': t('form.move'), title: t('form.move'), onpointerdown: (e) => startDrag(l, e), onkeydown: (e) => altMove(l, e) }, svg('grip', 14)),
    icoBtn('more', t('form.line_menu'), (e) => lineMenu(l, e.currentTarget), { class: 'icon sm', 'data-act': 'line-menu' }),
    icoBtn('x', t('form.line_remove'), () => removeLine(l), { class: 'icon sm red-x', 'data-act': 'line-remove' }))
  l.notes = h('div', { class: 'ln-notes' })
  l.idea = h('div', { class: 'ln-idea' })
  if (d.kind === 'header') {
    text('name', { 'aria-label': t('form.header'), placeholder: t('form.header_hint'), maxlength: 200, oninput: (e) => { d.name = oneLine(e.target); touched(key('name'), { calc: false }); grow(e.target) } })
    l.node = h('div', { class: 'ln header', role: 'group', onkeydown: (e) => lineKeys(l, e) }, h('div', { class: 'c name' }, l.el.name), l.notes, tools)
    f.watch.observe(l.el.name)
    return l
  }
  text('name', {
    class: 'ln-name', 'aria-label': t('form.item'), placeholder: t('form.item_hint'), maxlength: 200, role: 'combobox', 'aria-expanded': 'false', 'aria-controls': 'opts',
    oninput: (e) => {
      d.name = oneLine(e.target)
      const item = S.items.find((i) => i.id === d.item_id)
      if (item && !d.name.includes(item.name)) d.item_id = null
      touched(key('name'))
      sizeLine(l)
      suggest(l)
    },
    onclick: () => { if (!f.list?.open()) suggest(l) },
    onblur: () => setTimeout(() => { if (f.list?.open() && f.list.line === l && document.activeElement !== l.el.name) dropMenu() }),
  })
  text('description', { class: 'ln-desc', 'aria-label': t('col.description'), placeholder: t('form.desc_hint'), maxlength: 1000, oninput: (e) => { d.description = e.target.value; touched(key('description'), { calc: false }); grow(e.target) }, onblur: () => sizeLine(l) })
  number('qty', t('col.qty'))
  l.el.unit = h('input', { class: 'ln-unit', 'data-f': 'unit', 'aria-label': t('col.unit'), placeholder: t('col.unit'), maxlength: 20, value: d.unit, oninput: (e) => { d.unit = e.target.value; touched(key('unit'), { calc: false }) } })
  number('rate', t('col.rate'))
  l.el.past = h('button', { class: 'link past', type: 'button', onclick: () => pastRates(l) }, t('form.past'))
  number('disc', t('col.disc'))
  l.el.disc_kind = select(d.disc_kind, [['pct', '%'], ['amt', symbol(f.doc.currency)]], (v) => { d.disc_kind = v; touched(key('disc')) }, { class: 'tiny', 'aria-label': t('form.disc_kind'), 'data-f': 'disc_kind' })
  l.el.tax = h('select', { 'data-f': 'tax', 'aria-label': t('col.tax'), onchange: (e) => pickTax(l, e.target.value) })
  paintTax(l)
  l.el.amount = h('b', { class: 'num' })
  l.node = h('div', { class: 'ln', role: 'group', onkeydown: (e) => lineKeys(l, e) },
    h('div', { class: 'c name' }, l.el.name, l.el.description),
    h('div', { class: 'c qty' }, l.el.qty, l.el.unit),
    h('div', { class: 'c rate' }, l.el.rate, l.el.past),
    h('div', { class: 'c disc' }, l.el.disc, l.el.disc_kind),
    h('div', { class: 'c tax' }, l.el.tax),
    h('div', { class: 'c amount' }, l.el.amount),
    l.notes, l.idea, tools)
  f.watch.observe(l.el.name)
  return l
}
/** A pasted line break would make two lines of one name. */
function oneLine(el) {
  if (/\n/.test(el.value)) { const at = el.selectionStart; el.value = el.value.replace(/\s*\n\s*/g, ' '); el.setSelectionRange(at, at) }
  return el.value
}
function sizeLine(l) {
  const { name, description, past } = l.el
  grow(name)
  if (!description) return
  const named = !!l.data.name.trim()
  description.hidden = !named && !l.data.description && document.activeElement !== description
  past.hidden = !named
  if (!description.hidden) grow(description)
}
function renumber() {
  form.lines.forEach((l, i) => { l.node.dataset.line = l.node.dataset.id = i; l.node.setAttribute('aria-label', t('form.line_n', { n: i + 1 })) })
  wideCells()
}
/** The number columns are as wide as the longest number in them. */
function wideCells() {
  const { style } = form.el.lines.parentElement, longest = (get, least) => Math.max(least, ...form.lines.map((l) => (get(l.el) ?? '').length))
  for (const [k, least] of [['qty', 5], ['rate', 5], ['disc', 2]]) style.setProperty(`--${k}`, longest((el) => el[k]?.value, least))
  style.setProperty('--amount', longest((el) => el.amount?.textContent, 5))
}
function paintLineNotes(l) {
  const f = form, out = []
  for (const k of ['name', 'description', 'qty', 'rate', 'disc', 'tax']) {
    const err = f.errs[`${l.id}.${k}`], hint = f.hints[`${l.id}.${k}`], name = { name: t('form.item'), description: t('col.description') }[k] ?? t(`col.${k}`)
    if (err) out.push(h('span', { class: 'bad-text' }, h('b', {}, name), err.text))
    if (hint?.level === 'doubt') out.push(doubtText(hint, name))
  }
  l.notes.replaceChildren(...out)
  l.el.past?.classList.toggle('marked', f.hints[`${l.id}.rate`]?.level === 'past')
}

/** A new line takes the tax of the one above once any line has a tax. */
function taxAbove(at) {
  const above = form.lines.slice(0, at).reverse().find((l) => l.data.kind === 'item')?.data
  return above?.tax ? { tax_id: above.tax_id, tax: clone(above.tax) } : {}
}
function addLine(at, over = {}, focus = false) {
  const f = form
  if (f.lines.length >= MAX_LINES) { say(t('bad.too_many_lines'), { error: true }); return null }
  const l = makeLine(newLine({ ...(over.kind === 'header' ? {} : taxAbove(at)), ...over }))
  f.lines.splice(at, 0, l)
  f.el.lines.insertBefore(l.node, f.lines[at + 1]?.node ?? null)
  renumber()
  sizeLine(l)
  paintTotals()
  if (focus) { l.el.name.focus(); l.node.scrollIntoView({ block: 'nearest' }) }
  recalc()
  return l
}
function removeLine(l) {
  const f = form, at = f.lines.indexOf(l), next = f.lines[at + 1] ?? f.lines[at - 1]
  const blank = isBlank(l.data)
  for (const box of [f.errs, f.hints]) for (const k of Object.keys(box)) if (k.startsWith(l.id + '.')) delete box[k]
  for (const k of [...f.wrong]) if (k.startsWith(l.id + '.')) f.wrong.delete(k)
  f.problems = f.problems.filter((p) => !p.key.startsWith(l.id + '.'))
  paintTops()
  l.node.remove()
  f.lines.splice(at, 1)
  const stand = next ? null : addLine(0, {}, true)
  next?.el.name.focus({ preventScroll: true })
  renumber()
  recalc()
  if (blank) return
  say(t('form.line_removed'), { act: [t('act.undo'), () => {
    if (form !== f) return
    if (stand && isBlank(stand.data)) { stand.node.remove(); f.lines.splice(f.lines.indexOf(stand), 1) }
    addLine(Math.min(at, f.lines.length), l.data, true)
  }] })
}
function lineMenu(l, at) {
  const f = form, i = () => f.lines.indexOf(l), item = l.data.kind === 'item'
  menu(at, [
    item && { label: t('form.describe'), icon: 'spark', act: 'describe', run: () => describe(l) },
    item && null,
    { label: t('do.copy'), act: 'line-copy', run: () => addLine(i() + 1, clone(l.data), true) },
    { label: t('form.insert_line'), run: () => addLine(i() + 1, {}, true) },
    { label: t('form.insert_many'), run: () => addMany(i() + 1) },
    { label: t('form.insert_header'), run: () => addLine(i() + 1, { kind: 'header' }, true) },
    null,
    { label: t('act.clear'), danger: true, run: () => removeLine(l) },
  ].filter((x) => x !== false), { right: true })
}

/** Tab and Enter go through the cells only; Shift+Tab also passes the buttons of a line. A new line follows the last cell. */
function lineKeys(l, e) {
  const f = form, el = e.target
  if (composing(e)) return
  if (f.list?.open() && f.list.line === l) { if (f.list.key(e)) return; if (e.key === 'Tab') dropMenu() }
  if (e.altKey && el.dataset.f) return altMove(l, e)
  const cell = el.dataset.f, tab = e.key === 'Tab' && !e.shiftKey, enter = e.key === 'Enter' && cell !== 'description' && !e.shiftKey
  if (e.key === 'ArrowDown' && cell === 'name' && l.data.kind === 'item') { e.preventDefault(); e.stopPropagation(); return suggest(l) }
  if (!cell || !(tab || enter)) return
  if (openMenu) dropMenu()
  const cells = f.lines.flatMap((x) => [...x.node.querySelectorAll('[data-f]')]).filter((x) => x.offsetParent && !x.disabled)
  const next = cells[cells.indexOf(el) + 1]
  if (next) { e.preventDefault(); next.focus(); return }
  if (isBlank(l.data) && tab) return
  e.preventDefault()
  if (!isBlank(l.data)) addLine(f.lines.length, {}, true)
}

// ---------- picking an item ----------
function suggest(l) {
  const f = form
  if (f.list?.open() && f.list.line === l) return f.list.paint()
  if (!S.items.length && !l.data.name.trim()) return
  const known = (q) => S.items.some((i) => i.name.toLowerCase() === q.toLowerCase())
  f.list = openList(l.el.name, {
    input: l.el.name, width: 340, name: t('form.item'),
    rows: (q) => S.items.filter((i) => !q || known(q) || i.name.toLowerCase().includes(q.toLowerCase())).slice(0, 50).map((i) => ({
      draw: h('span', {}, h('b', { class: 'cut' }, i.name), h('small', { class: 'num' }, `${t('col.rate')} ${money(i.rate, S.settings.currency)}${i.unit ? ` / ${i.unit}` : ''}`)),
      run: () => putItem(l, i),
    })),
    foot: (q) => [!known(q) && { draw: [svg('plus', 14), h('span', {}, q ? t('form.save_item') : t('new.item'))], run: async () => { const i = await itemDialog(null, { name: q, description: l.data.description, unit: l.data.unit, rate: f.doc.currency === S.settings.currency ? l.data.rate : '0', tax_id: l.data.tax_id }); if (i && form === f) putItem(l, i) } }],
  })
  f.list.line = l
}
function putItem(l, item, qty = null) {
  const f = form, { data: d, el } = l, same = f.doc.currency === S.settings.currency
  const tax = S.taxes.find((x) => x.id === item.tax_id)
  Object.assign(d, { item_id: item.id, name: item.name, description: item.description, unit: item.unit, rate: same ? item.rate : '0', qty: qty ?? (zero(d.qty) ? '1' : d.qty), ...(tax ? { tax_id: tax.id, tax: lineTax(tax) } : {}) })
  for (const k of ['name', 'description', 'unit']) el[k].value = d[k]
  el.qty.write(d.qty)
  el.rate.write(d.rate)
  for (const k of ['name', 'qty', 'rate', 'description']) { delete f.hints[`${l.id}.${k}`]; notNumber(`${l.id}.${k}`, false) }
  if (!same) f.hints[`${l.id}.rate`] = { level: 'doubt', key: 'form.other_currency', vars: { currency: S.settings.currency } }
  paintTax(l)
  clearProblem(`${l.id}.name`)
  for (const k of ['name', 'qty', 'rate']) paintField(`${l.id}.${k}`)
  sizeLine(l)
  wideCells()
  recalc(true)
  if (qty !== null) return
  if (f.lines.at(-1) === l && f.lines.length < MAX_LINES) addLine(f.lines.length)
  el.qty.focus()
}
async function pickTax(l, v) {
  const { data: d } = l
  if (v === 'new') {
    paintTax(l)
    const made = await taxDialog()
    for (const x of form.lines) if (x.el.tax) paintTax(x)
    if (!made) return
    v = made.id
  }
  if (v !== 'kept') {
    const x = S.taxes.find((y) => y.id === Number(v))
    d.tax_id = x?.id ?? null
    d.tax = x ? lineTax(x) : null
  }
  touched(`${l.id}.tax`)
  paintTax(l)
  l.el.tax.focus()
}
async function pastRates(l) {
  const f = form, { data: d } = l
  try {
    const { rows } = await call('past_rates', { item_id: d.item_id ?? undefined, name: d.name, contact_id: f.doc.contact_id ?? undefined })
    if (form !== f || !l.node.isConnected) return
    if (!rows.length) return say(t('form.past_none'))
    f.list = openList(l.el.past, {
      input: l.el.past, width: 280, name: t('form.past'),
      rows: () => rows.map((r) => ({
        draw: [h('span', {}, h('b', { class: 'cut' }, r.contact), h('small', {}, day(r.date))), h('b', { class: 'num' }, money(r.rate, r.currency))],
        run: () => {
          if (r.currency !== f.doc.currency) return say(t('form.past_currency', { currency: r.currency }), { error: true })
          d.rate = r.rate
          l.el.rate.write(r.rate)
          notNumber(`${l.id}.rate`, false)
          touched(`${l.id}.rate`)
          wideCells()
          l.el.rate.focus()
        },
      })),
    })
    f.list.line = l
  } catch (e) { sayError(e) }
}

/** Several saved items at once, each with how many. */
async function addMany(at) {
  const f = form, chosen = new Map()
  const count = h('span', { class: 'dim' }), list = h('div', { class: 'many' })
  const paintCount = () => { count.textContent = t('form.many_count', { n: chosen.size }) }
  const find = h('input', { type: 'text', autocomplete: 'off', placeholder: t('form.find'), 'aria-label': t('form.find'), oninput: () => paint() })
  const paint = () => {
    const q = find.value.trim().toLowerCase(), rows = S.items.filter((i) => i.name.toLowerCase().includes(q) || i.description.toLowerCase().includes(q))
    list.replaceChildren(...rows.map((i) => {
      const tick = h('input', { type: 'checkbox', checked: chosen.has(i.id), onchange: () => put(tick.checked ? '1' : null) })
      const qty = numInput(`${i.name} ${t('col.qty')}`, chosen.get(i.id) ?? '1', (v) => chosen.set(i.id, v))
      const step = (n) => () => { const v = Math.max(1, Number(chosen.get(i.id)) + n); chosen.set(i.id, String(v)); qty.write(String(v)) }
      const steps = h('span', { class: 'steps-n' }, h('button', { class: 'icon sm', type: 'button', 'aria-label': t('form.less'), onclick: step(-1) }, '−'), qty, icoBtn('plus', t('form.moreof'), step(1), { class: 'icon sm' }))
      const put = (v) => { if (v === null) chosen.delete(i.id); else chosen.set(i.id, v); steps.hidden = v === null; if (v) qty.write(v); row.classList.toggle('on', v !== null); paintCount() }
      const row = h('div', { class: 'many-row' + (chosen.has(i.id) ? ' on' : ''), 'data-id': i.id }, h('label', {}, tick, h('span', {}, h('b', { class: 'cut' }, i.name), h('small', { class: 'cut' }, [money(i.rate, S.settings.currency), i.unit].filter(Boolean).join(' / ')))), steps)
      steps.hidden = !chosen.has(i.id)
      return row
    }))
    if (!rows.length) list.append(h('p', { class: 'dim' }, t(S.items.length ? 'form.no_match' : 'item.empty')))
  }
  paint()
  paintCount()
  const ok = await dialog({ title: t('form.add_many'), width: 560, body: h('div', { class: 'stack' }, find, list, count), buttons: [{ label: t('act.add'), run: () => (chosen.size ? 'add' : (find.focus(), false)) }, { label: t('act.cancel') }] })
  if (ok !== 'add' || form !== f) return
  const last = f.lines[at - 1]
  if (last && isBlank(last.data) && last.data.kind === 'item' && f.lines.length > 0) at = f.lines.indexOf(last)
  for (const [id, qty] of chosen) {
    const item = S.items.find((i) => i.id === id), free = f.lines[at]
    const l = free && isBlank(free.data) && free.data.kind === 'item' ? free : addLine(at)
    if (!l) break
    putItem(l, item, qty)
    at++
  }
  if (!isBlank(f.lines.at(-1).data) && f.lines.length < MAX_LINES) addLine(f.lines.length)
}

/** The model words a line better; nothing changes until it is put in. */
async function describe(l, again = false) {
  const f = form, mine = l.asking = {}, { doc, lines } = payload(), at = lines.indexOf(l)
  const close = () => { l.asking = null; l.idea.replaceChildren(); l.el.name.focus({ preventScroll: true }) }
  if (at < 0) { l.el.name.focus(); return say(t('form.describe_first')) }
  l.idea.replaceChildren(h('div', { class: 'idea' }, spin(), h('span', { class: 'gap dim' }, t('form.describing')), btn(t('act.stop'), close, 'sm')))
  l.idea.scrollIntoView({ block: 'nearest' })
  try {
    const { text } = await call('ai.describe', { doc, line: at, again })
    if (l.asking !== mine || form !== f) return
    l.idea.replaceChildren(h('div', { class: 'idea' }, h('span', { class: 'spark' }, svg('spark', 15)), h('p', {}, text), h('div', { class: 'bar' },
      btn(t('form.put_in'), () => { l.data.description = l.el.description.value = text.slice(0, 1000); close(); touched(`${l.id}.description`, { calc: false }); sizeLine(l) }, 'sm pri', { 'data-act': 'idea-put' }),
      btn(t('form.again'), () => describe(l, true), 'sm'), icoBtn('x', t('act.close'), close, { class: 'icon sm' }))))
    l.idea.querySelector('button').focus({ preventScroll: true })
  } catch (e) {
    if (l.asking !== mine) return
    l.idea.replaceChildren(h('div', { class: 'idea' }, h('p', {}, errorText(e)), h('div', { class: 'bar' }, btn(t('act.retry'), () => describe(l), 'sm'), icoBtn('x', t('act.close'), close, { class: 'icon sm' }))))
  }
}

// ---------- moving lines ----------
function moveLine(from, to) {
  const f = form, [l] = f.lines.splice(from, 1)
  f.lines.splice(to, 0, l)
  f.el.lines.insertBefore(l.node, f.lines[to + 1]?.node ?? null)
  renumber()
  recalc()
  f.el.live.textContent = t('form.moved', { n: to + 1 })
}
function altMove(l, e) {
  const by = { ArrowUp: -1, ArrowDown: 1 }[e.key]
  if (!e.altKey || !by) return
  e.preventDefault()
  e.stopPropagation()
  const f = form, from = f.lines.indexOf(l), to = from + by, at = document.activeElement
  if (to < 0 || to >= f.lines.length) return
  const were = new Map(f.lines.map((x) => [x, x.node.getBoundingClientRect().top]))
  moveLine(from, to)
  at.focus({ preventScroll: true })
  l.node.scrollIntoView({ block: 'nearest' })
  if (!calm()) for (const [x, top] of were) { const d = top - x.node.getBoundingClientRect().top; if (Math.abs(d) > 1 && Math.abs(d) < 400) x.node.animate([{ transform: `translateY(${d}px)` }, { transform: 'none' }], { duration: 150, easing: 'ease-out' }) }
}
/** Pointer events, because the browser's own drag and drop is not dependable inside the app's window. */
function startDrag(l, e) {
  const f = form
  if (e.button || f.lines.length < 2) return
  e.preventDefault()
  const grip = e.currentTarget, { sheet, lines: box } = f.el, from = f.lines.indexOf(l), rects = f.lines.map((x) => x.node.getBoundingClientRect())
  const tall = rects[from].height, y0 = e.clientY, scroll0 = sheet.scrollTop
  let y = y0, to = from, moving = false, frame = 0
  grip.focus({ preventScroll: true })
  grip.setPointerCapture(e.pointerId)
  const place = () => {
    const dy = y - y0 + sheet.scrollTop - scroll0
    if (!moving && Math.abs(dy) < 4) return
    if (!moving) { moving = true; dropMenu(); box.classList.add('sorting'); l.node.classList.add('lift') }
    l.node.style.transform = `translateY(${dy}px)`
    to = from
    if (dy < 0) { const i = rects.findIndex((r, n) => n < from && rects[from].top + dy < r.top + r.height / 2); if (i >= 0) to = i }
    else for (let i = from + 1; i < rects.length; i++) if (rects[from].bottom + dy > rects[i].top + rects[i].height / 2) to = i
    f.lines.forEach((x, i) => { if (x !== l) x.node.style.transform = i >= to && i < from ? `translateY(${tall}px)` : i <= to && i > from ? `translateY(${-tall}px)` : '' })
  }
  const roll = () => {
    const r = sheet.getBoundingClientRect(), by = y < r.top + 40 ? y - r.top - 40 : y > r.bottom - 40 ? y - r.bottom + 40 : 0
    if (moving && by) { sheet.scrollTop += Math.max(-14, Math.min(14, by / 3)); place() }
    frame = requestAnimationFrame(roll)
  }
  const move = (ev) => { y = ev.clientY; place() }
  const esc = (ev) => { if (ev.key === 'Escape') { ev.preventDefault(); ev.stopImmediatePropagation(); end(false) } }
  const end = (keep) => {
    cancelAnimationFrame(frame)
    grip.removeEventListener('pointermove', move)
    grip.removeEventListener('pointerup', up)
    grip.removeEventListener('pointercancel', cancel)
    removeEventListener('keydown', esc, true)
    if (!moving) return
    box.classList.remove('sorting')
    l.node.classList.remove('lift')
    for (const x of f.lines) x.node.style.transform = ''
    if (keep && to !== from) moveLine(from, to)
    grip.focus({ preventScroll: true })
    if (keep) { l.node.classList.add('landed'); setTimeout(() => l.node.classList.remove('landed'), 1500) }
  }
  const up = () => end(true), cancel = () => end(false)
  grip.addEventListener('pointermove', move)
  grip.addEventListener('pointerup', up)
  grip.addEventListener('pointercancel', cancel)
  addEventListener('keydown', esc, true)
  frame = requestAnimationFrame(roll)
}

// ---------- totals ----------
function totalsBox() {
  const f = form, d = f.doc
  const number = (k, name, props) => (f.el[k] = numInput(name, d[k], (v) => { d[k] = v; touched(k) }, { id: `f-${k}`, 'data-f': k, empty: true, placeholder: '0', wrong: (bad) => notNumber(k, bad), ...props }))
  const value = (k) => (f.el[`v_${k}`] = h('b', { class: 'num' }))
  const line = (k, name, control, help) => (f.el[`t_${k}`] = h('div', { class: 'tr' }, name, h('span', { class: 'tr-in' }, control, help && tip(help)), value(k), f.msg[k] = h('div', { class: 'f-msg' })))
  f.el.disc_kind = select(d.disc_kind, [['pct', '%'], ['amt', symbol(d.currency)]], (v) => { d.disc_kind = v; touched('disc') }, { class: 'tiny', 'aria-label': t('form.disc_kind') })
  f.el.adjust_name = h('input', { class: 'auto', value: d.adjust_name, placeholder: t('sums.adjust'), 'aria-label': t('form.adjust_name'), maxlength: 60, oninput: (e) => { d.adjust_name = e.target.value; touched('adjust_name', { calc: false }) } })
  const disc = line('disc', h('label', { for: 'f-disc' }, t('sums.discount')), h('span', { class: 'in-with' }, number('disc', t('sums.discount')), f.el.disc_kind), t(d.disc_after_tax ? 'form.disc_after' : 'form.disc_before'))
  f.el.taxes = h('div', { class: 'tr-taxes' })
  return f.el.tot = h('div', { class: 'tot' },
    f.el.t_subtotal = h('div', { class: 'tr strong' }, f.el.subName = h('span', {}), h('span', {}), value('subtotal')),
    d.disc_after_tax ? [f.el.taxes, disc] : [disc, f.el.taxes],
    line('shipping', h('label', { for: 'f-shipping' }, t('sums.shipping')), number('shipping', t('sums.shipping')), t('form.shipping_help')),
    line('adjust', f.el.adjust_name, number('adjust', t('sums.adjust')), t('form.adjust_help')),
    f.el.t_rounding = h('div', { class: 'tr' }, h('span', {}, t('sums.rounding')), h('span', {}), value('rounding')),
    h('div', { class: 'tr sum' }, h('span', {}, t('sums.total')), h('span', {}), value('total')),
    f.msg.total = h('div', { class: 'f-msg' }),
    f.el.unfold = h('button', { class: 'link', type: 'button', onclick: openTotals }, t('form.unfold'), svg('down', 13)))
}
function tip(text) {
  return icoBtn('help', text, (e) => { const at = e.currentTarget; menu(at, []).replaceChildren(h('p', { class: 'tip' }, text)); at.focus() }, { class: 'icon sm' })
}
function paintTotals() {
  const f = form, x = f.totals, cur = f.doc.currency
  if (!x) return
  for (const l of f.lines) if (l.el.amount) l.el.amount.textContent = num(x.of.get(l) ?? '0', cur)
  const put = (k, v) => { const el = f.el[`v_${k}`]; el.textContent = num(v || '0', cur); el.classList.toggle('neg', Number(v) < 0) }
  f.el.subName.replaceChildren(t('sums.subtotal'), f.doc.inclusive ? h('small', {}, t('sums.inclusive')) : '')
  put('subtotal', x.subtotal)
  put('disc', zero(x.discount) ? '0' : `-${x.discount}`)
  put('shipping', x.shipping)
  put('adjust', x.adjust)
  put('rounding', x.rounding)
  f.el.v_total.textContent = money(x.total || '0', cur)
  f.el.v_total.classList.toggle('neg', Number(x.total) < 0)
  f.el.taxes.replaceChildren(...x.taxes.map((y) => h('div', { class: 'tr' }, h('span', {}, taxLabel(y)), h('span', {}), h('b', { class: 'num' }, num(y.amount, cur)))))
  f.el.footTotal.textContent = `${t('sums.total')} ${money(x.total || '0', cur)}`
  f.el.footQty.textContent = t('sums.qty', { n: plain(x.qty || '0') })
  wideCells()
  paintSimple()
}
/** The simple view hides what is empty; a hidden field that holds something stays in sight. */
function paintSimple() {
  const f = form, simple = S.settings.simple && !f.open, d = f.doc
  f.el.refRow.hidden = S.settings.simple && !d.ref
  f.el.t_subtotal.hidden = f.el.taxes.hidden = simple
  f.el.t_disc.hidden = simple && zero(d.disc)
  f.el.t_shipping.hidden = simple && zero(d.shipping)
  f.el.t_adjust.hidden = simple && zero(d.adjust)
  f.el.t_rounding.hidden = simple || !d.round_to || zero(f.totals?.rounding)
  f.el.unfold.hidden = !simple
  f.el.tot.classList.toggle('simple', simple && [f.el.t_disc, f.el.t_shipping, f.el.t_adjust].every((x) => x.hidden))
}
function openTotals() { form.open = true; paintSimple() }
async function setSimple(on) {
  S.settings.simple = on
  form.open = false
  paintSimple()
  try { const out = await call('settings.save', { settings: { simple: on }, force: true }); if (out.settings) S.settings = { ...out.settings, simple: on } } catch (e) { sayError(e) }
}

// ---------- long texts and files ----------
function longText(key, name, rows) {
  const f = form
  f.el[key] = h('textarea', { id: `f-${key}`, 'data-f': key, rows, value: f.doc[key], oninput: (e) => { f.doc[key] = e.target.value; touched(key, { calc: false }); grow(e.target) } })
  f.msg[key] = h('div', { class: 'f-msg' })
  return h('div', { class: 'long' }, h('label', { for: `f-${key}` }, name), f.el[key], f.msg[key])
}
function filesBox() {
  const f = form
  f.el.pickFile = h('input', { type: 'file', multiple: true, hidden: true, onchange: (e) => { addFiles([...e.target.files]); e.target.value = '' } })
  f.el.files = h('div', { class: 'files' })
  const over = (on) => (e) => { e.preventDefault(); f.el.fileBox.classList.toggle('over', on) }
  return f.el.fileBox = h('div', { class: 'long file-box', ondragover: over(true), ondragleave: over(false), ondrop: (e) => { over(false)(e); addFiles([...e.dataTransfer.files]) } },
    h('span', {}, t('form.files')), f.el.files, f.el.addFile = h('button', { class: 'btn', type: 'button', id: 'add-file', onclick: () => f.el.pickFile.click() }, svg('clip', 14), t('form.add_file')), h('small', { class: 'dim' }, t('form.files_help')), f.el.pickFile)
}
const fileSize = (n) => (n < 1024 * 1024 ? t('form.kb', { n: Math.max(1, Math.round(n / 1024)) }) : t('form.mb', { n: Math.round(n / 1024 / 102.4) / 10 }))
function paintFiles() {
  const f = form
  f.el.files.replaceChildren(...f.doc.files.map((x) => h('div', { class: 'file', 'data-id': `file-${x.id}` }, svg('clip', 14),
    h('button', { class: 'link cut', type: 'button', title: t('form.file_out'), onclick: () => takeOut(x) }, x.name), h('small', { class: 'dim' }, fileSize(x.size)), h('span', { class: 'gap' }),
    icoBtn('x', t('form.file_remove', { name: x.name }), () => dropFile(x), { class: 'icon sm' }))))
  f.el.addFile.disabled = f.doc.files.length >= 3
}
async function addFiles(list) {
  const f = form
  for (const file of list) {
    if (f.doc.files.length >= 3) return say(t('error.files_full'), { error: true })
    if (file.size > 10 * 1024 * 1024) { say(t('error.file_big'), { error: true }); continue }
    try {
      const { name, b64 } = await readFile(file)
      const { file: saved } = await call('file.add', { name, b64 })
      if (form !== f) return call('file.remove', { id: saved.id })
      f.doc.files = [...f.doc.files, saved]
      f.newFiles.push(saved.id)
      paintFiles()
    } catch (e) { sayError(e) }
  }
}
/** A file of a saved document goes only when the form is saved, so leaving puts it back. */
function dropFile(x) {
  const f = form
  f.doc.files = f.doc.files.filter((y) => y.id !== x.id)
  if (f.newFiles.includes(x.id)) { f.newFiles = f.newFiles.filter((id) => id !== x.id); call('file.remove', { id: x.id }).catch(sayError) } else f.goneFiles.push(x.id)
  paintFiles()
  f.el.addFile.focus()
}
async function takeOut(x) {
  try { const { files, names } = await call('file.save', { id: x.id }); await saveFile(files[0]); say(t('say.file', { name: names[0] })) } catch (e) { sayError(e) }
}

// ---------- filling from a text ----------
function paintPaste() { if (form.pasted) showPaste(false) }
function showPaste(open) {
  const f = form, side = f.el.paste
  side.hidden = false
  side.classList.toggle('shut', !open)
  if (!open) return side.replaceChildren(h('button', { class: 'paste-open', type: 'button', id: 'paste-open', 'aria-expanded': 'false', onclick: () => showPaste(true) }, svg('note', 15), h('span', {}, t('form.pasted'))))
  const area = h('textarea', { id: 'paste-text', 'aria-label': t('form.pasted'), placeholder: t('form.paste_hint'), value: f.pasted, readOnly: !!f.reading, oninput: (e) => { f.pasted = e.target.value } })
  side.replaceChildren(
    h('header', {}, h('h2', {}, t('form.pasted')), icoBtn('left', t('form.paste_fold'), () => { if (f.pasted.trim() || f.reading) showPaste(false); else side.hidden = true; byId('paste-open')?.focus() }, { class: 'icon sm' })),
    area,
    h('div', { class: 'bar' }, f.reading
      ? [h('span', { class: 'busy' }, spin(), t('form.reading')), btn(t('act.stop'), stopRead, '', { id: 'paste-stop' })]
      : h('button', { class: 'btn', type: 'button', id: 'paste-read', onclick: readPaste }, h('span', { class: 'spark' }, svg('spark', 15)), t('form.read'))))
  area.focus()
}
function stopRead() { form.reading = null; showPaste(true) }
async function readPaste() {
  const f = form, text = f.pasted.trim()
  if (!text) return say(t('error.nothing'), { error: true })
  if (text.length > 6000) return say(t('error.too_long'), { error: true })
  const mine = f.reading = {}
  showPaste(true)
  try {
    const out = await call('ai.read', { text, kind: f.kind })
    if (form !== f || f.reading !== mine) return
    f.reading = null
    if (f.lines.some((l) => !isBlank(l.data)) && !(await confirmAsk(t('form.replace'), t('form.replace_body'), t('form.replace_yes')))) return showPaste(true)
    const { id, rev, number, auto_number, status, files, quote_id, round_to, disc_after_tax } = f.doc
    const keep = { id, rev, number, auto_number, status, files, quote_id, round_to, disc_after_tax, contact_id: out.doc.contact_id ?? f.doc.contact_id, note: out.hints.note ? out.doc.note : f.doc.note, conditions: out.hints.conditions ? out.doc.conditions : f.doc.conditions, ref: out.doc.ref || f.doc.ref }
    const { newFiles, goneFiles, start } = f
    drawForm(f.root, { ...out.doc, ...keep }, { read: { ...out, text }, kept: f.kept })
    Object.assign(form, { newFiles, goneFiles, start })
  } catch (e) {
    if (f.reading !== mine) return
    f.reading = null
    sayError(e)
    if (form === f) showPaste(true)
  }
}
function takeHints(read) {
  const f = form
  f.notices = read.notices ?? []
  if (read.by === 'rules' && !f.notices.some((n) => /rules/.test(n.key))) f.notices = [{ key: 'form.by_rules', vars: {} }, ...f.notices]
  for (const [field, hint] of Object.entries(read.hints ?? {})) {
    f.hints[lineKey(field, f.lines)] = hint
    paintField(lineKey(field, f.lines))
  }
}

// ---------- leaving and saving ----------
const leaveForm = () => goBack({ at: 'list', kind: form.kind, ...(form.doc.id ? { id: form.doc.id } : {}) })
/** Asks only when something was written. What was put aside before this form goes back to its place. */
async function leaveCheck() {
  const f = form
  if (!f) return true
  if (f.saving) return false
  if (isDirty() && !(await confirmAsk(t('ask.leave'), t('ask.leave_body'), t('act.leave'), true))) return false
  clearInterval(f.beat)
  for (const id of f.newFiles) call('file.remove', { id }).catch(() => {})
  if (f.wrote) call(f.kept ? 'draft.keep' : 'draft.drop', { kind: f.kind, ...(f.kept ? { doc: f.kept.doc } : {}) }).catch(() => {})
  form = null
  return true
}
function setBusy(on) {
  const f = form
  f.saving = on
  for (const b of f.node.querySelectorAll('.foot button')) b.disabled = on
  f.node.querySelector('.foot .spin')?.remove()
  if (on) f.node.querySelector('#cancel').after(spin())
}
async function saveForm(then, over = {}) {
  const f = form
  if (!f || f.saving) return
  document.activeElement?.blur?.()
  if (f.wrong.size) return showProblems([...f.wrong].map((key) => ({ key, text: `${fieldTitle(key)}: ${t('bad.number')}` })))
  const { doc, lines } = payload(), way = then === 'print' ? (doc.id && doc.status !== 'draft' ? 'keep' : 'draft') : then
  setBusy(true)
  let out
  // A document that was sent has a method of its own: the app asks the person when its assistant presses for it.
  try { out = await call(doc.id && doc.status !== 'draft' && !over.as_new ? 'doc.save_sent' : 'doc.save', { doc, then: way, ...over }) } catch (e) { setBusy(false); return sayError(e) }
  if (form !== f) return
  setBusy(false)
  if (out.ok) return afterSave(f, out, then)
  if (out.already) { say(t('form.already')); return leaveTo(f, { at: 'list', kind: 'invoice', id: out.already }) }
  if (out.problems) return showProblems(out.problems.map((p) => {
    const key = lineKey(p.field, lines), l = lineOf(key)
    return { key, text: say_(p.key, l ? { ...p.vars, ...(/line_name/.test(p.key) ? { n: f.lines.indexOf(l) + 1 } : {}) } : p.vars) }
  }).map((p) => (lineOf(p.key) && !p.key.endsWith('.name') ? { ...p, text: `${fieldTitle(p.key)}: ${p.text}` } : p)))
  if (!out.conflict) return
  const what = await askConflict(out.conflict)
  if (form !== f) return
  if (what === 'mine') { f.doc.status = out.conflict.current.status; return saveForm(then, { force: true }) }
  if (what === 'new') return saveForm(then, { as_new: true })
  if (what === 'leave') return leaveTo(f, { at: 'list', kind: f.kind })
  if (what === 'load') loadNewer(f)
}
/** "2번째 줄 단가" for a cell, the field's own name for the rest. */
function fieldTitle(key) {
  const l = lineOf(key), k = key.split('.').pop()
  return l ? `${t('form.line_n', { n: form.lines.indexOf(l) + 1 })} ${k === 'name' ? t('form.item') : t(`col.${k}`)}` : fieldName(k)
}
/** Goes somewhere without asking: there is nothing left to lose. */
function leaveTo(f, route) {
  clearInterval(f.beat)
  leaveGuard = null
  form = null
  return go(route)
}
async function afterSave(f, out, then) {
  clearInterval(f.beat)
  f.saving = true
  if (f.wrote) await call('draft.drop', { kind: f.kind }).catch(() => {})
  for (const id of f.goneFiles) await call('file.remove', { id }).catch(() => {})
  await reboot()
  say(out.renumbered ? t('say.renumbered', { number: out.renumbered }) : t('say.saved'))
  if (then === 'print') try { openUrl((await call('print', { ids: [out.id], each: false })).url); say(t('say.print')) } catch (e) { sayError(e) }
  leaveTo(f, then === 'send' ? { at: 'mail', use: f.kind, doc_id: out.id, saved: true } : { at: 'list', kind: f.kind, id: out.id })
}
