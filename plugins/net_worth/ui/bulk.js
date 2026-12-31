// New values for many items at once: one box for each.
const bulkBox = (i) => i.kind !== 'invest' ? 'amount' : i.mode === 'units' ? 'price' : 'value'
/** Only what was typed is kept, so a value the assistant changes meanwhile shows in the other boxes. */
const bulkChanged = () => U.bulk ? S.items.filter((i) => i.id in U.bulk.text && U.bulk.text[i.id] !== i.boxes[bulkBox(i)]).map((i) => ({ id: i.id, text: U.bulk.text[i.id] })) : []
const newBulk = () => ({ text: {}, notes: {}, touch: true, rows: new Map() })
function startBulk() {
  if (!S.items.length) return
  U.bulk ??= newBulk()
  U.only = null
  goTab('items')
  reveal(byId('body'))
  byId('body').querySelector('[data-bulk]')?.focus({ preventScroll: true })
}
const mayStopBulk = async () => !bulkChanged().length || await confirmAsk(t('panel.leave_title'), t('panel.leave_body'), t('panel.leave'), true)
async function stopBulk() {
  if (!await mayStopBulk()) return
  U.bulk = null
  still(drawBody)
}

const bulkOrder = () => KINDS.flatMap((k) => S.items.filter((i) => i.kind === k).sort(byWorth))
function drawBulk() {
  const items = bulkOrder(), here = byId('bulk-table')
  // The boxes stay while the same items are in them: one may be being written in.
  if (here && here.dataset.ids === items.map((i) => i.id).sort().join()) return items.forEach((i) => U.bulk.rows.get(i.id)?.(i))
  U.bulk.rows.clear()
  put('body', h('section', { class: 'card bulk' },
    h('header', {}, h('h2', {}, t('bulk.title')), h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: 'bulk-touch', checked: U.bulk.touch, onchange: (e) => { U.bulk.touch = e.target.checked; drawBulkSave() } }), h('span', {}, t('bulk.touch'))),
      h('div', { class: 'acts' }, btn(t('bulk.stop'), stopBulk, 'quiet', { id: 'bulk-stop' }), btn(t('bulk.save'), saveBulk, 'accent', { id: 'bulk-save' }))),
    h('div', { class: 'table', id: 'bulk-table', 'data-ids': items.map((i) => i.id).sort().join() },
      h('div', { class: 'line heads', 'aria-hidden': 'true' }, h('span'), h('span', {}, t('bulk.checked')), h('span', { class: 'num' }, t('bulk.before')), h('span', {}, t('bulk.new'))),
      items.map(bulkRow))))
  drawBulkSave()
}
function bulkRow(item) {
  let i = item
  const id = i.id, was = h('span', { class: 'num was', 'data-label': t('bulk.before') }), on = h('span', { class: 'sub on' }), note = h('span', { class: 'under' })
  const input = h('input', { type: 'text', inputmode: 'decimal', class: 'num', autocomplete: 'off', 'data-bulk': id, 'data-key': 'bulk-' + id, 'aria-label': `${placed(i)}, ${boxName(bulkBox(i), i.kind)}`,
    oninput: (e) => { U.bulk.text[id] = e.target.value; delete U.bulk.notes[id]; show(); drawBulkSave(); checkBulk() },
    onfocus: (e) => e.target.select(),
    onkeydown: (e) => {
      if (e.key !== 'Enter' || e.isComposing || e.keyCode === 229) return
      e.preventDefault()
      const all = [...byId('bulk-table').querySelectorAll('[data-bulk]')], next = all[all.indexOf(e.target) + (e.shiftKey ? -1 : 1)]
      next ? next.focus() : byId('bulk-save').focus()
    } })
  function show() {
    const n = U.bulk.notes[id]
    n?.bad ? input.setAttribute('aria-invalid', 'true') : input.removeAttribute('aria-invalid')
    note.replaceChildren(...[n?.bad ? h('span', { class: 'bad' }, t(n.bad.key, n.bad.vars)) : n?.far && h('span', { class: 'warn' }, t('bulk.far'))].filter(Boolean))
  }
  const fill = (now) => {
    i = now
    const text = i.boxes[bulkBox(i)]
    was.textContent = text ? priced(text, i.currency) : t(invested(i) ? 'list.no_price' : 'check.empty_before')
    on.textContent = i.checked_on ? dayText(i.checked_on) : ''
    if (!(id in U.bulk.text) && document.activeElement !== input) input.value = text
    show()
  }
  input.value = U.bulk.text[id] ?? i.boxes[bulkBox(i)]
  fill(i)
  U.bulk.rows.set(id, fill)
  return h('label', { class: 'line', 'data-id': id }, h('span', { class: 'who' }, h('b', {}, i.name), h('span', { class: 'sub' }, [i.place, boxName(bulkBox(i), i.kind)].filter(Boolean).join(' · '))), on, was, h('span', { class: 'box' }, input, i.currency !== S.base && h('span', { class: 'sub' }, i.currency)), note)
}
function drawBulkSave() {
  const b = byId('bulk-save')
  if (b) b.disabled = !!U.saving || (!bulkChanged().length && !U.bulk.touch)
}
let bulkTimer, bulkTurn = 0
function checkBulk() {
  clearTimeout(bulkTimer)
  const mine = ++bulkTurn
  bulkTimer = setTimeout(async () => {
    const rows = bulkChanged()
    if (!rows.length) return
    try {
      const r = await call('bulk.check', { rows })
      if (mine === bulkTurn && U.bulk) noteBulk(r.rows)
    } catch (e) { if (mine === bulkTurn) sayError(e) }
  }, 300)
}
function noteBulk(notes) {
  U.bulk.notes = notes
  for (const i of S.items) U.bulk.rows.get(i.id)?.(i)
}
async function saveBulk() {
  if (U.saving) return
  U.saving = true
  drawBulkSave()
  bulkTurn++
  try {
    const rows = bulkChanged()
    const r = await call('bulk.save', { rows, touch: U.bulk.touch })
    if (r.wrong) {
      noteBulk(Object.fromEntries(Object.entries(r.wrong).map(([id, bad]) => [id, { bad }])))
      byId('body').querySelector('[data-bulk][aria-invalid]')?.focus()
      return say(t('check.fill'), { error: true, ms: 6000 })
    }
    U.bulk = null
    U.a = U.b = null
    await showFresh(rows.map((x) => x.id))
    saySaved(t('bulk.saved'), r)
  } catch (e) { sayError(e) } finally {
    U.saving = false
    if (U.bulk) drawBulkSave()
  }
}
