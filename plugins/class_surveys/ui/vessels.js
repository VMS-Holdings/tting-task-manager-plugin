// The vessels: the list, one vessel with all that hangs on it, and the panels that write a vessel and an item.
const vesselFilter = { find: '', state: '', kind: '', sort: 'state', down: false }
const clearVesselFilter = () => Object.assign(vesselFilter, { find: '', state: '', kind: '' })

function drawVessels() {
  const f = vesselFilter
  const find = f.find.trim().toLowerCase()
  const rows = V.rows.filter((v) => (!f.state || v.state === f.state) && (!f.kind || v.kind === f.kind) && (!find || v.name.toLowerCase().includes(find) || (v.imo ?? '').includes(find.replace(/^imo\s*/, '') || find)))
  const key = { state: (v) => [STATES.indexOf(v.state), v.next?.due ?? '9999'], name: (v) => [v.name], kind: (v) => [t(`kind.${v.kind}`), v.name], class: (v) => [v.class ?? '', v.name], next: (v) => [v.next?.due ?? '9999'], booked: (v) => [v.booking ? 0 : 1, v.name] }[f.sort]
  rows.sort((a, b) => { const x = key(a), y = key(b); for (let i = 0; i < x.length; i++) if (x[i] !== y[i]) return (typeof x[i] === 'number' ? x[i] - y[i] : x[i].localeCompare(y[i], lang, { numeric: true })) * (f.down ? -1 : 1); return 0 })
  const head = (k, label) => h('th', { scope: 'col', 'aria-sort': f.sort === k ? (f.down ? 'descending' : 'ascending') : null }, h('button', { type: 'button', title: t('common.sort_by', { name: label }), onclick: () => { f.down = f.sort === k && !f.down; f.sort = k; draw() } }, label, f.sort === k && svg(f.down ? 'down' : 'up', 13)))
  const counts = Object.fromEntries(STATES.map((s) => [s, V.rows.filter((v) => v.state === s).length]))
  const kinds = [...new Set(V.rows.map((v) => v.kind))]
  const bare = !V.rows.length && S.fleet == null
  return h('div', {},
    h('div', { class: 'filters', role: 'group', 'aria-label': t('vessels.state_filter') },
      STATES.map((s) => chip([statePic(s, { size: 15 }), `${t(`state.${s}`)} ${comma(counts[s])}`], () => { f.state = f.state === s ? '' : s; draw() }, f.state === s, { id: `only-${s}` })),
      h('span', { class: 'gap' }), btn([svg('plus'), t('vessels.add')], () => openVessel(null), 'fill', { id: 'add-vessel' })),
    h('div', { class: 'filters' },
      h('div', { class: 'find' }, svg('search'), input(f.find, (v) => { f.find = v; draw() }, { id: 'find-vessel', type: 'search', placeholder: t('vessels.search'), 'aria-label': t('vessels.search') })),
      select(f.kind, [['', t('vessels.kind_all')], ...kinds.map((k) => [k, t(`kind.${k}`)])], (v) => { f.kind = v; draw() }, { 'aria-label': t('table.kind'), id: 'only-kind' }),
      S.company_set && [h('span', { class: 'gap' }), btn([svg('building'), S.company || t('common.company')], () => go('vessels', { vessel: 'company' }), 'small quiet', { id: 'company' })]),
    h('section', { class: 'card' }, rows.length
      ? h('table', { class: 'folds keep' }, h('thead', {}, h('tr', {}, head('state', t('table.status')), head('name', t('table.vessel')), head('kind', t('table.kind')), head('class', t('table.class')), head('next', t('table.next')), head('booked', t('table.booked')))),
        h('tbody', {}, rows.map((v) => h('tr', { 'data-id': `vessel-${v.id}`, 'data-go': v.id, onclick: () => go('vessels', { vessel: v.id }) },
          h('td', { class: 'side' }, stateWord(v.state)),
          h('td', { class: 'main' }, h('button', { type: 'button', class: 'link' }, two(v.name))),
          h('td', { class: 'rest words' }, t(`kind.${v.kind}`)), h('td', { class: 'rest society' }, two(v.class)),
          h('td', { class: 'rest' }, v.next && h('div', { class: 'next' }, h('span', { class: 'date' }, v.next.due ?? t('item.no_date')), h('div', { class: 'sub' }, two(itemTitle(v.next))))),
          h('td', { class: 'rest status' }, v.booking && h('span', { class: 'tag sea' }, t(`status.${v.booking}`)))))))
      : bare ? nothing(t('vessels.none'), btn(t('vessels.add'), () => openVessel(null))) : !V.rows.length ? nothing(t('first.fleet'), btn(t('fleet.manage'), openFleets)) : nothing(t('vessels.empty'), btn(t('common.clear_filters'), () => { clearVesselFilter(); draw() }, '', { id: 'clear-filters' }))))
}

