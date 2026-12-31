// One charter: the cards beside it, its head, the tabs of the form, what has to be done, and saving.
const CT_WIDE = matchMedia('(min-width: 1180px)')
const CT_LEFT = matchMedia('(max-width: 760px)')
/** Which of the two sides is open. null: as the window is wide. */
const CT_SIDE = { cards: false, panel: null, rows: [], log: null }
const ctPanelOpen = () => CT_SIDE.panel ?? CT_WIDE.matches
for (const m of [CT_WIDE, CT_LEFT]) m.addEventListener('change', () => { if (W.shown === 'contract' && CT.view) { CT_SIDE.panel = null; CT_SIDE.cards = false; drawAround(ctDraw) } })
let CT_DRAFT = null

screen('contract', {
  async load([id, tab], at) {
    if (id === 'new') {
      if (!CT_DRAFT && !(CT.fresh && CT.view)) return () => { put('screen'); go('contracts', { instead: true, force: true }).then(() => openNew()) }
      const rows = await ctCardRows()
      return () => {
        if (CT_DRAFT) { ctBegin(CT_DRAFT, true); CT_DRAFT = null }
        CT_SIDE.rows = rows
        ctPickTab(tab)
        ctDraw()
      }
    }
    const n = Number(id)
    const keep = CT.id === n && CT.view && !CT.fresh
    let view = null
    const rows = ctCardRows()
    try { view = await call('open', { id: n }) } catch (e) {
      if (!/error\.gone/.test(String(e?.message ?? e))) throw e
      if (!keep || !ctDirty()) return () => { say(t('error.gone'), { error: true }); ctForget(); go('contracts', { instead: true, force: true }) }
      return () => { CT.gone = true; ctDraw() }
    }
    if (!view?.doc) throw new Error('error.failed')
    const cards = await rows
    return () => {
      if (keep && CT.id === n) ctAdopt(view)
      else ctBegin(view, false)
      CT_SIDE.rows = cards
      ctPickTab(tab)
      ctDraw()
    }
  },
  async leave(at) {
    const [, id] = at.split('/')
    if (!CT.view || (CT.id != null && String(CT.id) === id)) return true
    if (CT.gone ? !ctDiff().length : !ctUnkept()) { ctForget(); return true }
    const what = await ctAskLeave()
    if (what === 'save') {
      if (!(await ctSave({ stay: true }))) return false
    } else if (what !== 'drop') return false
    ctForget()
    return true
  },
})
/** Something would be lost: a change, or a new charter that has more than its first values. */
const ctUnkept = () => ctDiff().length > 0 || (CT.fresh && !!(CT.view.title || CT.doc.party || CT.doc.source))
function ctForget() {
  clearTimeout(CT.timer)
  CT.turn++
  // What was drawn may still be pressed until the next screen is there, so the terms stay and only stop being anybody's.
  Object.assign(CT, { id: undefined, base: CT.doc, fresh: false, gone: false })
}
function ctBegin(view, fresh) {
  clearTimeout(CT.timer)
  Object.assign(CT, { id: view.id ?? null, view, fresh, open: new Set(), nomsToo: true, clock: CT.clock ?? (S?.settings?.clock || 'gmt') })
  CT_SIDE.log = null
  ctAdopt(view, false)
  const next = (view.calc?.hires?.rows ?? []).find((r) => ['late', 'soon'].includes(r.state))
  if (next) CT.open.add(next.n)
  if (fresh) ctCalcSoon(0)
}
function ctPickTab(tab) {
  const all = CT_TABS[CT.view.kind] ?? CT_TABS.tc
  CT.tab = all[tab] ? tab : tab === 'hires' && all.turns ? 'turns' : tab && CT.tab && all[CT.tab] ? CT.tab : 'basic'
}
/** The cards follow the list: its filter and its order. */
async function ctCardRows() {
  const args = typeof listArgs === 'function' ? listArgs() : { filter: { live: true } }
  try { return (await call('list', { ...args, limit: 200 })).rows ?? [] } catch { return [] }
}
/** Opens a charter that is not saved yet. */
async function openDraft(view) {
  if (!view?.doc) return sayError(new Error('error.failed'))
  if (CT.view && ctUnkept() && W.at.startsWith('contracts/') && !(await SCREENS.contract.leave('contracts/new/'))) return
  CT_DRAFT = view
  if (W.at === 'contracts/new') await show()
  else await go('contracts/new', { force: true })
}
/** Resolves to `save`, `drop` or nothing. */
function ctAskLeave() {
  return new Promise((done) => {
    let what = null
    const pick = (v) => async () => { what = v; await d.close(true); done(what) }
    const d = dialog({ title: t('ct.leave_title'), width: 440, id: dialogs.length ? 'dlg-leave' : 'dlg', body: [h('p', {}, t('ct.leave_body'))], leave: () => { done(null); return true },
      foot: [btn(t('act.discard'), pick('drop'), '', { id: 'leave-drop' }), h('span', { class: 'gap' }), btn(t('act.keep_editing'), pick(null), '', { id: 'leave-keep' }), btn(t('act.save'), pick('save'), 'main', { id: 'leave-save', autofocus: true })] })
  })
}

