// The frame: the band on top, moving between screens, saving by itself, and reading again when something else changed the data.
const TABS = ['now', 'sheet', 'team', 'crew', 'issues', 'rules']
let booting = 0
/** Something the screen shows was not read since it changed. */
let behind = false

// ---------- saving by itself ----------
/**
 * Days painted and not saved yet, one group for each crew member. Two seconds after the last change a group is saved.
 * put(crew_id, date, spans, rev) · drafts(crew_id?) for the reading methods · badge(crew_id) · badge('all') · flush()
 */
const Saver = (() => {
  const groups = new Map()
  const group = (id) => groups.get(id) ?? groups.set(id, { days: new Map(), revs: new Map(), state: 'saved', timer: 0, running: null, used: false }).get(id)
  function tell(id, state) {
    group(id).state = state
    for (const el of document.querySelectorAll(`[data-save="${id}"], [data-save="all"]`)) fillBadge(el)
  }
  const later = (id, ms = 2000) => { const g = group(id); clearTimeout(g.timer); g.timer = setTimeout(() => save(id), ms) }
  function put(crew_id, date, spans, rev) {
    const g = group(crew_id)
    const before = g.days.get(date)
    const known = g.revs.get(date)
    // The page may still hold the rev from before the last save.
    g.days.set(date, { crew_id, date, spans, rev: before?.rev ?? (known?.olds.includes(rev) ? known.rev : rev) })
    g.used = true
    clearTimeout(g.timer)
    if (g.state === 'changed') return
    later(crew_id)
    tell(crew_id, 'editing')
  }
  async function save(crew_id, force = false) {
    const g = group(crew_id)
    clearTimeout(g.timer)
    if (g.running) { await g.running; return save(crew_id, force) }
    if (!g.days.size) return true
    const items = [...g.days.values()]
    let done
    g.running = new Promise((r) => { done = r })
    tell(crew_id, 'saving')
    try {
      const out = await call('days.save', { items, ...(force && { force }) })
      for (const it of items) {
        const rev = out.revs.find((r) => r.date === it.date && r.crew_id === crew_id)?.rev ?? it.rev
        g.revs.set(it.date, { olds: [...(g.revs.get(it.date)?.olds ?? []), it.rev], rev })
        const mine = g.days.get(it.date)
        if (mine === it) g.days.delete(it.date)
        else if (mine) mine.rev = rev
      }
      tell(crew_id, g.days.size ? 'editing' : 'saved')
      if (g.days.size) later(crew_id)
      SCREENS[ROUTE.name].saved?.(crew_id, out)
      setTimeout(peek)
      return true
    } catch (e) {
      const m = String(e?.message ?? e)
      if (m.includes('error.gone')) {
        drop(crew_id)
        say(t('save.gone'), { error: true })
        if (!leaving) boot().then(() => go('crew')).catch(sayError)
        return true
      }
      if (/error\.(off|far)/.test(m)) { drop(crew_id); sayError(e); if (!leaving) reload(); return true }
      if (m.includes('error.changed')) { tell(crew_id, 'changed'); return false }
      console.error(e)
      tell(crew_id, 'failed')
      return false
    } finally { g.running = null; done() }
  }
  /** `all`: the worst of everyone, without buttons. `quiet`: says nothing until this person's days were changed here. */
  function fillBadge(el) {
    const id = el.dataset.save === 'all' ? 'all' : Number(el.dataset.save)
    const g = id === 'all' ? null : group(id)
    const s = g ? g.state : ['changed', 'failed', 'saving', 'editing'].find((x) => [...groups.values()].some((v) => v.state === x)) ?? 'saved'
    el.className = `save-state ${s}`
    if (el.dataset.quiet && !g.used) return el.replaceChildren()
    const icon = { editing: 'pen', saving: null, saved: 'check', failed: 'warn', changed: 'warn' }[s]
    el.replaceChildren(icon ? svg(icon, 14) : spin(), t(s === 'changed' ? 'save.changed' : `save.${s}`))
    if (g && s === 'failed') el.append(btn(t('save.retry'), () => save(id), 'small'))
    if (g && s === 'changed') el.append(btn(t('save.changed_see'), () => { drop(id); reload() }, 'small'), btn(t('save.changed_mine'), () => save(id, true).then(reload), 'small'))
  }
  function badge(id, { quiet = false } = {}) {
    const el = h('span', { 'data-save': id, 'data-quiet': quiet && 'yes', role: 'status' })
    fillBadge(el)
    return el
  }
  function drop(id) { const g = group(id); clearTimeout(g.timer); g.days.clear(); tell(id, 'saved') }
  return {
    put, save, badge, drop,
    drafts: (id) => [...groups].filter(([k]) => id == null || k === id).flatMap(([, g]) => [...g.days.values()].map(({ crew_id, date, spans }) => ({ crew_id, date, spans }))),
    dirty: () => [...groups.values()].some((g) => g.days.size),
    /** Saves everything now. False when something could not be saved. */
    flush: async () => (await Promise.all([...groups.keys()].map((id) => save(id)))).every(Boolean),
    dropAll: () => { for (const id of groups.keys()) drop(id) },
    /** The page was read again, so the revs it holds are the newest. */
    seen: () => { for (const g of groups.values()) g.revs.clear() },
  }
})()

