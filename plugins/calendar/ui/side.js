// The side: the next seven days, the person's calendars and the other places.
const COLORS = ['blue', 'green', 'amber', 'coral', 'rose', 'violet', 'teal', 'slate']

function drawAhead() {
  const n = S.next, r = n.look, busy = U.looking || n.running
  paint('week-ahead', [n, !!busy, S.today, S.lists.length, r && r.cards.map((c) => c.items?.map((i) => S.items[i.key]?.start_time))], () => [
    h('header', {}, h('h2', {}, t('look.title')), h('span', { class: 'hint' }, n.n > 0 && t('look.count', { n: n.n }))),
    !n.n && !busy ? h('p', { class: 'empty' }, t('look.empty')) : [
      r && !busy && r.stale && h('p', { class: 'note' }, t('look.changed')),
      r && !busy && !r.stale && r.by === 'rules' && h('p', { class: 'note' }, t('look.by_rules')),
      h('div', { class: 'run' },
        btn(busy ? [spin(), t('look.running')] : [svg('sparkle', 15), t(!r ? 'look.run' : !r.stale && r.by === 'rules' ? 'look.ai_again' : 'look.again')], runLook, r && !busy ? '' : 'accent', { id: 'look', disabled: busy }),
        busy && btn(t('look.stop'), stopLook, 'quiet', { id: 'look-stop' })),
      h('p', { class: 'hint' }, t('look.sent_to_ai')),
    ],
    n.n > 0 && r && !busy && h('div', { class: 'cards' + (r.stale ? ' stale' : '') }, r.cards.map((c) => card(c, r)), !r.cards.length && h('p', { class: 'empty' }, t('look.nothing')), r.more > 0 && h('p', { class: 'hint' }, t('look.more', { n: r.more }))),
  ])
}
const cardHead = (icon, name, right) => h('div', { class: 'cardhead' }, svg(icon, 14), h('span', { class: 'kind' }, name), h('span', { class: 'hint' }, right))
function card(c, r) {
  const act = (cls, text, onclick, disabled = false) => btn(text, onclick, 'small ' + cls, { 'data-f': c.id + cls, disabled })
  if (c.type === 'overlap') return h('article', { class: 'card overlap', 'data-id': c.id }, cardHead('overlap', t('look.overlap'), nearDay(c.date)),
    h('ul', {}, c.items.map((i) => { const from = i.start_time ?? S.items[i.key]?.start_time; return h('li', {}, from && h('span', { class: 'at' }, clock(from)), h('span', {}, i.title)) })),
    h('p', { class: 'fact' }, t('look.overlap_for', { time: minutesText(c.minutes) })), h('p', {}, c.line ?? t('look.overlap_line')),
    h('div', { class: 'acts' }, c.items.filter((i) => i.id != null).map((i, n) => act('fix' + n, t('look.fix', { title: i.title }), () => openEvent(i.id, i.key.split(':')[1])))))
  if (c.type === 'busy') return h('article', { class: 'card busy', 'data-id': c.id }, cardHead('busy', t('look.busy'), nearDay(c.date)),
    h('p', { class: 'fact' }, t('look.busy_most', { n: c.n })), h('p', {}, c.line ?? t('look.busy_line')),
    h('div', { class: 'acts' }, act('see', t('look.see_day'), () => seeDay(c.date))))
  const past = c.days < 0 || (c.days === 0 && c.at && c.at < S.now)
  return h('article', { class: 'card prepare', 'data-id': c.id }, cardHead('prepare', t('look.prepare'), t(past ? 'look.due_past' : 'look.due', { when: farText(c.days).toLocaleLowerCase(lang) })),
    h('h3', {}, c.title), h('p', { class: 'hint source', 'data-from': c.source }, svg(c.source, 13), t('other.' + c.source)),
    c.slot ? [h('p', { class: 'fact' }, `${nearDay(c.slot.date)} ${clocks(c.slot.start, c.slot.end)}`), h('p', {}, c.line ?? t('look.prepare_line'))] : h('p', {}, t('look.no_slot')),
    c.added != null ? h('div', { class: 'acts done' }, h('span', { class: 'added' }, svg('check', 14), t('look.added')), act('undo', t('look.undo'), () => run(() => call('look.undo', { card: c.id }))))
      : c.slot && h('div', { class: 'acts' }, act('add accent', t('look.add'), once(() => addPrepared(c)), r.stale), act('other-time', t('look.other_time'), () => newEvent({ title: c.event_title, start: c.slot.date, end: c.slot.end === '00:00' ? plus(c.slot.date, 1) : c.slot.date, start_time: c.slot.start, end_time: c.slot.end, prepares: c.key }))))
}
async function addPrepared(c) {
  await run(async () => { const { id } = await call('look.add', { card: c.id }); mark([id]) })
}
async function runLook() {
  if (U.looking) return
  const mine = U.looking = {}
  drawAhead()
  try { await call('look.run') } catch (e) { if (U.looking === mine) sayError(e) }
  if (U.looking !== mine) return
  await load()
  U.looking = null
  drawAhead()
}
async function stopLook() {
  U.looking = null
  try { await call('look.stop') } catch (e) { sayError(e) }
  await load()
  say(t('look.stopped'))
}