// ---------- drawing ----------
function ctDraw() {
  if (!CT.view) return
  popClose?.()
  CT.heads = []
  CT.paints = []
  const cards = CT_LEFT.matches ? CT_SIDE.cards : true
  put('screen', h('div', { class: `party ${ctPanelOpen() ? 'with-panel' : ''}`, id: 'ct' },
    cards && ctCards(),
    h('div', { class: 'sheet' }, ctHead(), h('div', { class: 'body', id: 'ct-body', tabindex: -1 }), h('div', { id: 'ct-band' })),
    ctPanelOpen() && ctPanel()))
  ctDrawBody()
  CT.heads.push(ctDrawBand)
  ctDrawBand()
}
function ctDrawBody() {
  CT.paints = []
  const make = (CT_TABS[CT.view.kind] ?? CT_TABS.tc)[CT.tab]
  put('ct-body', ctNotes(), make())
  byId('ct-body').setAttribute('aria-label', t(ctTabName(CT.tab)))
}
const ctTabName = (tab) => (tab === 'basic' && CT.view.kind !== 'tc' ? 'sub.basic_ports' : `sub.${tab}`)
async function ctGoTab(tab) {
  if (tab === CT.tab) return
  CT.tab = tab
  const at = `contracts/${CT.id ?? 'new'}/${tab}`
  W.at = at
  markPlace(at, true)
  ctDraw()
  byId('ct-body').scrollTop = 0
}

const ctDayPair = (a, b) => [a, b].filter(Boolean).map((x) => dayNear(x)).join(' – ')
function ctCards() {
  const { view } = CT
  const rows = CT_SIDE.rows
  const here = CT.fresh ? null : rows.find((r) => r.id === CT.id)
  const mine = { id: CT.id, no: view.no, kind: view.kind, vessel: view.doc.vessel, cargo: view.doc.cargo, title: view.title, qty: view.doc.qty, party: view.sub, laycan: true, from: view.doc.laycan?.from, to: view.doc.laycan?.to }
  const card = (r, now) => {
    const cargo = r.kind !== 'tc'
    const first = cargo ? [r.cargo || r.title, num(r.qty)].filter(Boolean).join(' ') : r.no
    const second = cargo ? r.vessel || ctDayPair(r.from, r.to) || r.no : r.vessel || named(r.title)
    return h('button', { type: 'button', class: 'cardlet', id: `card-${r.id ?? 'new'}`, 'aria-current': now ? 'true' : 'false', onclick: () => { CT_SIDE.cards = false; if (!now) go(`contracts/${r.id}`) } }, h('b', { class: 'cut' }, first || t('nav.new')), h('span', { class: 'cut' }, second || ' '), h('span', { class: 'cut' }, [cargo && r.no !== second && r.no, r.party].filter(Boolean).join(' · ') || ' '))
  }
  return h('nav', { class: 'cards', id: 'ct-cards', 'aria-label': t('nav.contracts') }, !here && card(mine, true), rows.map((r) => card(r, r.id === CT.id && !CT.fresh)))
}

