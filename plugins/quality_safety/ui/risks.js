// The risk register, one risk, its controls, and what the job, permit and settings screens share with them.
const WS_ICON = { isolation: 'lock', confined: 'cylinder', hot: 'flame', high: 'mountain', dig: 'shovel', live: 'zap' }
const WS_KINDS = Object.keys(WS_ICON)
/** What was searched for and how many pages are shown, by screen. Not kept for next time. */
const WS_Q = {}; const WS_PAGES = {}

// ---------- shared ----------
const wsSub = (...c) => h('span', { class: 'sub', style: 'display:block' }, c)
const wsBack = (name, args = {}) => h('button', { class: 'icon back', type: 'button', 'aria-label': t('common.back'), title: t('common.back'), onclick: () => go(name, args) }, svg('chevron-left', 19))
const wsNote = (...c) => h('p', { class: 'sub' }, c)
const wsSample = (r) => r.sample && pill(t('common.sample'))
const wsProps = (rows) => h('div', { class: 'props' }, rows.filter((r) => r && r[1] != null && r[1] !== '').flatMap(([name, value]) => [h('span', {}, name), h('div', { class: 'prose' }, value)]))
const wsToggle = (words, on, onclick, { icon, ...extra } = {}) => btn(words, onclick, 'small toggle', { icon, 'aria-pressed': !!on, ...extra })
const wsTile = (icon, tone, n, words, on, onclick, extra = {}) => h('button', { type: 'button', class: 'tile', 'aria-pressed': !!on, onclick, ...extra }, h('span', { class: `fig ${tone}` }, svg(icon, 19)), h('span', {}, h('b', {}, comma(n ?? 0)), h('span', { class: 'sub' }, words)))
const wsFold = (id, state, name, summary, ...inside) => h('details', { class: 'fold', id, open: !!state[id], ontoggle: (e) => { state[id] = e.target.open; e.target.lastChild.hidden = !e.target.open } }, h('summary', {}, h('span', { class: 'ico chev', 'aria-hidden': 'true' }, svg('chevron-right')), h('span', { class: 'strong gap' }, name), summary), h('div', { class: 'in', hidden: !state[id] }, inside))
/** A field that writes what is typed into `set[key]`. */
const wsText = (set, key, { area = false, onchange = () => {}, ...extra } = {}) => h(area ? 'textarea' : 'input', { type: area ? null : 'text', maxlength: area ? 5000 : 200, value: set[key] ?? '', oninput: (e) => { set[key] = e.target.value; e.target.removeAttribute('aria-invalid'); onchange() }, ...extra })
/** Marks an empty field, goes to it and gives the words for the window. */
const wsNeed = (input, words) => { const el = input.matches('input, select, textarea') ? input : input.querySelector('input, select, textarea'); el.setAttribute('aria-invalid', 'true'); el.addEventListener('input', () => el.removeAttribute('aria-invalid'), { once: true }); el.focus(); return words }
const wsAddDays = (v, n) => { const d = asDate(v); d.setDate(d.getDate() + n); return dayOf(d.getTime()) }
const wsWhen = (ms) => dayOf(ms) === S.today ? `${t('common.today')} ${clock(ms)}` : when(ms)
/** The state of a step in words: the server gives times and lengths as numbers. */
const wsStage = (note, vars = {}, more = {}) => note ? t(note, Object.fromEntries(Object.entries({ ...more, ...vars }).map(([k, v]) => [k, typeof v === 'number' ? k === 'at' || k.endsWith('_at') ? wsWhen(v) : k === 'ms' || k.endsWith('_ms') ? span(v) : v : typeof v === 'string' && has(v) ? t(v) : v]))) : ''
/** Opens the window named by `args.do` once, when the screen came with one. */
const wsDo = (args, doing) => { const what = args.do; args.do = null; if (doing[what]) setTimeout(doing[what]) }
const wsSend = (method, args, said, more = {}) => change(method, args, { quiet: true, said, ...more })
const wsReasons = (blocked) => blocked.map((b) => h('li', { class: 'reason' }, svg('circle-alert', 15), whyText(b)))

async function wsList(kind, query, pages = 1) {
  const all = await Promise.all(Array.from({ length: pages }, (_, n) => call('list', { kind, ...query, offset: n * 50, limit: 50 })))
  return { ...all[0], rows: all.flatMap((a) => a.rows) }
}
const wsMore = (name, list) => list.rows.length < list.total && h('div', { class: 'bar', style: 'justify-content:center;margin-top:12px' }, btn(t('common.load_more'), () => { WS_PAGES[name] = (WS_PAGES[name] ?? 1) + 1; load() }))
const wsSearch = (name, label, id) => searchBox(WS_Q[name], (q) => { WS_Q[name] = q; WS_PAGES[name] = 1; load() }, label, id)

/** What a window writes into. The `words` of it wait under `key` when the record changed meanwhile, and are there when the window opens again. */
const WORDS = new Map(); const WS_KEPT = new WeakMap()
function wsSet(key, set, words) { Object.assign(set, WORDS.get(key)); WS_KEPT.set(set, { key, words }); return set }
/**
 * A window with one main button. `send()` gives words to show, `{ blocked }`, null when it did not happen, or anything else when done.
 * Until then the window stays with what was typed.
 */
function wsWindow({ title, body, go: words, send, size = '', danger = false, before = [], set = null, dirty = null, onclose }) {
  const first = JSON.stringify(set)
  const left = set && WS_KEPT.get(set)
  const line = h('p', { class: 'badline gap', role: 'alert' })
  const main = btn(words, async () => {
    line.textContent = ''
    const r = await send()
    if (typeof r === 'string') line.textContent = r
    else if (r?.blocked) line.textContent = r.blocked.map(whyText).join(' ')
    else if (r) { WORDS.delete(left?.key); m.close(true) }
  }, `go${danger ? ' danger' : ''}`, { id: 'modal-go' })
  const m = modal({ title, size, body, foot: [...before, line, main], dirty: dirty ?? (() => set != null && JSON.stringify(set) !== first), ...(onclose ? { onclose } : {}) })
  m.keep = () => { const typed = Object.fromEntries((left?.words ?? []).map((k) => [k, set[k]]).filter(([, v]) => v?.trim())); if (left) WORDS.set(left.key, typed); return Object.keys(typed).length > 0 }
  return Object.assign(m, { main, line })
}
/**
 * Asks the AI while the rest stays usable. `box` shows the waiting, with a way to stop, and what went wrong, with a way to do it again.
 * `method` may be a function that asks for more than one thing: an answer nobody waits for any more never reaches `onanswer`.
 */
function wsAsk(box, method, args, words, onanswer) {
  const mine = box.mine = {}
  const end = (...c) => { box.mine = null; box.replaceChildren(...c) }
  box.replaceChildren(h('div', { class: 'waiting', role: 'status' }, spin(), h('span', { class: 'gap' }, words), btn(t('common.stop'), () => end(), 'quiet small')))
  ;(typeof method === 'function' ? method(args) : call(method, args)).then((r) => { if (box.mine === mine) { end(); onanswer(r) } }, (e) => { if (box.mine === mine) end(strip('risk', 'circle-alert', errorText(e), btn(t('common.retry'), () => wsAsk(box, method, args, words, onanswer), 'small'))) })
}
/** Whatever is on its way for `box` is dropped when it comes. */
const wsStop = (box) => { box.mine = null; box.replaceChildren() }
/** Chips of records with a field that finds more. `chosen` holds `{ id, title }` and is changed in place. */
function wsPicks(chosen, find, label, onchange = () => {}) {
  const box = h('div', { class: 'stack', style: 'gap:6px' })
  const draw = () => box.replaceChildren(...[chosen.length > 0 && h('div', { class: 'bar', style: 'gap:6px' }, chosen.map((r, n) => h('span', { class: 'pill chip' }, h('span', { class: 'clip' }, r.title), h('button', { type: 'button', class: 'link', 'aria-label': `${t('common.remove')}: ${r.title}`, onclick: () => { chosen.splice(n, 1); onchange(); draw() } }, svg('x', 12))))),
    suggestBox({ label, placeholder: label, clear: true, find: async (q) => (await find(q)).filter((r) => !chosen.some((c) => c.id === r.id)).slice(0, 8).map((r) => ({ words: r.title, sub: r.no, value: { id: r.id, title: r.title } })), onpick: (r) => { chosen.push(r); onchange(); draw(); box.querySelector('input').focus() } })].filter(Boolean))
  draw()
  return box
}
const wsFind = (kind, f = {}) => async (q) => (await call('list', { kind, q, f, limit: 20 }).catch(() => ({ rows: [] }))).rows
const wsRiskPicks = (chosen, onchange) => wsPicks(chosen, wsFind('risk', { tab: 'open' }), t('risk.pick'), onchange)
const wsHazards = (chosen, onchange, words = {}) => h('div', { class: 'bar', role: 'group' }, ['high', 'hot', 'confined', 'isolation', 'dig', 'live'].map((k) => { const b = wsToggle([t(`hazard.${k}`), words[k] && h('span', { class: 'sub' }, `“${words[k]}”`)], chosen.includes(k), () => { const at = chosen.indexOf(k); at < 0 ? chosen.push(k) : chosen.splice(at, 1); b.setAttribute('aria-pressed', at < 0); onchange?.() }, { icon: WS_ICON[k] }); return b }))
/** Buttons of which one is chosen, for a form that keeps the answer in `set[key]`. */
function wsOne(set, key, options, label, onchange = () => {}) {
  const box = h('span', { class: 'bar' })
  const draw = () => box.replaceChildren(seg(set[key], options, (v) => { set[key] = v; draw(); onchange() }, label))
  draw()
  return box
}
const wsActions = (rows) => rows.map((a) => h('div', { class: 'line', 'data-id': `action-${a.id}` }, h('span', { class: 'what' }, link(a.title, () => openAction(a.id)), wsSub([a.no, a.assignee?.name].filter(Boolean).join(' · '))), a.due && h('span', { class: `num nowrap ${a.late ? 'bad' : 'sub'}` }, [day(a.due), a.late && a.late_days > 0 && t('common.ago_days', { n: a.late_days })].filter(Boolean).join(' · ')), priorityPill(a.priority), statusPill('action', a.status)))

