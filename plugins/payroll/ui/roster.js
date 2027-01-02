// The window for a list of employees pasted from a sheet or read from a file. Nothing is kept before "put in".
/** `from`: what was pasted or the file. `as`, `since`, `yearly`: what the person chose about it. `got`: how it was read. */
let L = null
const FILE_MOST = 2 * 1024 * 1024

async function openRoster() {
  await once('open-roster', async () => {
    P = await call('people')
    L = { text: '', from: null, as: null, since: null, yearly: false, got: null, columns: false, same: false, shown: 200, error: null }
    L.dialog = openDialog({ id: 'roster', wide: true, place: () => ['roster'], title: () => t('roster.title'), make: makeRoster, guard: () => !!L.text.trim() || !!L.from, onclose: () => { L = null } })
    // The list says what each line would change, so it is compared again.
    follow(L.dialog, () => { if (L.got) readRoster() })
  })
}
const rosterArgs = () => ({ ...L.from, ...(L.as && { as: L.as }), ...(L.since && { since: L.since }), yearly: L.yearly })
/** Reads it again with what is chosen now. */
const readRoster = (change = {}) => once('roster', async () => {
  const mine = L, before = { from: L.from, as: L.as, since: L.since, yearly: L.yearly }
  Object.assign(L, change, { busy: true, error: null })
  L.dialog.draw()
  try {
    const got = await call('roster.read', rosterArgs())
    if (L !== mine) return
    L.got = got
    if (!got.columns.some((c) => c.as === 'name')) L.columns = true
  } catch (e) {
    if (L !== mine) return
    Object.assign(L, before, { error: failText(e) })
  } finally {
    mine.busy = false
    if (L === mine) L.dialog.draw()
  }
})
const readPasted = () => { if (L.text.trim()) readRoster({ from: { text: L.text }, as: null }) }
async function takeFile(file) {
  if (file.size > FILE_MOST) { L.error = t('roster.too_big', { n: decimal(Math.round(file.size / 104857.6) / 10) }); return L.dialog.draw() }
  try { await readRoster({ from: await readFile(file), as: null }) } catch (e) { sayError(e) }
}