function ctHead() {
  const { view } = CT
  const saved = !CT.fresh && view.template == null
  const checks = h('button', { type: 'button', class: 'btn quiet small checks', id: 'checks-open', 'aria-haspopup': 'menu', onclick: (e) => ctCheckMenu(e.currentTarget) })
  const paintChecks = () => {
    const { must = [], some = [], level = 'ok' } = CT.checks ?? {}
    const n = must.length + some.length
    checks.replaceChildren(h('i', { class: `light ${level}` }), h('span', {}, n ? t('ct.missing', { n }) : t('ct.complete')))
    checks.disabled = !n
  }
  paintChecks()
  CT.heads.push(paintChecks)
  const what = view.template != null ? h('span', { class: 'pill', style: '--c:var(--s-plain)' }, t('ct.frame'))
    : CT.fresh ? h('span', { class: 'pill', style: '--c:var(--s-plain)' }, t('ct.unsaved_one'))
      : h('button', { type: 'button', class: 'pill pick', id: 'status-open', style: `--c:var(--s-${STATUS_COLOR[view.status]})`, 'aria-haspopup': 'menu', 'aria-label': `${t('f.status')}: ${t(`status.${view.status}`)}`, disabled: view.lock === 'cancelled', onclick: (e) => ctStatusMenu(e.currentTarget) }, t(`status.${view.status}`), svg('down', 13))
  const title = view.template ?? [view.no, named(view.title)].filter(Boolean).join(' ')
  const tabs = Object.keys(CT_TABS[view.kind] ?? CT_TABS.tc)
  return h('div', { class: 'head', id: 'ct-head' },
    h('div', { class: 'row' },
      CT_LEFT.matches && icoBtn('group', t('ct.cards'), () => { CT_SIDE.cards = !CT_SIDE.cards; if (CT_SIDE.cards) CT_SIDE.panel = false; drawAround(ctDraw) }, { id: 'cards-open', 'aria-expanded': CT_SIDE.cards }),
      h('h1', { class: 'cut', title }, title || t('nav.new')), what, checks,
      view.kind === 'tc' && segment(CT.clock, [['gmt', t('clock.gmt'), { id: 'clock-gmt' }], ['local', t('clock.local'), { id: 'clock-local' }]], (v) => { CT.clock = v; drawAround(ctDraw) }, t('ct.clock')),
      h('span', { class: 'gap' }),
      saved && h('button', { type: 'button', class: 'btn small wideonly', id: 'copy-open', 'aria-haspopup': 'menu', onclick: (e) => ctCopyMenu(e.currentTarget) }, t('act.copy')),
      view.lock !== 'cancelled' && !CT.fresh && h('button', { type: 'button', class: 'btn small wideonly', id: 'change-open', onclick: ctByText }, t('ct.by_text')),
      saved && h('button', { type: 'button', class: 'btn small wideonly', id: 'paper-open', onclick: ctPaperOpen }, t('ct.paper')),
      !CT.fresh && icoBtn('more', t('act.more'), (e) => ctMoreMenu(e.currentTarget), { id: 'more-open', 'aria-haspopup': 'menu' }),
      saved && icoBtn('columns', t('ct.panel'), () => { CT_SIDE.panel = !ctPanelOpen(); CT_SIDE.cards = false; drawAround(ctDraw) }, { id: 'panel-open', 'aria-expanded': ctPanelOpen() })),
    ctSummary(),
    h('div', { class: 'subtabs', role: 'tablist', 'aria-label': t('ct.tabs'), onkeydown: (e) => {
      const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key]
      if (!step) return
      e.preventDefault()
      ctGoTab(tabs[(tabs.indexOf(CT.tab) + step + tabs.length) % tabs.length]).then(() => byId(`sub-${CT.tab}`)?.focus())
    } }, tabs.map((x) => {
      const mark = h('i', { class: 'light must', hidden: true, role: 'img', 'aria-label': t('ct.tab_wrong') })
      const paint = () => { mark.hidden = ![...CT.bad.keys()].some((at) => ctTabOf(at) === x) }
      paint()
      CT.heads.push(paint)
      return h('button', { type: 'button', role: 'tab', id: `sub-${x}`, 'aria-selected': x === CT.tab, tabindex: x === CT.tab ? 0 : -1, 'aria-controls': 'ct-body', onclick: () => ctGoTab(x) }, t(ctTabName(x)), mark)
    })))
}
/** One line under the name: the life of a time charter, the laycan of a voyage, how much of a contract is agreed. */
function ctSummary() {
  const el = h('div', { id: 'ct-summary' })
  let was = null
  const paint = (light) => {
    const now = { tc: ctLife, voyage: ctVoyageLine, coa: ctAmount }[CT.view.kind]?.()
    const text = now?.outerHTML ?? ''
    if (text === was) return
    el.replaceChildren(...(now ? [now] : []))
    if (light && was !== null) ctLight(el)
    was = text
  }
  paint()
  CT.heads.push(paint)
  return el
}
function ctLife() {
  const { start, first, last, start_by, end, end_by } = CT.calc ?? {}
  if (!start || !(last || end)) return h('p', { class: 'sub lifenote' }, t(start ? 'ct.life_end' : 'ct.life_start'))
  const over = end_by === 'act' ? end : last ?? end
  const a = asDate(start).getTime(), b = Math.max(asDate(over).getTime(), a + 1)
  const at = (s) => Math.max(0, Math.min(100, ((asDate(s).getTime() - a) / (b - a)) * 100))
  const today = S?.today ?? null
  const now = today ? at(today) : 0
  const inside = today && now > 0 && now < 100
  const early = first && end_by !== 'act' ? at(first) : null
  const zone = (port) => (CT.clock === 'local' ? CT.doc[port]?.tz : null)
  const day = (s, port) => dayNear(zone(port) ? ctToLocal(s, zone(port)) : s)
  return h('div', { class: 'life' }, h('div', { class: 'rail' }), now > 0 && h('div', { class: 'done', style: `width:${now.toFixed(2)}%` }),
    early !== null && h('div', { class: 'may', style: `left:${early.toFixed(2)}%;right:0` }),
    h('div', { class: 'dot', style: 'left:0' }), early !== null && h('div', { class: 'dot', style: `left:${early.toFixed(2)}%` }), h('div', { class: 'dot', style: 'left:100%' }),
    inside && [h('div', { class: 'nowline', style: `left:${now.toFixed(2)}%` }), h('span', { class: `nowtext ${now > 85 ? 'before' : ''}`, style: `left:${now.toFixed(2)}%` }, t('act.today'))],
    h('span', { style: 'left:0' }, h('b', {}, t('f.delivery')), ` ${day(start, 'delivery')}${start_by && start_by !== 'act' ? ` (${t(`report.${start_by}`)})` : ''}`),
    early !== null && h('span', { class: 'c', style: `left:clamp(32%, ${early.toFixed(2)}%, 72%)` }, h('b', {}, t('ct.first')), ` ${day(first, 'redelivery')}`),
    h('span', { class: 'r', style: 'left:100%' }, h('b', {}, t(end_by === 'act' ? 'f.redelivery' : 'ct.last')), ` ${day(over, 'redelivery')}`))
}
const ctGap = (day) => Math.round((asDate(day.slice(0, 10)) - asDate((S?.today ?? day).slice(0, 10))) / 864e5)
function ctVoyageLine() {
  const { laycan: l = {}, unit = '' } = CT.doc
  const { min, max, full } = CT.calc ?? {}
  const from = l.narrow_from ?? l.from, to = l.narrow_to ?? l.to
  const good = (s) => /^\d{4}-\d\d-\d\d/.test(s ?? '')
  const left = good(from) && good(to) ? (ctGap(to) < 0 ? leftText(ctGap(to)) : ctGap(from) > 0 ? t('ct.laycan_in', { n: ctGap(from) }) : t('ct.laycan_now', { n: ctGap(to) })) : null
  const amount = full ? t('ct.full_from', { v: num(min) }) : [min, max].filter((x) => x != null).map(num).filter((x, n, all) => all.indexOf(x) === n).join(' – ')
  return h('dl', { class: 'gist' }, h('div', {}, h('dt', {}, `${t('f.laycan')} (${t('clock.local')})`), h('dd', {}, good(from) || good(to) ? ctDayPair(good(from) && from, good(to) && to) : t('ct.empty'), left && h('span', { class: `badge ${ctGap(to) < 0 ? 'late' : 'due'}` }, left))), amount && h('div', {}, h('dt', {}, t('report.qty')), h('dd', {}, `${amount} ${unit}`)))
}
function ctAmount() {
  const { fixed, left, over, max } = CT.calc ?? {}
  const { qty, unit = '' } = CT.doc
  const whole = Number(over ? fixed : qty ?? max)
  if (fixed == null || !(whole > 0)) return h('p', { class: 'sub lifenote' }, t('ct.amount_need'))
  const part = Math.min(100, (Number(fixed) / whole) * 100)
  return h('div', { class: 'amountbar' }, h('div', { class: `meter ${over ? 'over' : ''}`, role: 'img', 'aria-label': t('ct.amount_of', { fixed: num(fixed), all: num(qty), unit }) }, h('i', { style: `width:${part.toFixed(1)}%` })),
    h('p', {}, h('b', {}, `${t('ct.amount_fixed')} ${num(fixed)}`), left != null && h('span', {}, ` · ${t(over ? 'ct.amount_over' : 'ct.amount_left')} ${num(over ? ctMinusSign(left) : left)}`), h('span', { class: 'sub' }, ` / ${num(qty)} ${unit}`)))
}
const ctMinusSign = (v) => String(v).replace(/^-/, '')

