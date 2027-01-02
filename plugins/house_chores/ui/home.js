// The home: who did how much, what waits to be looked at, who lives here, and what was done.
const homeState = { span: 'week', pages: 1, help: false, who: null, going: new Map() }
let homeView = null

async function loadHome(next) {
  const [board, waiting, log] = await Promise.all([call('board', { span: homeState.span }), call('waiting'), homeLog()])
  next.home = { board: board.rows, waiting: waiting.rooms, ...log }
}
async function homeLog() {
  const days = []
  let more = null
  for (let n = 0; n < homeState.pages; n++) {
    const got = await call('records', { before: more })
    days.push(...got.days)
    more = got.next
    if (!more) break
  }
  return { days, more }
}
const homeNarrow = () => innerWidth < 760

function drawHome(main) {
  if (!S.home) return
  if (!main.firstChild) buildHome(main)
  const v = homeView
  if (!free() && U.pane) U.pane = 'log'
  const pane = U.pane ?? (homeNarrow() ? null : 'log')
  v.left.hidden = homeNarrow() && !!pane
  v.right.hidden = !pane
  v.top.replaceChildren(...(S.sample ? [homeSample()] : []))
  v.board.replaceChildren(...homeBoard())
  v.menu.replaceChildren(...homeMenu(pane))
  if (!pane) return
  v.right.dataset.pane = pane
  v.bar.replaceChildren(icoBtn('back', t('common.back'), () => { U.pane = null; draw(); document.querySelector(`[data-key="go-${pane}"]`)?.focus() }, { 'data-key': 'home-back' }), h('span', { class: 'one' }, t('home.' + pane)))
  v.pane.replaceChildren(...{ log: logPane, review: reviewPane, members: membersPane }[pane]())
}
function buildHome(main) {
  const v = homeView = { top: h('div', { class: 'slot' }), board: h('section', { class: 'board', 'aria-label': t('board.title') }), menu: h('nav', { class: 'menu card', 'aria-label': t('tab.home') }), bar: h('div', { class: 'pane-bar' }), pane: h('div', { class: 'pane' }) }
  v.left = h('div', { class: 'left' }, v.top, v.board, v.menu)
  v.right = h('section', { class: 'right-pane' }, v.bar, v.pane)
  main.replaceChildren(h('div', { class: 'wide home' }, v.left, v.right))
}
const homeSample = () => h('div', { class: 'note-line info sample-line' }, h('span', { class: 'gap' }, t('sample.on')), free() && btn(t('sample.clear'), async () => {
  if (await confirmAsk(t('sample.clear'), t('sample.ask'), t('sample.clear'), true)) run(async () => { await call('sample.clear'); say(t('common.deleted')) })
}, 'line small', { id: 'clear-sample', 'data-key': 'clear-sample' }))

// ---------- the board ----------
function homeBoard() {
  const st = homeState, rows = S.home.board.filter((x) => member(x.member))
  const stand = (x, place) => x && h('div', { class: place }, faceOf(member(x.member)), h('span', { class: 'medal num r' + Math.min(x.rank, 4) }, comma(x.rank)), h('b', { class: 'one' }, member(x.member).name), h('span', { class: 'num' }, t('points', { n: x.points })))
  return [
    h('header', {}, t('board.title'), icoBtn('help', t('board.help_label'), () => { st.help = !st.help; draw() }, { 'data-key': 'board-help', 'aria-expanded': String(st.help) })),
    st.help && h('p', { class: 'board-help' }, t('board.help')),
    h('div', { class: 'seg', role: 'group', 'aria-label': t('board.title') }, ['week', 'month', 'year', 'all'].map((span) => h('button', { type: 'button', 'data-span': span, 'data-key': 'span-' + span, 'aria-pressed': String(span === st.span), onclick: () => { st.span = span; load() } }, t('board.' + span)))),
    h('div', { class: 'podium' + (rows.length === 1 ? ' few' : rows.length === 2 ? ' pair' : '') }, stand(rows[0], 'first'), stand(rows[1], 'second'), stand(rows[2], 'third')),
    rows.length > 3 && h('div', { class: 'others' }, rows.slice(3).map((x) => h('div', { class: 'row' }, h('span', { class: 'sub num' }, comma(x.rank)), faceOf(member(x.member)), h('b', { class: 'gap one' }, member(x.member).name), h('span', { class: 'sub num' }, t('points', { n: x.points }))))),
  ].filter(Boolean)
}
function homeMenu(pane) {
  const go = (key) => () => { homeState.who = null; U.pane = key; draw(); homeView.pane.scrollTop = 0; if (homeNarrow()) document.querySelector('[data-key="home-back"]')?.focus() }
  const item = (id, icon, act, count) => h('button', { type: 'button', id: 'go-' + id, 'data-key': 'go-' + id, 'aria-current': id === pane ? 'true' : null, onclick: act }, h('span', { class: 'tile' }, svg(icon, 18)), h('span', { class: 'gap' }, t('home.' + id)), count > 0 && h('span', { class: 'count num' }, comma(count)), svg('right', 18))
  return [...(free() ? [item('review', 'check', go('review'), S.waiting), item('add', 'user_plus', () => memberForm()), item('members', 'users', go('members'))] : []), item('log', 'history', go('log'))]
}