const show = (id, on) => run(() => call('show', { id, on })).then(() => on && readOthers())
function drawLists() {
  if (U.editing) return
  paint('lists', S.lists, () => [
    h('header', {}, h('h2', {}, t('list.title')), h('button', { type: 'button', class: 'btn quiet small', id: 'add-list', 'aria-label': t('list.add_long'), title: t('list.add_long'), onclick: () => editList() }, svg('plus', 14), t('list.add'))),
    S.lists.map((l) => h('div', { class: 'place', 'data-id': l.id }, h('label', {}, h('input', { type: 'checkbox', class: 'mine', 'data-color': l.color, checked: l.shown, 'data-f': 'list' + l.id, 'aria-label': t('list.show', { name: l.name }), onchange: (e) => show(l.id, e.target.checked) }), h('span', { class: 'name' }, l.name)),
      icoBtn('pencil', t('list.edit', { name: l.name }), () => editList(l), { class: 'icon edit', 'data-f': 'edit' + l.id }))),
  ])
}
/** Stays as it is until it is closed: `drawLists` leaves the section alone meanwhile. */
function editList(l) {
  const box = byId('lists'), back = l ? `[data-f="edit${l.id}"]` : '#add-list'
  if (U.editing) closeEdit()
  const used = S.lists.map((x) => x.color)
  let color = l?.color ?? COLORS.find((c) => !used.includes(c)) ?? COLORS[0]
  const name = h('input', { id: 'list-name', value: l?.name ?? '', autocomplete: 'off', 'data-field': 'name', 'aria-label': t('list.name'), placeholder: t('list.name') })
  function closeEdit() { U.editing = null; painted.lists = null; drawLists() }
  const close = () => { closeEdit(); box.querySelector(back)?.focus() }
  const save = once(async () => {
    const r = await call('list.save', { ...(l && { id: l.id }), name: name.value, color })
    if (r.bad) return showBad(form, r.bad)
    U.editing = null
    painted.lists = null
    await load()
    box.querySelector(l ? back : `[data-f="edit${r.id}"]`)?.focus()
    say(t('list.saved'))
  })
  const others = () => S.lists.filter((x) => x.id !== l.id)
  let to = null
  const remove = once(async () => {
    const n = S.lists.find((x) => x.id === l.id)?.n ?? 0
    if (!await confirmAsk(t('list.delete_ask', { name: l.name }), t('list.delete_body', { n }), t('list.delete'), true)) return
    await call('list.delete', { id: l.id, to })
    U.editing = null
    painted.lists = null
    await load()
    byId('add-list')?.focus()
    say(t('list.deleted'))
  })
  const foot = h('div', { class: 'acts' })
  const usual = () => foot.replaceChildren(...[l && btn(t('list.delete'), askWhere, 'quiet danger small'), h('span', { class: 'gap' }), btn(t('list.cancel'), close, 'quiet small'), h('button', { type: 'submit', class: 'btn accent small', id: 'list-save' }, t('list.save'))].filter(Boolean))
  function askWhere() {
    const rest = others()
    if (!rest.some((x) => x.id === to)) to = rest[0]?.id
    if (!rest.length) return foot.replaceChildren(h('p', { class: 'hint' }, t('list.last')), h('span', { class: 'gap' }), btn(t('list.cancel'), usual, 'quiet small'))
    if (!S.lists.find((x) => x.id === l.id)?.n) return remove()
    foot.replaceChildren(h('label', { class: 'field' }, h('span', { class: 'name' }, t('list.move_to')), select(to, rest.map((x) => [x.id, x.name]), (v) => { to = Number(v) }, { id: 'list-to' })), h('span', { class: 'gap' }), btn(t('list.cancel'), usual, 'quiet small'), btn(t('list.delete'), remove, 'danger small', { id: 'list-delete' }))
    byId('list-to').focus()
  }
  const form = h('form', { class: 'editing', novalidate: true, oninput: clearBad, onsubmit: (e) => { e.preventDefault(); save() }, onkeydown: (e) => { if (e.key === 'Escape' && !e.isComposing) { e.stopPropagation(); close() } } },
    name, reason('name'),
    h('div', { class: 'colors', role: 'radiogroup', 'aria-label': t('list.color') }, COLORS.map((c) => h('input', { type: 'radio', name: 'color', value: c, checked: c === color, 'data-color': c, 'aria-label': t('color.' + c), title: t('color.' + c), onchange: () => { color = c } }))), foot)
  usual()
  /** What was changed elsewhere shows, unless the person has changed the same thing here. */
  const follow = () => {
    const now = l && S.lists.find((x) => x.id === l.id)
    if (l && !now) { closeEdit(); return say(t('list.gone'), { error: true }) }
    if (!now) return
    if (name.value === l.name) name.value = now.name
    if (color === l.color) { color = now.color; form.querySelector(`[value="${color}"]`).checked = true }
    l = now
  }
  U.editing = { close: closeEdit, follow }
  const line = l && box.querySelector(`[data-id="${l.id}"]`)
  if (line) line.replaceChildren(form)
  else box.append(form)
  name.focus()
  name.select()
}

