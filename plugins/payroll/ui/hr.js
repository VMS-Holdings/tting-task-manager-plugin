// Where the employees differ from the HR records plugin. It is asked for in the background; nothing changes before "apply".
let HR = null
const Ask = { rev: null, busy: false }
/** Asked again whenever something here was changed. */
async function askHr() {
  if (Ask.busy || Ask.rev === S.rev) return
  Object.assign(Ask, { busy: true, rev: S.rev })
  try { HR = await call('hr.read') } catch (e) { console.error(e) } finally { Ask.busy = false }
  if (U.tab === 'staff' && P) drawStaff()
  dialogs.find((d) => d.id === 'hr')?.asked()
}
/** Too old to ask: what it said before still stands, and why nothing newer comes is told. */
const hrNote = () => HR && h('div', { class: 'note hr-note' }, h('span', {}, [HR.rows.length > 0 && t('hr.note', { n: HR.rows.length }), HR.old && t('hr.old')].filter(Boolean).join(' · ')), HR.rows.length > 0 && btn(t('hr.look'), openHr, 'small', { id: 'open-hr' }))

function openHr() {
  let { rows, read_on } = HR
  /** By the id there: who it is here, and the fields to take over. */
  const picks = {}
  const optionOf = (r, as = picks[r.id]?.as) => r.state === 'change' ? r : r.options.find((o) => String(o.staff) === String(as))
  const sent = () => rows.filter((r) => picks[r.id] && (r.state !== 'change' || picks[r.id].fields.length)).map((r) => ({ id: r.id, as: picks[r.id].as, fields: picks[r.id].fields }))
  const pick = (r, as, fields = []) => { if (as == null) delete picks[r.id]; else picks[r.id] = { as, fields } }
  const about = (x) => [x.dept, x.number, t('hr.joined_on', { date: dayText(x.joined) }), x.left && `${t('common.left')} ${dayText(x.left)}`].filter(Boolean).join(' · ')
  const draw = () => dialog.draw()
  const fieldsOf = (r) => optionOf(r)?.changes.map((c) => check([t('common.' + c.k), ' ', h('span', { class: 'was' }, told(c.from)), ' → ', h('b', {}, told(c.to))], !!picks[r.id]?.fields.includes(c.k), (on) => {
    const now = picks[r.id]?.fields ?? []
    pick(r, r.state === 'change' ? r.staff : picks[r.id].as, on ? [...now, c.k] : now.filter((k) => k !== c.k))
    draw()
  }, { 'data-key': `${r.id}-${c.k}` }))
  const line = (r) => h('li', { 'data-id': r.id },
    h('p', { class: 'hr-name' }, r.state === 'new' && h('input', { type: 'checkbox', checked: !!picks[r.id], 'data-key': r.id + '-new', 'aria-label': `${t('hr.new')}: ${r.name}`, onchange: (e) => { pick(r, e.target.checked ? 'new' : null); draw() } }),
      h('b', {}, r.name), h('span', { class: 'hint' }, about(r)), tag(t('hr.' + r.state), { new: 'new', change: 'warn', who: 'stop' }[r.state])),
    r.state === 'who' && field(t('hr.who_ask'), select(picks[r.id]?.as, [['', t('hr.pick')], ...r.options.map((o) => [o.staff, `${o.name} (${about(o)})`]), ['new', t('hr.as_new')]], (v) => { pick(r, v === '' ? null : v === 'new' ? v : Number(v)); draw() }, { 'data-key': r.id + '-who' })),
    fieldsOf(r), r.state === 'who' && optionOf(r) && h('p', { class: 'hint' }, t('hr.remember')))
  const apply = () => once('hr', async () => {
    const args = { rows: sent() }
    const { months } = await call('trial', { method: 'hr.take', args })
    const moved = months.map((m) => ({ ...m, lines: m.lines.filter((l) => (l.from ?? 0) !== (l.to ?? 0)) })).filter((m) => m.lines.length)
    if (moved.length && !await askMoves(moved)) return
    const { matched } = await change('hr.take', args)
    dialog.close(true)
    say(t('hr.done', { n: matched }))
  })
  const dialog = openDialog({ id: 'hr', title: () => t('hr.title'), guard: () => sent().length > 0, make: (close) => {
    const easy = rows.filter((r) => r.state !== 'who'), likely = rows.filter((r) => r.likely)
    return {
      body: h('div', { class: 'stack' }, h('p', {}, t('hr.help')), read_on && h('p', { class: 'note' }, sentences(t('hr.read_on', { date: dayText(read_on) }), HR?.old && t('hr.old'))),
        easy.length > 1 && check(t('hr.all'), easy.every((r) => picks[r.id] && (r.state === 'new' || picks[r.id].fields.length === r.changes.length)), (on) => { for (const r of easy) pick(r, on ? r.staff ?? 'new' : null, on ? r.changes?.map((c) => c.k) : []); draw() }, { id: 'hr-all' }),
        likely.length > 0 && h('div', {}, btn(t('hr.likely', { n: likely.length }), () => { for (const r of likely) if (!picks[r.id]) pick(r, r.options[0].staff); draw() }, 'small', { id: 'hr-likely' })),
        h('ul', { class: 'hr' }, rows.map(line)), rows.some((r) => picks[r.id]?.as === 'new') && h('p', { class: 'hint' }, t('hr.terms'))),
      foot: [btn(t('common.cancel'), () => close(), '', { id: 'hr-cancel' }), btn(t('hr.apply', { n: sent().length }), apply, 'accent', { id: 'hr-apply', disabled: !sent().length })],
    }
  } })
  /** What was picked stays for everyone who is still listed the same way. */
  dialog.asked = () => {
    if (running.has('hr')) return
    if (!HR?.rows.length) return overFor(dialog, 'gone.hr')
    const was = new Map(rows.map((r) => [r.id, JSON.stringify(r)]))
    ;({ rows, read_on } = HR)
    const now = new Map(rows.map((r) => [r.id, JSON.stringify(r)]))
    for (const id of Object.keys(picks)) if (now.get(id) !== was.get(id)) delete picks[id]
    draw()
  }
}