// ---------- what was done ----------
function logPane() {
  const { days, more } = S.home
  if (!days.length) return [h('div', { class: 'log bare' }, emptyBox('house', t('log.empty'), t('log.empty_body')))]
  const line = (x) => h('div', { class: 'line', 'data-id': 'd' + x.id }, okMark(), h('span', { class: 'gap two' }, x.name), h('span', { class: 'p num' }, t('points', { n: x.points })),
    free() && h('button', { class: 'x', type: 'button', 'data-key': 'log-' + x.id, 'aria-label': t('log.delete', { name: x.name }), title: t('common.delete'), onclick: () => dropRecord(x) }, svg('x', 14)))
  const slip = (x) => h('div', { class: 'slip' }, h('div', { class: 'by' }, faceOnce(x.member), h('div', { class: 'two' }, x.name), !member(x.member) && h('small', { class: 'sub' }, t('log.gone'))), h('div', {}, x.rooms.map((r) => [h('h3', {}, r.name), r.lines.map(line)])))
  const older = async (e) => { e.target.disabled = true; homeState.pages++; await load() }
  return [h('div', { class: 'log' }, days.map((d) => [h('h2', { class: 'date' }, dateText(d.day)), d.slips.map(slip)]), h('p', { class: 'end' }, more ? btn(t('log.more'), older, '', { id: 'log-more', 'data-key': 'log-more' }) : t('log.end')))]
}
async function dropRecord(x) {
  if (await confirmAsk(t('log.delete_ask'), t('log.delete_body', { name: x.name }), t('common.delete'), true)) run(async () => { await call('record.delete', { id: x.id }); say(t('common.deleted')) })
}

// ---------- what waits to be looked at ----------
function reviewPane() {
  const rooms = S.home.waiting
  if (!rooms.length) return [h('div', { class: 'plain-page' }, h('h2', { class: 'pane-title' }, t('home.review')), emptyBox('kids', t('review.none'), t('review.none_body')))]
  const card = (x) => {
    const who = member(x.member), way = homeState.going.get(x.record)
    const side = (ok) => h('button', { class: ok ? 'yes' : 'no', type: 'button', disabled: way !== undefined, 'aria-label': t(ok ? 'review.yes' : 'review.no', { name: x.name }), title: t(ok ? 'review.yes' : 'review.no', { name: x.name }), onclick: () => judge(x, ok) }, svg(ok ? 'check' : 'x', 24))
    return h('article', { class: 'judge card' + (way === undefined ? '' : way ? ' gone-yes' : ' gone-no'), 'data-id': 'w' + x.record, 'data-record': x.record }, side(false),
      h('div', { class: 'mid' }, faceOnce(x.member), h('div', { class: 'gap' }, h('b', { class: 'two' }, x.name), h('span', { class: 'sub' }, `${who?.name ?? ''} · ${dateText(x.day, 'short')}`)), h('span', { class: 'p num' }, t('points', { n: x.points }))), side(true))
  }
  return [h('div', { class: 'plain-page' }, h('h2', { class: 'pane-title' }, t('home.review')), rooms.map((r) => [h('h3', { class: 'room-name' }, h('span', { class: 'two' }, r.name)), r.rows.map(card)]))]
}
async function judge(x, ok) {
  const { going } = homeState
  if (going.has(x.record)) return
  going.set(x.record, ok)
  const card = homeView.pane.querySelector(`[data-record="${x.record}"]`)
  const next = card.nextElementSibling?.dataset.record ?? homeView.pane.querySelector(`.judge:not([data-record="${x.record}"])`)?.dataset.record
  card.classList.add(ok ? 'gone-yes' : 'gone-no')
  const slid = new Promise((r) => setTimeout(r, 280))
  try {
    const { points } = await call('review', { record: x.record, ok })
    say(ok ? t('review.accepted', { n: points }) : t('review.denied'))
  } catch (e) { sayError(e) }
  await slid
  going.delete(x.record)
  await load()
  homeView.pane.querySelector(`[data-record="${next}"] .${ok ? 'yes' : 'no'}`)?.focus({ preventScroll: true })
}