function drawVessel() {
  const { vessel: v, items, done, certs, ports, bookings } = V
  const company = v.id === 'company'
  const facts = company ? [] : [t(`kind.${v.kind}`), v.class, v.flag, v.imo && t('vessel.imo_label', { n: v.imo }), v.gt && t('vessel.gt_label', { n: v.gt }), v.built].filter(Boolean)
  const more = h('button', { type: 'button', class: 'icon', 'aria-label': t('common.more'), title: t('common.more'), id: 'vessel-more', 'aria-haspopup': 'menu', onclick: (e) => menu(e.currentTarget, [[t('common.delete'), () => removeVessel(v), { danger: true }]]) }, svg('more', 18))
  const act = (i) => i.handled === 'waiting' ? btn(t('item.new_cert'), (e) => { e.stopPropagation(); openNewCert(i) }, 'small') : btn(t('item.receive'), (e) => { e.stopPropagation(); openReceive(i.id) }, 'small', { 'data-key': `receive-${i.id}`, 'aria-label': `${itemTitle(i)}: ${t('item.receive')}` })
  return h('div', {},
    h('div', { class: 'vessel-head' }, icoBtn('left', t('common.back'), () => go(U.from ?? 'vessels', { back: true }), { id: 'back' }),
      h('div', { class: 'grow' }, h('h1', {}, statePic(V.state, { size: 22, named: true }), h('span', {}, v.name), company && svg('building', 20)), facts.length > 0 && h('div', { class: 'facts' }, facts.map((x) => h('span', {}, x))), v.note && h('p', { class: 'memo' }, v.note)),
      h('div', { class: 'acts' }, btn(t('common.edit'), () => company ? openSettings() : openVessel(v.id), '', { id: 'edit-vessel' }), !company && btn(t('vessel.plan'), () => openPlan(v.id), '', { id: 'plan' }), btn(t('vessel.book'), () => openBooking({ vessel: company ? null : v.id }), 'fill', { id: 'book' }), !company && more)),
    U.flagged === v.id && h('div', { class: 'note-line warn', role: 'status' }, svg('warn'), h('span', { class: 'grow' }, t('vessel.flag_changed')), icoBtn('x', t('common.close'), () => { U.flagged = null; draw() }, { class: 'close' })),
    h('section', { class: 'card' },
      h('header', {}, h('h2', {}, t('vessel.items')), V.norecord.length > 0 && h('button', { type: 'button', class: 'tag look', id: 'norecord', 'aria-haspopup': V.norecord.length > 1 ? 'menu' : null, onclick: (e) => fillPast(e.currentTarget, V.norecord) }, t('vessel.norecord', { n: V.norecord.reduce((n, x) => n + x.n, 0) }), svg('right', 13)), btn([svg('plus'), t('item.new')], () => openItem(null, { vessel: v.id }), 'small', { id: 'add-item' })),
      items.length ? itemTable(items, false, act, t('item.overdue_note')) : nothing(t('vessel.items_empty')),
      done.length > 0 && h('details', { id: 'done-items' }, h('summary', {}, t('vessel.done', { n: done.length })), h('ul', { class: 'done-list' }, done.map((i) => h('li', { 'data-id': `item-${i.id}` }, statePic('later', { size: 15 }), link(itemTitle(i), () => openItem(i.id)), h('span', { class: 'date' }, i.handled === 'done' ? t('item.done', { date: i.done_on }) : t(`item.${i.handled}`))))))),
    h('section', { class: 'card' },
      h('header', {}, h('h2', {}, t('vessel.certs')), btn([svg('plus'), t('vessel.add_cert')], () => openCert(null, { vessel: v.id }), 'small', { id: 'add-cert' })),
      certs.length ? certTable(certs) : nothing(t('vessel.certs_empty'))),
    !company && h('section', { class: 'card' },
      h('header', {}, h('h2', {}, t('vessel.ports')), btn([svg('scan'), t('head.read')], () => openRead({ vessel: v.id }), 'small quiet', { id: 'read-ports' })),
      !ports.length && h('p', { class: 'hint' }, t('vessel.ports_empty')),
      portRows(ports, v.id)),
    h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('vessel.history'))), bookings.length ? bookingTable(bookings, true, false) : nothing(t('vessel.history_empty'))))
}
/** To where the days of past surveys are written: in the panel of their certificate. */
function fillPast(at, list) {
  const open = (x) => openCert(x.cert, { past: true })
  if (list.length === 1) open(list[0]); else menu(at, list.map((x) => [`${x.name} (${x.n})`, () => open(x)]))
}
/** A renewal that was received and still waits for its certificate: a new one of the same kind ends the wait. */
async function openNewCert(item) {
  try {
    const { cert } = await call('cert', { id: item.cert })
    openCert(null, { vessel: item.vessel ?? 'company', cert: { kind: cert.kind, custom: cert.custom ?? '', form: 'full', issuer: cert.issuer ?? '', issued: item.done_on } })
  } catch (e) { sayError(e) }
}
/** A vessel's certificates, the ones that end first on top. */
function certTable(certs) {
  return h('table', { class: 'folds keep' },
    h('thead', {}, h('tr', {}, ['cert', 'form', 'issued', 'expires', 'files', 'status'].map((k) => h('th', { scope: 'col' }, t(`table.${k}`))))),
    h('tbody', {}, certs.map((c) => h('tr', { 'data-id': `cert-${c.id}`, 'data-go': c.id, onclick: () => openCert(c.id) },
      h('td', { class: 'main' }, h('button', { type: 'button', class: 'link' }, c.name)),
      h('td', { class: 'rest' }, t(`form.${c.form}`)), h('td', { class: 'rest date' }, c.issued ?? ''),
      h('td', { class: 'side date' }, c.form === 'none' ? t('certs.never') : c.extended ?? c.expires ?? ''),
      h('td', { class: 'rest' }, c.files > 0 && t('certs.files', { n: c.files })), h('td', { class: 'side' }, stateWord(c.state))))))
}

