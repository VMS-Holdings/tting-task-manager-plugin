// What to buy, in the order of the aisles.
const aisleName = (id) => S.aisles.find((a) => a.id === id)?.name ?? S.aisles.at(-1)?.name ?? ''
const what = (x) => [x.name, x.qty].filter(Boolean).join(' ')
/** Nothing on the list and nothing ever bought: the same as when the sample can be put in. */
const isFirst = () => S.empty

function drawBanner() {
  put('banner', S.sample > 0 && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'sample-clear' })))
}
async function clearSample() {
  if (!await confirmAsk(t('sample.clear_title'), t('sample.clear_body'), t('sample.clear'), true)) return
  await run(async () => { await saveText(); await call('sample.clear'); say(t('sample.cleared')) })
}

function drawList() {
  const n = S.to_buy.length
  if (n) U.justDone = false
  const known = new Set(S.aisles.map((a) => a.id))
  const groups = S.aisles.map((a) => [a, S.to_buy.filter((x) => (known.has(x.aisle) ? x.aisle : 'other') === a.id)]).filter(([, rows]) => rows.length)
  put('list',
    h('header', {}, h('h2', {}, t('list.title', { n })), h('div', { class: 'acts' },
      n > 0 && btn(t('list.copy'), copyList, 'small quiet', { id: 'copy' }),
      btn(t('list.aisles'), openAisles, 'small quiet', { id: 'aisles-open' }),
      btn(t('list.pick'), openPick, 'small quiet', { id: 'pick-open' }),
      n > 0 && btn(t('list.all_bought'), () => buy(S.to_buy.map((x) => x.id)), 'small', { id: 'all-bought' }))),
    groups.map(([a, rows]) => h('section', { class: 'group' },
      h('div', { class: 'grouphead' }, h('h3', {}, a.name), a.id === 'other' && finder()),
      h('ul', { onkeydown: moveRow }, rows.map(itemRow)))),
    !n && h('div', { class: 'empty' }, h('p', {}, t(U.justDone ? 'list.just_done' : 'list.empty')), S.due.length > 0 && btn(t('list.see_due', { n: S.due.length }), seeDue, 'small', { id: 'see-due' })))
}
function itemRow(x) {
  const moved = U.moved.has(x.id)
  const about = [x.qty, x.note, x.mark && t('mark.' + x.mark), x.dish].filter(Boolean).join(', ')
  return h('li', { class: 'item' + (U.fresh.has(x.id) ? ' fresh' : ''), 'data-id': x.id, onclick: (e) => { if (!e.target.closest('button, select')) buy([x.id]) } },
    h('button', { class: 'done', type: 'button', 'aria-label': [t('list.buy', { name: x.name }), about].filter(Boolean).join(', '), onclick: () => buy([x.id]) },
      h('span', { class: 'ring', 'aria-hidden': 'true' }, svg('check', 12)),
      h('span', { class: 'words' },
        h('span', { class: 'who' }, x.name), x.qty && h('span', { class: 'much' }, x.qty), x.note && h('span', { class: 'memo' }, x.note),
        x.mark && h('span', { class: 'tag ' + x.mark }, t('mark.' + x.mark)), x.dish && h('span', { class: 'dish' }, x.dish))),
    moved && h('span', { class: 'moved' }, h('span', { class: 'tag' }, t('list.moved_by_ai')), movedAisle(x)),
    h('button', { class: 'edit btn small quiet', type: 'button', 'aria-label': t('list.edit_of', { name: x.name }), onclick: () => openItem(x.id) }, t('list.edit')))
}
function moveRow(e) {
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key], cls = ['done', 'edit'].find((c) => e.target.classList.contains(c))
  if (!step || !cls) return
  const all = [...byId('list').querySelectorAll('.' + cls)], to = all[all.indexOf(e.target) + step]
  e.preventDefault()
  to?.focus()
}
function seeDue() {
  byId('due').scrollIntoView({ block: 'nearest', behavior: 'smooth' })
  byId('due').querySelector('.take')?.focus({ preventScroll: true })
}