/** Nights typed on one day, for the screens that save by themselves. */
const Nights = (() => {
  const kept = new Map()
  const key = (id, date) => `${id}:${date}`
  return {
    /** The spans of a Day as they were typed. Forgets a night that something else has changed. */
    shown(id, day) {
      const spans = asTyped(day.spans, day.into, kept.get(key(id, day.date)))
      if (spans === day.spans) kept.delete(key(id, day.date))
      return spans
    },
    /** A bar painted by hand is the person's own: no span of the day before takes it back. */
    painted: (id, date) => kept.delete(key(id, plusDays(date, -1))),
    /** Puts the part after midnight into the next day. → { spans(this day's own), into }, or null when the next day cannot take it. */
    async typed(id, { date }, spans) {
      const [today, tail] = overMidnight(spans), k = key(id, date), had = kept.get(k)
      if (!tail.length && !had) return { spans: today, into: 0 }
      const next = plusDays(date, 1)
      const got = await call('sheet', { crew_id: id, date: next, drafts: Saver.drafts(id) })
      if (got.date !== next || got.day.state !== 'open') {
        if (tail.length) { say(t(got.day.state === 'far' ? 'error.far' : 'error.spill_off'), { error: true, ms: 6000 }); return null }
        kept.delete(k)
        return { spans: today, into: 0 }
      }
      const [then, now] = carry(got.day.spans, had, tail), edited = had ? had.edited : got.day.edited
      if (!sameSpans(then, got.day.spans)) Saver.put(id, next, then, got.day.rev)
      if (now) { kept.set(k, { ...now, edited }); say(t('bar.over_midnight', { time: clock(now.to) })) } else {
        kept.delete(k)
        // Nobody had touched the next day before: it goes by the schedule again.
        if (!edited) setTimeout(async () => { try { if (await Saver.save(id) && !kept.has(k)) { await call('days.revert', { crew_id: id, dates: [next] }); await reload() } } catch (e) { sayError(e) } })
      }
      return { spans: today, into: now?.to ?? 0 }
    },
  }
})()

// ---------- the band ----------
function drawBand() {
  const tab = (name) => h('button', { type: 'button', role: 'tab', id: `tab-${name}`, 'aria-selected': String(ROUTE.name === name), onclick: () => go(name) }, t(`tab.${name}`),
    name === 'issues' && BOOT.missing.n > 0 && h('span', { class: 'count num', title: t('tab.missing', { n: BOOT.missing.n }) }, t('tab.missing_n', { n: BOOT.missing.n })))
  redraw('band', h('div', { class: 'ship' }, svg('anchor', 20), h('span', {}, BOOT.ship.name || t('name'))),
    h('nav', { class: 'tabs', role: 'tablist', 'aria-label': t('tab.main'), 'data-scroll': 'tabs' }, TABS.map(tab)),
    h('div', { class: 'tail' }, btn([svg('pen', 15), t('log.open')], () => openLog(), '', { id: 'log-open' })))
  const on = byId(`tab-${ROUTE.name}`), row = on.parentElement
  if (on.offsetLeft < row.scrollLeft || on.offsetLeft + on.offsetWidth > row.scrollLeft + row.clientWidth) row.scrollLeft = on.offsetLeft - 24
}
const sampleBanner = () => h('div', { class: 'banner' }, h('span', {}, t('sample.on')), h('span', { class: 'gap' }), btn(t('sample.clear'), clearSample, 'small quiet', { id: 'sample-clear' }))
async function loadSample() { if (await run(() => call('sample.load'))) say(t('sample.loaded')) }
async function clearSample() {
  if (!await confirmAsk(t('sample.clear_title'), t('sample.clear_body'), t('sample.clear'), true)) return
  Saver.dropAll()
  await run(() => call('sample.clear'))
}