// ---------- the ports a vessel will call at ----------
// What is being written stays here until it is saved, so that drawing the page again loses nothing.
const portDrafts = new Map()
let portNo = 0
const PORT = ['port', 'arrive', 'depart', 'note']
const portOf = (p) => ({ port: (p.port ?? '').trim(), arrive: p.arrive || null, depart: p.depart || null, note: (p.note ?? '').trim() })
const samePort = (a, b) => PORT.every((k) => portOf(a)[k] === portOf(b)[k])
const newPort = () => ({ key: `port${++portNo}`, id: null, rev: null, ...portOf({}), base: portOf({}), typed: {}, bad: {}, conflict: null, busy: false, asked: false })
const isNew = (r) => r.id == null && samePort(r, {})

/** The saved ports with what is written over them. */
function mergePorts(ports, vessel) {
  const have = portDrafts.get(vessel) ?? []
  const rows = ports.map((p) => {
    const r = have.find((x) => x.id === p.id) ?? newPort()
    if (!Object.keys(r.typed).length && (samePort(r, r.base) || samePort(r, p))) Object.assign(r, portOf(p), { conflict: null, bad: {} })
    else if (![r.base, r.sent].some((x) => x && samePort(x, p))) return r
    return Object.assign(r, { id: p.id, rev: p.rev, base: portOf(p) })
  })
  rows.push(...have.filter((r) => !rows.includes(r) && (r.id == null || r.busy || !samePort(r, r.base))))
  if (!rows.length) rows.push(newPort())
  portDrafts.set(vessel, rows)
  return rows
}
function portRows(ports, vessel) {
  mergePorts(ports, vessel)
  return h('div', { class: 'port-rows', 'data-vessel': vessel }, portBody(vessel))
}
const paintPorts = (vessel) => { for (const box of document.querySelectorAll(`.port-rows[data-vessel="${vessel}"]`)) redraw(box, portBody(vessel)) }
const focusPort = (r) => (panels.at(-1)?.el ?? byId('view')).querySelector(`[data-key="${r.key}-port"]`)?.focus()

