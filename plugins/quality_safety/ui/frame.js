// The menu and the page. Each screen puts itself into SCREENS: `load(args)` reads what it shows and `draw(data, args)` returns it.
const SCREENS = {}
let S = null
const U = { at: { name: 'today', args: {} }, data: null, active: true, busy: false, kept: {} }
let turn = 0
/** What a screen remembers while the app is open and next time: filters, sorting, the chosen view. */
function kept(name, first) {
  if (!U.kept[name]) { let old = {}; try { old = JSON.parse(localStorage.getItem(`qs.${name}`) ?? '{}') } catch { /* nothing kept */ } U.kept[name] = { ...first, ...old } }
  return U.kept[name]
}
const keep = (name) => { try { localStorage.setItem(`qs.${name}`, JSON.stringify(U.kept[name])) } catch { /* the preview has no storage */ } }

const NAV = [['today', 'sun'], ['inspections', 'clipboard-check'], ['risks', 'triangle-alert'], ['jobs', 'hard-hat'], ['permits', 'key-round'], ['actions', 'list-checks'], ['checklists', 'clipboard-list', true], ['settings', 'settings']]
function drawFrame() {
  const here = SCREENS[U.at.name]?.nav ?? U.at.name
  byId('side').setAttribute('aria-label', t('nav.label'))
  put('side', NAV.map(([name, icon, foot]) => {
    const { n = 0, hot = 0 } = S.nav?.[name] ?? {}
    return h('button', { type: 'button', id: `nav-${name}`, class: `nav${foot ? ' foot' : ''}`, 'aria-current': name === here ? 'page' : null, onclick: () => go(name) }, svg(icon, 17), h('span', { class: 'clip' }, t(`nav.${name}`)), n > 0 && h('span', { class: `n${hot ? '' : ' calm'}` }, comma(n)))
  }))
  put('banner', S.sample && h('div', { class: 'banner' }, h('span', { class: 'gap' }, t('first.sample_on')), btn(t('first.sample_clear'), clearSample, 'small quiet', { id: 'sample-clear' })))
}
async function clearSample() {
  if (!(await confirmAsk(t('first.sample_clear'), t('first.sample_clear_body'), t('first.sample_clear'), true))) return
  // What is still being typed is kept first: afterwards its record may be gone.
  await SCREENS[U.at.name]?.left?.()
  await change('sample.clear', {}, { said: t('first.sample_cleared'), reload: false }) && go('today')
}

/** Before leaving a screen with something unsaved: its `dirty()` says so, or gives `{ title, body, go }` to ask in its own words. */
async function leave() { const d = SCREENS[U.at.name]?.dirty?.(); return !d || confirmAsk(d.title ?? t('common.unsaved'), d.body ?? t('common.unsaved_body'), d.go ?? t('common.discard'), !d.go) }
/** Goes to a screen. `args.id` names one record. */
async function go(name, args = {}, { asked = false } = {}) {
  U.moving = true
  try {
    if (!asked && !(await leave())) return false
    if (OPEN.panel && !await OPEN.panel.close()) return false
    while (OPEN.modal) if (!await OPEN.modal.close()) return false
  } finally { U.moving = false }
  SCREENS[U.at.name]?.left?.()
  U.at = { name, args }
  U.data = null
  drawFrame()
  await load(true)
  return true
}
/** Opens the record of a kind, wherever it is shown. */
const SHOWN = { inspection: 'inspection', checklist: 'checklist', risk: 'risk', control: 'control', job: 'job', meeting: 'meeting', permit: 'permit' }
function open(kind, id, more = {}) {
  if (kind === 'action') return openAction(id)
  return go(SHOWN[kind], { id, ...more })
}
const openSource = (s) => s?.id && open(s.kind, s.id, s.item ? { item: s.item } : {})
/** The words of a source, as a button when it is still there. */
const sourceLink = (s) => !s ? null : s.gone ? h('span', { class: 'sub' }, t('common.source_gone', { kind: t(`kind.${s.kind}`) })) : link([s.no, s.title].filter(Boolean).join(' · '), () => openSource(s))