// Text that follows the clock, and the moments when the page has to be read again.
const wsTick = (el, tick) => { el.tick = tick; el.dataset.tick = ''; tick(el); return el }
const wsTurn = (at) => at > Date.now() && h('i', { hidden: true, 'data-turn': at })
setInterval(() => {
  for (const el of document.querySelectorAll('[data-tick]')) el.tick(el)
  const due = [...document.querySelectorAll('[data-turn]')].filter((el) => Number(el.dataset.turn) <= Date.now())
  if (due.length) { due.forEach((el) => el.remove()); refresh() }
}, 5000)

// ---------- the register ----------
const riskLevel = (n) => n <= 4 ? 1 : n <= 9 ? 2 : n <= 16 ? 3 : 4
const riskScore = (l, s) => l && s ? { likelihood: l, severity: s, score: l * s, level: riskLevel(l * s) } : null
const riskCycle = (n) => t('risk.cycle', { n: n ?? 0 })
const RISK_CLEAR = { category: '', place: '', over: false, bare: false, noaction: false, review: false, cell: null }
const riskKept = () => kept('risks', { register: null, which: 'left', tab: 'open', sort: 'left', ...RISK_CLEAR })
const riskShow = (set) => { Object.assign(riskKept(), set); keep('risks'); WS_PAGES.risks = 1; return load() }
const riskQuery = () => { const { which, sort, cell, ...f } = riskKept(); return { f: { ...f, cell: cell && { ...cell, which } }, sort, q: WS_Q.risks ?? '' } }

SCREENS.risks = {
  nav: 'risks',
  async load() {
    const k = riskKept()
    const registers = (await call('list', { kind: 'register' })).rows
    if (!registers.some((r) => r.id === k.register && !r.archived)) k.register = registers.find((r) => !r.archived)?.id ?? null
    const [list, all] = await Promise.all([wsList('risk', riskQuery(), WS_PAGES.risks), call('list', { kind: 'risk', f: { register: k.register, tab: 'all' }, limit: 1 })])
    return { registers, list, counts: { ...all.counts, top: all.top ?? all.counts.top } }
  },
  draw(data, args) {
    wsDo(args, { add: () => riskEdit(), ai: riskAi, import: riskImport })
    const { counts } = data
    const k = riskKept()
    const register = data.registers.find((r) => r.id === k.register)
    const none = !(counts.all + (counts.archived ?? 0))
    const tile = (key, icon, tone, words) => wsTile(icon, tone, counts[key], words, k[key], () => riskShow({ ...RISK_CLEAR, tab: 'open', [key]: !k[key] }))
    return h('div', { class: 'wrap' },
      h('div', { class: 'top' }, registerName(register, data.registers), gap(),
        !none && [btn(t('import.short'), riskImport, '', { icon: 'upload', id: 'risk-import' }), btn(t('risk.ai'), riskAi, 'soft', { icon: 'sparkles', id: 'risk-ai' }), btn(t('risk.add'), () => riskEdit(), 'go', { icon: 'plus', id: 'risk-add' })],
        moreBtn(() => [[t('risk.packs'), riskPacks, { icon: 'layers' }], [t('control.list'), () => go('controls'), { icon: 'shield' }], !none && [t('common.csv'), () => saveFile({ what: 'list', kind: 'risk', ...riskQuery(), as: 'csv' }), { icon: 'download' }]])),
      none ? riskEmpty() : [
        h('div', { class: 'tiles' }, wsTile('triangle-alert', '', counts.open, t('risk.tile_open'), k.tab === 'open' && !k.over && !k.review && !k.bare, () => riskShow({ ...RISK_CLEAR, tab: 'open' })), tile('over', 'shield-alert', 'risk', t('risk.over')), tile('review', 'calendar', 'warn', t('risk.review_due')), tile('bare', 'shield', '', t('risk.bare'))),
        h('div', { class: 'cols even' }, riskMatrix(counts.grid), h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('risk.top'))), counts.top?.length ? counts.top.map(riskTopLine) : wsNote(t('risk.top_none')))),
        riskTable(data.list, counts),
      ])
  },
}
function registerName(register, registers) {
  const live = registers.filter((r) => !r.archived); const kept_ = S.registers.filter((r) => r.archived)
  const items = () => [...live.map((r) => [r.title, () => riskShow({ ...RISK_CLEAR, register: r.id }), { icon: r.id === register?.id ? 'check' : 'book-open' }]),
    [t('risk.register_new'), () => registerEdit(), { icon: 'plus' }], register && [t('risk.register_edit'), () => registerEdit(register), { icon: 'pencil' }],
    register && [t('risk.register_archive'), async () => { if (await confirmAsk(t('risk.register_archive'), t('risk.register_archive_body', { title: register.title }), t('common.archive'))) await change('register.archive', { id: register.id, on: true }, { said: t('common.archived'), undo: () => change('register.archive', { id: register.id, on: false }) }) }, { icon: 'archive' }],
    ...kept_.map((r) => [t('risk.register_restore', { title: r.title }), () => change('register.archive', { id: r.id, on: false }, { said: t('common.restored') }), { icon: 'archive-restore' }])]
  const b = h('button', { type: 'button', class: 'named', 'aria-haspopup': 'menu', title: t('risk.register_pick'), onclick: () => menu(b, items()) }, h('span', { class: 'clip' }, register?.title ?? t('nav.risks')), svg('chevron-down', 18))
  return h('h1', {}, b)
}
function registerEdit(r = null) {
  const set = { title: r?.title ?? '', scope: r?.scope ?? '', accept: r?.accept ?? 2, cycle: r?.cycle ?? 6 }
  const title = wsText(set, 'title')
  wsWindow({ title: t(r ? 'risk.register_edit' : 'risk.register_new'), set, go: t('common.save'), body: h('div', { class: 'fields' }, field(t('risk.register_name'), title, { must: true, all: true }), field(t('field.scope'), wsText(set, 'scope'), { all: true, hint: t('risk.scope_hint') }),
    field(t('field.accept'), select(set.accept, [1, 2, 3, 4].map((n) => [n, t(`level.${n}`)]), (v) => { set.accept = Number(v) }), { hint: t('risk.accept_hint') }), field(t('field.cycle'), select(set.cycle, [0, 1, 3, 6, 12].map((n) => [n, riskCycle(n)]), (v) => { set.cycle = Number(v) }))),
  async send() {
    if (!set.title.trim()) return wsNeed(title, t('error.required'))
    const done = await wsSend('register.save', { ...set, ...(r && { id: r.id, rev: r.rev }) }, t('common.saved'), { base: r, take: registerEdit })
    if (done?.record && !r) riskShow({ ...RISK_CLEAR, register: done.record.id })
    return done
  } })
}
const riskEmpty = () => h('div', { class: 'empty', style: 'padding-bottom:16px' }, svg('triangle-alert', 30), h('h2', {}, t('risk.none')), h('p', {}, t('risk.none_body')),
  h('div', { class: 'picks four' }, [['risk-ai', 'sparkles', 'ai', riskAi], ['risk-packs', 'layers', 'pack', riskPacks], ['risk-import', 'table', 'import', riskImport], ['risk-add', 'plus', 'own', () => riskEdit()]].map(([id, icon, key, what]) => h('button', { type: 'button', class: 'pick', id, onclick: what }, h('span', { style: 'color:var(--teal-ink)' }, svg(icon, 22)), h('span', { class: 'strong' }, t(`risk.start_${key}`)), sub(t(`risk.start_${key}_body`))))))