function portBody(vessel) {
  const cell = (r, k, control) => h('div', { class: `cell ${k}` }, h('span', { class: 'label', 'aria-hidden': 'true' }, t(`port.${k === 'port' ? 'name' : k}`)), control)
  const words = (r, k) => input(r[k], (v) => { r[k] = v; r.asked = false; delete r.bad[k] }, { 'data-key': `${r.key}-${k}`, maxlength: k === 'port' ? 80 : 200, 'aria-label': t(k === 'port' ? 'port.name' : 'port.note'), 'aria-invalid': r.bad[k] ? 'true' : null })
  const day = (r, k) => dateBox(r.typed[k] ?? r[k], (d, text) => { if (d === null) { r.bad[k] = 'bad.date'; r.typed[k] = text } else { r[k] = d || null; delete r.bad[k]; delete r.typed[k] } r.asked = false; paintPorts(vessel) }, { 'data-key': `${r.key}-${k}`, 'aria-label': t(`port.${k}`), 'aria-invalid': r.bad[k] ? 'true' : null })
  const row = (r) => h('div', { class: 'port-item', role: 'group', 'data-id': `port-${r.key}`, 'data-row': r.key, onfocusout: () => setTimeout(leavePort, 0, vessel, r), oncalendar: () => setTimeout(leavePort, 0, vessel, r), onkeydown: (e) => { if (e.key === 'Enter' && !composing(e) && e.target.matches('input')) { e.preventDefault(); nextPort(vessel, r, e.target) } } },
    h('div', { class: 'port-row' }, cell(r, 'port', words(r, 'port')), cell(r, 'arrive', day(r, 'arrive')), cell(r, 'depart', day(r, 'depart')), cell(r, 'note', words(r, 'note')),
      icoBtn('x', t('port.remove', { name: r.port }), () => removePort(vessel, r), { 'data-key': `${r.key}-x`, onmousedown: (e) => e.preventDefault() })),
    Object.values(r.bad).length > 0 && h('p', { class: 'bad', role: 'alert' }, [...new Set(Object.values(r.bad))].map((k) => t(k)).join(' ')),
    r.conflict && portConflict(vessel, r))
  return [h('div', { class: 'port-head', 'aria-hidden': 'true' }, ['name', 'arrive', 'depart', 'note'].map((k) => h('span', {}, t(`port.${k}`))), h('span')),
    portDrafts.get(vessel).map(row),
    h('div', {}, btn([svg('plus'), t('port.add')], () => addPort(vessel), 'small', { 'data-key': 'add-port' }))]
}
function portConflict(vessel, r) {
  const { now, gone } = r.conflict
  const act = (words, work) => btn(words, () => { r.conflict = null; work(); paintPorts(vessel) }, 'small')
  if (gone) return h('div', { class: 'note-line warn', role: 'alert' }, svg('warn'), h('div', {}, t('conflict.gone'), h('div', { class: 'acts' },
    act(t('conflict.again'), () => { Object.assign(r, { id: null, rev: null, base: portOf({}) }); savePort(vessel, r) }), act(t('common.close'), () => dropPort(vessel, r)))))
  const theirs = PORT.filter((k) => portOf(now)[k] !== r.base[k])
  return h('div', { class: 'note-line warn', role: 'alert' }, svg('warn'), h('div', {}, h('b', {}, t('conflict.title')), theirs.map((k) => h('div', {}, t('conflict.field', { name: t(`port.${k === 'port' ? 'name' : k}`), value: shownValue(now[k]) }))),
    h('div', { class: 'acts' }, act(t('conflict.take'), () => { for (const k of PORT) if (portOf(r)[k] === r.base[k]) r[k] = portOf(now)[k]; Object.assign(r, { rev: now.rev, base: portOf(now), sent: null }) }))))
}
const dropPort = (vessel, r) => portDrafts.set(vessel, portDrafts.get(vessel).filter((x) => x !== r))
function addPort(vessel) {
  const rows = portDrafts.get(vessel)
  const last = rows.at(-1)
  const r = isNew(last) ? last : newPort()
  if (r !== last) rows.push(r)
  paintPorts(vessel)
  focusPort(r)
}
function removePort(vessel, r) {
  dropPort(vessel, r)
  if (r.id != null) return change(() => call('delete', { what: 'port', ids: [r.id] }), t('common.deleted'))
  if (!portDrafts.get(vessel).length) portDrafts.set(vessel, [newPort()])
  paintPorts(vessel)
}
/** A row is saved when the person has left it, not at every field. */
function leavePort(vessel, r) {
  const rows = portDrafts.get(vessel) ?? []
  if (!rows.includes(r) || r.busy || byId('calendar') || document.activeElement?.closest?.(`[data-row="${r.key}"]`)) return
  if (isNew(r) && !Object.keys(r.bad).length) { if (rows.length > 1) { dropPort(vessel, r); paintPorts(vessel) } return }
  if (!samePort(r, r.base) && !r.asked && !r.conflict) savePort(vessel, r)
}
async function nextPort(vessel, r, from) {
  if (from.matches('.day')) from.dispatchEvent(new Event('change'))
  if (isNew(r) || r.busy) return
  if (!samePort(r, r.base) && !(await savePort(vessel, r))) return
  const rows = portDrafts.get(vessel), i = rows.findIndex((x) => x.key === r.key)
  if (i === rows.length - 1) addPort(vessel); else focusPort(rows[i + 1])
}
async function savePort(vessel, r, sure = false) {
  if (Object.values(r.bad).includes('bad.date')) return false
  if (!r.depart) r.depart = r.arrive
  const sent = portOf(r)
  let out
  r.busy = true
  r.sent = sent
  try { out = await call('port.save', { id: r.id, rev: r.rev, vessel, ...sent, sure }) } catch (e) { r.asked = true; sayError(e); return false } finally { r.busy = false }
  if (out.ask) {
    if (await confirmAsk(t('ask.title'), out.ask.map((a) => t(a.key, a.vars ?? {})).join('\n'), t('ask.go'))) return savePort(vessel, r, true)
    r.asked = true
    return false
  }
  if (out.bad) { r.bad = Object.fromEntries(out.bad.map((b) => [b.field, b.key])); r.asked = true }
  if (out.conflict) r.conflict = out.conflict
  if (out.bad || out.conflict) { paintPorts(vessel); return false }
  r.id = out.id
  r.base = sent
  await change(() => out, t('common.saved'))
  leavePort(vessel, r)
  return true
}