const brief = (s) => s.length > 30 ? s.slice(0, 30) + '…' : s
const told = (value) => dayText(value) || value || t('common.none')
const useName = (use) => use === '' ? t('roster.skip') : ['name', 'number', 'dept', 'title', 'joined', 'left'].includes(use) ? t('common.' + use) : ['family', 'infants', 'kids'].includes(use) ? t('staff.' + use) : use === 'yearly' ? t('roster.yearly') : P.items.find((i) => String(i.id) === use)?.name ?? use
function makeRoster(close) {
  const drop = {
    ondragover: (e) => { e.preventDefault(); e.currentTarget.classList.add('over') },
    ondragleave: (e) => { if (!e.currentTarget.contains(e.relatedTarget)) e.currentTarget.classList.remove('over') },
    ondrop: (e) => { e.preventDefault(); e.currentTarget.classList.remove('over'); const f = e.dataTransfer.files[0]; if (f) takeFile(f) },
  }
  const wrong = L.error && h('p', { class: 'bad', role: 'alert' }, L.error)
  if (!L.got) return {
    body: h('div', { class: 'drop', ...drop },
      h('p', {}, t('roster.help')),
      h('textarea', { id: 'roster-text', rows: 9, value: L.text, 'data-first': true, 'aria-label': t('roster.paste'), placeholder: t('roster.paste'), oninput: (e) => { L.text = e.target.value; byId('roster-read').disabled = L.busy || !L.text.trim() } }),
      h('div', { class: 'acts' }, btn([svg('file', 15), t('roster.file')], () => byId('roster-file').click(), '', { id: 'roster-pick', disabled: L.busy }), filePicker('roster-file', takeFile), h('span', { class: 'hint' }, t('roster.limit'))),
      wrong, h('p', { class: 'hint' }, t('roster.no_ai'))),
    foot: btn(L.busy ? [spin(), t('roster.read')] : t('roster.read'), readPasted, 'accent', { id: 'roster-read', disabled: L.busy || !L.text.trim() }),
  }
  const { got } = L, n = got.counts, on = n.new + n.change
  return {
    body: h('div', { class: 'read' },
      h('div', { class: 'acts' }, h('p', { class: 'counts' }, ['new', 'change', 'same', 'fix'].map((k) => n[k] > 0 && tag(`${t('roster.' + k)} ${comma(n[k])}`, STATE_TAG[k]))), h('span', { class: 'gap' }), link(t('roster.again'), () => { L.got = L.from = L.as = null; L.dialog.draw(); byId('roster-text').focus() }, { id: 'roster-again' })),
      wrong,
      h('div', { class: 'choose' },
        got.money && monthPick('roster-since', t('staff.since_label'), got.since, (since) => readRoster({ since }), { hint: t('roster.since_hint') }),
        got.has_yearly && check(t('roster.by_twelve'), L.yearly, (yearly) => readRoster({ yearly }), { id: 'roster-yearly' })),
      got.unread.length > 0 && h('p', { class: 'hint' }, t('roster.unread', { names: got.unread.map(brief).join(', ') })),
      !got.columns.some((c) => c.as === 'name') && h('p', { class: 'note warn', role: 'alert' }, t('roster.need_name')),
      fold('roster-columns', t('roster.columns'), L.columns, () => { L.columns = !L.columns; L.dialog.draw() }),
      L.columns && h('div', { class: 'form' }, got.columns.map((c) => field(brief(c.head) || t('roster.column', { n: c.n + 1 }), select(c.as, ['', ...got.choices.filter(Boolean)].map((x) => [x, useName(x)]), (x) => pickColumn(c.n, x), { id: 'column-' + c.n }), { hint: c.sample }))),
      rosterRows(got)),
    foot: [n.fix > 0 && on > 0 && h('p', { class: 'hint' }, t('roster.fix_stays')), h('span', { class: 'gap' }), btn(t('common.cancel'), () => close(), '', { id: 'roster-cancel' }),
      btn(L.busy ? [spin(), t('roster.apply', { n: on })] : t('roster.apply', { n: on }), applyRoster, 'accent', { id: 'roster-apply', disabled: L.busy || !on })],
  }
}
/** One use has one column: the column that had it before is left out. */
function pickColumn(n, use) {
  const as = Object.fromEntries(L.got.columns.map((c) => [c.n, c.n === n ? use : use && c.as === use ? '' : c.as]))
  readRoster({ as })
}
const STATE_TAG = { new: 'new', change: 'warn', same: '', fix: 'stop' }
function rosterRows(got) {
  const order = { fix: 0, change: 1, new: 2 }
  const live = got.rows.filter((r) => r.state !== 'same').sort((a, b) => order[a.state] - order[b.state] || a.line - b.line), same = got.rows.filter((r) => r.state === 'same')
  const row = (r) => h('tr', { 'data-id': r.line }, h('th', { scope: 'row' }, r.name || '-', h('span', { class: 'opt num' }, t('roster.line', { n: r.line }))), h('td', {}, tag(t('roster.' + r.state), STATE_TAG[r.state])),
    h('td', { class: 'changes' }, r.fix && h('p', { class: 'bad' }, r.fix),
      r.changes.map((c) => h('span', { class: 'moved' }, h('span', { class: 'opt' }, c.name), ' ', r.state === 'change' && [h('span', { class: 'none' }, told(c.from)), ' → '], h('b', {}, told(c.to))))))
  const list = L.same ? [...live, ...same] : live
  return [
    list.length > 0 && h('div', { class: 'scroll' }, h('table', { class: 'table pin' }, h('thead', {}, h('tr', {}, [t('common.name'), t('staff.status'), t('roster.values')].map((x) => h('th', { scope: 'col' }, x)))), h('tbody', {}, list.slice(0, L.shown).map(row)))),
    list.length > L.shown && btn(t('roster.more', { n: list.length - L.shown }), () => { L.shown += 300; L.dialog.draw() }, 'small', { id: 'roster-more' }),
    same.length > 0 && fold('roster-same', t('roster.same_n', { n: same.length }), L.same, () => { L.same = !L.same; L.dialog.draw() })]
}
const applyRoster = () => once('roster', async () => {
  const mine = L
  L.busy = true
  L.dialog.draw()
  try {
    const { added, changed } = await change('roster.apply', rosterArgs())
    mine.dialog.close(true)
    say(added && changed ? t('roster.done', { added, changed }) : added ? t('roster.done_new', { n: added }) : t('roster.done_change', { n: changed }))
  } finally {
    mine.busy = false
    if (L === mine) L.dialog.draw()
  }
})