function drawOthers() {
  paint('others', [S.others, [...U.retrying]], () => [
    h('header', {}, h('h2', {}, t('other.title'))),
    S.others.map((o) => {
      const gone = o.status === 'none' && !o.sample && o.id !== 'tasks', name = t('other.' + o.id), waiting = o.shown && (o.status === 'waiting' || U.retrying.has(o.id))
      return h('div', { class: 'place' + (gone ? ' gone' : ''), 'data-id': o.id },
        h('label', {}, h('input', { type: 'checkbox', checked: o.shown && !gone, disabled: gone, 'data-from': o.id, 'data-f': 'other' + o.id, 'aria-label': t('list.show', { name }), onchange: (e) => show(o.id, e.target.checked) }), h('span', { class: 'icon-of', 'data-from': o.id }, svg(o.id, 15)), h('span', { class: 'name' }, name, o.sample && tag(t('sample.mark')))),
        o.shown && !gone && !waiting && o.status !== 'failed' && h('span', { class: 'count', title: t('other.count', { n: o.n }) }, h('span', { 'aria-hidden': 'true' }, comma(o.n)), unseen(t('other.count', { n: o.n }))),
        gone && h('button', { type: 'button', class: 'link under', 'data-f': 'get' + o.id, onclick: () => post({ kind: 'go', route: { screen: 'plugins', key: o.id } }) }, t('other.none')),
        waiting && h('span', { class: 'hint under' }, t('other.waiting')),
        !waiting && o.shown && o.status === 'failed' && h('span', { class: 'under failed' }, t('other.failed'), link(t('other.retry'), () => retry(o.id), { 'data-f': 'retry' + o.id })),
        o.shown && o.partial && h('span', { class: 'hint under' }, t('other.partial_posts')))
    }),
  ])
}
async function retry(id) {
  U.retrying.add(id)
  drawOthers()
  await readOther(id, true)
  U.retrying.delete(id)
  await load()
}
