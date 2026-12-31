// What was read, to check before it is put in. `D` is what is on the screen: it is ahead of the server while something is being typed.
let D = null
const KINDS = {
  amounts: { count: 'draft.items', boxes: [['name', 'draft.name', 'name'], ['amount', 'table.amount', 'amount_text']] },
  receivables: { count: 'draft.customers', boxes: [['name', 'table.customer', 'name'], ['balance', 'table.balance', 'balance_text'], ['oldest', 'table.oldest', 'oldest']] },
  stock: { count: 'draft.products', boxes: [['name', 'table.product', 'name'], ['qty', 'table.qty', 'qty_text'], ['price', 'table.price', 'price_text'], ['amount', 'table.amount', 'amount_text'], ['safety', 'table.safety', 'safety_text']] },
  people: { boxes: [] },
}
const OF_CARD = ['sum', 'now', 'after', 'gone', 'two_tables', 'left_out', 'checks', 'bad', 'month']
const OF_ROW = ['amount', 'balance', 'qty', 'price', 'marks', 'bad']
const editing = () => !!(D?.timer || D?.flying)
/** Only what a person can change. */
const inputsOf = (cards) => JSON.stringify(cards.map((c) => [c.id, c.on, c.month, c.as_of, c.group, c.how, c.people_text, c.rows.map((r) => [...KINDS[c.kind].boxes.map(([, , k]) => r[k]), r.not_stock])]))

function adopt(d) {
  const was = new Map(D?.cards.map((c) => [c.id, c.open]))
  clearTimeout(D?.timer)
  D = { ...structuredClone(d), v: 0, timer: null, flying: null, again: false, views: new Map(), echo: inputsOf(d.cards) }
  for (const c of D.cards) c.open = was.get(c.id) || needsFix(c) || D.cards.length === 1
}
/** Takes what the server counted and leaves what is typed. */
function merge(d) {
  const fits = d.cards.length === D.cards.length && D.cards.every((c, n) => c.id === d.cards[n].id && c.rows.length === d.cards[n].rows.length)
  if (!fits) { adopt(d); return drawDraft() }
  D.echo = inputsOf(d.cards)
  D.checks = d.checks
  D.skipped = d.skipped
  D.cards.forEach((c, n) => {
    for (const k of OF_CARD) c[k] = d.cards[n][k]
    c.rows.forEach((r, i) => { for (const k of OF_ROW) r[k] = d.cards[n].rows[i][k] })
  })
  refreshDraft()
}
function edited(ms = 400) {
  D.v++
  U.touched = true
  refreshDraft()
  clearTimeout(D.timer)
  D.timer = setTimeout(sendDraft, ms)
}
/** One at a time, so an older one cannot arrive last. */
async function sendDraft() {
  const mine = D, v = D.v
  clearTimeout(mine.timer)
  mine.timer = null
  if (mine.flying) { mine.again = true; return }
  mine.flying = call('draft.update', { cards: mine.cards })
  try {
    const r = await mine.flying
    if (D === mine && mine.v === v) merge(r.draft)
  } catch (e) { if (D === mine) sayError(e) }
  mine.flying = null
  if (mine.again && D === mine) { mine.again = false; sendDraft() }
}

// ---------- on the screen ----------
const needsFix = (c) => !!c.bad || c.rows.some((r) => r.bad)
const whatOf = (c) => c.kind === 'amounts' ? c.group ? t('group.' + c.group) : t('edit.amounts') : t('metric.' + c.kind)
const headOf = (c) => c.month ? t('draft.head', { month: monthName(c.month), what: whatOf(c) }) : whatOf(c)
const totalOf = (c, n) => c.kind === 'people' ? t('draft.people', { n }) : money(n)
const checkLine = (x, month) => h('li', { class: x.ok ? '' : 'off' }, svg(x.ok ? 'check' : 'alert', 14), h('span', {}, month && `${monthName(month)} `, x.ok ? t('draft.check_ok', { name: x.name }) : t('draft.check_off', { name: x.name, amount: money(Math.abs(x.diff)) })))
const fill = (node, ...children) => { node.replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false)); node.hidden = !node.firstChild }

