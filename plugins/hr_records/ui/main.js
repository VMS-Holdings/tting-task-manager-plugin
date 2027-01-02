// The frame: what is saved (`S`), what only the screen knows (`U`), the tabs, the panel at the side and the messages of the app.
let S = null
const U = {
  tab: 'chart', date: null, allDates: false, flash: false,
  org: null, orgForm: null, folded: null, zoom: null,
  panel: null, wide: false, active: true, day: localDay(),
}
let turn = 0

// ---------- the frame ----------
const TABS = ['chart', 'people', 'moves', 'settings']
/** Each tab makes its places once (`shell`) and fills them again whenever something changed (`draw`). */
const VIEWS = {
  chart: { shell: chartShell, draw: drawChartTab, load: () => loadOrg() },
  people: { shell: peopleShell, draw: drawPeople },
  moves: { shell: movesShell, draw: drawMoves, load: (how) => loadMoves(how) },
  settings: { shell: () => [h('div', { id: 'settings' })], draw: drawSettings },
  first: { shell: () => [h('div', { id: 'first' })], draw: drawFirst },
}
const viewName = () => S.empty && (U.tab === 'chart' || U.tab === 'people') ? 'first' : U.tab

painters.banner = () => put('banner', S.sample && h('div', { class: 'banner' }, h('span', {}, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample' })))
painters.top = () => {
  const tabs = TABS.map((k) => h('button', { class: 'tab', type: 'button', role: 'tab', id: 'tab-' + k, 'aria-selected': String(U.tab === k), 'aria-controls': 'view', tabindex: U.tab === k ? '0' : '-1', onclick: () => showTab(k) }, t('tab.' + k)))
  const loud = !S.empty && !U.panel && viewName() !== 'settings' && !(W.done && U.tab === 'chart')
  const left = S.draft?.left
  put('top',
    h('h1', { class: 'unseen' }, t('name')),
    h('div', { class: 'tabs', role: 'tablist', 'aria-label': t('tab.label'), onkeydown: (e) => {
      const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key]
      if (!step) return
      e.preventDefault()
      const k = TABS[(TABS.indexOf(U.tab) + step + TABS.length) % TABS.length]
      showTab(k)
      whenDrawn(() => byId('tab-' + k).focus())
    } }, tabs),
    btn([svg('plus', 15), t('tab.write'), left > 0 && h('span', { class: 'count num' }, comma(left))], leave(openWrite), loud ? 'accent' : '', { id: 'write', 'aria-label': left > 0 ? `${t('tab.write')}, ${t('draft.left', { n: left })}` : null }))
}
painters.view = () => {
  const name = viewName(), v = byId('view')
  v.setAttribute('aria-labelledby', 'tab-' + U.tab)
  if (v.dataset.now !== name) {
    v.dataset.now = name
    v.className = 'in-' + name
    v.replaceChildren(...VIEWS[name].shell())
  }
  byId('app').dataset.tab = name
  VIEWS[name].draw()
}
const paintAll = () => paint('words', 'banner', 'top', 'when', 'view', 'panel')
/** Values already used, offered while typing. */
painters.words = () => {
  const root = byId('words') ?? document.body.appendChild(h('div', { id: 'words', hidden: true }))
  root.replaceChildren(...['post', 'rank', 'job', 'label'].map((f) => h('datalist', { id: 'words-' + f }, S.values[f].map((v) => h('option', { value: v })))))
}
function showTab(k) {
  U.tab = k
  if (U.panel && covers()) U.panel = null
  paint('top', 'when', 'view', 'panel')
  byId('page').scrollTop = 0
  VIEWS[viewName()].load?.()
}

// ---------- the day the chart and the list are seen at ----------
let dateTimer
const dateBox = h('input', { type: 'date', id: 'date', oninput: () => {
  clearTimeout(dateTimer)
  if (sane(dateBox.value)) dateTimer = setTimeout(() => setDate(dateBox.value), 450)
}, onblur: () => { if (!sane(dateBox.value) && S) dateBox.value = S.date } })
const DATES = 5
painters.when = () => {
  const on = !S.empty && (U.tab === 'chart' || U.tab === 'people')
  byId('when').hidden = !on
  if (!on) return
  if (document.activeElement !== dateBox) dateBox.value = S.date
  const jump = (date, label, extra = {}) => h('button', { type: 'button', class: 'chip', 'aria-pressed': String(S.date === date), onclick: () => setDate(date), ...extra }, label)
  const more = S.dates.length - DATES
  put('when',
    h('label', { class: 'whenbox', for: 'date' }, h('span', {}, t('date.label')), dateBox),
    h('div', { class: 'chips', role: 'group', 'aria-label': t('date.planned') },
      jump(S.today, t('common.today'), { id: 'date-today' }),
      (U.allDates ? S.dates : S.dates.slice(0, DATES)).map((d) => jump(d.date, t('date.jump', { date: dayText(d.date), n: d.n }), { 'data-id': d.date })),
      more > 0 && h('button', { type: 'button', class: 'chip quiet', id: 'dates-more', 'aria-expanded': String(U.allDates), onclick: () => { U.allDates = !U.allDates; paint('when') } }, U.allDates ? t('common.less') : t('date.rest', { n: more }))),
    h('span', { class: 'gap' }),
    U.tab === 'chart' && [
      btn([svg('plus', 14), t('chart.add_org')], () => openOrgForm({ parent: U.org ?? 1 }), 'small', { id: 'add-org' }),
      btn([svg('save', 14), t('chart.export')], () => exportFile({ what: 'orgs', date: S.date }), 'small', { id: 'export-orgs' })],
    U.tab === 'people' && btn([svg('save', 14), t('people.export')], exportPeople, 'small', { id: 'export-people' }))
}
async function setDate(day) {
  clearTimeout(dateTimer)
  U.date = !day || day === S.today ? null : day
  U.flash = true
  await load()
}
const exportFile = (args) => guard(async () => saveFile((await call('export', args)).file))

// ---------- first screen ----------
function drawFirst() {
  put('first',
    h('div', { class: 'ghost', 'aria-hidden': 'true' }, ghost()),
    h('h2', { class: 'hero' }, t('first.title')),
    h('p', { class: 'lead' }, t('first.body')),
    h('div', { class: 'starts' },
      btn(t('first.sample'), loadSample, 'accent big', { id: 'load-sample' }),
      btn(t('first.paste'), leave(openWrite), 'big', { id: 'paste-list' }),
      btn(t('first.add'), () => openHand({ kind: 'hire' }), 'big', { id: 'add-person' })))
}
function ghost() {
  const span = h('span')
  const card = (x, y, w, on) => `<g transform="translate(${x} ${y})"><rect width="${w}" height="44" rx="8" fill="var(--panel)" stroke="var(${on ? '--ink' : '--input'})" stroke-width="${on ? 1.75 : 1.25}"/><rect x="11" y="12" width="${w * 0.45}" height="7" rx="3.5" fill="var(${on ? '--ink' : '--ink3'})"/><rect x="11" y="26" width="${w * 0.62}" height="5" rx="2.5" fill="var(--line)"/></g>`
  span.innerHTML = `<svg viewBox="-2 0 404 178" width="400" height="178"><path d="M200 46v4q0 7-7 7H97q-7 0-7 7v4M200 46v4q0 7 7 7h96q7 0 7 7v4M90 112v3q0 7-7 7H49q-7 0-7 7v3M90 112v3q0 7 7 7h34q7 0 7 7v3M310 112v20" fill="none" stroke="var(--input)" stroke-width="1.5"/>${card(152, 2, 96)}${card(42, 68, 96)}${card(262, 68, 96)}${card(0, 132, 84)}${card(96, 132, 84)}${card(268, 132, 84, true)}</svg>`
  return span
}
async function loadSample() {
  await guard(async () => {
    const r = await call('sample.load')
    setMemo(r.memo, null)
    U.tab = 'chart'
    U.date = null
    await load()
    openWrite()
  })
}
async function clearSample() {
  await guard(async () => {
    const e = await call('sample.clear', { dry: true })
    const body = [t('sample.clear_body', { n: e.people }), e.moved > 0 && t('sample.clear_moved', { n: e.moved }), e.orgs > 0 && t('sample.clear_orgs', { n: e.orgs })].filter(Boolean).join(' ')
    if (!await confirmAsk(t('sample.clear_title'), body, t('sample.clear'), true)) return
    await call('sample.clear')
    Object.assign(U, { panel: null, org: null, orgForm: null, date: null, folded: null })
    W.done = null
    await load({ gone: false })
    setMemo(S.input?.text ?? '', S.input?.date)
    say(t('sample.cleared'))
  })
}

// ---------- typed and not saved ----------
const typedOf = (w) => JSON.stringify([w.people, w.set, w.name, w.info, w.until, w.reason, w.title, w.body, w.labels])
const unsaved = () => !!(W.hand && typedOf(W.hand) !== W.hand.was) || !!(U.orgForm && JSON.stringify(U.orgForm.v) !== JSON.stringify(U.orgForm.was)) || !!(E && Object.keys(editPatch()).length)
let asking = false
/** True when nothing typed is lost, or when the person lets it go. */
async function mayLeave() {
  if (!unsaved()) return true
  if (asking) return false
  asking = true
  const ok = await confirmAsk(t('common.drop_title'), t('common.drop_body'), t('common.drop'), true)
  asking = false
  return !!ok
}
const leave = (go) => async () => { if (await mayLeave()) go() }

// ---------- the panel at the side ----------
const PANELS = {
  write: { title: () => t(W.hand ? 'hand.title' : 'write.title'), body: writeBody, foot: writeFoot, load: () => loadDraft(), wide: () => U.wide, first: () => W.hand ? '#hand-kind' : W.done ? '#done button.accent' : hasDraft() ? D?.rows.length === 0 ? '#draft-title' : '#register' : '#text' },
  person: { title: () => t('field.person'), body: personBody, foot: personFoot, load: (how) => loadPerson(null, how), first: () => '#panel-close' },
  notice: { title: () => t('notice.title'), body: noticeBody, foot: noticeFoot, load: (how) => followNotice(how), wide: () => true, first: () => '#notice-write' },
}
const DOCK = 1080
/** Over the page: when there is no room beside it, or when it was asked to be wide. */
const covers = (p = U.panel) => !!p && (innerWidth < DOCK || !!PANELS[p.kind].wide?.())
painters.panel = () => {
  const p = U.panel, root = byId('panel'), over = covers()
  root.hidden = !p
  byId('app').classList.toggle('docked', !!p && !over)
  byId('app').classList.toggle('covered', over)
  byId('page').inert = over
  if (!p) return root.replaceChildren()
  const def = PANELS[p.kind]
  root.className = def.wide?.() ? 'wide' : ''
  root.setAttribute('role', 'dialog')
  root.setAttribute('aria-labelledby', 'panel-title')
  over ? root.setAttribute('aria-modal', 'true') : root.removeAttribute('aria-modal')
  if (!byId('panel-body')) root.replaceChildren(h('header', { id: 'panel-head' }), h('div', { id: 'panel-body' }), h('footer', { id: 'panel-foot' }))
  const back = p.prev || (p.kind === 'write' && W.hand && !W.hand.only)
  put('panel-head',
    back && icoBtn('back', t('common.back'), leave(goBack), { id: 'panel-back' }),
    h('h2', { id: 'panel-title' }, def.title()),
    h('span', { class: 'gap' }),
    p.kind === 'write' && innerWidth >= DOCK && icoBtn(U.wide ? 'narrow' : 'wide', t(U.wide ? 'write.narrow' : 'write.wide'), () => { U.wide = !U.wide; paint('panel', 'view') }, { id: 'panel-wide' }),
    icoBtn('x', t('common.close'), leave(closePanel), { id: 'panel-close' }))
  put('panel-body', def.body())
  put('panel-foot', def.foot())
  byId('panel-foot').hidden = !byId('panel-foot').childElementCount
}
/** `over`: the panel that is open now is kept behind it. */
function openPanel(p, { over = false, first } = {}) {
  letGo()
  if (!over && E?.inPanel) E = null
  U.panel = { ...p, back: U.panel?.back ?? spot(document.activeElement) ?? clicked, prev: over ? U.panel : null }
  paint('panel', 'top', 'view')
  whenDrawn(() => {
    const body = byId('panel-body')
    if (body) body.scrollTop = 0
    ;(document.querySelector(first ?? PANELS[p.kind].first()) ?? byId('panel-close'))?.focus({ preventScroll: true })
  })
}
function goBack() {
  letGo()
  if (U.panel.kind === 'write' && W.hand && !W.hand.only) W.hand = null
  else U.panel = U.panel.prev
  paint('panel', 'top', 'view')
  whenDrawn(() => byId('panel-close')?.focus({ preventScroll: true }))
  PANELS[U.panel.kind].load?.()
}
/** What this panel shows is not there any more. */
function dropPanel() {
  const at = document.activeElement
  if ('kept' in at) at.kept = at.value
  if (E?.inPanel) E = null
  U.panel.prev ? goBack() : closePanel({ keep: true })
}
/** `keep`: nobody was asked, so a move that is being changed in the tab stays. */
function closePanel({ keep = false } = {}) {
  letGo()
  const back = U.panel?.back
  W.hand = null
  if (!keep) E = null
  U.panel = null
  paint('panel', 'top', 'view')
  whenDrawn(() => (back && document.querySelector(back) || byId('write')).focus({ preventScroll: true }))
}

// ---------- where the person is, for the app's back and forward ----------
/** The panels from the first opened to the one that is seen. A form by hand is one of its own, also inside the panel to write in. */
function panelsOpen() {
  const all = []
  let hand = W.hand
  for (let p = U.panel; p; p = p.prev) {
    if (p.kind !== 'write') all.unshift(p.place ?? `${p.kind}-${p.id}`)
    else { all.unshift(...(hand ? [!hand.only && 'write', hand.place].filter(Boolean) : ['write'])); hand = null }
  }
  return all
}
/** `chart/org-5/person-12`, `moves/write/hand-exit-12`: the tab, the org beside the chart, the panels. */
const placeOf = () => [U.tab, U.tab === 'chart' && U.org && `org-${U.org}`, ...panelsOpen()].filter(Boolean).join('/')
const OPENS = {
  write: () => openWrite(), person: (id) => openPerson(Number(id)), hand: (kind, ids) => KINDS.includes(kind) && openHand({ kind, people: ids ? ids.split('.').map(Number) : [] }),
  // The id of a move is a text.
  notice: (of = '') => openNotice(of.startsWith('b') ? { batch: Number(of.slice(1)) } : { ids: of.split('.') }),
}
/** So many places the app led to are still being opened. Only where that ends is told, not what is passed on the way. */
let ahead = 0
const mark = () => { if (S && !ahead) markPlace(placeOf()) }
let known, way = new Promise((done) => { known = done })
onPlace((at) => {
  ahead++
  way = way.then(() => lead(at)).catch(sayError).then(() => { ahead--; mark() })
})
async function lead(at) {
  letGo()
  const [to, ...panels] = at.split('/'), tab = TABS.includes(to) ? to : 'chart'
  const id = Number(/^org-(\d+)$/.exec(panels[0])?.[1]) || null
  if (id) panels.shift()
  const shown = tab !== 'chart' ? U.org : org(id) ? id : null, open = panelsOpen()
  const kept = [...open, null].findIndex((p, n) => !p || p !== panels[n])
  if ((kept < open.length || shown !== U.org) && !await mayLeave()) return
  for (let n = kept; n < open.length; n++) {
    E = null
    const { only } = W.hand ?? {}, hand = U.panel.kind === 'write' && W.hand
    if (hand) W.hand = null
    if (!hand || only) U.panel = U.panel.prev
  }
  if (shown !== U.org) Object.assign(U, { org: shown, orgForm: null })
  if (tab !== U.tab) byId('page').scrollTop = 0
  U.tab = tab
  paint('panel', 'top', 'when', 'view')
  VIEWS[viewName()].load?.()
  if (U.panel) PANELS[U.panel.kind].load?.()
  for (const [name, ...of] of panels.slice(kept).map((p) => p.split('-'))) {
    const had = panelsOpen().length
    await OPENS[name]?.(...of)
    if (panelsOpen().length <= had) return
  }
}

// ---------- the state ----------
/** Work the person began here. Until it is over nothing is read for changes from outside, so what they delete is not told as gone. */
let ownWork = 0, failures = 0
/** `gone`: what is no longer there is told. Not after the person took it away themselves. */
async function load({ gone = true } = {}) {
  const show = await fresh({ gone })
  while (TYPED.composing) await TYPED.composing
  show?.()
}
/** Reads the state and gives what puts it on the screen: also where it cannot be read. Nothing when a newer question is out. */
async function fresh(how) {
  const mine = ++turn
  let s, wrong
  try { s = await call('state', U.date ? { date: U.date } : {}) } catch (e) { wrong = e }
  return () => { if (mine === turn) wrong ? failed(wrong) : take(s, how) }
}
function take(s, { gone }) {
  const begin = !S
  S = s
  toldFailure = false
  U.day = localDay()
  const lost = followOrg()
  if (begin) {
    setMemo(S.input?.text ?? '', S.input?.date)
    if (S.reading) W.reading = 'away'
  }
  if (W.reading === 'away' && !S.reading) W.reading = null
  const hand = W.hand, still = hand?.people.filter(person)
  const fewer = !!hand && still.length < hand.people.length
  if (hand) hand.people = still
  if (byId('failed')) byId('failed').remove()
  byId('app').hidden = false
  paintAll()
  if ((lost || fewer) && gone) sayError(new Error('error.gone'))
  if (hand) loadNow()
  VIEWS[viewName()].load?.({ gone })
  if (U.panel) PANELS[U.panel.kind].load?.({ gone })
  else if (S.draft.left) loadDraft()
  if (begin) known()
}
/** The org that is open beside the chart, and its form. True when it is not there any more. */
function followOrg() {
  const f = U.orgForm, lost = !!(U.org && !org(U.org)) || !!(f?.id && !org(f.id))
  if (U.org && !org(U.org)) U.org = null
  if (!f) return lost
  if (f.id && !org(f.id)) { U.orgForm = null; return true }
  if (f.id) f.clash = follow(f.was, f.v, orgBoxes(org(f.id))) || f.clash
  // The one to put it under is gone: under the company, as when none is chosen.
  if (f.v.parent && !org(f.v.parent)) { f.v.parent = 1; return true }
  return lost
}
/** What was changed elsewhere comes into an open form, but never over what the person changed in it. True when both changed the same. */
function follow(was, v, now) {
  let both = false
  for (const k of Object.keys(now)) {
    if (now[k] === was[k]) continue
    if (v[k] === was[k]) {
      // Typed and put back: the box may take the new value too.
      if (TYPED.field?.value === String(was[k] ?? '')) TYPED.field = null
      v[k] = now[k]
    }
    else if (v[k] !== now[k]) both = true
    was[k] = now[k]
  }
  return both
}
const mayWriteOver = (clash) => !clash || confirmAsk(t('common.both_title'), t('common.both_body'), t('common.save'))
let toldFailure = false
/** What is on the screen stays, and it is told once that it could not be read again. `peek` tries on. */
function failed(e) {
  if (S) {
    if (!toldFailure) sayError(e)
    toldFailure = true
    U.date = S.date === S.today ? null : S.date
    return
  }
  if (byId('failed')) return byId('failed').querySelector('p').replaceChildren(errorText(e))
  document.body.append(h('div', { id: 'failed' }, h('p', {}, errorText(e)), btn(t('error.retry'), () => load(), 'accent', { id: 'retry' })))
}
/** Says what went wrong. Something that is gone means the screen is old. */
async function guard(work) {
  ownWork++
  try { return await work() } catch (e) {
    failures++
    sayError(e)
    if (/error\.gone/.test(String(e?.message))) await load({ gone: false })
  } finally { ownWork-- }
}

/** What the assistant changes, and a new day, show up by themselves. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking || ownWork) return
  peeking = true
  try {
    const r = await call('rev')
    if (ownWork) return
    if (r.rev !== S.rev || U.day !== localDay() || (W.reading === 'away' && !r.reading)) await refresh()
    else toldFailure = false
  } catch (e) { failed(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

// ---------- the app ----------
addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || e.isComposing || !S) return
  if (U.panel) return U.panel.prev || (U.panel.kind === 'write' && W.hand && !W.hand.only) ? leave(goBack)() : leave(closePanel)()
  if (U.org || U.orgForm) leave(closeOrg)()
})
addEventListener('dragover', (e) => e.preventDefault())
addEventListener('drop', (e) => { e.preventDefault(); const f = e.dataTransfer?.files[0]; if (f && S) leave(() => { openWrite(); readFile(f) })() })
let sizeTimer
addEventListener('resize', () => { clearTimeout(sizeTimer); sizeTimer = setTimeout(() => S && paint('panel', 'view'), 80) })
start({
  init(m) {
    U.active = m.active !== false
    // The language may be another one. What was read stays on the screen in it, also when it cannot be read again.
    byId('failed')?.remove()
    if (S) paintAll()
    load()
    placeFrom(m)
  },
  // While the person's own work goes on it is left to `peek`, which looks again after it.
  async reload() {
    if (!S || !U.active || ownWork) return
    const show = await fresh({ gone: true })
    return ownWork ? null : show
  },
  route: placeFrom,
  tick: peek,
  active(m) { U.active = m.active !== false; peek() },
  files(m) { if (S && m.items?.[0]) readDropped(m.items[0]) },
})