// ---------- moving ----------
/** `sheet/3/day/2026-12-05`: the tab, and what is open in it as the screen itself says it. */
const placeOf = () => [ROUTE.name, ...(SCREENS[ROUTE.name].at?.() ?? [])].join('/')
function routeOf(at) {
  const [name, ...rest] = at.split('/')
  const args = SCREENS[name]?.args?.(rest) ?? {}
  return TABS.includes(name) && (!BOOT || args.crew_id == null || crewOf(args.crew_id)) ? { name, args } : { name: 'now', args: {} }
}
/** Ways of the app that are still being gone: the screens on the way are no places to tell. */
let leads = 0, way = Promise.resolve()
const tellPlace = () => { if (!leads) markPlace(placeOf()) }
onPlace((at) => {
  if (!BOOT) { startAt = at; ROUTE = routeOf(at); return }
  leads++
  way = way.then(async () => {
    // An open window is left first, as with Esc.
    await layers.at(-1)?.close()
    const { name, args } = routeOf(at)
    if (!layers.length && placeOf() !== at) await go(name, args)
  }).catch(sayError).then(() => { leads--; tellPlace() })
})
/** The place the app opened the plugin at, until the first screen is drawn. */
let startAt = null
let leaving = false
/** An answer that comes after the person went to another screen must not be drawn over it. */
const isOn = (name) => ROUTE.name === name
/** Another screen. What is painted is saved first. */
async function go(name, args = {}) {
  if (leaving || !await mayLeave()) return false
  ROUTE = { name, args }
  drawBand()
  scrollTo(0, 0)
  await openScreen()
  return true
}
async function mayLeave() {
  leaving = true
  try {
    if (!await SCREENS[ROUTE.name].leave()) return false
    if (await Saver.flush()) return true
    if (!await confirmAsk(t('save.leave_title'), t('save.leave_body'), t('save.leave_yes'), true)) return false
    Saver.dropAll()
    return true
  } finally { leaving = false }
}
async function openScreen() {
  const route = ROUTE
  try { await SCREENS[route.name].open(route.args); Saver.seen() } catch (e) {
    if (route === ROUTE) redraw('page', h('section', { class: 'panel nothing' }, h('p', {}, errorText(e)), btn(t('error.retry'), () => openScreen())))
  }
  tellPlace()
}

// ---------- the data ----------
let lastRead = 0
async function boot() {
  const mine = ++booting
  const b = await call('boot')
  if (mine === booting) { BOOT = b; lastRead = Date.now(); drawBand() }
}
/** Everything on the screen is read again, where the person is. */
async function reload({ quiet = false } = {}) {
  behind = true
  try { await boot(); behind = false; const s = SCREENS[ROUTE.name]; await (s.refresh ?? s.open)({}); Saver.seen() } catch (e) { behind = true; quiet ? console.warn(e) : sayError(e) }
}
/** Work the person began here. Until it is over nothing is looked at by itself, so what they delete is not told as gone. */
let ownWork = 0
async function doing(work) { ownWork++; try { return await work() } finally { ownWork-- } }
/** The language changed: the screen and the windows over it say everything again, where the person is. What is not saved yet stays. */
async function sayAgain() {
  for (const layer of layers) layer.again()
  await reload()
  SCREENS[ROUTE.name].again?.()
}
/** One change, then what is saved is read again. What is painted goes first, so that the change sees it. */
async function run(work) {
  return doing(async () => {
    let out
    try { if (Saver.dirty()) await Saver.flush(); out = await work() } catch (e) { sayError(e) }
    await reload()
    return out
  })
}
/** The line that says what changed, with the way back. */
const sayUndo = (text, batch) => say(text, { ms: 6000, act: batch && [t('common.undo'), () => run(async () => { const out = await call('undo', { batch }); say(t('bar.undone')); return out })] })