function drawDraft() {
  if (!D) return C.draft.replaceChildren()
  D.views.clear()
  D.top = h('ul', { class: 'checks' })
  D.left = h('div', { class: 'skips' })
  const none = !D.cards.length
  C.draft.replaceChildren(
    h('p', { class: 'lead' }, t(none ? 'draft.nothing' : 'draft.title')), D.top,
    h('div', { class: 'cards' }, D.cards.map((c) => cardView(c).el)), D.left,
    h('div', { class: 'bar end' },
      btn(t('draft.drop'), dropDraft, 'quiet', { id: 'drop' }), btn(t('draft.back'), backToText, 'quiet', { id: 'back' }), btn(t('draft.again'), readAgain, 'quiet', { id: 'again' }),
      gap(), !none && btn(t('draft.apply'), applyDraft, 'accent', { id: 'apply' })))
  refreshDraft()
}
function refreshDraft() {
  fill(D.top, D.checks.map((x) => checkLine(x, x.month)))
  drawSkipped()
  for (const v of D.views.values()) v.refresh()
  const go = byId('apply')
  if (go) go.disabled = U.saving || !D.cards.some((c) => c.on)
}
function drawSkipped() {
  const n = D.skipped.length
  if (D.left.dataset.n === String(n) && n) return
  D.left.dataset.n = n
  fill(D.left, n > 0 && [
    h('button', { class: 'fold', type: 'button', id: 'skipped', 'aria-expanded': String(!!D.showLeft), onclick: () => { D.showLeft = !D.showLeft; D.left.dataset.n = ''; still(drawSkipped) } }, svg(D.showLeft ? 'down' : 'right'), t('draft.skipped', { n })),
    D.showLeft && h('ul', {}, D.skipped.map((x) => h('li', {}, h('span', { class: 'hint num' }, x.line), h('span', { class: 'what' }, x.text), x.unread && h('span', { class: 'bad' }, t('draft.unread')))))])
}