function riskMatrix(grid) {
  const k = riskKept()
  return h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('risk.matrix')), gap(), seg(k.which, [['now', t('risk.now'), { id: 'grid-now' }], ['left', t('risk.left'), { id: 'grid-left' }]], (which) => riskShow({ which, cell: null }), t('risk.matrix'))),
    h('div', { class: 'matrixbox' }, h('div', { class: 'matrix' }, [5, 4, 3, 2, 1].map((l) => [h('span', { class: 'y' }, scaleName('likelihood', l)), [1, 2, 3, 4, 5].map((s) => {
      const n = grid?.[k.which]?.[l - 1]?.[s - 1] ?? 0
      const on = k.cell?.likelihood === l && k.cell?.severity === s
      return h('button', { type: 'button', id: `cell-${l}-${s}`, class: `cell lv${riskLevel(l * s)}${n ? '' : ' none'}`, disabled: !n && !on, 'aria-pressed': on, 'aria-label': t('risk.cell', { l, s, n }), title: t('risk.cell', { l, s, n }), onclick: () => riskShow({ tab: 'open', cell: on ? null : { likelihood: l, severity: s } }) }, n || '')
    })]), h('span'), [1, 2, 3, 4, 5].map((s) => h('span', { class: 'x' }, scaleName('severity', s))))), h('div', { class: 'sub', style: 'margin-top:6px' }, t('risk.axes')))
}
const riskOver = (r) => r.accepted_until ? pill(t('accept.until_short', { date: day(r.accepted_until) }), 'good') : r.over && pill(t('risk.over_short'), 'risk')
const riskTopLine = (r) => h('div', { class: 'line' }, h('span', { class: `pill num lv${r.left?.level ?? 0}`, style: 'min-width:34px;justify-content:center', title: t(`level.${r.left?.level ?? 0}`), 'aria-label': r.left ? `${r.left.score} ${t(`level.${r.left.level}`)}` : t('level.0') }, r.left?.score ?? '–'), h('span', { class: 'what' }, link(r.title, () => go('risk', { id: r.id })), wsSub([r.no, r.place].filter(Boolean).join(' · '))), riskOver(r))
function riskTable(list, counts) {
  const k = riskKept()
  const flag = (key, words) => btn(words, () => riskShow({ [key]: !k[key] }), `small filter${k[key] ? ' on' : ''}`, { 'aria-pressed': !!k[key] })
  const filtered = WS_Q.risks || Object.keys(RISK_CLEAR).some((key) => k[key])
  return [h('div', { id: 'risk-list', style: 'margin-top:18px' }, tabs(k.tab, ['all', 'open', 'draft', 'closed', 'archived'].map((v) => [v, [v === 'all' ? t('common.all') : statusText('risk', v), ' ', h('span', { class: 'num' }, comma(counts[v] ?? 0))]]), (tab) => riskShow({ tab }))),
    h('div', { class: 'filters snug' }, wsSearch('risks', t('risk.search'), 'risk-search'),
      list.options?.categories?.length > 0 && filter(t('field.category'), k.category, list.options.categories.map((v) => [v, v]), (category) => riskShow({ category })), list.options?.places?.length > 0 && filter(t('field.place'), k.place, list.options.places.map((v) => [v, v]), (place) => riskShow({ place })),
      flag('over', t('risk.over_short')), flag('bare', t('risk.bare')), flag('noaction', t('risk.noaction')), flag('review', t('risk.review_due')),
      k.cell && btn(t('risk.cell_on', { l: k.cell.likelihood, s: k.cell.severity }), () => riskShow({ cell: null }), 'small filter on', { icon: 'x' }),
      filtered && link(t('common.clear_filters'), () => { WS_Q.risks = ''; riskShow(RISK_CLEAR) }), gap(), select(k.sort, [['left', t('risk.sort_left')], ['title', t('field.title')], ['next_review', t('risk.next_review')]], (sort) => riskShow({ sort }), { class: 'filter', 'aria-label': t('common.sort') })),
    list.rows.length ? h('div', { class: 'tablebox' }, h('table', {}, h('thead', {}, h('tr', {}, [t('kind.risk'), t('field.place'), t('field.owner'), t('risk.left_level'), t('kind.control'), t('kind.action'), t('risk.next_review')].map((x) => h('th', {}, x)))), h('tbody', {}, list.rows.map(riskRow))))
      : h('div', { class: 'tablebox empty' }, h('p', {}, t('common.no_match'))), wsMore('risks', list)]
}
const riskRow = (r) => h('tr', { 'data-id': `risk-${r.id}` },
  h('td', { class: 'main' }, h('span', { class: 'two' }, link(r.title, () => go('risk', { id: r.id }))), h('span', { class: 'bar sub', style: 'gap:6px' }, [r.no, r.category].filter(Boolean).join(' · '), wsSample(r), r.status !== 'open' && statusPill('risk', r.status))),
  h('td', {}, r.place), h('td', { class: 'nowrap' }, r.owner?.name), h('td', { class: 'nowrap' }, levelPill(r.left), ' ', riskOver(r)),
  h('td', { class: 'nowrap' }, r.controls ? t('risk.n_controls', { n: r.controls }) : h('span', { class: 'sub' }, t('risk.bare'))),
  h('td', { class: 'nowrap' }, r.open_actions ? h('span', { class: r.late_actions ? 'bad' : null }, r.late_actions ? t('risk.n_late', { n: r.late_actions }) : t('risk.n_actions', { n: r.open_actions })) : '–'),
  h('td', { class: 'nowrap num' }, r.status === 'draft' ? btn(t('risk.open'), () => riskOpen(r), 'small') : r.next_review ? h('span', { class: r.review_due ? 'bad' : null }, day(r.next_review)) : '–'))
const riskOpen = (r) => change('risk.move', { id: r.id, rev: r.rev, to: 'open' }, { said: t('risk.opened') })

// ---------- a risk to write ----------
/** Five buttons with the name of the chosen one below. */
function riskScale(which, value, onpick) {
  const box = h('div')
  const draw = () => box.replaceChildren(h('div', { class: 'scale', role: 'group', 'aria-label': t(`${which}.title`) }, [1, 2, 3, 4, 5].map((n) => h('button', { type: 'button', 'aria-pressed': n === value, 'aria-label': `${n} ${scaleName(which, n)}`, title: scaleName(which, n), onclick: () => { value = n === value ? null : n; draw(); onpick(value) } }, n))), wsSub(value ? scaleName(which, value) : t('risk.scale_none')))
  draw()
  return box
}
function riskEdit(r = null, given = {}) {
  const k = riskKept()
  const set = { register: r?.register?.id ?? k.register, title: r?.title ?? '', hazard: r?.hazard ?? '', description: r?.description ?? '', category: r?.category ?? '', place: r?.place ?? '', owner: r?.owner ?? null, likelihood: r?.likelihood ?? null, severity: r?.severity ?? null, target: { likelihood: r?.target?.likelihood ?? null, severity: r?.target?.severity ?? null }, cycle: r?.cycle ?? null, ...given }
  const title = wsText(set, 'title', { placeholder: t('risk.title_hint') })
  const now = h('span'); const target = h('span')
  const draw = () => { now.replaceChildren(levelPill(riskScore(set.likelihood, set.severity))); target.replaceChildren(levelPill(riskScore(set.target.likelihood, set.target.severity))) }
  const pair = (words, of, shown) => h('div', { class: 'all ratebox' }, h('div', { class: 'bar' }, h('span', { class: 'strong' }, words), shown), h('div', { class: 'halves' }, field(t('likelihood.title'), riskScale('likelihood', of.likelihood, (v) => { of.likelihood = v; draw() })), field(t('severity.title'), riskScale('severity', of.severity, (v) => { of.severity = v; draw() }))))
  const registers = S.registers.filter((x) => !x.archived || x.id === set.register)
  draw()
  const save = async (open) => {
    if (!set.title.trim()) return wsNeed(title, t('error.required'))
    if (open && !riskScore(set.likelihood, set.severity)) return t('block.risk_score')
    if (!!set.target.likelihood !== !!set.target.severity) return t('risk.target_half')
    const out = { ...set, target: set.target.likelihood ? set.target : null }
    if (out.cycle == null) delete out.cycle
    const done = await wsSend('risk.save', { ...(r && { id: r.id, rev: r.rev }), set: out, ...(!r && !open && { draft: true }) }, r ? t('common.saved') : null, { base: r, take: (latest) => riskEdit(latest) })
    if (!done?.record || r) return done
    say(t(open ? 'risk.opened' : 'common.saved'), { act: [t('risk.see'), () => go('risk', { id: done.record.id })] })
    riskShow({ ...RISK_CLEAR, register: done.record.register?.id ?? k.register, tab: open ? 'open' : 'draft' })
    return done
  }
  const m = wsWindow({ title: t(r ? 'risk.edit' : 'risk.add'), size: 'mid', set, go: t(r ? 'common.save' : 'risk.save_open'), send: () => save(!r),
    before: r ? [] : [btn(t('risk.save_draft'), async () => { const x = await save(false); if (typeof x === 'string') m.line.textContent = x; else if (x && !x.blocked) m.close(true) }, 'quiet')],
    body: h('div', { class: 'fields' }, field(t('field.title'), title, { must: true, all: true }), field(t('field.hazard'), wsText(set, 'hazard', { placeholder: t('risk.hazard_hint') })), field(t('field.category'), textBox(set.category, S.categories, (v) => { set.category = v }, { label: t('field.category') })),
      field(t('field.place'), textBox(set.place, S.places, (v) => { set.place = v }, { label: t('field.place') })), field(t('field.owner'), personBox(set.owner, (v) => { set.owner = v }, { label: t('field.owner') })), field(t('field.description'), wsText(set, 'description', { area: true }), { all: true }),
      pair(t('risk.now_level'), set, now), pair(t('risk.target_level'), set.target, target),
      field(t('field.cycle'), select(set.cycle ?? '', [...(r ? [] : [['', t('risk.cycle_register')]]), ...[0, 1, 3, 6, 12].map((n) => [n, riskCycle(n)])], (v) => { set.cycle = v === '' ? null : Number(v) })), registers.length > 1 && field(t('kind.register'), select(set.register, registers.map((x) => [x.id, x.title]), (v) => { set.register = Number(v) }))) })
}