// ---------- who lives here ----------
function membersPane() {
  const st = homeState, boss = me().role === 'leader'
  const card = (m) => {
    const on = st.who === m.id
    const act = (icon, text, run, cls = '') => h('button', { type: 'button', class: cls, 'data-key': `member-${icon}-${m.id}`, onclick: run }, svg(icon), h('span', {}, text))
    return h('article', { class: 'member card', 'data-id': 'm' + m.id, 'data-who': m.id },
      h('button', { class: 'member-head', type: 'button', 'data-key': 'member-' + m.id, 'aria-expanded': String(on), onclick: () => { st.who = on ? null : m.id; draw() } }, faceOf(m), h('span', { class: 'gap' }, h('b', { class: 'one' }, m.name), h('span', { class: 'sub' }, t('role.' + m.role))), h('span', { class: 'sub num week-sum' }, svg('bars', 14), t('member.week', { n: m.points.reduce((a, b) => a + b, 0) })), svg(on ? 'up' : 'down', 18)),
      on && h('div', { class: 'member-acts' }, (boss || m.id === S.me) && act('pen', t('act.edit'), () => memberForm(m)), act('bars', t('member.amounts'), () => amountForm(m.id)), boss && m.role !== 'leader' && act('trash', t('common.delete'), () => dropMember(m), 'drop')))
  }
  return [h('div', { class: 'plain-page' }, h('div', { class: 'pane-head' }, h('h2', { class: 'pane-title gap' }, t('home.members')), S.members.length > 1 && btn([svg('spark'), t('split.title')], () => splitForm(), 'ai', { id: 'split-home', 'data-key': 'split-home' })), S.members.map(card))]
}
async function dropMember(m) {
  if (await confirmAsk(t('member.delete_ask', { name: m.name }), t('member.delete_body'), t('common.delete'), true)) run(async () => { await call('member.delete', { id: m.id }); homeState.who = null; say(t('common.deleted')) })
}