function cardView(c) {
  const title = h('span', { class: 'title' }), count = h('span', { class: 'hint' }), sum = h('strong', { class: 'num' }), notes = h('ul', { class: 'checks' }), now = h('div', { class: 'now' })
  const pick = h('input', { type: 'checkbox', checked: c.on, 'data-key': `${c.id}-on`, onchange: (e) => { c.on = e.target.checked; edited() } })
  const flip = h('button', { class: 'link', type: 'button', 'data-draft-open': c.id, 'data-key': `${c.id}-open`, 'aria-expanded': String(!!c.open), onclick: () => { c.open = !c.open; again() } }, t(c.open ? 'draft.hide' : 'draft.show'))
  const rows = []
  const again = () => still(() => { const next = cardView(c); el.replaceWith(next.el); next.refresh() })
  const el = h('article', { class: 'part', 'data-draft': c.id, 'data-id': c.id },
    h('header', {}, h('label', {}, pick, title), count, gap(), sum, flip), notes, now,
    c.open && h('div', { class: 'inside' }, headBoxes(c), rowBoxes(c, rows, again)))
  let how = null
  const refresh = () => {
    const head = headOf(c)
    title.textContent = head
    pick.setAttribute('aria-label', t('draft.include', { name: head }))
    flip.setAttribute('aria-label', `${head}: ${t(c.open ? 'draft.hide' : 'draft.show')}`)
    el.classList.toggle('out', !c.on)
    count.textContent = KINDS[c.kind].count ? t(KINDS[c.kind].count, { n: c.rows.length }) : ''
    sum.textContent = c.sum == null ? '' : totalOf(c, c.sum)
    fill(notes,
      needsFix(c) && h('li', { class: 'fix' }, svg('alert', 14), h('span', {}, h('b', {}, t('draft.fix')), c.bad && [' · ', t(c.bad)])),
      c.checks?.map((x) => checkLine(x)),
      c.two_tables && h('li', { class: 'off' }, svg('alert', 14), h('span', {}, t('draft.two_tables'))),
      c.left_out > 0 && h('li', {}, h('span', {}, t('draft.left_out', { n: c.left_out }))))
    // The three choices are kept while they stand, so the focus stays on them.
    if (!c.now) { how = null; fill(now) } else {
      if (!how) {
        how = { said: h('p'), set: h('div', { class: 'seg', role: 'group', 'aria-label': t('draft.exists') }, ['replace', 'merge', 'keep'].map((v) => h('button', { type: 'button', 'data-how': v, 'data-key': `${c.id}-${v}`, onclick: () => { c.how = v; edited(0) } }, t('draft.' + v)))) }
        fill(now, how.said, how.set)
      }
      const after = c.how === 'keep' ? c.now.sum : c.after
      how.said.textContent = [t('draft.exists'), c.now.sum != null && after != null && t('draft.now', { before: totalOf(c, c.now.sum), after: totalOf(c, after) }), c.how === 'replace' && c.gone > 0 && t('draft.gone', { n: c.gone })].filter(Boolean).join(' · ')
      for (const b of how.set.children) b.setAttribute('aria-pressed', String(b.dataset.how === c.how))
    }
    for (const r of rows) r()
  }
  D.views.set(c.id, { el, refresh })
  return { el, refresh }
}
const small = (label, control) => h('label', { class: 'field' }, h('span', { class: 'name' }, label), control)
function headBoxes(c) {
  const day = c.kind === 'receivables' || c.kind === 'stock'
  return h('div', { class: 'headboxes' },
    // The month of a list follows from its day.
    day ? small(t('draft.as_of'), h('input', { type: 'date', max: S.today, value: c.as_of, 'data-key': `${c.id}-as_of`, oninput: (e) => { c.as_of = e.target.value; edited() } }))
      : small(t('draft.month'), select(c.month, [...(c.month ? [] : [['', t('draft.no_month')]]), ...monthOpts(c.month)], (v) => { c.month = v; edited(0) }, { 'data-key': `${c.id}-month` })),
    c.kind === 'amounts' && small(t('draft.group'), select(c.group, [...(c.group ? [] : [['', t('bad.group')]]), ...GROUPS.map((g) => [g, t('group.' + g)])], (v) => { c.group = v; edited(0) }, { 'data-key': `${c.id}-group` })),
    c.kind === 'people' && small(t('metric.people'), h('input', { type: 'text', inputmode: 'numeric', class: 'num', autocomplete: 'off', value: c.people_text, 'data-key': `${c.id}-people`, oninput: (e) => { c.people_text = e.target.value; edited() } })))
}
function rowBoxes(c, views, again) {
  const { boxes } = KINDS[c.kind]
  if (!boxes.length) return null
  const line = (r, n) => {
    const cells = boxes.map(([name, label, key]) => {
      const bad = h('span', { class: 'bad' }), day = key === 'oldest'
      const control = h('input', { type: day ? 'date' : 'text', max: day ? S.today : null, inputmode: day || key === 'name' ? null : 'decimal', class: day || key === 'name' ? null : 'num', autocomplete: 'off', spellcheck: 'false', value: r[key] ?? '', 'data-key': `${c.id}-${n}-${name}`, oninput: (e) => {
        r[key] = e.target.value
        if (r.bad?.[name]) delete r.bad[name]
        if (r.bad && !Object.keys(r.bad).length) r.bad = null
        edited()
      } })
      return { name, bad, control, el: h('label', { class: 'cell ' + name }, h('span', { class: 'name' }, t(label)), control, bad) }
    })
    const marks = h('span', { class: 'marks' })
    const remove = icoBtn('x', '', () => { c.rows.splice(n, 1); again(); edited() })
    const el = h('div', { class: 'line' }, cells.map((x) => x.el),
      c.kind === 'stock' && h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: r.not_stock, 'data-key': `${c.id}-${n}-not`, onchange: (e) => { r.not_stock = e.target.checked; edited() } }), t('stock.not_stock')),
      remove, c.kind === 'stock' && marks)
    views.push(() => {
      for (const x of cells) {
        const key = r.bad?.[x.name]
        key ? x.control.setAttribute('aria-invalid', 'true') : x.control.removeAttribute('aria-invalid')
        x.bad.textContent = key ? t(key) : ''
        x.bad.hidden = !key
        // Without an amount of its own it is the quantity times the price.
        if (c.kind === 'stock' && x.name === 'amount') x.control.placeholder = r.amount == null || r.amount_text ? '' : digits(r.amount)
      }
      const label = t('draft.remove', { name: r.name })
      remove.setAttribute('aria-label', label)
      remove.title = label
      fill(marks, (r.marks ?? []).filter((m) => m !== 'not_stock').map(markTag))
    })
    return el
  }
  return h('div', { class: 'lines ' + c.kind },
    h('div', { class: 'line heads', 'aria-hidden': 'true' }, boxes.map(([name, label]) => h('span', { class: name }, t(label)))),
    c.rows.map(line),
    btn([svg('plus', 14), t('draft.add_row')], () => {
      c.rows.push({ ...Object.fromEntries(boxes.map(([, , k]) => [k, ''])), ...(c.kind === 'stock' && { not_stock: false, marks: [] }), bad: null })
      again()
      C.draft.querySelector(`[data-key="${c.id}-${c.rows.length - 1}-name"]`)?.focus()
      edited()
    }, 'small quiet'))
}
const markTag = (m) => h('span', { class: 'tag' + (['low', 'negative', 'no_price', 'mismatch', 'old'].includes(m) ? ' strong' : '') }, t('mark.' + m))