// ---------- many risks at once: from the AI, a pack or a table ----------
/** Rows to look over, each with its own switch. Only the chosen ones go in, as drafts. */
function riskDrafts(rows, onchange, byAi) {
  const one = (r) => {
    const level = h('span'); const box = h('div', { class: `draft${r.on ? '' : ' off'}` })
    const show = () => level.replaceChildren(levelPill(riskScore(r.likelihood, r.severity)))
    const scale = (which) => select(r[which] ?? '', [['', t(`${which}.title`)], ...[1, 2, 3, 4, 5].map((n) => [n, `${n} ${scaleName(which, n)}`])], (v) => { r[which] = v ? Number(v) : null; show() }, { 'aria-label': t(`${which}.title`) })
    const controls = h('div', { class: 'stack', style: 'gap:6px;margin-top:8px' })
    const drawControls = () => controls.replaceChildren(...r.controls.map((c, n) => h('div', { class: 'bar', style: 'flex-wrap:nowrap' }, svg('shield', 15), wsText(c, 'name', { 'aria-label': t('kind.control') }), select(c.type, RISK_TYPES.map((v) => [v, t(`control_type.${v}`)]), (v) => { c.type = v }, { style: 'width:112px;flex:none', 'aria-label': t('control.type') }), icoBtn('x', `${t('common.remove')}: ${c.name}`, () => { r.controls.splice(n, 1); drawControls() }))), h('div', {}, btn(t('control.new'), () => { r.controls.push({ name: '', type: 'admin' }); drawControls(); controls.querySelector('.bar:last-of-type input')?.focus() }, 'quiet small', { icon: 'plus' })))
    show(); drawControls()
    box.replaceChildren(...[h('div', { class: 'bar', style: 'flex-wrap:nowrap' }, h('input', { type: 'checkbox', checked: r.on, 'aria-label': t('common.select', { title: r.title }), onchange: (e) => { r.on = e.target.checked; box.classList.toggle('off', !r.on); onchange() } }), wsText(r, 'title', { 'aria-label': t('field.title') }), byAi && pill(t('common.ai'), 'ai'), level),
      h('div', { class: 'fields tight' }, wsText(r, 'hazard', { placeholder: t('field.hazard'), 'aria-label': t('field.hazard') }), textBox(r.category, S.categories, (v) => { r.category = v }, { label: t('field.category'), placeholder: t('field.category') }), scale('likelihood'), scale('severity')), r.why && h('p', { class: 'sub', style: 'margin-top:6px' }, r.why), controls].filter(Boolean))
    return box
  }
  return rows.map(one)
}
/** Sends the rows and says what was left out. */
async function riskPut(rows, register = riskKept().register) {
  if (rows.some((r) => !r.title.trim())) return t('risk.row_title')
  const done = await wsSend('risk.add', { register, rows: rows.map(({ on, why, ...r }) => ({ ...r, controls: (r.controls ?? []).filter((c) => c.name.trim()) })) }, null, { reload: false })
  if (!done || done.blocked) return done
  const same = (done.skipped ?? []).filter((x) => x.why === 'skip.same'); const other = (done.skipped ?? []).filter((x) => x.why !== 'skip.same')
  const left = [same.length > 0 && t('risk.skipped', { n: same.length, titles: same.map((x) => x.title).join(', ') }), other.length > 0 && t('risk.skipped_why', { n: other.length, titles: other.map((x) => `${x.title} (${whyText(x)})`).join(', ') })].filter(Boolean).join(' · ')
  if (!done.n && left) return left
  say([t('risk.added', { n: done.n }), left].filter(Boolean).join(' '), { ms: left ? 9000 : 7000 })
  if (register) riskKept().register = register
  await riskShow({ ...RISK_CLEAR, tab: 'draft' })
  setTimeout(() => byId('risk-list')?.scrollIntoView({ block: 'start' }))
  return done
}
/** The window that takes many drafts. `start(show)` puts in what comes before them. */
function riskMany(title, start, typed = () => false) {
  let rows = []; let first = null
  const changed = () => rows.length > 0 && JSON.stringify(rows) !== first
  const count = () => { const n = rows.filter((r) => r.on).length; m.main.replaceChildren(t('risk.put_drafts', { n })); m.main.disabled = !n; m.main.hidden = !rows.length }
  const box = h('div')
  const m = wsWindow({ title, size: 'wide', go: '', body: box, dirty: () => typed() || changed(), send: () => riskPut(rows.filter((r) => r.on)) })
  m.show = (list, byAi, ...head) => { rows = list.map((r) => ({ hazard: '', description: '', category: '', place: '', controls: [], ...r, on: true })); first = JSON.stringify(rows); box.replaceChildren(...head.flat().filter(Boolean), ...riskDrafts(rows, count, byAi)); count() }
  m.start = () => { rows = []; box.replaceChildren(...start(m)); count() }
  m.again = async () => { if (!changed() || await confirmAsk(t('common.unsaved'), t('common.unsaved_body'), t('common.discard'), true)) m.start() }
  m.start()
  box.querySelector('textarea, input, button')?.focus()
  return m
}
function riskAi() {
  const kept_ = { text: '' }
  riskMany(t('risk.ai'), (m) => {
    const wait = h('div', { 'aria-live': 'polite' })
    const text = wsText(kept_, 'text', { area: true, id: 'words-text', rows: 5, placeholder: t('risk.ai_hint'), 'aria-label': t('risk.ai_label') })
    const ask = () => {
      if (!kept_.text.trim()) { text.focus(); return wait.replaceChildren(h('p', { class: 'badline' }, t('error.nothing'))) }
      wsAsk(wait, 'ai.risks', { text: kept_.text, register: riskKept().register }, t('risk.ai_wait'), (r) => {
        const known = r.known?.length > 0 && strip('', 'circle-check', t('risk.ai_known', { titles: r.known.join(', ') }))
        if (!r.rows.length) return wait.replaceChildren(...[strip('', 'circle-help', t('risk.ai_none'), btn(t('risk.start_own'), () => { m.close(true); riskEdit(null, { description: kept_.text.trim() }) }, 'small')), known].filter(Boolean))
        m.show(r.rows, r.by === 'model', r.by === 'rules' && strip('', 'circle-help', t('risk.ai_rules')), known, h('div', { class: 'bar' }, btn(t('risk.ai_again'), m.again, 'quiet small', { icon: 'chevron-left' })))
      })
    }
    return [h('div', { class: 'stack' }, h('label', { for: 'words-text' }, t('risk.ai_label')), text, h('div', { class: 'bar' }, h('span', { class: 'sub gap' }, t('common.sent_to_ai')), btn(t('risk.ai_go'), ask, 'go', { icon: 'sparkles', id: 'words-read' })), wait)]
  }, () => !!kept_.text.trim())
}
function riskPacks() {
  const pictures = { metal: 'factory', food: 'wheat', store: 'warehouse', repair: 'wrench' }
  riskMany(t('risk.packs'), (m) => {
    const box = h('div', { class: 'picks' }, h('div', { class: 'waiting' }, spin(), t('risk.packs_wait')))
    call('packs').then(({ rows }) => box.replaceChildren(...rows.map((p) => h('button', { type: 'button', class: 'pick', disabled: !p.risks.length, onclick: () => m.show(p.risks, false, h('div', { class: 'bar' }, btn(t('risk.packs_back'), m.again, 'quiet small', { icon: 'chevron-left' }), gap(), h('span', { class: 'strong' }, p.name))) }, h('span', { style: 'color:var(--teal-ink)' }, svg(pictures[p.key] ?? 'layers', 24)), h('span', { class: 'strong' }, p.name), sub(t('risk.n_risks', { n: p.risks.length }))))), (e) => box.replaceChildren(strip('risk', 'circle-alert', errorText(e), btn(t('common.retry'), m.start, 'small'))))
    return [wsNote(t('risk.packs_body')), h('div', { style: 'height:10px' }), box]
  })
}
const IMPORT_FIELDS = ['title', 'hazard', 'description', 'category', 'place', 'likelihood', 'severity', 'controls']
function riskImport() {
  const it = { text: '', register: riskKept().register, sheet: null, map: {}, own: new Set(), args: null, found: null }
  const box = h('div', { class: 'stack' })
  const step = (n) => h('ol', { class: 'bar crumbs' }, ['source', 'match', 'check'].map((k, i) => h('li', { 'aria-current': i === n ? 'step' : null }, `${i + 1} ${t(`import.${k}`)}`)))
  const m = modal({ title: t('import.title'), size: 'wide', body: box, dirty: () => !!(it.sheet || it.text) })
  const wait = h('div', { 'aria-live': 'polite' })
  // A table whose first line is a title has no rows until the line with the names of the columns is chosen.
  const read = (args) => wsAsk(wait, 'sheet.read', args, t('import.reading'), (r) => { if (!r.rows.length && !(r.heads?.length > 1)) return wait.replaceChildren(strip('', 'circle-help', t('import.no_rows'))); it.args = args; it.sheet = r; it.map = { ...r.map }; it.own.clear(); match() })
  const take = async (file) => {
    if (!file) return
    if (!/\.(csv|xlsx|tsv|txt)$/i.test(file.name)) return wait.replaceChildren(strip('risk', 'circle-alert', t('import.kind')))
    if (file.size > 20 * 1024 * 1024) return wait.replaceChildren(strip('risk', 'circle-alert', t('error.file_big')))
    const data = await new Promise((done) => { const f = new FileReader(); f.onload = () => done(f.result); f.onerror = () => done(null); f.readAsDataURL(file) })
    if (data) read({ file: { name: file.name, data } }); else wait.replaceChildren(strip('risk', 'circle-alert', t('error.unread')))
  }
  const source = () => {
    wsStop(wait)
    const input = h('input', { type: 'file', accept: '.csv,.xlsx,.tsv,.txt', hidden: true, onchange: (e) => { take(e.target.files[0]); e.target.value = '' } })
    const drop = h('button', { type: 'button', class: 'dropfile', onclick: () => input.click(), ondragover: (e) => { e.preventDefault(); drop.classList.add('dropping') }, ondragleave: () => drop.classList.remove('dropping'), ondrop: (e) => { e.preventDefault(); drop.classList.remove('dropping'); take(e.dataTransfer.files[0]) } }, svg('upload', 22), h('span', { class: 'strong' }, t('import.file')), sub(t('import.file_hint')))
    const text = wsText(it, 'text', { area: true, maxlength: 400000, rows: 5, placeholder: t('import.paste_hint') })
    m.draw(box); box.replaceChildren(step(0), drop, input, field(t('import.paste'), text), h('div', { class: 'bar' }, btn(t('import.blank'), () => saveFile({ what: 'form', as: 'xlsx' }), 'quiet', { icon: 'file-down' })), wait)
    m.foot(btn(t('common.next'), () => it.text.trim() ? read({ text: it.text }) : text.focus(), 'go', { id: 'modal-go' }))
  }
  const match = () => {
    const { columns, rows, total, head, heads = [], lines, merged } = it.sheet
    wsStop(wait)
    const example = (key) => { const at = it.map[key]; const v = at == null ? '' : String(rows[0]?.[at] ?? '').trim(); return at == null ? sub('–') : h('span', { class: 'clip' }, v || t('import.blank_cell')) }
    const table = h('div', { class: 'matchrows' })
    const draw = () => table.replaceChildren(sub(t('import.field')), sub(t('import.column')), sub(t('import.example')), ...IMPORT_FIELDS.flatMap((key) => {
      const shown = h('span', { class: 'clip' }, example(key))
      return [h('span', { class: key === 'title' ? 'must' : null }, t(`field.${key}`)), select(it.map[key] ?? '', [['', t('import.skip')], ...columns.map((c, n) => [n, c || t('import.nameless', { n: n + 1 })])], (v) => { it.map[key] = v === '' ? null : Number(v); it.own.add(key); shown.replaceChildren(example(key)) }, { 'aria-label': t(`field.${key}`) }), shown]
    }))
    draw()
    const live = S.registers.filter((r) => !r.archived)
    box.replaceChildren(step(1), h('div', { class: 'bar' }, h('span', { class: 'gap' }, t('import.rows', { n: total })), btn(t('import.ai'), () => wsAsk(wait, 'ai.columns', { columns, rows: rows.slice(0, 3) }, t('import.ai_wait'), (r) => { for (const [key, at] of Object.entries(r.map)) if (!it.own.has(key)) it.map[key] = at; draw(); wait.replaceChildren(strip('', r.by === 'model' ? 'sparkles' : 'circle-help', t(r.by === 'model' ? 'import.ai_done' : 'import.ai_rules'))) }), 'soft small', { icon: 'sparkles' })),
      heads.length > 1 ? field(t('import.head'), select(head, heads.map((x) => [x.line, `${t('import.line', { n: x.line })} · ${x.text}`]), (v) => read({ ...it.args, head: Number(v) }), { id: 'import-head' }), { hint: t('import.head_hint') }) : '', merged ? strip('', 'circle-alert', t('import.merged')) : '', !rows.length ? strip('', 'circle-help', t('import.no_rows')) : '',
      total > rows.length && strip('', 'circle-alert', t('import.cut', { n: rows.length })) || '', wait, table, live.length > 1 ? field(t('import.into'), select(it.register, live.map((r) => [r.id, r.title]), (v) => { it.register = Number(v) })) : '')
    m.foot(btn(t('common.previous'), source, 'quiet'), gap(), btn(t('common.next'), () => {
      if (it.map.title == null) return wait.replaceChildren(strip('risk', 'circle-alert', t('import.need_title')))
      wsAsk(wait, 'sheet.check', { columns, rows, map: Object.fromEntries(Object.entries(it.map).filter(([, v]) => v != null)), register: it.register, ...(lines && { lines }) }, t('import.checking'), (r) => { it.found = r; check() })
    }, 'go', { id: 'modal-go', disabled: !rows.length }))
  }
  const check = () => {
    const { good, bad, same } = it.found
    const line = h('p', { class: 'badline gap', role: 'alert' })
    wsStop(wait)
    box.replaceChildren(step(2), h('div', { class: 'bar' }, pill(t('import.good', { n: good.length }), 'good', 'circle-check'), bad.length > 0 && pill(t('import.bad', { n: bad.length }), 'risk', 'circle-alert'), same > 0 && pill(t('import.same', { n: same }))),
      bad.length ? h('section', {}, h('h3', {}, t('import.bad_rows')), h('div', { class: 'scrollbox' }, bad.map((b) => h('div', { class: 'line' }, h('span', { class: 'num strong nowrap' }, t('import.line', { n: b.line })), h('span', { class: 'what' }, whyText(b)))))) : '',
      good.length ? h('section', {}, h('h3', {}, t('import.good_rows')), h('div', { class: 'scrollbox' }, good.map((r) => h('div', { class: 'line' }, h('span', { class: 'what' }, r.title, r.place && wsSub(r.place)), levelPill(riskScore(r.likelihood, r.severity)))))) : strip('', 'circle-help', t('import.nothing')), wsNote(t('import.as_draft')))
    m.foot(btn(t('common.previous'), match, 'quiet'), line, good.length > 0 && btn(t(bad.length ? 'import.go_without' : 'import.go', { n: good.length }), async () => { const r = await riskPut(good, it.register); if (typeof r === 'string') line.textContent = r; else if (r?.blocked) line.textContent = r.blocked.map(whyText).join(' '); else if (r) m.close(true) }, 'go', { id: 'modal-go' }))
  }
  source()
}

