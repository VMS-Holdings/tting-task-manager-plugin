// The panels that write a vessel and an item.
const KINDS = ['bulk', 'container', 'tanker', 'chemical', 'gas', 'cargo', 'roro', 'passenger', 'offshore', 'other']

/** Enter in a box saves the panel. A box with a day has to say first which day it is. */
const saveOnEnter = (save) => (e) => {
  if (e.key !== 'Enter' || composing(e) || !e.target.matches('input:not([type=checkbox], [type=radio])')) return
  e.preventDefault()
  e.target.dispatchEvent(new Event('change'))
  save()
}
const moreButton = (items) => h('button', { type: 'button', class: 'icon', id: 'panel-more', 'aria-label': t('common.more'), title: t('common.more'), 'aria-haspopup': 'menu', onclick: (e) => menu(e.currentTarget, items) }, svg('more', 18))
/** Sets a day in a panel's record. What is not a day stays in the box as it was written. */
const dayField = (p, f, k, extra = {}, then = null) => dateBox(f.typed[k] ?? f.now[k], (v, text) => {
  if (v === null) { f.bad[k] = 'bad.date'; f.typed[k] = text; p.dirty = true } else if ((v || null) !== (f.now[k] ?? null) || f.typed[k] != null) { f.set(k, v || null); then?.() }
  p.redraw()
}, extra)

/** What this side found wrong. What the server found is asked again with the next save. */
const stopHere = (p, f) => {
  for (const [k, v] of Object.entries(f.bad)) if (!['bad.date', 'bad.gt', 'bad.gt_big', 'bad.repeat'].includes(v)) delete f.bad[k]
  if (!Object.keys(f.bad).length) return false
  p.redraw()
  p.el.querySelector('[aria-invalid]')?.focus()
  return true
}

// ---------- a vessel ----------
const GT_TOP = 1_000_000
/** A gross tonnage as typed: `[the number or null, what is wrong with it]`. */
function readTons(text) {
  const n = String(text ?? '').replace(/[\s,.]/g, '')
  return !n ? [null] : !/^[1-9]\d*$/.test(n) ? [null, 'bad.gt'] : Number(n) > GT_TOP ? [null, 'bad.gt_big'] : [Number(n)]
}
async function openVessel(id) {
  let record = { id: null, rev: null, name: '', imo: '', kind: 'other', class: '', flag: '', built: null, gt: null, note: '' }
  if (id) try { record = (await call('vessel', { id })).vessel } catch (e) { return sayError(e) }
  const LABELS = ['name', 'imo', 'kind', 'class', 'flag', 'built', 'gt', 'note']
  let f
  const text = (k, max, extra = {}) => input(f.now[k], (v) => f.set(k, v), { id: `vessel-${k}`, maxlength: max, ...extra })
  const p = openPanel({ width: 520, name: 'vessel', draw: () => ({
    title: id ? t('vessel.edit') : t('vessel.new'), sub: id && f.base.name,
    body: h('div', { class: 'sheet', onkeydown: saveOnEnter(save) }, f.notice(), h('div', { class: 'fields' },
      field(t('vessel.name'), text('name', 80, { 'data-first': '' }), { wide: true, need: true, bad: f.bad.name }),
      field(t('vessel.kind'), select(f.now.kind, KINDS.map((k) => [k, t(`kind.${k}`)]), (v) => f.set('kind', v), { id: 'vessel-kind' }), { bad: f.bad.kind }),
      field(t('vessel.imo'), text('imo', 14, { inputmode: 'numeric' }), { bad: f.bad.imo }),
      field(t('vessel.class'), text('class', 60), { bad: f.bad.class }),
      field(t('vessel.flag'), text('flag', 60), { bad: f.bad.flag }),
      field(t('vessel.built'), dayField(p, f, 'built', { id: 'vessel-built' }), { bad: f.bad.built }),
      field(t('vessel.gt'), text('gt', 12, { inputmode: 'numeric' }), { bad: f.bad.gt }),
      field(t('vessel.note'), area(f.now.note, (v) => f.set('note', v), { id: 'vessel-note', maxlength: 1000, rows: 3 }), { wide: true, hint: t('vessel.note_hint'), bad: f.bad.note }))),
    foot: [id && moreButton([[t('common.delete'), () => removeVessel(f.base, p), { danger: true }]]), h('span', { class: 'gap' }), btn(t('common.cancel'), () => p.close()), btn(t('common.save'), save, 'fill', { id: 'save-vessel' })],
  }) })
  const edit = () => { f = editing(p, record, (k) => LABELS.includes(k) && t(`vessel.${k}`), (k, v) => (k === 'kind' ? t(`kind.${v}`) : shownValue(v))) }
  edit()
  async function save() {
    const v = f.now
    const [gt, wrong] = readTons(v.gt)
    if (wrong) f.bad.gt = wrong
    if (stopHere(p, f)) return
    const out = await f.send('vessel.save', { name: v.name, imo: String(v.imo ?? '').replace(/^\s*imo/i, '').replace(/[\s.:-]/g, '') || null, kind: v.kind, class: v.class || null, flag: v.flag || null, built: v.built, gt, note: v.note ?? '' })
    if (!out) return
    await p.close(true)
    if (out.flag_changed) U.flagged = id
    if (!v.id) { Object.assign(U, { tab: 'vessels', vessel: out.id, from: 'vessels' }); V = null }
    change(() => out, t('common.saved'))
  }
  p.reread = async (own) => {
    if (!id || p.dirty) return
    try { record = (await call('vessel', { id })).vessel; if (!p.dirty) { edit(); p.redraw() } } catch (e) { leavePanel(p, e, own) }
  }
  return p
}
/** `p` is the panel it was asked from. */
async function removeVessel(v, p = null) {
  const look = await call('delete.look', { what: 'vessel', id: v.id }).catch(sayError)
  if (!look) return
  const also = goesWith(look, ['certs', 'items', 'bookings', 'ports', 'files'])
  const body = [also, look.open.length && t('vessel.delete_open', { names: look.open.join(', ') })].filter(Boolean).join('\n')
  if (!(await confirmAsk(t('vessel.delete_title', { name: v.name }), body, t('common.delete'), true))) return
  const out = await call('delete', { what: 'vessel', ids: [v.id] }).catch(sayError)
  if (!out) return
  await p?.close(true)
  portDrafts.delete(v.id)
  Object.assign(U, { tab: 'vessels', vessel: null })
  V = null
  change(() => out, t('common.deleted'))
}