/** What stands above the form: why it is locked, that it is gone, or what follows from its place. */
function ctNotes() {
  const { view } = CT
  const line = (text, ...acts) => h('div', { class: 'note', role: 'status' }, h('span', {}, text), acts)
  if (CT.gone) return line(t('error.gone'), btn(t('ct.make_again'), (e) => working(e.currentTarget, ctAgain), 'small', { id: 'make-again' }))
  if (view.lock === 'cancelled') return line(t('ct.locked_cancelled'), btn(t('ct.copy_again'), (e) => working(e.currentTarget, () => ctCopy('same')), 'small', { id: 'copy-again' }))
  if (view.lock === 'confirmed') { const back = view.kind === 'coa' ? 'pending' : 'offer'; return line([svg('lock', 14), ' ', t('ct.locked_about')], btn(t('ct.back_to', { status: t(`status.${back}`) }), (e) => ctStatus(e.currentTarget, back), 'small', { id: 'unlock' })) }
  return view.coa && view.kind === 'voyage' ? line(t('ct.lift_of', { no: view.coa.no, n: view.seq ?? 0 }), btn(t('ct.open_coa'), () => go(`contracts/${view.coa.id}/liftings`), 'small')) : null
}
/** The band of what is not saved. */
function ctDrawBand() {
  const box = byId('ct-band')
  if (!box) return
  const n = ctCount()
  if ((!CT.fresh && !n) || CT.gone) return box.replaceChildren()
  const wrong = CT.bad.size
  const text = CT.fresh ? t('ct.band_new') : t('ct.band', { n })
  const key = `${text}|${wrong}|${CT.fault}|${CT.saving}`
  if (box.dataset.key === key && box.firstChild) return
  box.dataset.key = key
  if (CT.saving && box.firstChild) return
  const held = box.contains(document.activeElement) && document.activeElement.id
  box.replaceChildren(h('div', { class: 'unsaved', role: 'status' }, h('span', {}, text, CT.moved.size > 0 && h('small', {}, t('ct.band_moved', { n: CT.moved.size }))),
    CT.fault ? h('span', { class: 'wrong' }, CT.fault) : wrong > 0 && btn(t('ct.band_wrong', { n: wrong }), () => ctJump([...CT.bad.keys()][0]), 'small quiet bad', { id: 'to-wrong' }),
    !CT.fresh && btn(t('act.undo'), ctRevert, 'small', { id: 'revert' }), btn(t('act.save'), () => ctSave(), 'small main', { id: 'save', title: /Mac/.test(navigator.platform) ? '⌘S' : 'Ctrl+S' })))
  if (held) byId(held)?.focus({ preventScroll: true })
}
async function ctRevert() {
  const was = { doc: CT.doc, old: new Map(CT.old), moved: new Set(CT.moved) }
  const { id } = CT
  ctAdopt(CT.view, false)
  drawAround(ctDraw)
  byId('ct-body')?.focus({ preventScroll: true })
  say(t('ct.reverted'), { act: [t('act.undo'), () => { if (CT.id !== id || ctDiff().length) return; Object.assign(CT, was); ctCalcSoon(0); drawAround(ctDraw) }] })
}