// ---------- one risk ----------
let riskTab = 'controls'
SCREENS.risk = {
  nav: 'risks',
  load: ({ id }) => call('get', { kind: 'risk', id }),
  draw(r, args) {
    wsDo(args, { review: () => riskReview(r), accept: () => riskAccept(r), why: () => riskWhy(r), edit: () => riskEdit(r) })
    const act = [r.status === 'draft' && btn(t('risk.open'), () => riskOpen(r), 'go'), r.status === 'open' && btn(t('risk.review'), () => riskReview(r), '', { icon: 'calendar' }), ['closed', 'archived'].includes(r.status) && btn(t(r.status === 'closed' ? 'risk.reopen' : 'common.restore'), () => riskOpen(r), 'go')]
    const move = (to, said) => change('risk.move', { id: r.id, rev: r.rev, to }, { said, undo: (x) => change('risk.move', { id: r.id, rev: x.record.rev, to: r.status }) })
    return h('div', { class: 'wrap' },
      h('div', { class: 'top' }, wsBack('risks'), h('h1', { class: 'clip', title: r.title }, r.title), h('span', { class: 'sub num nowrap' }, r.no), statusPill('risk', r.status), wsSample(r), gap(), act, btn(t('common.edit'), () => riskEdit(r), '', { icon: 'pencil' }),
        moreBtn(() => [r.status === 'open' && [t('risk.close'), () => riskClose(r), { icon: 'circle-check' }], r.status !== 'archived' && [t('common.archive'), () => move('archived', t('common.archived')), { icon: 'archive' }],
          r.status === 'draft' && [t('common.delete'), async () => { if (await confirmAsk(t('risk.delete'), t('risk.delete_body', { title: r.title }), t('common.delete'), true) && await change('risk.delete', { ids: [r.id] }, { said: t('common.deleted'), reload: false })) go('risks') }, { icon: 'trash-2', danger: true }]])),
      r.status === 'draft' && strip('', 'pen-line', t('risk.draft_note')), r.status === 'closed' && strip('good', 'circle-check', t('risk.closed_note', { why: r.closed_why ?? '' })), riskBand(r),
      r.review_due && strip('', 'calendar', t('risk.review_note', { date: day(r.next_review) }), btn(t('risk.review'), () => riskReview(r), 'small')),
      h('div', { class: 'halves rating', style: 'margin-bottom:16px' }, riskRates(r), h('section', { class: 'card' }, r.description && h('p', { class: 'prose', style: 'margin-bottom:10px' }, r.description), wsProps([[t('field.hazard'), r.hazard], [t('field.category'), r.category], [t('field.place'), r.place], [t('field.owner'), personName(r.owner)], [t('kind.register'), r.register?.title], [t('field.accept'), t(`level.${r.accept}`)], [t('field.cycle'), riskCycle(r.cycle)], r.next_review && [t('risk.next_review'), day(r.next_review)]]))),
      tabs(riskTab, [['controls', `${t('field.controls')} ${r.controls.length}`], ['actions', `${t('nav.actions')} ${r.actions.length}`], ['history', t('risk.activity')]], (v) => { riskTab = v; drawAround(drawPage) }),
      riskTab === 'controls' ? riskControls(r) : riskTab === 'actions' ? h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('nav.actions')), gap(), btn(t('risk.action_add'), () => riskAction(r), 'soft small', { icon: 'plus' })), r.actions.length ? wsActions(r.actions) : wsNote(t('risk.actions_none')))
        : h('div', { class: 'halves' }, h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('risk.reviews'))), r.reviews.length ? r.reviews.map((x) => h('div', { class: 'line' }, h('span', { class: 'what' }, t(`risk.result_${x.result}`), x.note && h('p', { class: 'prose' }, x.note), wsSub([day(x.at), x.by?.name ?? x.by].filter(Boolean).join(' · '))))) : wsNote(t('risk.reviews_none'))), h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('common.history'))), historyList('risk', r.id))))
  },
}
const riskAction = (r) => newAction({ title: '', type: 'risk', priority: r.left?.level >= 3 ? 'high' : 'medium', place: r.place, source: { kind: 'risk', id: r.id, title: r.title } }, () => { riskTab = 'actions'; load() })
function riskRates(r) {
  const row = (words, x) => [h('span', { class: 'strong' }, words), x ? h('span', {}, `${x.likelihood} ${scaleName('likelihood', x.likelihood)}`) : h('span', { class: 'sub' }, '–'), x ? h('span', {}, `${x.severity} ${scaleName('severity', x.severity)}`) : h('span', { class: 'sub' }, '–'), h('span', { class: 'num strong' }, x?.score ?? '–'), h('span', {}, x ? pill(t(`level.${x.level}`), `lv${x.level}`) : '')]
  return h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('risk.level')), gap(), r.left && btn(t('risk.why'), () => riskWhy(r), 'quiet small', { icon: 'circle-help', id: 'risk-why' })),
    h('div', { class: 'ratescroll' }, h('div', { class: 'rate' }, ['', t('likelihood.title'), t('severity.title'), t('risk.score'), ''].map((x) => h('span', { class: 'h' }, x)), row(t('risk.now'), r.now?.score ? r.now : null), row(t('risk.left'), r.left), row(t('risk.target'), r.target))))
}
const RISK_WEIGHT = { low: 0.2, mid: 0.5, high: 0.8 }; const RISK_HEALTH = { good: 1, watch: 0.5, failed: 0, unknown: 0 }; const RISK_EVIDENCE = { low: 0.5, mid: 0.75, high: 1 }
const RISK_TYPES = ['remove', 'replace', 'isolate', 'engineer', 'admin', 'ppe']
function riskWhy(r) {
  const p = (n) => percent(Math.round(n * 1e4) / 100)
  const n = (x) => dec(Math.round(x * 1e4) / 1e4)
  const works = r.controls.filter((c) => c.effect > 0)
  modal({ title: t('risk.why'), size: 'mid', body: h('ol', { class: 'whys' },
    h('li', {}, h('h3', {}, t('risk.why_1')), wsNote(t('risk.why_1_body')), r.controls.length ? h('div', { class: 'tablebox' }, h('table', {}, h('thead', {}, h('tr', {}, [t('kind.control'), t('field.weight'), t('field.status'), t('field.evidence'), t('risk.effect')].map((x, i) => h('th', { class: i ? 'r' : null }, x)))), h('tbody', {}, r.controls.map((c) => h('tr', {}, h('td', { class: 'main' }, c.title, (c.state !== 'active' || c.verify === 'none') && wsSub(t(c.state !== 'active' ? 'risk.not_active' : 'risk.not_checked'))), h('td', { class: 'r nowrap' }, wsSub(t(`risk_kind.${c.weight}`)), p(RISK_WEIGHT[c.weight])), h('td', { class: 'r nowrap' }, wsSub(t(`health.${c.health}`)), p(RISK_HEALTH[c.health])), h('td', { class: 'r nowrap' }, wsSub(t(`risk_kind.${c.evidence}`)), p(RISK_EVIDENCE[c.evidence])), h('td', { class: 'r strong num' }, p(c.effect))))))) : h('p', {}, t('risk.why_none'))),
    h('li', {}, h('h3', {}, t('risk.why_2')), wsNote(t('risk.why_2_body')), h('p', { class: 'sum num' }, [r.now.likelihood, ...works.map((c) => `(1 − ${n(c.effect)})`)].join(' × '), ' = ', h('b', {}, n(r.why.exact)))),
    h('li', {}, h('h3', {}, t('risk.why_3')), wsNote(t('risk.why_3_body')), h('p', { class: 'sum num' }, t('risk.why_left', { exact: n(r.why.exact), l: r.left.likelihood, s: r.left.severity }), ' ', levelPill(r.left)))), foot: [btn(t('common.close'), () => OPEN.modal.close(), 'go', { id: 'modal-go' })] })
}
/** Above the accepted level: what can be done, and every step of accepting it. */
function riskBand(r) {
  if (r.status !== 'open') return null
  const a = r.acceptance
  const step = (s, more = {}, said = null) => change('risk.accept', { id: r.id, rev: r.rev, step: s, ...more }, { said })
  const who = a && t('accept.line', { by: a.by?.name ?? a.by ?? '', date: day(a.until), why: a.why ?? '' })
  if (a?.valid) return strip('good', 'shield-check', h('span', {}, h('span', { class: 'strong' }, t('accept.until', { date: day(a.until) })), wsSub(who)), btn(t('accept.withdraw'), () => riskSay(t('accept.withdraw'), t('accept.withdraw_why'), (why) => step('withdraw', { why }, t('accept.withdrawn'))), 'small'))
  if (!r.over) return null
  const over = t('risk.over_note', { level: t(`level.${r.left?.level ?? 0}`), accept: t(`level.${r.accept}`) })
  if (a?.state === 'asked') return strip('', 'clock', h('span', {}, h('span', { class: 'strong' }, t('accept.asked')), wsSub(who)), btn(t('accept.reject'), () => riskSay(t('accept.reject'), t('accept.reject_why'), (why) => step('reject', { why }, t('accept.rejected'))), 'small danger'), btn(t('accept.accept'), async () => { if (await confirmAsk(t('accept.accept'), t('accept.accept_body', { by: a.by?.name ?? a.by ?? '', date: day(a.until) }), t('accept.accept'))) step('accept', {}, t('did.accepted')) }, 'small'))
  const past = a?.state === 'accepted' && (a.until < S.today ? t('accept.ended', { date: day(a.until) }) : t('accept.rose', { from: a.score, to: r.left?.score ?? 0 }))
  return strip('risk', 'shield-alert', h('span', {}, h('span', { class: 'strong' }, over), past && wsSub(past), a?.state === 'rejected' && wsSub(t('accept.was_rejected')), a?.state === 'draft' && wsSub(t('accept.has_draft'))), btn(t('risk.action_add'), () => riskAction(r), 'small'), btn(t(a?.state === 'draft' ? 'accept.go_on' : 'accept.title'), () => riskAccept(r), 'small'))
}
function riskSay(title, words, send, { must = true, danger = true, note = null, extra = null } = {}) {
  const set = wsSet(`${U.at.name}:${U.at.args.id ?? ''}:${title}`, { why: '' }, ['why'])
  const text = wsText(set, 'why', { area: true })
  return wsWindow({ title, set, danger, go: title, body: h('div', { class: 'stack' }, note, field(words, text, { must }), extra), send: () => must && !set.why.trim() ? wsNeed(text, t('error.required')) : send(set.why.trim()) })
}
function riskAccept(r) {
  const a = ['draft', 'rejected'].includes(r.acceptance?.state) ? r.acceptance : {}
  const set = wsSet(`accept:${r.id}`, { why: a.why ?? '', by: typeof a.by === 'string' ? { name: a.by } : a.by ?? null, until: a.until ?? '', note: a.note ?? '' }, ['why', 'note'])
  const min = wsAddDays(S.today, 1)
  const why = wsText(set, 'why', { area: true }); const by = personBox(set.by, (v) => { set.by = v }, { label: t('accept.by') }); const until = h('input', { type: 'date', min, value: set.until, onchange: (e) => { set.until = e.target.value } })
  const save = (step) => {
    if (step === 'ask') {
      if (!set.why.trim()) return wsNeed(why, t('error.required'))
      if (!set.by) return wsNeed(by, t('error.required'))
      if (!set.until) return wsNeed(until, t('error.required'))
    }
    if (set.until && set.until < min) return wsNeed(until, t('error.past'))
    return wsSend('risk.accept', { id: r.id, rev: r.rev, step, ...set }, t(step === 'ask' ? 'accept.sent' : 'common.saved'))
  }
  const m = wsWindow({ title: t('accept.title'), set, go: t('accept.ask'), send: () => save('ask'), before: [btn(t('accept.draft'), async () => { const x = await save('draft'); if (typeof x === 'string') m.line.textContent = x; else if (x?.blocked) m.line.textContent = x.blocked.map(whyText).join(' '); else if (x) { WORDS.delete(`accept:${r.id}`); m.close(true) } }, 'quiet')],
    body: h('div', { class: 'stack' }, h('div', { class: 'bar' }, t('risk.left'), levelPill(r.left)), field(t('accept.why'), why, { must: true, hint: t('accept.why_hint') }), h('div', { class: 'fields' }, field(t('accept.by'), by, { must: true }), field(t('accept.until_field'), until, { must: true, hint: t('accept.until_hint') })), field(t('common.note'), wsText(set, 'note', { area: true }))) })
}
function riskReview(r) {
  const set = wsSet(`review:${r.id}`, { result: 'same', note: '' }, ['note'])
  wsWindow({ title: t('risk.review'), set, go: t('risk.review_go'), body: h('div', { class: 'stack' }, h('div', { class: 'bar' }, t('risk.left'), levelPill(r.left)), field(t('risk.result'), wsOne(set, 'result', ['same', 'changed', 'raised'].map((k) => [k, t(`risk.result_${k}`)]), t('risk.result'))), field(t('common.note'), wsText(set, 'note', { area: true })), r.cycle > 0 && wsNote(t('risk.review_next', { cycle: riskCycle(r.cycle) }))), send: () => wsSend('risk.review', { id: r.id, rev: r.rev, ...set }, t('risk.reviewed')) })
}
const riskClose = (r) => riskSay(t('risk.close'), t('risk.close_why'), (why) => wsSend('risk.move', { id: r.id, rev: r.rev, to: 'closed', why }, t('risk.closed')), { danger: false })