const PHOTO = 192
/** The middle square of a picture file, small enough to be kept with the person. */
async function photoFrom(file) {
  if (file.size > 10 * 1024 * 1024) throw new Error('error.image_big')
  try {
    const img = await createImageBitmap(file), side = Math.min(img.width, img.height)
    const canvas = Object.assign(document.createElement('canvas'), { width: PHOTO, height: PHOTO }), pen = canvas.getContext('2d')
    pen.fillStyle = '#ffffff'
    pen.fillRect(0, 0, PHOTO, PHOTO)
    pen.imageSmoothingQuality = 'high'
    pen.drawImage(img, (img.width - side) / 2, (img.height - side) / 2, side, side, 0, 0, PHOTO, PHOTO)
    return canvas.toDataURL('image/jpeg', 0.86)
  } catch { throw new Error('error.image') }
}
function memberForm(m = null) {
  const faces = Array.from({ length: 12 }, (_, i) => `face:${i + 1}`)
  const start = (x) => ({ name: x?.name ?? '', photo: x?.photo ?? faces.find((f) => !S.members.some((y) => y.photo === f)) ?? faces[0], limited: x?.role === 'limited', hint: x?.hint ?? '' })
  const boss = me().role === 'leader', leads = m?.role === 'leader'
  let f = start(m), was = JSON.stringify(f), rev = m?.rev, why = {}, note = null, picking = false, saving = false
  const body = h('div', { class: 'member-form' })
  const file = h('input', { type: 'file', accept: 'image/*', hidden: true, 'aria-label': t('member.file'), onchange: async () => {
    const got = file.files[0]
    file.value = ''
    if (!got) return
    try { f.photo = await photoFrom(got); why = {} } catch (e) { why = { photo: errorText(e) } }
    redraw()
    body.querySelector('.photo-now').focus()
  } })
  const redraw = () => {
    const name = h('input', { type: 'text', id: 'member-name', maxlength: 20, value: f.name, autocomplete: 'off', oninput: (e) => { f.name = e.target.value }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) save() } })
    const pick = (photo) => { f.photo = photo; why = {}; redraw(); body.querySelector(`[data-face="${photo}"]`)?.focus() }
    const photo = h('div', { class: 'photo' }, h('button', { class: 'photo-now', type: 'button', 'aria-label': t('member.photo_pick'), 'aria-expanded': String(picking), onclick: () => { picking = !picking; redraw(); body.querySelector('.photo-now').focus() } }, faceOf({ photo: f.photo }), h('span', { class: 'pen', 'aria-hidden': 'true' }, svg('pen', 16))),
      picking && h('div', { class: 'photo-picks' }, faces.map((x, i) => h('button', { type: 'button', 'data-face': x, 'aria-pressed': String(x === f.photo), 'aria-label': t('member.face', { n: i + 1 }), onclick: () => pick(x) }, faceOf({ photo: x })))),
      picking && btn([svg('image'), t('member.file')], () => file.click(), '', { id: 'member-file' }))
    const hint = h('textarea', { id: 'member-hint', maxlength: 200, rows: 2, placeholder: t('member.hint_hint'), value: f.hint, oninput: (e) => { f.hint = e.target.value } })
    const changed = note === 'changed' && h('div', { class: 'note-line changed', role: 'alert' }, h('b', { class: 'gap' }, t('changed.title')), btn(t('changed.view'), fresh, 'small'), btn(t('changed.keep'), () => { rev = undefined; save() }, 'small'))
    body.replaceChildren(...[changed, note === 'gone' && h('p', { class: 'note-line bad', role: 'alert' }, t('changed.gone')),
      field(t('member.name'), name, { why: why.name }), field(t('member.photo'), photo, { why: why.photo }),
      (!m || boss) && !leads && h('div', { class: 'f' }, checkbox(t('member.limited'), f.limited, (on) => { f.limited = on }, { body: t('member.limited_body'), id: 'member-limited' })),
      leads && h('p', { class: 'f leader-note' }, t('member.leader_note')),
      (!m || boss) && field(t('member.hint'), hint), file].filter(Boolean))
    go.disabled = note === 'gone'
  }
  const fresh = async () => {
    await load()
    const now = member(m.id)
    note = now ? null : 'gone'
    if (now) { f = start(now); was = JSON.stringify(f); rev = now.rev; why = {} }
    redraw()
  }
  const save = async () => {
    if (saving || note === 'gone') return
    why = f.name.trim() ? {} : { name: t('error.name') }
    if (!why.name) {
      saving = true
      try {
        await call(m ? 'member.update' : 'member.add', { ...(m && { id: m.id, ...(rev !== undefined && { rev }) }), name: f.name.trim(), photo: f.photo, limited: f.limited, hint: f.hint.trim() })
        w.close()
        say(t('common.saved'))
        return await load()
      } catch (e) {
        const key = /error\.([a-z_]+)/.exec(e.message)?.[1]
        if (/^name/.test(key)) why = { name: errorText(e) }
        else if (/^image/.test(key)) why = { photo: errorText(e) }
        else if (key === 'changed' || key === 'gone') note = key
        else sayError(e)
      } finally { saving = false }
    }
    redraw()
    body.querySelector(why.name ? '#member-name' : '.changed .btn')?.focus()
  }
  const go = btn(t('common.save'), save, 'big', { id: 'member-save' })
  redraw()
  const w = panel({ title: t(m ? 'member.edit' : 'member.new'), body, foot: [go], dirty: () => note !== 'gone' && JSON.stringify(f) !== was })
}