// ---------- the side: tasks and changes ----------
function ctPanel() {
  const { view } = CT
  const tasks = view.tasks ?? []
  const log = CT_SIDE.log?.id === CT.id ? CT_SIDE.log.rows : view.log ?? []
  const more = CT_SIDE.log?.id === CT.id ? CT_SIDE.log.more : view.log_more
  const who = { me: 'ct.by_me', ai: 'ct.by_ai', read: 'ct.by_read' }
  const at = (ms) => new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }).format(ms)
  return h('aside', { class: 'panel', id: 'ct-panel', 'aria-label': t('ct.panel') },
    h('header', {}, h('h3', {}, t('sub.tasks')), h('span', { class: 'gap' }), icoBtn('plus', t('ct.task_add'), ctNewTask, { id: 'panel-task-add', disabled: CT.fresh }), !CT_WIDE.matches && icoBtn('x', t('act.close'), () => { CT_SIDE.panel = false; drawAround(ctDraw); byId('panel-open')?.focus() })),
    tasks.length ? h('ul', { class: 'mini' }, tasks.map((x) => h('li', { 'data-id': `p${x.id}`, class: x.state === 'done' ? 'past' : '' }, h('button', { type: 'button', class: 'link plain', onclick: () => openTask({ task: x }) }, x.important && h('span', { class: 'flagged', role: 'img', 'aria-label': t('ct.important') }, svg('flag', 13)), x.name), h('div', {}, h('span', { class: 'sub' }, ctTaskWhen(x)), ctTaskState(x, 'panel-'))))) : h('p', { class: 'sub ct-none' }, t('ct.none_tasks')),
    h('header', {}, h('h3', {}, t('sub.log'))),
    log.length ? h('ul', { class: 'log' }, log.map((x) => h('li', {}, h('div', { class: 'sub' }, `${at(x.at)} · ${t(who[x.who] ?? 'ct.by_me')}`), h('b', {}, ctLogName(x.what ?? '')), h('div', {}, x.was && [h('s', {}, ctLogValue(x.what, x.was)), ' → '], h('span', {}, x.now ? ctLogValue(x.what, x.now) : t('ct.emptied')))))) : h('p', { class: 'sub ct-none' }, t('ct.none_log')),
    more && btn(t('act.more'), (e) => working(e.currentTarget, async () => {
      const { id } = CT
      const next = await call('log', { id, before: log.at(-1)?.id })
      if (CT.id !== id) return
      CT_SIDE.log = { id, rows: [...log, ...(next.rows ?? [])], more: next.more }
      setTimeout(() => drawAround(ctDraw))
    }), 'small'))
}
function ctLogName(what) {
  const [name, n, cut] = what.split('/')
  if (name === 'turns') return [t('ct.turn_no', { n: n ?? '' }), cut && t('turn.cut')].filter(Boolean).join(' · ')
  return ctName(what)
}
const ctLogValue = (what, v) => (['status', 'side', 'no'].includes(what) || what.startsWith('turns/') ? v : ctWords(what, v))