// ---------- work started and ended now ----------
const punching = new Set()
/** Starts or ends work now for one person, whichever fits. `clock`: when a running one began, or null. */
async function punch({ crew_id, name, clock: since, state }) {
  if (punching.has(crew_id)) return
  punching.add(crew_id)
  try {
    await run(async () => {
      if (since == null && state !== 'work') {
        const out = await call('clock.start', { crew_id })
        return say(t('clock.started', { name, time: clockOf(out.clock) }))
      }
      const out = await call('clock.stop', { crew_id })
      if (out.ask) return askEnd(crew_id, out.started)
      stopped(out)
    })
  } finally { punching.delete(crew_id) }
}
const stopped = (out) => sayUndo(t('clock.stopped', { range: spanText([out.from, out.to]) }), out.batch)
/** Started more than a day ago: nobody means that, so the person says when it ended, or throws it away. */
function askEnd(crew_id, started) {
  const day = (ms) => isoOf(new Date(ms))
  let date = day(started)
  const bad = h('p', { class: 'bad', role: 'alert' })
  const time = h('input', { class: 'time num', placeholder: '00:00', maxlength: 5, inputmode: 'numeric', 'aria-label': t('clock.ended_at') })
  const layer = openModal({ id: 'clock-end', title: () => t('clock.ask_title'), again: () => time.setAttribute('aria-label', t('clock.ended_at')),
    gone: async () => !(await call('now')).rows.some((r) => r.crew_id === crew_id && r.clock === started) && 'gone.clock',
    body: () => [h('p', {}, t('clock.ask_body', { time: `${dayWeek(date)} ${clockOf(started)}` })),
      h('div', { class: 'row' }, h('label', { class: 'field' }, h('span', {}, t('common.date')), h('input', { type: 'date', value: date, min: date, max: day(Date.now()), onchange: (e) => { date = e.target.value } })), h('label', { class: 'field' }, h('span', {}, t('clock.ended_at')), time)), bad],
    foot: () => [btn([svg('trash', 14), t('clock.drop')], () => finish(async () => { await call('clock.drop', { crew_id }); say(t('clock.drop_done')) }), 'danger'), h('span', { class: 'gap' }), btn(t('common.cancel'), () => layer.close()), btn(t('clock.save'), save, 'accent')] })
  time.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) save() })
  time.focus()
  async function finish(work) {
    await doing(async () => { try { await work(); layer.drop(); await reload() } catch (e) { bad.textContent = errorText(e) } })
  }
  function save() {
    const m = /^(\d{1,2}):?(\d{2})$/.exec(time.value.trim())
    const at = m && date && +m[1] <= 24 && +m[2] < 60 ? asDate(date).setHours(+m[1], +m[2], 0, 0) : NaN
    if (!(at > started && at <= Date.now())) { bad.textContent = t('error.clock_time'); return time.focus() }
    finish(async () => stopped(await call('clock.stop', { crew_id, at })))
  }
}

// ---------- reading again by itself ----------
let peeking = false
let touched = 0
document.addEventListener('input', () => { touched = Date.now() }, true)
/** False while a hand is painting, a window is open, or something is being typed: nothing changes under it. */
function idle() {
  const at = document.activeElement
  if (!BOOT || !active || document.hidden || peeking || leaving || ownWork) return false
  // A window over the page keeps what is typed in it. Under it only a half typed span is nowhere but in its row.
  if (layers.length) return !composing && !Saver.dirty() && ![...document.querySelectorAll('.span-row.fresh input')].some((x) => x.value.trim())
  return !Saver.dirty() && !openMenu && !painting() && !document.querySelector('.span-row.fresh')
    && !at?.matches('input:not([type=checkbox], [type=radio]), textarea') && !(at?.matches('select') && Date.now() - touched < 10000)
}
/** The windows over the page: one whose record is gone after a change from outside closes and says so. */
async function catchUp(changed) {
  for (const layer of [...layers].reverse()) {
    const gone = changed && layer.open && await layer.gone?.()
    // The person may have closed it, or begun to save it, while that was read.
    if (!layer.open || ownWork) continue
    if (gone) { layer.drop(); say(t(gone === true ? 'save.gone' : gone), { error: true, ms: 6000 }) } else await layer.live?.()
  }
}
/** What the assistant or another window changes shows up by itself. The time of day moves on every minute. `told`: the app says that something changed. */
async function peek(told = false) {
  behind ||= told
  if (!idle()) return
  peeking = true
  try {
    const changed = behind || Date.now() - lastRead > 60000 || (await call('rev')).rev !== BOOT.rev
    if (changed) await reload({ quiet: !told })
    if (!behind) await catchUp(changed)
  } catch (e) { behind = true; console.warn(e) } finally { peeking = false }
}
setInterval(() => peek(), 3000)
document.addEventListener('visibilitychange', () => { if (document.hidden) Saver.flush(); else peek() })
addEventListener('pagehide', () => { Saver.flush() })

// ---------- the app ----------
async function begin() {
  try { await boot() } catch (e) {
    byId('app').hidden = false
    return redraw('page', h('section', { class: 'panel nothing' }, h('p', {}, errorText(e)), btn(t('error.retry'), begin)))
  }
  byId('app').hidden = false
  // Who was open may be gone since.
  if (startAt != null) { ROUTE = routeOf(startAt); startAt = null; drawBand() }
  await openScreen()
}
start({
  init(m) {
    active = m.active !== false
    // It comes again when the language changes.
    if (BOOT) way = way.then(sayAgain).catch(sayError)
    else begin()
    placeFrom(m)
  },
  // It draws by itself and keeps what is typed, so nothing is given to core.js to draw.
  reload: () => peek(true),
  route: placeFrom,
  active(m) { active = m.active !== false; if (active) peek(); else Saver.flush() },
})