// ---------- an item ----------
/** The window from the day it opens to the last one, with today on it. */
function windowBar(i) {
  if (!i.opens || !i.due || i.opens >= i.due) return null
  const all = between(i.opens, i.due), at = (d) => Math.min(100, Math.max(0, between(i.opens, d) / all * 100))
  const inside = (d) => d && d > i.opens && d < i.due
  return h('div', { class: `window-bar b-${i.state}`, 'aria-hidden': 'true' },
    h('div', {}, i.gap && h('i', { class: 'rest', style: `left:${at(i.gap[0])}%;width:${at(i.gap[1]) - at(i.gap[0])}%` }), inside(i.base) && h('i', { class: 'base', style: `left:${at(i.base)}%` }), inside(today()) && h('i', { class: 'now', style: `left:${at(today())}%` })),
    h('p', {}, h('span', { class: 'date' }, i.opens), inside(today()) && h('span', { class: 'now-word', style: `left:${at(today())}%` }, t('common.today')), h('span', { class: 'date' }, i.due)))
}
/** One item. Without an id it is a new one of `start.vessel` (`"company"` for the company). */
async function openItem(id, start = {}) {
  const company = start.vessel === 'company'
  let data = { item: null, bookings: [] }
  if (id) try { data = await call('item', { id }) } catch (e) { return sayError(e) }
  const read = () => data.item ? { ...data.item, gap_from: data.item.gap?.[0] ?? null, gap_to: data.item.gap?.[1] ?? null }
    : { id: null, rev: null, vessel: company ? null : start.vessel ?? null, kind: company ? 'other' : 'bottom', name: '', last_on: null, opens: null, base: null, due: null, gap_from: null, gap_to: null, repeat: null }
  const LABELS = { name: 'name', last_on: 'last', opens: 'opens', base: 'base', due: 'due', gap_from: 'gap_from', gap_to: 'gap_to', repeat: 'repeat' }
  let f, typed = new Set()
  const p = openPanel({ width: 520, name: 'item', draw: () => {
    const c = f.now, i = data.item
    const own = !i?.cert, bottom = c.kind === 'bottom', open = !i || i.handled === 'open'
    const day = (k, label, opt = {}, then) => field(t(`item.${label}`), dayField(p, f, k, { id: `item-${k}` }, () => { typed.add(k); then?.() }), { bad: f.bad[k], ...opt })
    // The last day decides the next one again, unless the person has written that one too.
    const again = () => { if (!typed.has('due')) { c.due = null; if (!typed.has('opens')) c.opens = null } }
    const fields = [
      !i && !company && h('div', { class: 'wide' }, pickOne(c.kind, [['bottom', t('item.pick_bottom')], ['other', t('item.pick_other')]], (v) => { f.set('kind', v); f.bad = {}; p.redraw() }, t('item.what'))),
      own && !bottom && field(t('item.name'), input(c.name, (v) => f.set('name', v), { id: 'item-name', maxlength: 80, ...(i ? {} : { 'data-first': '' }) }), { wide: true, need: true, bad: f.bad.name }),
      own && bottom && day('last_on', 'last', { wide: true, hint: t('item.bottom_hint') }, again),
      day('opens', 'opens'),
      !own && !i.renewal && day('base', 'base'),
      day('due', 'due', { need: !bottom, hint: own && bottom ? t('item.due_auto') : null }),
      i?.gap && [day('gap_from', 'gap_from'), day('gap_to', 'gap_to')],
      own && !bottom && field(t('item.repeat'), input(c.repeat, (v) => f.set('repeat', v), { id: 'item-repeat', inputmode: 'numeric', maxlength: 3 }), { wide: true, hint: t('item.repeat_hint'), bad: f.bad.repeat }),
    ]
    return {
      title: i ? itemTitle(i) : t('item.new'),
      sub: i && link(whose(i), () => leaveTo(i.vessel ?? 'company'), { id: 'item-vessel' }),
      body: h('div', { class: 'sheet', onkeydown: saveOnEnter(save) }, f.notice(),
        i && h('div', { class: 'item-now' }, statePic(i.handled === 'open' || i.handled === 'waiting' ? i.state : 'later', { size: 26 }),
          h('div', {}, h('b', { class: `t-${i.state}` }, i.handled === 'done' ? t('item.done', { date: i.done_on }) : ['covered', 'norecord'].includes(i.handled) ? t(`item.${i.handled}`) : t(`state.${i.state}`)), (open || i.handled === 'waiting') && i.left != null && h('span', {}, leftText(i.left)))),
        i && open && windowBar(i),
        i && open && i.state === 'overdue' && h('p', { class: 'note-line warn' }, svg('warn'), t('item.overdue_note')),
        i?.recheck && h('p', { class: 'note-line warn' }, svg('warn'), h('span', {}, h('b', {}, t('item.recheck')), ' ', t('item.recheck_note'))),
        i?.handled === 'waiting' && h('div', { class: 'note-line' }, svg('file'), h('div', {}, t('item.waiting'), h('div', { class: 'acts' }, btn(t('item.new_cert'), async () => { if (await p.close()) openNewCert(i) }, 'small', { id: 'new-cert' })))),
        open && h('section', {}, i && h('header', { class: 'row' }, h('h3', {}, t('item.dates')), i.manual && [h('span', { class: 'tag' }, t('item.manual')), !own && btn(t('item.reset'), reset, 'small quiet', { id: 'item-reset' })]),
          h('div', { class: `fields${!own && !i.renewal ? ' three' : ''}` }, fields), !own && h('p', { class: 'hint after' }, t('common.manual_first'))),
        data.bookings.length > 0 && h('section', {}, h('h3', {}, t('booking.edit')), h('ul', { class: 'group' }, data.bookings.map((b) => h('li', { 'data-id': `booking-${b.id}` }, svg('anchor'), link([b.office, b.port].filter(Boolean).join(' · ') || t(`status.${b.status}`), () => openBooking({ id: b.id }), { 'data-key': `booking-${b.id}` }), h('span', { class: 'tag sea' }, t(`status.${b.status}`)), h('span', { class: 'date' }, b.attend ?? ''))))),
        i?.cert && h('section', {}, h('h3', {}, t('table.cert')), h('ul', { class: 'group' }, h('li', {}, svg('file'), link(i.cert_name, () => openCert(i.cert), { id: 'item-cert' }))))),
      foot: [i && moreButton([[t('common.delete'), remove, { danger: true }]]), h('span', { class: 'gap' }),
        !i && btn(t('common.cancel'), () => p.close()),
        open && btn(t('common.save'), save, !i || p.dirty || i.recheck ? 'fill' : '', { id: 'save-item' }),
        i && open && btn(t('item.receive'), async () => { if (await p.close()) openReceive(id) }, p.dirty || i.recheck ? '' : 'fill', { id: 'item-receive' })],
    }
  } })
  const edit = () => {
    f = editing(p, read(), (k) => LABELS[k] && t(`item.${LABELS[k]}`))
    typed = new Set()
    const set = f.set
    // The filled button moves from "received" to "save" with the first change.
    f.set = (k, v) => { const first = !p.dirty; set(k, v); if (first) p.redraw() }
  }
  edit()
  async function save() {
    const c = f.now
    if (id && !p.dirty && !data.item.recheck) return p.close()
    const repeat = String(c.repeat ?? '').trim()
    if (c.kind === 'other' && repeat && !(/^\d+$/.test(repeat) && Number(repeat) >= 1 && Number(repeat) <= 120)) f.bad.repeat = 'bad.repeat'
    if (stopHere(p, f)) return
    const out = await f.send('item.save', { vessel: c.vessel, kind: c.kind, name: c.name, last_on: c.last_on ?? null, opens: c.opens, base: c.base ?? null, due: c.due, gap_from: c.gap_from, gap_to: c.gap_to, repeat: repeat && c.kind === 'other' ? Number(repeat) : null })
    if (!out) return
    await p.close(true)
    change(() => out, t('common.saved'))
  }
  async function reset() {
    const out = await f.send('item.reset', {})
    if (out) change(() => out, t('common.saved'))
  }
  async function remove() {
    const look = await call('delete.look', { what: 'item', id }).catch(sayError)
    if (!look) return
    if (!(await confirmAsk(t('item.delete_title', { name: itemTitle(data.item) }), look.open.length ? t('item.delete_booking', { names: look.open.join(', ') }) : '', t('common.delete'), true))) return
    await p.close(true)
    change(() => call('delete', { what: 'item', ids: [id] }), t('common.deleted'))
  }
  p.reread = async (own) => {
    if (!id || p.dirty) return
    try { data = await call('item', { id }); if (!p.dirty) { edit(); p.redraw() } } catch (e) { leavePanel(p, e, own) }
  }
  return p
}