// ---------- the app's back and forward ----------
/** `risks/risk/12`, with `/report` for its report and `/action/31` for the action open beside it. */
function addressOf({ name, args }, action = null) {
  const { nav } = SCREENS[name]
  const own = name === nav ? nav : name === 'controls' ? `${nav}/${name}` : `${nav}/${name}/${args.id ?? 'new'}`
  return [own, args.view === 'report' && 'report', action && `action/${action}`].filter(Boolean).join('/')
}
function readPlace(at) {
  const [page, action] = at.split(/(?:^|\/)action\//)
  const [nav, name = nav, id, view] = page.split('/')
  const found = SCREENS[name]?.nav === nav && (name === nav || name === 'controls' || Number(id) || name === 'checklist')
  if (!found) return { name: 'today', args: {}, action: null }
  return { name, args: { ...(Number(id) ? { id: Number(id) } : {}), ...(view === 'report' ? { view } : {}) }, action: Number(action) || null }
}
const markHere = () => { if (!U.moving && !U.led) markPlace(addressOf(U.at, OPEN.panel?.id)) }
/** Goes where the app leads. Only where it ends is told, so the steps between do not become places of their own. */
async function follow({ name, args, action }) {
  if (addressOf({ name, args }) !== addressOf(U.at)) { if (!await go(name, args)) return }
  else if (!action && OPEN.panel && !await OPEN.panel.close()) return
  if (action) await openAction(action)
}
onPlace(async (at) => {
  const to = readPlace(at)
  if (!S) { U.at = { name: to.name, args: to.args }; U.beside = to.action; return }
  U.led = (U.led ?? 0) + 1
  try { await follow(to) } finally { U.led-- }
  markHere()
})

function drawPage() {
  const { name, args } = U.at
  markHere()
  const made = SCREENS[name].draw(U.data, args)
  // A screen that keeps its own element up to date gives the same one back: a press or a cursor inside it stays alive.
  if (made !== byId('body').firstChild) put('body', made)
}
/** Reads the state and the screen again. `fresh` starts at the top. */
async function load(fresh = false) {
  const mine = ++turn
  const { name, args } = U.at
  try {
    const [s, data] = await Promise.all([call('state'), SCREENS[name].load(args)])
    if (mine !== turn) return
    S = s; U.data = data
    const draw = () => { drawFrame(); drawPage() }
    if (fresh) { draw(); byId('page').scrollTo(0, 0) } else drawAround(draw)
    byId('app').hidden = false
  } catch (e) {
    if (mine !== turn) return
    byId('app').hidden = false
    const gone = String(e?.message).includes('error.gone')
    put('body', h('div', { class: 'wrap' }, h('div', { class: 'empty' }, svg('circle-alert', 28), h('h2', {}, errorText(e)), btn(t(gone ? 'common.back' : 'common.retry'), () => gone ? go(SCREENS[name].nav ?? 'today', {}, { asked: true }) : load(true)))))
  }
}
/** The list part only: after a filter, without reading the state again. */
async function reread() { const mine = ++turn; try { const data = await SCREENS[U.at.name].load(U.at.args); if (mine === turn) { U.data = data; drawAround(drawPage) } } catch (e) { sayError(e) } }

/**
 * Sends one change and draws what came of it. Gives the answer, or null when it did not happen. A second press while it runs does nothing.
 * `said`: words, or a function of the answer. `undo(answer)`: takes it back. `quiet`: the caller shows `blocked` itself.
 * For a record that was changed elsewhere: `base` is the record the person began with, `mine` what they wrote where `args` has only ids,
 * `typed` are the words for a finish that had to stop at keeping what was written, `take(latest)` puts the latest into their form, `onstale(latest)` starts their answers over and tells whether any words stayed.
 */
async function change(method, args = {}, how = {}) {
  const { said = null, undo = null, quiet = false, reload = true } = how
  if (U.busy) return null
  U.busy = true
  let r = null
  try {
    r = await call(method, args)
    if (r?.conflict) { U.busy = false; return await conflicted(method, args, r.conflict, how) }
    if (r?.blocked && !quiet) { say(r.blocked.map(whyText).join(' '), { error: true, ms: 7000 }); r = null }
  } catch (e) { sayError(e); U.busy = false; return null }
  U.busy = false
  if (r && !r.blocked) {
    if (reload) await load()
    OPEN.panel?.reload?.()
    const words = typeof said === 'function' ? said(r) : said
    if (words) say(words, undo ? { act: [t('common.undo'), () => undo(r)] } : {})
  }
  return r
}
/** What only writes fields: there the person may choose whose words stay. Everything else moves a state, and nobody confirms what they have not seen. */
const EDITS = new Set(['action.save', 'checklist.save', 'inspection.edit', 'register.save', 'risk.save', 'control.save', 'job.save', 'job.plan', 'meeting.save', 'permit.save'])
/** Closes every window without asking, also one that lies under another. */
function closeWindows() { for (let m; (m = OPEN.modal);) { m.close(true); if (OPEN.modal === m) return } }
/** Finishing moves a state too: what was written with it can be kept, but the end needs another press. */
function conflicted(method, { finish, ...args }, latest, how) {
  if (!EDITS.has(method) || (finish && !how.typed)) return outdated(latest, how)
  return clash(method, args, latest, finish ? { ...how, said: how.typed } : how)
}
/** The state did not move: the latest is drawn and the person begins again. A window with `keep()` puts its words aside first. */
async function outdated(latest, { onstale } = {}) {
  const stays = [OPEN.modal?.keep?.(), onstale?.(latest)].some(Boolean)
  closeWindows()
  await load(); OPEN.panel?.reload?.()
  say(t(stays ? 'common.changed_kept' : 'common.changed'), { error: true, ms: 9000 })
  return null
}
/** Fields were changed elsewhere: theirs or mine. Closing the question leaves everything as it was, so the next save asks again. */
async function clash(method, args, latest, how) {
  const base = how.base ?? (U.data?.id === latest.id && U.data.kind === latest.kind && U.data.rev === args.rev ? U.data : null)
  const pick = await askClash(latest, how.mine ?? args.set ?? args, base)
  if (pick === 'mine') return change(method, { ...args, rev: latest.rev }, { ...how, base: latest })
  if (pick !== 'latest') return null
  closeWindows()
  how.take?.(latest)
  await load(); OPEN.panel?.reload?.()
  return null
}
const CLASH_FIELDS = ['status', 'title', 'type', 'description', 'scope', 'accept', 'register', 'hazard', 'category', 'place', 'zone', 'equipment', 'owner', 'lead', 'team', 'holder', 'assignee', 'inspector', 'doc_no', 'day', 'at', 'start', 'end', 'priority', 'due', 'time', 'repeat', 'labels', 'need', 'topic', 'agenda', 'crew', 'hazards', 'points', 'extra', 'steps', 'risks', 'jobs', 'job', 'likelihood', 'severity', 'target', 'cycle', 'state', 'verify', 'checklist', 'every', 'evidence', 'pass', 'part', 'form', 'notes', 'note']
const CLASH_NAMES = { notes: 'common.note', register: 'kind.register', checklist: 'kind.checklist', job: 'kind.job' }
const clashName = (kind, key) => t([`${kind}.${key}`, `field.${key}`, CLASH_NAMES[key]].find((k) => k && has(k) && !raw(k).includes('{')) ?? key)
/** `[name, theirs, mine]` for each field that differs. `mine` is null where the person's form does not have the field. */
function clashRows(latest, base, mine) {
  const words = (key, v) => clashWords(latest.kind, key, v)
  const shown = (key, v) => key === 'form' ? JSON.stringify(v) : words(key, v)
  // The `steps` of a permit are its stages, and a meeting is titled by its topic.
  const twice = { permit: 'steps', meeting: 'title' }[latest.kind]
  return CLASH_FIELDS.filter((key) => key in latest && key !== twice && (base ? shown(key, base[key]) !== shown(key, latest[key]) : key in mine && shown(key, mine[key]) !== shown(key, latest[key])))
    .map((key) => [clashName(latest.kind, key), words(key, latest[key]), key in mine ? words(key, mine[key]) : null])
}
/** Any value of a record as a person reads it. */
function clashWords(kind, key, v) {
  const list = (rows, one) => rows.map(one).filter(Boolean).join(['steps', 'agenda', 'form'].includes(key) ? '\n' : ', ')
  if (v == null || v === '' || (Array.isArray(v) && !v.length)) return '–'
  if (key === 'agenda') return list(v, (a) => a.answer && `${t(`meeting.agenda_${a.key}`)} ${t(`common.${a.answer}`)}${a.note ? ` · ${a.note}` : ''}`) || '–'
  if (key === 'steps') return list(v, (s, n) => `${n + 1}. ${[s.title, s.hazard, ...(s.controls ?? []), ...(s.permits ?? []).map((k) => t(`hazard.${k}`)), s.hold && t('plan.hold_short')].filter(Boolean).join(' · ')}`)
  if (key === 'points') return list(v, (p) => [p.name, p.place, t(`energy.${p.energy}`)].filter(Boolean).join(' · '))
  if (key === 'form') return list(v.pages.flatMap((p) => p.sections.flatMap((s) => s.items)), (i) => i.ask)
  if (key === 'crew') return list(v, (c) => c.who ? `${c.who.name}${c.sign ? ` (${t('did.signed')})` : ''}` : c.name)
  if (key === 'target') return v.likelihood ? `${v.likelihood} × ${v.severity}` : '–'
  if (key === 'extra') return Object.values(v).filter(Boolean).join(', ') || '–'
  if (key === 'need') return list(Object.entries(v).filter(([, x]) => x?.length), ([to, x]) => `${t(`status.${to}`)}: ${x.map((y) => t(`common.${y}`)).join(', ')}`) || '–'
  if (key === 'status' || key === 'state') return statusText(kind, v)
  if (key === 'hazards') return list(v, (k) => t(`hazard.${k}`))
  if (key === 'type') return t(`${{ action: 'action_type', control: 'control_type' }[kind] ?? 'hazard'}.${v}`)
  if (['priority', 'verify', 'repeat'].includes(key)) return t(`${key}.${v}`)
  if (key === 'evidence') return t(`control.evidence_${v}`)
  if (key === 'accept') return t(`level.${v}`)
  if (key === 'cycle') return riskCycle(v)
  if (key === 'likelihood' || key === 'severity') return `${v} ${scaleName(key, v)}`
  if (key === 'day' || key === 'due') return day(v)
  if (['at', 'start', 'end'].includes(key)) return typeof v === 'number' ? kind === 'permit' && key === 'end' ? clock(v) : when(v) : v.includes('T') ? when(v) : v
  if (key === 'register' && typeof v === 'number') return S.registers.find((r) => r.id === v)?.title ?? `#${v}`
  if (key === 'checklist' && typeof v === 'number') return S.checklists.find((c) => c.id === v)?.name ?? `#${v}`
  const one = (x) => typeof x === 'object' ? x.title ?? x.name ?? '' : typeof x === 'number' ? dec(x) : String(x)
  return Array.isArray(v) ? list(v, one) : one(v)
}
/** Whose words stay? Asked over the window that is open. Gives 'latest', 'mine' or null. `mine` holds the fields being saved, `base` the record they were begun with. */
const askClash = (latest, mine, base = null) => askWhose(clashRows(latest, base, mine))
/** The same for rows of `[name, theirs, mine]`. */
const askWhose = (rows) => new Promise((done) => {
  let pick = null
  const choose = (id, words) => btn(words, () => { pick = id; m.close(true) }, '', { id: `clash-${id}` })
  const cell = (words, cls) => h('span', { class: cls, role: 'cell' }, words)
  const m = modal({ title: t('common.conflict'), size: 'mid', over: true, onclose: () => done(pick), foot: [choose('latest', t('common.take_latest')), choose('mine', t('common.keep_mine'))],
    body: h('div', { class: 'stack' }, h('p', {}, t('common.conflict_body')), !rows.length ? h('p', { class: 'sub' }, t('common.conflict_other'))
      : h('div', { class: 'clashrows', role: 'table' }, h('div', { role: 'row' }, [t('common.conflict_field'), t('common.conflict_now'), t('common.conflict_mine')].map((x) => h('span', { class: 'sub', role: 'columnheader' }, x))), rows.map(([name, theirs, mine]) => h('div', { role: 'row' }, cell(name, 'strong'), cell(theirs, 'prose'), cell(mine ?? '', 'prose'))))) })
})