// ---------- menus of the head ----------
function ctCheckMenu(by) {
  const { must = [], some = [] } = CT.checks ?? {}
  menu(by, [...must.map((at) => ({ text: ctName(at), sub: t('ct.must'), run: () => ctJump(at) })), ...some.map((at) => ({ text: ctName(at), run: () => ctJump(at) }))])
}
/** Opens the tab of a field and puts the cursor in it. */
async function ctJump(at) {
  const spot = { party: 'party', laycan: 'laycan/from' }[at] ?? at
  await ctGoTab(ctTabOf(spot))
  const name = spot.split('/')[0]
  const el = byId(ctId(spot)) ?? document.querySelector(`#ct-body [data-id="${CSS.escape(spot.split('/')[1] ?? '')}"] :is(input, select)`) ?? document.querySelector(`#part-${CSS.escape(name)} :is(input, select, .add, .btn)`) ?? byId(`f-${name}`) ?? byId('ct-body')
  el.focus({ preventScroll: true })
  el.scrollIntoView({ block: 'center', inline: 'nearest' })
  ctPaint()
}
const ctSaveFirst = () => say(t('error.save_first'), { error: true, act: [t('act.save'), () => ctSave()], ms: 7000 })
/** Something that is stored at once: with its line to take it back, and everything read again. */
async function ctDo(button, method, args, text) {
  const run = () => call(method, args)
  const out = button ? await working(button, run) : await run().catch((e) => { sayError(e); return null })
  if (!out) return refresh()
  if (out.bad?.length) { say(t(`bad.${out.bad[0].key}`), { error: true }); return refresh() }
  sayUndo(text, out.undo, refresh)
  await refresh()
}
function ctStatusMenu(by) {
  const { view } = CT
  menu(by, [...(view.steps ?? []).map((s) => ({ text: t(`status.${s}`), on: s === view.status, run: () => { if (s !== view.status) ctStatus(byId('status-open'), s) } })),
    { text: t('card.cancel'), icon: 'x', danger: true, run: () => ctCancel('cancelled') }, view.kind === 'voyage' && { text: t('card.withdraw'), icon: 'x', danger: true, run: () => ctCancel('withdrawn') }])
}
async function ctStatus(button, status) {
  if (ctDirty()) return ctSaveFirst()
  const { view, id } = CT
  let liftings = false
  const early = (view.liftings?.rows ?? []).filter((r) => ['opportunity', 'target', 'enquiry', 'offer'].includes(r.status)).length
  if (view.kind === 'coa' && view.status === 'pending' && status === 'confirmed' && early) {
    const too = h('input', { type: 'checkbox', id: 'status-too', checked: true })
    const yes = await ctWindow(t('ct.confirm_title'), [h('label', { class: 'tick' }, too, h('span', {}, t('ct.confirm_too', { n: early })))], t('status.confirmed'))
    if (!yes) return
    liftings = too.checked
  }
  const out = await working(button?.isConnected ? button : byId('status-open'), () => call('status', { id, status, liftings }))
  if (!out) return
  if (out.bad?.length) {
    const { at, key } = out.bad[0]
    say(t(`bad.${key}`), { ms: 6000 })
    return ctJump(at)
  }
  sayUndo(t('ct.status_now', { status: t(`status.${status}`) }), out.undo, refresh)
  await refresh()
}
/** A small window with one button. True when it was pressed. */
function ctWindow(title, body, yes, danger = false) {
  return new Promise((done) => {
    const d = dialog({ title, width: 460, body, leave: () => { done(false); return true }, foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.close()), btn(yes, async () => { await d.close(true); done(true) }, danger ? 'danger' : 'main', { id: 'window-yes' })] })
  })
}
const ctRadio = (name, options, picked) => {
  const rows = options.map(([v, text, sub]) => h('label', { class: 'tick' }, h('input', { type: 'radio', name, value: v, id: `${name}-${v}`, checked: v === picked }), h('span', {}, text, sub && h('small', { class: 'sub' }, sub))))
  return { el: h('div', { class: 'ticksbox', role: 'radiogroup' }, rows), get: () => rows.map((r) => r.firstChild).find((x) => x.checked)?.value }
}
async function ctCancel(status) {
  if (ctDirty()) return ctSaveFirst()
  const { view, id } = CT
  const early = (view.liftings?.rows ?? []).filter((r) => ['opportunity', 'target', 'enquiry', 'offer'].includes(r.status)).length
  let liftings = false
  if (view.kind === 'coa' && early) {
    const pick = ctRadio('lift', [['yes', t('ct.cancel_too', { n: early }), t('ct.cancel_too_about')], ['no', t('ct.cancel_keep')]], 'yes')
    if (!(await ctWindow(t('card.cancel'), [pick.el], t('act.next')))) return
    liftings = pick.get() === 'yes'
  }
  const name = [view.no, named(view.title)].filter(Boolean).join(' ')
  if (!(await confirmAsk(t(status === 'withdrawn' ? 'card.withdraw' : 'card.cancel'), `${name}\n${t('card.forever')}`, t(status === 'withdrawn' ? 'card.withdraw' : 'card.cancel'), true))) return
  try { await call('cancel', { id, status, liftings }); say(t('ct.status_now', { status: t(`status.${status}`) })) } catch (e) { sayError(e) }
  await refresh()
}
function ctMoreMenu(by) {
  const { view } = CT
  const frame = view.template != null
  const live = view.lock !== 'cancelled'
  const narrow = getComputedStyle(byId('paper-open') ?? by).display === 'none'
  menu(by, [
    ...(narrow && !frame ? [{ text: t('ct.copy_same'), icon: 'doc', run: () => ctCopyFrom('same') }, { text: t('ct.copy_other'), icon: 'doc', run: () => ctCopyFrom('other') }, view.kind === 'voyage' && { text: t('ct.copy_many'), icon: 'group', run: ctCopies }, live && { text: t('ct.by_text'), icon: 'find', run: ctByText }, { text: t('ct.paper'), icon: 'save', run: ctPaperOpen }] : []),
    !frame && { text: t('ct.frame_save'), icon: 'columns', run: () => (ctDirty() ? ctSaveFirst() : ctAskName(t('ct.frame_save'), view.title, async (name) => { await call('template.save', { id: CT.id, name }); say(t('ct.frame_saved', { name })) })) },
    frame && { text: t('act.rename'), icon: 'doc', run: () => ctAskName(t('act.rename'), view.template, async (name) => { await call('template.save', { template: CT.id, name }); await refresh() }) },
    live && !frame && { text: t('card.cancel'), icon: 'x', danger: true, run: () => ctCancel('cancelled') },
    live && !frame && view.kind === 'voyage' && { text: t('card.withdraw'), icon: 'x', danger: true, run: () => ctCancel('withdrawn') },
    { text: t(frame ? 'card.template' : 'card.delete'), icon: 'x', danger: true, run: frame ? ctDropFrame : ctDelete },
  ], { right: true })
}
async function ctDropFrame() {
  const { view, id } = CT
  if (!(await confirmAsk(t('card.template'), `${view.template}\n${t('card.forever')}`, t('act.delete'), true))) return
  try { await call('template.delete', { template: id }); await go('contracts', { force: true, instead: true }); ctForget() } catch (e) { sayError(e) }
}
async function ctDelete() {
  const { id, view } = CT
  let about
  try { about = await call('delete.about', { ids: [id] }) } catch (e) { return sayError(e) }
  let liftings
  if (about.liftings > 0) {
    const pick = ctRadio('lift', [['keep', t('ct.delete_keep'), t('ct.delete_keep_about')], ['delete', t('ct.delete_too', { n: about.liftings })]], 'keep')
    if (!(await ctWindow(t('card.delete'), [pick.el], t('act.next')))) return
    liftings = pick.get()
  }
  const parts = ['turns', 'notices', 'files'].filter((k) => about[k] > 0).map((k) => t(`card.${k}`, { n: about[k] }))
  if (liftings === 'delete') parts.push(t('card.liftings', { n: about.liftings }))
  const body = [[view.no, named(view.title)].filter(Boolean).join(' '), parts.length && `${t('card.with')}: ${parts.join(', ')}`, liftings === 'keep' && t('card.keep'), t('card.forever')].filter(Boolean).join('\n')
  if (!(await confirmAsk(t('card.delete'), body, t('act.delete'), true))) return
  try {
    await call('delete', { ids: [id], ...(liftings ? { liftings } : {}) })
    ctForget()
    await go('contracts', { force: true, instead: true })
    say(t('ct.deleted'))
  } catch (e) { sayError(e) }
}
const ctCopyMenu = (by) => menu(by, [{ text: t('ct.copy_same'), run: () => ctCopyFrom('same') }, { text: t('ct.copy_other'), sub: t(`side.${CT.view.kind}_${CT.view.side === 'in' ? 'out' : 'in'}`), run: () => ctCopyFrom('other') }, CT.view.kind === 'voyage' && { text: t('ct.copy_many'), run: ctCopies }], { right: true })
const ctCopyFrom = (side) => (ctDirty() ? ctSaveFirst() : ctCopy(side).catch(sayError))
const ctCopies = () => (ctDirty() ? ctSaveFirst() : openPlan({ id: CT.id, what: 'copies' }))
async function ctCopy(side) {
  const view = await call('copy', { id: CT.id, side })
  await openDraft(view)
}
const ctPaperOpen = () => (ctDirty() ? ctSaveFirst() : openPaper({ id: CT.id }))
/** Changes that were read from a text go into the form, and the person saves them. */
function ctByText() {
  if (ctDirty()) return ctSaveFirst()
  const { id } = CT
  openRead({ id, what: 'terms', onSet: (set) => {
    if (CT.id !== id) return
    let held = 0
    for (const { at, value } of set ?? []) {
      const [name, key, cell] = at.split('/')
      if (ctLocked(at)) { held++; continue }
      if (key === '+') (CT.doc[name] ??= []).push({ ...CT_BLANK[name]?.(), ...value, id: ctNewId() })
      else if (CT_LISTS.includes(name) && cell === undefined) CT.doc[name] = value ? ctRows(name).map((r) => (r.id === key ? { ...r, ...value } : r)) : ctRows(name).filter((r) => r.id !== key)
      else { ctPut(at, value); const mark = ctOwnMark(at); if (mark) ctPut(mark, value != null) }
    }
    ctCalcSoon(0)
    drawAround(ctDraw)
    say(t(held ? 'ct.put_held' : 'ct.put', { n: (set ?? []).length - held, held }))
  } })
}