async function buy(ids) {
  const row = ids.length === 1 && byId('list').querySelector(`[data-id="${ids[0]}"]`)
  if (row) {
    if (row.classList.contains('going')) return
    row.classList.add('going')
    if (row.contains(document.activeElement)) U.focus = neighbor(row, '.done')
  }
  await run(async () => {
    const r = await call('buy', { ids })
    if (!r.n) return
    U.justDone = true
    sayDone([r.n === 1 ? t('said.bought', { name: r.name }) : t('said.bought_n', { n: r.n })], r.undo)
  })
}

// ---------- finding aisles ----------
function finder() {
  if (U.finding) return [h('span', { class: 'hint working' }, spin(), t('list.finding')), btn(t('write.stop'), stopFinding, 'small', { id: 'find-stop' })]
  if (!S.find) return null
  return [
    U.findFailed && h('span', { class: 'bad', role: 'alert' }, t('list.find_failed')),
    btn(t(U.findFailed ? 'list.again' : 'list.find'), () => findAisles(), 'small', { id: 'find' }),
    h('span', { class: 'hint wide' }, t('list.sent_to_ai'))]
}
/** `aisle`: only what goes to this new one. */
async function findAisles(aisle) {
  if (U.finding) return
  const mine = U.finding = { req: newReq() }
  U.findFailed = false
  U.focus = '#find-stop'
  drawFinding()
  try {
    const r = await call('find', { req: mine.req, ...(aisle && { aisle }) })
    if (U.finding !== mine) return
    U.finding = null
    if (r.moved?.length) {
      for (const m of r.moved) U.moved.add(m.id)
      sayDone([t('list.moved', { n: r.moved.length })], r.undo, () => { for (const m of r.moved) U.moved.delete(m.id) })
    } else if (r.moved) say(t('list.none_moved'), { ms: 6000 })
  } catch (e) {
    if (U.finding !== mine) return
    U.finding = null
    if (/no_answer/.test(e.message)) {
      U.findFailed = true
      if (P) say(t('list.find_failed'), { error: true, ms: 6000 })
    } else sayError(e)
  }
  const first = [...U.moved].find((id) => S.to_buy.some((x) => x.id === id))
  U.focus = first && !U.findFailed ? `#list [data-id="${first}"] .edit` : '#find'
  await load()
  drawFinding()
}
function stopFinding() {
  if (!U.finding) return
  call('cancel', { req: U.finding.req }).catch(console.error)
  U.finding = null
  U.focus = '#find'
  drawFinding()
}
function drawFinding() {
  redraw(drawList)
  P?.renew?.()
}
function movedAisle(x) {
  return select(x.aisle, S.aisles.map((a) => [a.id, a.name]), (aisle) => run(async () => {
    const r = await call('edit', { id: x.id, rev: x.rev, aisle, force: true })
    U.moved.delete(x.id)
    U.focus = `#list [data-id="${x.id}"] .edit`
    if (r.gone || r.bought) return sayError(new Error(r.gone ? 'error.gone' : 'error.bought'))
    sayDone([t('said.saved')], r.undo)
  }), { class: 'to', 'aria-label': `${x.name}, ${t('panel.aisle')}` })
}

// ---------- copying ----------
/** Begins right in the press: a browser refuses the clipboard later on. */
function copyList() {
  const text = S.copy
  const done = () => say(t('list.copied'), { ms: 7000 })
  const other = () => copyOld(text) ? done() : openCopy(text)
  if (!navigator.clipboard?.writeText) return other()
  navigator.clipboard.writeText(text).then(done, other)
}
function copyOld(text) {
  const at = document.activeElement, el = h('textarea', { value: text, readOnly: true, 'aria-hidden': 'true', style: 'position:fixed;top:0;opacity:0' })
  document.body.append(el)
  el.select()
  let ok = false
  try { ok = document.execCommand('copy') } catch { /* the panel shows the text */ }
  el.remove()
  at?.focus({ preventScroll: true })
  return ok
}
