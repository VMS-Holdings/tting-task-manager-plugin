// The one screen: the tabs over the sections, the first tab, and the app's messages.
const app = (() => {
  const { t } = scope('shell')
  const S = { tab: 'todo', today: false, active: true, q: '', asking: '', asked: '' }
  const TABS = ['todo', 'now', 'voc', 'agents', 'why', 'act', 'doc', 'data']
  const SHOWS = { todo: ['cx'], now: ['board', 'alert', 'docs', 'cx'], voc: ['cx'], agents: ['cx'], why: ['board'], act: ['alert', 'assist', 'docs', 'cx'], doc: ['docs'], data: ['data', 'cx'] }
  const shows = (section) => S.today ? section === 'board' : SHOWS[S.tab].includes(section)

  // ---------- drawing ----------
  let waitingDraw = false
  /** Redraws when `section` is on the screen. A half-typed Korean or Japanese syllable is never interrupted. */
  async function render(section) {
    if (waitingDraw || section && !shows(section)) return
    waitingDraw = !!TYPED.composing
    while (TYPED.composing) await TYPED.composing
    waitingDraw = false
    draw()
  }

  function bar(v) {
    const label = (k) => k === 'act' && alerts.S.fresh.length ? [t('tab_act'), count(alerts.S.fresh.length)] : k === 'todo' && cx.replies() ? [t('tab_todo'), count(cx.replies())] : t('tab_' + k)
    return h('div', { class: 'bar' },
      h('div', { class: 'tabs', role: 'tablist' }, TABS.map((k) => h('button', { type: 'button', role: 'tab', class: 'tab' + (S.tab === k ? ' on' : ''), 'aria-selected': String(S.tab === k), onclick: () => open(k) }, label(k)))),
      v.actions?.some(Boolean) ? h('div', { class: 'r' }, v.actions) : null)
  }
  function top(v) {
    const left = v.lead ?? (v.subs ? seg(v.sub, v.subs, (k) => open(S.tab, k)) : null)
    if (!left && !v.tools) return null
    return h('div', { class: 'toolbar' }, h('div', { class: 'row grow' }, left), v.tools ? h('div', { class: 'row wrap end' }, v.tools) : null)
  }
  function paint() {
    const root = byId('app')
    if (S.today) root.replaceChildren(h('main', {}, board.viewToday()))
    else {
      const v = { todo: cx.viewInbox, now: viewNow, voc: cx.viewVoc, agents: cx.viewAgents, why: board.viewWhy, act: () => alerts.S.rules && alerts.S.ov ? alerts.viewRulesTab() : assist.view(), doc: docs.view, data: data.view }[S.tab]()
      root.replaceChildren(...[bar(v), h('main', {}, top(v), v.body), v.over].flat(Infinity).filter(Boolean))
      tellPlace()
    }
    requestAnimationFrame(board.drawCharts)
  }
  const draw = () => drawAround(paint)

  // ---------- moving between tabs ----------
  const FIRST = { agents: 'people', why: 'analysis', act: 'alerts', doc: 'ask', data: 'connect' }
  const at = { ...FIRST }
  let turns = 0, begun = false
  function open(tab, sub) {
    const moved = S.tab !== tab
    turns++
    S.tab = tab
    if (sub) at[tab] = sub
    if (tab === 'act') alerts.S.rules = false
    if (moved) window.scrollTo(0, 0)
    if (tab === 'now') { board.S.tab = 'board'; board.S.explain = null }
    if (tab === 'why') board.open(at.why)
    if (tab === 'agents') cx.openAgents(at.agents)
    if (tab === 'act') assist.open(at.act)
    if (tab === 'doc') docs.open(at.doc)
    if (tab === 'data') data.open(at.data)
    draw()
    if (moved || tab === 'agents' || tab === 'data') return load()
  }
  /** Reads what the open tab shows. `quiet`: a tool changed something, so what is open over it is read again too, and nothing is drawn. */
  async function load(quiet) {
    begun = true
    if (S.today) return board.loadToday(quiet)
    const metrics = () => board.S.ov ? null : board.refresh(quiet)
    if (S.tab === 'todo') await cx.refreshInbox(quiet)
    if (S.tab === 'now') await Promise.all([board.refresh(quiet), alerts.refresh(quiet), docs.refresh(quiet), cx.refreshNow(quiet)])
    if (S.tab === 'voc') await Promise.all([metrics(), cx.refreshVoc(quiet)])
    if (S.tab === 'agents') await Promise.all([metrics(), cx.refreshAgents(quiet)])
    if (S.tab === 'why') await board.refresh(quiet)
    if (S.tab === 'act') { await Promise.all([alerts.refresh(quiet), docs.S.ov && !quiet ? null : docs.refresh(quiet), cx.refreshTasks(quiet)]); await assist.refresh(quiet) }
    if (S.tab === 'doc') await docs.refresh(quiet)
    if (S.tab === 'data') await Promise.all([data.refresh(quiet), ['connect', 'template'].includes(at.data) ? cx.refreshData(at.data, quiet) : null])
    if (quiet) await cx.refreshOpen()
  }

  // ---------- places ----------
  const SUBS = { agents: ['people', 'staffing', 'qa'], why: ['analysis', 'records'], act: ['alerts', 'tasks', 'repeat', 'ideas'], doc: ['ask', 'kms'], data: ['connect', 'template', 'sources', 'ontology', 'ai', 'metrics', 'approvals'] }
  const subOf = () => ({ agents: cx.S.agTab, why: board.S.tab, act: assist.S.tab, doc: docs.S.tab, data: data.S.tab })[S.tab]
  const inside = () => ({ now: board, why: board, act: S.tab === 'act' && subOf() === 'tasks' ? cx : assist, doc: docs, data })[S.tab] ?? cx
  /** The tab, its sub tab unless it is the first one, and what is open there. */
  function placeOf() {
    const sub = subOf(), part = S.tab === 'act' && alerts.S.rules && alerts.S.ov ? alerts : inside()
    return [S.tab, sub !== FIRST[S.tab] && sub, ...part.place()].filter(Boolean).join('/')
  }
  let leading = 0
  function tellPlace() {
    if (leading || S.today) return
    const place = placeOf()
    // A question that was sent takes the place of its blank form.
    markPlace(place, place.startsWith(PLACE.at + '-'))
  }
  /** One press that takes more than one step: only where it ends is a place. */
  async function step(fn) {
    leading++
    try { await fn() } finally { leading--; tellPlace() }
  }
  /** What lies over the screen closes first, as with Esc. */
  function closeOver() {
    board.S.pop = board.S.explain = assist.S.pop = assist.S.dEdit = data.S.drawer = cx.S.peek = null
    if (data.S.adding) data.closeSource()
  }
  async function goTo(place) {
    const [name, ...rest] = place.split('/'), known = TABS.includes(name)
    const tab = known ? name : 'todo', parts = known ? rest : []
    const sub = SUBS[tab]?.includes(parts[0]) ? parts.shift() : FIRST[tab]
    leading++
    try {
      // A box saves its text when it is left.
      document.activeElement?.blur()
      closeOver()
      if (!itemIn(parts, 'ticket')) cx.S.drawer = null
      const read = S.tab !== tab || sub && sub !== subOf() ? open(tab, sub) : begun ? null : (draw(), load())
      const mine = ++turns
      const needs = { now: board.S.ov, why: board.S.ov, act: alerts.S.ov && assist.S.ov, doc: docs.S.ov, data: data.S.ov }
      if (tab in needs && !needs[tab]) await (read ?? load())
      if (mine !== turns) return
      const rules = tab === 'act' && parts[0] === 'rules', answer = docs.S.answer
      if (tab === 'act') alerts.S.rules = rules
      await (rules ? alerts : inside()).lead(parts)
      // The overview shows the same answer.
      if (answer && !docs.S.answer && answer.question === S.asked) S.asked = ''
    } finally {
      leading--
      draw()
    }
  }
  onPlace(goTo)

  // ---------- the first tab ----------
  const hasMetrics = () => !!board.S.ov?.metrics.length
  const hasDocs = () => !!docs.S.ov?.scopes.length
  async function ask(e) {
    e.preventDefault()
    const q = S.q.trim()
    if (!q || S.asking) return
    S.asking = q
    S.asked = ''
    board.S.ask = null
    draw()
    await Promise.all([hasMetrics() ? board.ask(q) : null, hasDocs() ? docs.ask(q) : null])
    S.asking = ''
    S.asked = q
    draw()
  }
  function viewAnswer() {
    const q = S.asking || S.asked
    if (!q) return null
    const metric = board.askView()
    const doc = !docs.S.asking && docs.S.answer?.question === q && docs.S.answer.found ? docs.answerBody(docs.S.answer) : null
    const failed = board.S.ask?.error
    return h('div', { class: 'card stack g12 mt12' },
      h('div', { class: 'between' }, h('span', { class: 'meta ellipsis' }, q), S.asking ? null : btn('ghost sm', t('close'), () => { S.asked = ''; S.q = ''; board.S.ask = null; draw() })),
      metric, doc,
      S.asking ? h('div', { class: 'row meta' }, dot('warn'), t('asking'))
        : metric || doc ? null
        : h('div', {}, h('div', { class: 'b' }, failed ? t('ask_failed') : t('ask_none')), h('div', { class: 'meta mt4' }, failed ? t('ask_failed_hint') : hasDocs() ? t('ask_none_hint') : t('ask_none_docs'))))
  }
  function viewToCheck() {
    const list = alerts.S.fresh
    if (!list.length) return null
    const show = (a, start) => step(() => { open('act', 'alerts'); assist.pick(a.id, start) })
    return [sec(t('to_check'), list.length, list.length > 4 ? btn('ghost sm', t('see_all'), () => open('act', 'alerts')) : null),
      h('div', { class: 'list' }, list.slice(0, 4).map((a) => h('div', { class: 'li', 'data-id': a.id }, dot('danger', t('new_alert')),
        h('div', { class: 'grow' }, h('span', { class: 'b' }, a.title), ' ', h('span', { class: 'muted' }, alerts.watches(a.kind) ? a.text : a.summary[0] ?? '')),
        h('span', { class: 'meta num', style: 'flex:none' }, when(a.at, a.timezone)),
        alerts.watches(a.kind) ? btn('outline sm', t('see_actions'), () => show(a, true), { 'aria-label': `${t('see_actions')} ${a.title}` }) : btn('outline sm', t('see'), () => show(a, false), { 'aria-label': `${t('see')} ${a.title}` }))))]
  }
  function viewNow() {
    if (!board.S.ov) return { body: loading() }
    if (board.S.edit) return { actions: board.boardActions(), body: board.viewBoard() }
    const canAsk = hasMetrics() || hasDocs()
    return {
      actions: board.boardActions(),
      lead: canAsk ? h('form', { class: 'row grow', onsubmit: ask }, input(S.q, (v) => { S.q = v }, { class: 'askbox', id: 'ask', placeholder: hasDocs() ? t('ask_both') : t('ask_metrics'), 'aria-label': t('ask_both') })) : null,
      tools: hasMetrics() || cx.S.ov?.tickets ? board.periodBar(() => { board.loadBoard(); cx.refreshNow() }) : null,
      body: [viewAnswer(), viewToCheck(), cx.viewNowTop(), hasMetrics() ? board.viewBoard() : board.noMetrics()],
      over: board.S.explain ? board.viewExplain() : null,
    }
  }

  // ---------- the app's messages ----------
  /** `alert:<id>` opens that alert; a tab's name opens the tab. */
  function useRoute(route) {
    // The app has opened this by itself: what it shows takes the place of where the app stands.
    const openRoute = (fn) => { PLACE.led = true; step(fn); return true }
    const tab = String((typeof route === 'object' ? route?.tab : new URLSearchParams(String(route || '').split('?')[1] || '').get('tab')) || '')
    if (tab.startsWith('alert:')) return openRoute(() => { open('act', 'alerts'); assist.pick(tab.slice(6)) })
    if (TABS.includes(tab)) return openRoute(() => { open(tab) })
    return false
  }
  function takeFiles(items) {
    const table = (f) => /\.(csv|tsv|xlsx|xlsm|xls|ods)$/i.test(f.name)
    if (S.tab === 'data' || (S.tab !== 'doc' && table(items[0]))) {
      if (S.tab !== 'data') open('data', 'sources')
      data.useFile(items[0])
    } else docs.useFiles(items)
  }
  const typing = () => ['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement?.tagName)
  const sections = () => ({ todo: [cx], now: [board, docs, cx], voc: [cx], agents: [cx], why: [board], act: [alerts, assist, cx], doc: [docs], data: [data, cx] })[S.tab]
  /** What time alone does not read again. What a tool changed is read at once, around what the person is doing. */
  const held = () => typing() || cx.editing() || board.editing() || assist.editing() || docs.editing() || alerts.S.edit || data.S.drawer || data.S.adding || data.S.objEdit || data.S.mDraft && S.tab === 'data' || S.asking
  const refreshQuietly = () => { if (S.active && !held()) refresh() }

  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !TYPED.composing && !S.today) for (const s of sections()) s.escape?.() })
  setInterval(() => { if (S.active && !typing() && (S.tab === 'data' && data.busy() || S.tab === 'doc' && docs.busy())) refresh() }, 2500)
  setInterval(refreshQuietly, 60000)

  start({
    init(m) {
      S.today = !!m.view
      S.active = m.active !== false
      document.body.classList.toggle('today', S.today)
      byId('app').hidden = false
      placeFrom(m)
      if (S.today || !leading && !useRoute(m.route)) { draw(); load() }
    },
    async reload() {
      // Each section says itself what it could not read.
      await load(true).catch(console.error)
      return paint
    },
    route(m) { if (!useRoute(m.route)) placeFrom(m) },
    theme() { requestAnimationFrame(board.redrawAll) },
    files(m) { if (m.items?.length) takeFiles(m.items) },
    tick: refreshQuietly,
    active(m) { S.active = m.active !== false; refreshQuietly() },
  })

  return { render, open, step, shows, tab: () => S.tab }
})()