// ---------- what can be done with it ----------
const dropDraft = once(async () => {
  if (!await confirmAsk(t('draft.drop_title'), t('draft.drop_body'), t('draft.drop'), true)) return
  leaveDraft()
  await run(() => call('draft.drop'))
})
const askAgain = async (yes) => !U.touched || confirmAsk(t('draft.again_title'), t('draft.again_body'), yes, true)
const backToText = once(async () => {
  if (!await askAgain(t('draft.back'))) return
  leaveDraft()
  await run(() => call('draft.drop', { keep_text: true }))
  box.focus({ preventScroll: true })
})
const readAgain = once(async () => {
  if (!await askAgain(t('draft.again'))) return
  const { text, csv } = D
  leaveDraft()
  await readText(text, csv)
})
/** Nothing more is sent for this one. */
function leaveDraft() {
  clearTimeout(D.timer)
  D.timer = null
  D.again = false
}
const applyDraft = once(async () => {
  leaveDraft()
  U.saving = true
  refreshDraft()
  try {
    await D.flying?.catch(() => {})
    const r = await call('apply', { cards: D.cards })
    if (r.wrong) {
      adopt(r.draft)
      drawDraft()
      if (r.changed) return say(t('error.others_changed'), { error: true, ms: 6000 })
      const first = C.draft.querySelector('[aria-invalid], .fix')
      first?.focus?.()
      first?.scrollIntoView({ block: 'center' })
      return say(t('draft.fix_first'), { error: true, ms: 6000 })
    }
    Object.assign(U, { month: r.month, open: false, tab: 'now', applied: true })
    D = null
    await load()
    scrollTo(0, 0)
    byId('undo')?.focus({ preventScroll: true })
  } finally {
    U.saving = false
    if (D) refreshDraft()
  }
})
const undoBtn = () => btn(t('draft.undo'), undoApply, 'small', { id: 'undo' })
const undoApply = once(async () => {
  try {
    const { month, draft } = await call('undo')
    Object.assign(U, { month, open: draft, tab: 'now', applied: false, touched: true })
    say(t('draft.undone'))
  } catch (e) { sayError(e) }
  await load()
  scrollTo(0, 0)
})