// ---------- controls ----------
/** Puts planned controls into use, one after another: only then do they lower a risk. Stops at the first that fails and says how far it came. */
async function controlUse(rows) {
  if (U.busy) return
  U.busy = true
  let n = 0; let wrong = null
  for (const c of rows) {
    try {
      const now = await call('get', { kind: 'control', id: c.id })
      const r = now.state === 'planned' ? await call('control.save', { id: c.id, rev: now.rev, set: { state: 'active' } }) : { conflict: now }
      wrong = r.conflict ? t('common.changed') : r.blocked ? r.blocked.map(whyText).join(' ') : null
    } catch (e) { wrong = errorText(e) }
    if (wrong) { wrong = t('control.use_failed', { n, title: c.title, why: wrong }); break }
    n++
  }
  U.busy = false
  await load(); say(wrong ?? t('control.used'), wrong ? { error: true, ms: 9000 } : {})
}
function riskControls(r) {
  const planned = r.controls.filter((c) => c.state === 'planned')
  return h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('field.controls')), gap(), btn(t('control.link'), () => controlLink(r), 'quiet small', { icon: 'link' }), btn(t('control.new'), () => controlEdit(null, r), 'soft small', { icon: 'plus' })),
    planned.length > 0 && strip('', 'circle-alert', t('control.planned', { n: planned.length }), btn(t('control.use_all'), () => controlUse(planned), 'small')),
    r.controls.length ? r.controls.map((c) => c.gone ? h('div', { class: 'line' }, h('span', { class: 'what sub' }, c.title), pill(t('common.source_gone', { kind: t('kind.control') }))) : h('div', { class: 'line', 'data-id': `control-${c.id}` }, healthPill(c.health), h('span', { class: 'what' }, link(c.title, () => go('control', { id: c.id })), c.key && [' ', pill(t('control.key'), 'warn')], wsSub([t(`control_type.${c.type}`), t(`risk_kind.${c.side}`), t('control.weight_is', { weight: t(`risk_kind.${c.weight}`) }), c.state !== 'active' && statusText('control', c.state), c.last_check ? t('control.last', { date: day(c.last_check) }) : t('control.last_none')].filter(Boolean).join(' · '))),
      h('span', { class: 'num sub nowrap' }, t('control.effect', { p: percent(Math.round(c.effect * 1e4) / 100) })), c.state === 'planned' ? btn(t('control.use'), () => controlUse([c]), 'soft small') : btn(t('control.check'), () => controlCheck(c), 'small'), moreBtn(() => [[t('control.link_edit'), () => controlLink(r, c), { icon: 'sliders-horizontal' }], [t('control.unlink'), () => change('risk.link', { id: r.id, control: c.id, off: true }, { said: t('did.unlinked'), undo: () => change('risk.link', { id: r.id, control: c.id, set: { side: c.side, key: c.key, weight: c.weight } }) }), { icon: 'unlink' }]]))) : wsNote(t('control.none_here')))
}
const controlLinkFields = (set) => h('div', { class: 'fields' }, field(t('control.side'), wsOne(set, 'side', ['prevent', 'limit'].map((k) => [k, t(`risk_kind.${k}`)]), t('control.side'))), field(t('field.weight'), wsOne(set, 'weight', ['low', 'mid', 'high'].map((k) => [k, t(`risk_kind.${k}`)]), t('field.weight')), { hint: t('control.weight_hint') }), h('div', { class: 'all' }, checkbox(t('control.key_hint'), set.key, (v) => { set.key = v })))
function controlLink(r, c = null) {
  const set = { control: c ? { id: c.id, title: c.title } : null, side: c?.side ?? 'prevent', key: c?.key ?? false, weight: c?.weight ?? 'mid' }
  const pick = !c && suggestBox({ label: t('kind.control'), placeholder: t('control.search'), find: async (q) => (await wsFind('control')(q)).filter((x) => !r.controls.some((y) => y.id === x.id)).slice(0, 8).map((x) => ({ words: x.title, sub: t(`health.${x.health}`), value: { id: x.id, title: x.title } })), onpick: (v) => { set.control = v }, oninput: () => { set.control = null } })
  wsWindow({ title: t(c ? 'control.link_edit' : 'control.link'), set, go: t(c ? 'common.save' : 'control.link_go'), body: h('div', { class: 'stack' }, c ? h('p', { class: 'strong' }, c.title) : field(t('kind.control'), pick, { must: true }), controlLinkFields(set)),
    before: c ? [] : [btn(t('control.new'), () => { OPEN.modal.close(true); controlEdit(null, r) }, 'quiet', { icon: 'plus' })],
    send: () => !set.control ? wsNeed(pick, t('control.pick_one')) : wsSend('risk.link', { id: r.id, control: set.control.id, set: { side: set.side, key: set.key, weight: set.weight } }, c ? t('common.saved') : t('did.linked')) })
}
function controlEdit(c = null, risk = null) {
  const set = { title: c?.title ?? '', description: c?.description ?? '', owner: c?.owner ?? null, type: c?.type ?? 'engineer', state: c?.state ?? 'active', verify: c?.verify ?? 'direct', checklist: c?.checklist?.id ?? null, every: c?.every ?? 30, evidence: c?.evidence ?? 'mid', pass: c?.pass ?? 90, part: c?.part ?? 70 }
  const how = { side: 'prevent', key: false, weight: 'mid' }
  const title = wsText(set, 'title')
  const number = (key, words) => field(words, h('input', { type: 'number', min: 0, max: key === 'every' ? 3650 : 100, value: set[key], oninput: (e) => { set[key] = e.target.value === '' ? null : Number(e.target.value) } }))
  const more = h('div', { class: 'fields all' })
  const draw = () => more.replaceChildren(...[set.verify === 'checklist' && [field(t('kind.checklist'), select(set.checklist ?? '', [['', t('control.checklist_pick')], ...S.checklists.map((x) => [x.id, x.name])], (v) => { set.checklist = v ? Number(v) : null }), { must: true, hint: t('control.checklist_hint') }), number('pass', t('control.pass')), number('part', t('control.part'))], set.verify !== 'none' && number('every', t('control.every'))].flat().filter(Boolean))
  draw()
  const one = (key, options, group, change_ = () => {}) => select(set[key], options.map((k) => [k, group(k)]), (v) => { set[key] = v; change_() })
  wsWindow({ title: t(c ? 'control.edit' : 'control.new'), size: 'mid', set, go: t('common.save'), body: h('div', { class: 'fields' }, field(t('field.title'), title, { must: true, all: true }), field(t('field.description'), wsText(set, 'description', { area: true }), { all: true }),
    field(t('control.type'), one('type', RISK_TYPES, (k) => t(`control_type.${k}`))), field(t('field.state'), one('state', ['planned', 'active', 'stopped'], (k) => statusText('control', k))), field(t('field.owner'), personBox(set.owner, (v) => { set.owner = v }, { label: t('field.owner') })),
    field(t('field.verify'), one('verify', ['direct', 'checklist', 'document', 'none'], (k) => t(`verify.${k}`), draw), { hint: t('control.verify_hint') }), field(t('field.evidence'), one('evidence', ['low', 'mid', 'high'], (k) => t(`control.evidence_${k}`))), more, risk && h('div', { class: 'all ratebox' }, h('p', { class: 'strong', style: 'margin-bottom:8px' }, t('control.in_risk')), controlLinkFields(how))),
  async send() {
    if (!set.title.trim()) return wsNeed(title, t('error.required'))
    if (set.verify === 'checklist' && !set.checklist) return t('control.checklist_pick')
    if (set.verify === 'checklist' && !(set.part < set.pass)) return t('control.part_less')
    if ([set.every, set.pass, set.part].some((n) => n == null || !Number.isInteger(n) || n < 0)) return t('error.number')
    return wsSend('control.save', { ...(c && { id: c.id, rev: c.rev }), set, ...(risk && { risk: risk.id, link: how }) }, t('common.saved'), { base: c, take: (latest) => controlEdit(latest) })
  } })
}
function controlCheck(c) {
  const set = { result: null, date: S.today, by: S.me, note: '' }
  const date = h('input', { type: 'date', max: S.today, value: set.date, onchange: (e) => { set.date = e.target.value } })
  wsWindow({ title: t('control.check'), set, go: t('control.check_go'), body: h('div', { class: 'stack' }, h('p', { class: 'strong' }, c.title), field(t('control.result'), wsOne(set, 'result', ['pass', 'part', 'fail'].map((k) => [k, t(`control.result_${k}`)]), t('control.result')), { must: true }), h('div', { class: 'fields' }, field(t('control.date'), date), field(t('control.by'), personBox(set.by, (v) => { set.by = v }, { label: t('control.by') }))), field(t('common.note'), wsText(set, 'note', { area: true }))),
    send: () => !set.result ? t('control.result_pick') : !set.date || set.date > S.today ? wsNeed(date, t('error.future')) : wsSend('control.check', { id: c.id, ...set }, t('did.checked')) })
}
async function controlDelete(c) {
  if (await confirmAsk(t('control.delete'), t('control.delete_body', { title: c.title, n: c.risks?.length ?? c.risks ?? 0 }), t('common.delete'), true) && await change('control.delete', { ids: [c.id] }, { said: t('common.deleted'), reload: false })) go('controls')
}
const controlKept = () => kept('controls', { health: '', type: '', state: '' })
const controlShow = (set) => { Object.assign(controlKept(), set); keep('controls'); WS_PAGES.controls = 1; load() }
SCREENS.controls = {
  nav: 'risks',
  load: () => wsList('control', { f: controlKept(), q: WS_Q.controls ?? '', sort: 'title' }, WS_PAGES.controls),
  draw(list) {
    const k = controlKept()
    const filtered = WS_Q.controls || k.health || k.type || k.state
    return h('div', { class: 'wrap' }, h('div', { class: 'top' }, wsBack('risks'), h('h1', {}, t('control.list')), gap(), btn(t('control.new'), () => controlEdit(), 'go', { icon: 'plus' })),
      h('div', { class: 'filters' }, wsSearch('controls', t('control.search'), 'control-search'), filter(t('field.status'), k.health, ['good', 'watch', 'failed', 'unknown'].map((v) => [v, t(`health.${v}`)]), (health) => controlShow({ health })), filter(t('control.type'), k.type, RISK_TYPES.map((v) => [v, t(`control_type.${v}`)]), (type) => controlShow({ type })), filter(t('control.state'), k.state, ['planned', 'active', 'stopped'].map((v) => [v, statusText('control', v)]), (state) => controlShow({ state })), filtered && link(t('common.clear_filters'), () => { WS_Q.controls = ''; controlShow({ health: '', type: '', state: '' }) })),
      list.rows.length ? h('div', { class: 'tablebox' }, h('table', {}, h('thead', {}, h('tr', {}, [t('kind.control'), t('field.status'), t('control.state'), t('field.owner'), t('kind.risk'), t('control.next')].map((x) => h('th', {}, x)))), h('tbody', {}, list.rows.map((c) => h('tr', { 'data-id': `control-${c.id}` }, h('td', { class: 'main' }, link(c.title, () => go('control', { id: c.id })), h('span', { class: 'bar sub', style: 'gap:6px' }, t(`control_type.${c.type}`), wsSample(c))), h('td', {}, healthPill(c.health)), h('td', { class: 'nowrap' }, statusText('control', c.state)), h('td', { class: 'nowrap' }, c.owner?.name), h('td', { class: 'nowrap' }, t('risk.n_risks', { n: c.risks?.length ?? c.risks ?? 0 })), h('td', { class: `num nowrap${c.next_check && c.next_check < S.today ? ' bad' : ''}` }, c.next_check ? day(c.next_check) : '–'))))))
        : h('div', { class: 'tablebox empty' }, h('p', {}, filtered ? t('common.no_match') : t('control.none')), !filtered && btn(t('control.new'), () => controlEdit(), 'soft', { icon: 'plus' })), wsMore('controls', list))
  },
}
SCREENS.control = {
  nav: 'risks',
  load: ({ id }) => call('get', { kind: 'control', id }),
  draw(c, args) {
    wsDo(args, { check: () => controlCheck(c) })
    return h('div', { class: 'wrap' }, h('div', { class: 'top' }, wsBack('controls'), h('h1', { class: 'clip', title: c.title }, c.title), healthPill(c.health), wsSample(c), gap(), c.state === 'planned' && btn(t('control.use'), () => controlUse([c]), 'soft'), c.verify === 'checklist' && c.checklist && btn(t('control.inspect'), async () => { const r = await change('inspection.start', { checklist: c.checklist.id, control: c.id }, { reload: false }); if (r?.record) go('inspection', { id: r.record.id }) }, '', { icon: 'clipboard-check' }), btn(t('control.check'), () => controlCheck(c), 'go', { icon: 'check' }), btn(t('common.edit'), () => controlEdit(c), '', { icon: 'pencil' }), moreBtn(() => [[t('common.delete'), () => controlDelete(c), { icon: 'trash-2', danger: true }]])),
      h('div', { class: 'halves' }, h('div', { class: 'stack' }, h('section', { class: 'card' }, c.description && h('p', { class: 'prose', style: 'margin-bottom:10px' }, c.description), wsProps([[t('control.type'), t(`control_type.${c.type}`)], [t('field.state'), statusText('control', c.state)], [t('field.owner'), personName(c.owner)], [t('field.verify'), t(`verify.${c.verify}`)], c.checklist && [t('kind.checklist'), c.checklist.title], c.verify === 'checklist' && [t('control.pass_line'), t('control.pass_words', { pass: c.pass, part: c.part })], [t('field.evidence'), t(`control.evidence_${c.evidence}`)], c.verify !== 'none' && [t('field.every'), t('control.days', { n: c.every ?? 0 })], c.next_check && [t('control.next'), day(c.next_check)]])),
        h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('control.risks'))), c.risks.length ? c.risks.map((r) => h('div', { class: 'line' }, h('span', { class: 'what' }, link(r.title, () => go('risk', { id: r.id })), wsSub(r.no)))) : wsNote(t('control.risks_none')))),
      h('div', { class: 'stack' }, h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('control.checks'))), c.checks.length ? c.checks.map((k) => h('div', { class: 'line' }, pill(t(`control.result_${k.result}`), { pass: 'good', part: 'warn', fail: 'risk' }[k.result]), h('span', { class: 'what' }, k.note && h('span', { class: 'prose' }, k.note), wsSub([day(k.date), k.by?.name].filter(Boolean).join(' · '))), k.inspection && link(t('control.see_inspection'), () => go('inspection', { id: k.inspection.id ?? k.inspection })))) : wsNote(t('control.last_none'))), h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('common.history'))), historyList('control', c.id)))))
  },
}