// ---------- saving ----------
/** The same terms as a new charter, when this one was deleted meanwhile. */
async function ctAgain() {
  const { view, doc } = CT
  const next = await call('new', { kind: view.kind, side: doc['#side'] })
  const kept = Object.fromEntries(Object.entries(ctClone(doc)).filter(([k]) => k[0] !== '#'))
  ctForget()
  await openDraft({ ...next, doc: { ...next.doc, ...kept }, title: view.title, sub: view.sub })
}
/** True when it is saved. What was typed stays when it is not. */
async function ctSave({ fix = false, stay = false } = {}) {
  if (CT.saving || !CT.view || CT.gone || !ctDirty()) return false
  await TYPED.composing
  const { view, fresh, id } = CT
  const sent = ctClone(CT.doc)
  const terms = Object.fromEntries(Object.entries(sent).filter(([k]) => k[0] !== '#'))
  const set = fresh ? [{ at: '*', old: null, value: terms }] : ctDiff().filter((x) => x.at[0] !== '#').map((x) => (CT.old.has(x.at) ? { ...x, old: CT.old.get(x.at) } : x))
  const args = { id: fresh ? null : id, v: view.v ?? 0, kind: view.kind, set, ...(fresh || sent['#side'] !== CT.base['#side'] ? { side: sent['#side'] } : {}), ...(sent['#no'] !== CT.base['#no'] || (fresh && sent['#no']) ? { no: sent['#no'] } : {}), ...(fix ? { fix: true } : {}), ...(!fresh && CT.nomsToo && set.some((x) => x.at.startsWith('noms/')) && view.liftings?.rows?.some((r) => !r.done) ? { noms_too: true } : {}) }
  CT.saving = true
  clearTimeout(CT.timer)
  let out
  try {
    const run = () => call('save', args)
    out = byId('save') ? await working(byId('save'), async () => ({ out: await run() })) : { out: await run() }
    out = out?.out
  } catch (e) { sayError(e) } finally { CT.saving = false }
  if (CT.view !== view && CT.id !== id) return false
  if (!out) { ctCalcSoon(0); ctDrawBand(); return false }
  if (out.gone === true) { CT.gone = true; ctDraw(); return false }
  if (out.conflict) { ctClash(out); return false }
  if (out.bad?.length) return ctRefused(out.bad)
  CT.base = sent
  CT.old.clear()
  CT.moved.clear()
  CT.bad.clear()
  CT.tried = false
  CT.fresh = false
  ctAdopt(out)
  if (!ctDiff().length) ctAdopt(out, false)
  say(t(fresh ? 'ct.made' : 'ct.saved', { no: out.no ?? '' }))
  if (stay) return true
  if (fresh) await go(`contracts/${out.id}/${CT.tab}`, { force: true, instead: true })
  else { drawAround(ctDraw); await refresh() }
  return true
}
function ctRefused(bad) {
  CT.tried = true
  CT.bad = new Map(bad.map((b) => [b.at, b.key]))
  TYPED.field = null
  ctPaint()
  const first = bad[0]
  if (first.key === 'subjects') {
    ctJump(first.at)
    ctWindow(t('status.subjects'), [h('p', {}, t('bad.subjects'))], t('ct.fix_save')).then((yes) => { if (yes) ctSave({ fix: true }) })
    return false
  }
  say(`${ctName(first.at)}: ${t(`bad.${first.key}`)}`, { error: true, ms: 7000 })
  ctJump(first.at)
  return false
}
/** The same field was changed on both sides: both values are shown, and the person picks. */
function ctClash({ conflict, view }) {
  const { id } = CT
  const rows = new Map()
  for (const c of conflict) { const at = ctPlain(c.at); if (!rows.has(at) || at === c.at) rows.set(at, c) }
  const picks = new Map()
  const yes = btn(t('ct.clash_save'), async () => {
    await d.close(true)
    if (CT.id !== id) return
    ctAdopt(view)
    for (const c of conflict) {
      const [name, row, cell] = c.at.split('/')
      const mine = picks.get(ctPlain(c.at)) === 'mine'
      const gone = CT_LISTS.includes(name) && cell !== undefined && c.now == null && !ctRows(name, view.doc).some((r) => r.id === row)
      if (gone) {
        CT.base[name] = ctRows(name, CT.base).filter((r) => r.id !== row)
        if (!mine) CT.doc[name] = ctRows(name).filter((r) => r.id !== row)
      } else if (mine) CT.old.set(c.at, c.now)
      else if (CT_LISTS.includes(name) && cell === undefined) { if (!ctRows(name).some((r) => r.id === row)) CT.doc[name] = [...ctRows(name), ctClone(c.now)] } else ctPut(c.at, ctClone(ctGet(c.at, CT.base)))
      CT.moved.delete(c.at)
    }
    drawAround(ctDraw)
    if (ctDirty()) await ctSave()
    else { ctAdopt(view, false); await refresh() }
  }, 'main', { id: 'clash-save', disabled: true })
  const choice = (at, which, value) => h('label', { class: 'tick' }, h('input', { type: 'radio', name: `clash-${ctId(at)}`, id: `clash-${which}-${ctId(at)}`, onchange: () => { picks.set(at, which); yes.disabled = picks.size < rows.size } }), h('span', {}, h('small', { class: 'sub' }, t(which === 'now' ? 'ct.clash_now' : 'ct.clash_mine')), h('b', {}, value)))
  const cell = (at) => at.split('/').length > 2 || !CT_LISTS.includes(at.split('/')[0])
  const d = dialog({ title: t('ct.clash_title'), width: 600, body: [h('p', { class: 'sub' }, t('ct.clash_about')), h('div', { class: 'clash' }, [...rows].map(([at, c]) => h('fieldset', {}, h('legend', {}, ctName(at)),
    choice(at, 'now', c.now == null && CT_LISTS.includes(at.split('/')[0]) && !ctRows(at.split('/')[0], view.doc).some((r) => r.id === at.split('/')[1]) ? t('ct.row_removed') : ctWords(at, c.now)), choice(at, 'mine', c.mine == null && !cell(at) ? t('ct.row_removed') : ctWords(at, c.mine)))))],
  foot: [h('span', { class: 'gap' }), btn(t('act.keep_editing'), () => d.close()), yes] })
}
addEventListener('keydown', (e) => {
  if ((e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && e.code === 'KeyS' && W.shown === 'contract') {
    e.preventDefault()
    if (!dialogs.length && !e.repeat) ctSave()
  }
})
/** Both sides lie over the form where there is no room beside it, and go with Escape or a press outside of them. */
function ctFold(back) {
  const cards = CT_LEFT.matches && CT_SIDE.cards, panel = !CT_WIDE.matches && ctPanelOpen()
  if (W.shown !== 'contract' || !(cards || panel) || dialogs.length) return
  if (cards) CT_SIDE.cards = false; else CT_SIDE.panel = false
  drawAround(ctDraw)
  if (back) byId(cards ? 'cards-open' : 'panel-open')?.focus()
}
addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.defaultPrevented && !document.querySelector('.pop')) ctFold(true) })
addEventListener('click', (e) => { if (e.target.isConnected && e.target.closest('.sheet') && !e.target.closest('#cards-open, #panel-open')) ctFold(false) })
