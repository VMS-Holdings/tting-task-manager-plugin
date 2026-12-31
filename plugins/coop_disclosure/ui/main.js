// The frame of the screen: the band at the top, the four tabs, reading the state and making one change after another.
const TABS = ['due', 'compare', 'items', 'files']

// ---------- places ----------
function openPlace(at) {
  const [tab, sub] = at.split(/\/(.*)/s)
  const from = `${U.tab}/${U.step}`
  U.tab = TABS.includes(tab) ? tab : 'due'
  if (U.tab === 'items') U.step = Math.min(4, Math.max(1, Number(sub) || U.step))
  U.open = U.tab === 'compare' ? sub || null : null
  if (U.tab !== 'compare') { U.filter = null; U.kept.clear() }
  // What was being written about a meeting belongs to the page it was begun on.
  if (`${U.tab}/${U.step}` !== from) { U.meeting = null; U.source = null }
}
const placeNow = () => (!F ? 'due' : U.tab === 'items' ? `items/${U.step}` : U.tab === 'compare' && U.open ? `compare/${U.open}` : U.tab)
/** Goes to a place the way the person does. */
function goTo(at) {
  const from = placeNow()
  openPlace(at)
  if (!S) return
  redraw()
  const now = placeNow()
  if (from.split('/')[0] !== now.split('/')[0] || (U.tab === 'items' && from !== now)) scrollTo({ top: 0, behavior: 'instant' })
  if (U.open) document.querySelector(`[data-id="${CSS.escape(U.open)}"]`)?.scrollIntoView({ block: 'nearest', behavior: 'instant' })
}
onPlace((at) => { for (const d of document.querySelectorAll('dialog[open]')) d.querySelector('.sheet-head .icon')?.click(); openPlace(at); if (S) redraw() })

// ---------- drawing ----------
function band() {
  const years = [...S.filings.map((x) => [String(x.id), `${x.year} · ${x.name && S.filings.some((y) => y !== x && y.year === x.year) ? `${x.name} · ` : ''}${t(`status.${x.status}`)}${x.sample ? ` · ${t('ui.sample.word')}` : ''}`]), ['new', t('ui.top.new')]]
  const counts = { compare: F.counts.decide + F.counts.check, items: F.counts.write, files: F.counts.files + F.counts.checks }
  return [
    h('div', { class: 'band' },
      select({ id: 'year', value: String(F.id), label: t('sheet.year'), cls: 'year', options: years, onchange: (v) => { if (v === 'new') { byId('year').value = String(F.id); return newFiling() } U.id = Number(v); U.filter = null; U.meeting = null; U.pick = null; load() } }),
      h('span', { class: 'coop', title: F.name }, F.name || t(`kind.${F.kind}`)),
      F.sample && h('span', { class: 'sample' }, tag(t('ui.sample.word'), 'orange'), btn(t('ui.sample.clear'), clearSample, 'small quiet', { id: 'sample-clear' })),
      h('span', { class: 'gap' }),
      F.locked ? tag([svg('lock', 13), t(`status.${F.status}`)], 'teal') : btn([svg('plus', 16), t('ui.bring.open')], () => bring(), 'fill', { id: 'bring' })),
    h('nav', { class: 'tabs', role: 'tablist', 'aria-label': t('name') }, TABS.map((k) => h('button', { type: 'button', role: 'tab', id: `tab-${k}`, 'aria-selected': U.tab === k, 'aria-controls': 'page', onclick: () => goTo(k === 'items' ? `items/${U.step}` : k) }, t(`ui.tab.${k}`), counts[k] > 0 && h('b', { class: 'num', title: t('ui.top.left', { n: counts[k] }) }, comma(counts[k])))))]
}
async function clearSample() {
  if (!await confirmAsk(t('ui.sample.ask'), t('ui.sample.body'), t('ui.sample.clear'), true)) return
  await act('sample.clear', async () => { await call('sample.clear'); U.id = null; U.filter = null })
  goTo('due')
}
function draw() {
  drawing = true
  try {
    byId('app').hidden = false
    if (!F) { put('top'); put('page', firstScreen()) } else {
      if (U.open && !F.items[U.open]) U.open = null
      put('top', band())
      put('page', { due: drawDue, compare: drawCompare, items: drawItems, files: drawFiles }[U.tab]())
    }
    byId('page').dataset.tab = F ? U.tab : 'first'
  } finally { drawing = false }
  markPlace(placeNow())
  if (U.focus && byId(U.focus)) { const at = U.focus; U.focus = null; setTimeout(() => byId(at)?.focus()) }
}
/** Draws again and leaves the person where they were. */
const redraw = () => drawAround(draw)

// ---------- the state ----------
let turn = 0
async function read() {
  let s = await call('state', U.id == null ? {} : { id: U.id }).catch((e) => { if (U.id == null || !/gone/.test(e.message)) throw e; return call('state') })
  // The one that was open is gone, or none was named: the newest one.
  if (!s.filing && s.filings.length) s = await call('state', { id: s.filings[0].id })
  return s
}
function take(s) { S = s; F = s.filing; U.id = F?.id ?? null }
/** Between pressing and letting go nothing is drawn: the press would be lost. */
let held = null
addEventListener('pointerdown', () => { let let_go; held = new Promise((r) => { let_go = r }); const end = () => { removeEventListener('pointerup', end, true); removeEventListener('pointercancel', end, true); setTimeout(() => { held = null; let_go() }, 30) }; addEventListener('pointerup', end, true); addEventListener('pointercancel', end, true); setTimeout(end, 1500) }, true)
async function load() {
  const mine = ++turn
  let s
  try { s = await read() } catch (e) {
    if (S) return sayError(e)
    byId('app').hidden = false
    return put('page', h('div', { class: 'broken' }, h('p', {}, errorText(e)), btn(t('error.retry'), load, 'fill')))
  }
  await held
  await TYPED.composing
  if (mine !== turn) return
  take(s)
  redraw()
  askOffers()
}
const busy = new Set()
let queue = Promise.resolve()
/** Changes go one after another, and what is saved is read again after each. The same press twice counts once. */
function act(key, work) {
  if (busy.has(key)) return Promise.resolve()
  busy.add(key)
  const done = queue.then(work).catch(sayError).then(load).finally(() => busy.delete(key))
  queue = done.catch(() => {})
  return done
}
/** The app says when its assistant has changed something. An assistant outside the app has nobody to say it, so the screen looks too. */
let peeking = false
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try { const now = await call('rev'); if (now.rev !== S.rev || now.today !== S.today) await refresh() } catch (e) { console.warn(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)
/** Other plugins are asked once for each filing that is opened, after it stands on the screen. */
let offered = null
async function askOffers() {
  if (!F || F.locked || F.sample || offered === F.id) return
  const id = offered = F.id
  try { const { offers } = await call('offers', { id }); if (F?.id !== id) return; U.offers = { id, list: offers }; if (offers.length) redraw() } catch (e) { console.warn(e) }
}

// ---------- the app ----------
start({
  init(m) { U.active = m.active !== false; placeFrom(m); load() },
  async reload() {
    const mine = ++turn
    const s = await read()
    await held
    return () => { if (mine === turn) { take(s); draw() } }
  },
  route: placeFrom,
  active(m) { U.active = m.active !== false; peek() },
})
