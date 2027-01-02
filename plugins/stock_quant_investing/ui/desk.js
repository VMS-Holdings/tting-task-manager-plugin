// The investors, House trades and paper account tabs. Loaded before `main.js`, whose helpers it calls later.
const desk = (() => {
  const TABS = ['report', 'investors', 'house', 'plan']
  const CURRENCIES = ['USD', 'KRW', 'JPY', 'CNY', 'EUR', 'BRL']
  const FEW = 15
  const POLL_MS = 2000

  let tab = 'report'
  const people = { list: null, contact: null, editing: false, email: null, find: '', found: null, cik: null, view: null, error: '', busy: false, all: false, contactError: '' }
  const house = { data: null, lang: '', find: '', followed: false, open: new Map(), poll: null, typed: null, asked: 0 }
  const plan = { account: null, poll: null, again: false, terms: null, form: null, preview: null, args: null, error: '', busy: false, turn: 0, side: 'buy', hand: { ticker: '', amount: '' }, stop: null, handError: '', stopped: new Map(), historyOpen: false }

  const box = (id) => document.getElementById('tab-' + id)
  const share = (v) => (v == null ? '-' : nf(v, 1) + '%')
  const flat = (v) => (Math.abs(v) < 0.005 ? 0 : v)
  const units = (v) => (v == null ? '-' : new Intl.NumberFormat(lang, { maximumFractionDigits: v < 100 ? 3 : 0 }).format(v))
  const stockName = (name, ticker) => el('div', { class: 'name wide-name' }, el('b', { title: name, text: name }), el('small', { text: ticker || '-' }))
  const person = (p) => (p.id ? t('investor.' + p.id) : p.name)
  const seg = (options, on, pick) => el('div', { class: 'seg', role: 'group' }, ...options.map(([v, label]) =>
    el('button', { type: 'button', class: v === on ? 'on' : '', 'aria-pressed': v === on, 'data-id': String(v), text: label, onclick: () => pick(v) })))
  const table = (heads, rows) => el('div', { class: 'scroll' }, el('table', {},
    el('thead', {}, el('tr', {}, ...heads.map(([label, cls]) => el('th', { class: cls, text: label })))), el('tbody', {}, ...rows)))
  const problem = (text) => (text ? el('p', { class: 'error', role: 'alert', text }) : null)

  const draw = (id, ...children) => drawAround(() => put(id, children))

  function render() {
    put('tabs', TABS.map((id) =>
      el('button', { type: 'button', role: 'tab', 'data-id': id, 'aria-controls': 'tab-' + id, class: id === tab ? 'on' : '', 'aria-selected': id === tab, text: t('tab.' + id), onclick: () => show(id) })))
    for (const id of TABS) box(id).hidden = id !== tab
    if (people.list) renderPeople()
    if (house.data || house.unread) renderHouse()
    if (plan.account || plan.failed) renderPlan()
    marked()
  }

  function show(id) {
    tab = id
    render()
    if (id === 'house') loadHouse()
    if (id === 'plan') loadPlan()
    if (id === 'investors') {
      if (!people.list) return loadPeople()
      openFirst()
    }
  }

  /** The tab, in it the investor that is open, and `contact` over it. The first one, which opens by itself, belongs to the tab. Null: the reports. */
  function place() {
    if (tab === 'report') return null
    if (tab !== 'investors' || !people.contact) return [tab]
    return [tab, people.cik !== people.list[0].cik && people.cik, people.editing && 'contact']
  }
  function lead(id, ...inside) {
    if (id === 'investors') {
      const cik = inside.find((x) => /^\d+$/.test(x)) ?? null
      people.editing = inside.at(-1) === 'contact'
      if (!people.list || !people.contact) people.cik = cik
      else if (people.cik !== (cik ?? people.list[0].cik)) pick(cik ?? people.list[0].cik)
    }
    return show(TABS.includes(id) ? id : TABS[0])
  }

  /** Reads the tab that is open. The answer puts it on the screen, unless the person has changed something meanwhile. */
  async function read() {
    const nothing = () => {}
    if (tab === 'investors' && people.list) {
      const r = await call('investors')
      return () => { people.list = r.investors; people.contact = r.contact }
    }
    if (tab === 'house') return readHouse()
    if (tab !== 'plan') return nothing
    const turn = plan.turn
    try {
      const a = await call('account')
      return () => { if (!people.list) return loadPlan(); if (missed(turn)) return; setAccount(a); whilePricing(a) }
    } catch (err) { return () => { if (!missed(turn)) lost(err) } }
  }

  // Investors

  async function loadPeople() {
    try {
      const r = await call('investors')
      people.list = r.investors
      people.contact = r.contact
    } catch (err) { put('tab-investors', problem(errorText(err))); return }
    renderPeople()
    openFirst()
  }

  /** The first investor, or the one the app asked for, opens by itself. */
  function openFirst() {
    if (people.contact && !people.view && !people.busy && !people.error) pick(people.cik ?? people.list[0].cik)
  }

  async function pick(cik) {
    Object.assign(people, { cik, view: null, error: '', busy: true, all: false })
    renderPeople()
    try {
      const view = await call('investor', { cik })
      if (people.cik !== cik) return
      people.view = view
      if (!people.list.some((p) => p.cik === cik)) people.list = (await call('investors')).investors
    } catch (err) {
      if (people.cik !== cik) return
      people.error = errorText(err)
    }
    people.busy = false
    renderPeople()
  }

  async function findPeople() {
    if (!people.find.trim()) return
    const name = people.find.trim()
    people.found = 'busy'
    renderFound()
    let found
    try { found = (await call('investor_find', { name })).found } catch (err) { found = errorText(err) }
    // Another name is being typed by now.
    if (people.find.trim() !== name) return
    people.found = found
    renderFound()
  }

  async function saveContact(email) {
    try {
      people.contact = (await call('contact_set', { email })).contact
      Object.assign(people, { editing: false, email: null, contactError: '' })
      if (people.contact) { pick(people.cik ?? people.list[0].cik); return }
    } catch (err) {
      people.contactError = errorText(err)
    }
    renderPeople()
  }

  function leaveContact() {
    Object.assign(people, { editing: false, email: null, contactError: '' })
    renderPeople()
  }

  /** What the search field leads to. The field itself stays while a name is typed. */
  function foundParts() {
    const want = people.find.trim().toLowerCase()
    const shown = people.list.filter((p) => !want || `${person(p)} ${p.name}`.toLowerCase().includes(want))
    const entry = (cik, name, firm) => el('button', { type: 'button', 'data-id': cik, class: cik === people.cik ? 'on' : '', 'aria-current': cik === people.cik, onclick: () => pick(cik) }, name, firm && firm !== name ? el('small', { text: firm }) : null)
    const found = people.found
    return [want && people.contact ? el('button', { class: 'outline', disabled: found === 'busy', text: t(found === 'busy' ? 'inv.finding' : 'inv.find') }) : null, [
      Array.isArray(found)
        ? found.length ? el('div', { class: 'list' }, ...found.map((p) => entry(p.cik, p.name))) : el('p', { class: 'note', text: t('inv.none_found') })
        : null,
      typeof found === 'string' && found !== 'busy' ? problem(found) : null,
      el('div', { class: 'list' }, ...shown.map((p) => entry(p.cik, person(p), p.name)))]]
  }

  function renderFound() {
    const [button, list] = foundParts()
    put('p-go', button)
    put('p-list', list)
  }

  function peopleList() {
    const [button, list] = foundParts()
    return el('div', { class: 'card' },
      el('form', { onsubmit: (e) => { e.preventDefault(); findPeople() } },
        el('input', { id: 'p-find', type: 'search', autocomplete: 'off', spellcheck: 'false', value: people.find, placeholder: t('inv.find_placeholder'), 'aria-label': t('inv.find_placeholder'), oninput: (e) => { people.find = e.target.value; people.found = null; renderFound() } }),
        el('div', { id: 'p-go' }, button)),
      el('div', { id: 'p-list' }, list))
  }

  function contactCard() {
    return el('form', { class: 'card', onsubmit: (e) => { e.preventDefault(); saveContact(people.email ?? people.contact ?? '') } },
      el('h3', { text: t('inv.contact_title') }),
      el('p', { class: 'muted', style: 'margin: 0 0 12px', text: t('inv.contact_body') }),
      el('div', { class: 'row' },
        el('input', { id: 'p-email', 'data-tting-private': true, type: 'email', autocomplete: 'email', style: 'flex: 0 1 320px', value: people.email ?? people.contact ?? '', placeholder: 'name@example.com', 'aria-label': t('inv.email'), oninput: (e) => { people.email = e.target.value } }),
        el('button', { text: t('inv.contact_save') }),
        people.contact ? el('button', { type: 'button', class: 'ghost', text: t('inv.contact_cancel'), onclick: leaveContact }) : null,
        people.contact ? el('button', { type: 'button', class: 'ghost', text: t('ui.remove'), onclick: () => saveContact('') }) : null),
      problem(people.contactError))
  }

  function change(h) {
    if (h.change === 'new') return el('span', { class: 'badge accent', text: t('inv.new') })
    if (h.change === 'same') return el('span', { class: 'muted', text: t('inv.same') })
    return h.change_pct == null ? '-' : el('span', { class: dir(h.change_pct), text: pct(h.change_pct, 1) })
  }

  function peopleDetail() {
    if (people.busy) return el('div', { class: 'card' }, el('p', { class: 'muted', role: 'status', style: 'margin: 0', text: t('inv.loading') }))
    if (people.error) return el('div', { class: 'card' }, problem(people.error))
    const v = people.view
    if (!v) return el('p', { class: 'empty', style: 'margin: 0', text: t('inv.pick') })
    const most = v.holdings[0]?.weight || 1
    const rows = people.all ? v.holdings : v.holdings.slice(0, FEW)
    return el('div', { class: 'card' },
      el('div', { class: 'dhead' },
        el('div', {}, el('h2', { text: person(v) }),
          v.id ? el('p', { class: 'meta', text: people.list.find((p) => p.cik === v.cik)?.name ?? v.name }) : null,
          el('p', { class: 'meta', text: t('inv.as_of', { period: day(v.period), filed: day(v.filed), count: nf(v.count), total: cap(v.total, 'USD') }) })),
        v.holdings.length ? el('button', { text: t('inv.to_plan'), onclick: () => toPlan(v.cik) }) : null),
      v.problem ? el('p', { class: 'warn', text: t('inv.kept', { error: reason(v.problem) }) }) : null,
      v.old ? el('p', { class: 'warn', text: t('inv.old') }) : null,
      el('div', { class: 'plain' }, table(
        [['#'], [t('report.stock'), 'l'], [t('inv.col_weight')], [t('inv.col_value')], ...(v.before ? [[t('inv.col_change')]] : [])],
        rows.map((h, i) => el('tr', {},
          el('td', { class: 'muted', text: String(i + 1) }),
          el('td', { class: 'l' }, stockName(h.name, h.ticker)),
          el('td', {}, el('div', { class: 'weight' }, el('i', { style: `width: ${(h.weight / most) * 100}%` }), share(h.weight))),
          el('td', { text: cap(h.value, 'USD') }),
          v.before ? el('td', {}, change(h)) : null)))),
      v.holdings.length > FEW ? el('p', { class: 'note' }, el('button', { class: 'outline sm', text: people.all ? t('inv.show_less') : t('inv.show_all', { count: nf(v.holdings.length) }), onclick: () => { people.all = !people.all; renderPeople() } })) : null,
      v.gone.length ? el('h3', { text: t('inv.gone') }) : null,
      v.gone.length ? el('div', { class: 'chips' }, ...v.gone.map((g) => el('span', { class: 'badge', title: g.name, text: g.ticker || g.name }))) : null,
      el('p', { class: 'note', text: t('inv.about') }),
      el('p', { class: 'note' }, el('button', { type: 'button', class: 'link', text: t('inv.source'), onclick: () => openWeb(v.url) })))
  }

  function renderPeople() {
    if (later(renderPeople)) return
    marked()
    if (!people.contact || people.editing) {
      draw('tab-investors', el('div', { class: 'layout people' }, peopleList(), contactCard()))
      return
    }
    draw('tab-investors',
      el('div', { class: 'layout people' }, peopleList(), peopleDetail()),
      el('p', { class: 'note foot' }, el('span', { 'data-tting-private': true }, t('inv.contact_now', { email: people.contact })), el('button', { type: 'button', class: 'link', text: t('inv.contact_edit'), onclick: () => { people.editing = true; renderPeople() } })))
  }

  // House trades

  async function readHouse() {
    clearTimeout(house.poll)
    const asked = ++house.asked
    let data = null, wrong = ''
    try { data = await call('congress', { find: house.find.trim() || undefined, followed: house.followed || undefined }) } catch (err) { wrong = errorText(err) }
    return () => {
      if (asked !== house.asked) return
      house.data = data ?? house.data
      house.unread = wrong
      if (data?.job && tab === 'house') house.poll = setTimeout(loadHouse, POLL_MS)
    }
  }

  async function loadHouse() {
    (await readHouse())()
    renderHouse()
  }

  /** What went wrong stays until the next press: the list is read again right after it. */
  async function press(run) {
    house.pressError = ''
    try { await run() } catch (err) { house.pressError = errorText(err) }
  }

  const follow = (f) => press(() => call('congress_follow', { seat: f.seat, member: f.member, on: !f.followed })).then(loadHouse)
  const openFiling = (id) => press(async () => house.open.set(id, await call('congress_filing', { id }))).then(renderHouse)

  function range(tr) {
    if (tr.min == null) return tr.amount || '-'
    const whole = new Intl.NumberFormat(lang, { style: 'currency', currency: 'USD', currencyDisplay: 'narrowSymbol', maximumFractionDigits: 0 })
    if (tr.max == null) return t('house.over', { amount: whole.format(tr.min) })
    return `${whole.format(tr.min)} – ${whole.format(tr.max)}`
  }

  function tradeRow(tr) {
    const key = tr.side === 'sell' && tr.partial ? 'sell_part' : tr.side
    const badges = [tr.owner && t('house.owner_' + tr.owner), tr.code === 'OP' && t('house.option'), tr.amended && t('house.amended')].filter(Boolean)
    return el('tr', {},
      el('td', { class: 'l', text: day(tr.date) }),
      el('td', { class: `l ${tr.side === 'buy' ? 'up' : tr.side === 'sell' ? 'down' : ''}`, text: t('house.' + key) }),
      el('td', { class: 'l asset' }, tr.ticker ? el('b', { text: tr.ticker + ' ' }) : null, el('span', { class: tr.ticker ? 'muted' : '', title: tr.note || null, text: tr.asset }), ...badges.map((text) => el('span', { class: 'badge', text }))),
      el('td', { class: 'sum', text: range(tr) }),
      el('td', { class: 'muted late', 'data-label': t('house.col_late'), text: tr.late == null ? '-' : t('house.days', { days: tr.late }) }))
  }

  function filingCard(f) {
    const opened = house.open.get(f.id)
    const trades = opened?.trades ?? f.trades
    return el('article', { class: 'card filing', 'data-id': f.id },
      el('header', {},
        el('div', { class: 'row' }, el('b', { text: f.member }), el('span', { class: 'badge', text: f.seat }), el('span', { class: 'muted', text: [t('house.filed', { date: day(f.filed) }), f.scanned ? '' : t('house.counts', { buys: nf(f.buys), sells: nf(f.sells) })].filter(Boolean).join(' · ') })),
        el('div', { class: 'row' }, el('button', { type: 'button', class: 'link', text: t('house.original'), onclick: () => openWeb(f.url) }),
          el('button', { type: 'button', class: 'outline sm', 'aria-pressed': f.followed, text: f.followed ? '★ ' + t('house.followed') : t('house.follow'), onclick: () => follow(f) }))),
      f.scanned
        ? el('footer', { class: 'muted', text: t('house.scanned') })
        : table([[t('house.col_date'), 'l'], ['', 'l'], [t('report.stock'), 'l'], [t('house.col_amount')], [t('house.col_late')]], trades.map(tradeRow)),
      !f.scanned && f.count > trades.length ? el('footer', {}, opened
        ? el('span', { class: 'muted', text: t('house.first_of', { shown: nf(trades.length), count: nf(f.count) }) })
        : el('button', { type: 'button', class: 'outline sm', text: t('house.show_all', { count: nf(f.count) }), onclick: () => openFiling(f.id) })) : null)
  }

  /** The search field stays while a name is typed; what is around it is drawn anew. */
  function houseFrame() {
    if (byId('h-find') && house.lang === lang) return
    house.lang = lang
    draw('tab-house',
      el('p', { class: 'meta', style: 'margin-top: 16px', text: t('house.about') }),
      el('div', { class: 'bar', style: 'margin-top: 12px' },
        el('div', { class: 'row' },
          el('input', { id: 'h-find', type: 'search', autocomplete: 'off', spellcheck: 'false', style: 'flex: none; width: 260px; max-width: 100%', value: house.find, placeholder: t('house.find_placeholder'), 'aria-label': t('house.find_placeholder'), oninput: (e) => { house.find = e.target.value; clearTimeout(house.typed); house.typed = setTimeout(loadHouse, 250) } }),
          el('div', { id: 'h-who' })),
        el('span', { id: 'h-state', class: 'muted', role: 'status' })),
      el('div', { id: 'h-list' }))
  }

  function renderHouse() {
    houseFrame()
    const d = house.data
    if (!d) { put('h-list', problem(house.unread)); return }
    const state = d.job ? (d.job.total ? t('house.reading', { done: nf(d.job.done), total: nf(d.job.total) }) : t('house.checking')) : d.checked_at ? t('house.checked', { time: when(d.checked_at) }) : ''
    byId('h-state').textContent = state
    draw('h-who', seg([[false, t('house.all')], [true, t('house.followed')]], house.followed, (v) => { house.followed = v; loadHouse() }))
    draw('h-list',
      el('p', { class: 'meta', text: t('house.alert_' + d.alert) }),
      problem(house.pressError || house.unread),
      d.error ? problem(t('house.failed', { error: reason(d.error) })) : null,
      el('div', { class: 'stack', style: 'margin-top: 16px' }, ...d.filings.map(filingCard)),
      !d.filings.length && !d.job ? el('p', { class: 'empty', text: t(house.find.trim() || house.followed ? 'house.empty_find' : 'house.empty') }) : null)
  }

  // Paper account

  /** After the first trade the currency stays. */
  const settled = (a) => a.positions.length > 0 || a.traded

  /** The form follows the account when the assistant changes it, and keeps what is typed otherwise. */
  function setAccount(a) {
    const terms = { budget: a.budget || '', currency: a.currency, cash_pct: a.cash_pct, max_pct: a.max_pct }
    plan.form ??= { ...terms, from: people.list[0].cik, top: 5 }
    for (const key of Object.keys(terms)) if (plan.terms && plan.terms[key] !== terms[key]) plan.form[key] = terms[key]
    if (settled(a)) plan.form.currency = a.currency
    Object.assign(plan, { account: a, terms, failed: '' })
  }

  async function loadPlan() {
    try {
      if (!people.list) {
        const r = await call('investors')
        Object.assign(people, { list: r.investors, contact: r.contact })
      }
      const turn = plan.turn
      const a = await call('account')
      whilePricing(a)
      if (missed(turn) || JSON.stringify(a) === JSON.stringify(plan.account)) return
      setAccount(a)
    } catch (err) { lost(err) }
    renderPlan()
  }

  /** Whether the person has changed the account since `turn`. What was read is from before that, so it is read once more after it. */
  function missed(turn) {
    if (turn === plan.turn && !plan.busy) return false
    plan.again = true
    if (!plan.busy) readAgain()
    return true
  }
  function readAgain() {
    if (!plan.again) return
    plan.again = false
    loadPlan()
  }

  function whilePricing(a) {
    clearTimeout(plan.poll)
    if (a.pricing && tab === 'plan') plan.poll = setTimeout(loadPlan, POLL_MS)
  }

  /** What is there stays. A record nobody can read takes its place: only starting over helps then. */
  function lost(err) {
    if (plan.account && err.message !== 'error.bad_account') return
    Object.assign(plan, { account: null, failed: err.message })
  }

  async function toPlan(cik) {
    tab = 'plan'
    render()
    await loadPlan()
    if (!plan.form) return
    plan.form.from = cik
    plan.preview = null
    renderPlan()
    if (plan.form.budget) preview(); else byId('b-budget').focus()
  }

  /** One change of the account at a time; the buttons rest meanwhile. */
  async function act(run) {
    if (plan.busy) return
    plan.turn++
    Object.assign(plan, { busy: true, error: '', handError: '', stop: null, changed: false })
    renderPlan()
    try { await run() } catch (err) {
      plan.error = errorText(err)
      if (err.message === 'error.no_orders') {
        // The assistant wrote another sheet since this one was drawn.
        await call('account').then(setAccount, () => {})
        plan.changed = plan.account.waiting.length > 0
        if (plan.changed) plan.error = ''
      }
    }
    plan.busy = false
    renderPlan()
    readAgain()
  }

  function formArgs() {
    const f = plan.form
    const number = (v) => (v === '' || v == null ? NaN : Number(v))
    return { ...(f.from === 'watchlist' ? { from: 'watchlist' } : { from: 'investor', cik: f.from }), currency: f.currency, budget: number(f.budget) || 0, top: number(f.top), cash_pct: number(f.cash_pct), max_pct: number(f.max_pct) }
  }

  const preview = () => act(async () => {
    plan.preview = null
    plan.args = formArgs()
    plan.preview = await call('plan_preview', plan.args)
  })

  const draft = () => act(async () => {
    const a = await call('plan_draft', plan.args)
    if (a.idle) {
      // The prices moved since the split was shown.
      plan.preview = await call('plan_preview', plan.args)
      return
    }
    setAccount(a)
    plan.preview = null
    plan.stopped.clear()
  })

  const decide = (ids, approve) => act(async () => {
    const r = await call(approve ? 'order_approve' : 'order_refuse', { ids })
    setAccount(r.account)
    plan.stopped = new Map(r.stopped.map((s) => [s.id, s.stop]))
  })

  const addByHand = () => act(async () => {
    const sent = { ...plan.hand }
    try {
      const r = await call('plan_order', { side: plan.side, ticker: sent.ticker, amount: sent.amount === '' ? undefined : Number(sent.amount) })
      setAccount(r.account)
      plan.stop = r.stop
      if (r.stop || plan.hand.ticker !== sent.ticker || plan.hand.amount !== sent.amount) return
      plan.hand = { ticker: '', amount: '' }
      TYPED.field = null
    } catch (err) { plan.handError = errorText(err) }
  })

  async function reset() {
    if (!await confirmAsk(t('card.reset'), t('card.reset_note'), t('plan.reset'), true)) return
    act(async () => {
      const a = await call('account_reset')
      Object.assign(plan, { form: null, terms: null, preview: null })
      setAccount(a)
    })
  }

  const stopText = (s, a) => t('stop.' + s.why, { pct: nf(s.why === 'cash' ? a.cash_pct : a.max_pct), limit: money(s.limit, a.currency) })

  function sheet(a) {
    if (!a.waiting.length) return null
    const shown = a.waiting.map((o) => o.id)
    return el('section', { class: 'card' },
      el('div', { class: 'bar' }, el('h3', { style: 'margin: 0; font-size: 15px', text: t('plan.sheet') }),
        a.waiting.length > 1 ? el('div', { class: 'row' },
          el('button', { class: 'outline sm', disabled: plan.busy, text: t('plan.refuse_all'), onclick: () => decide(shown, false) }),
          el('button', { class: 'sm', disabled: plan.busy, text: t('plan.approve_all'), onclick: () => decide(shown, true) })) : null),
      el('p', { class: 'meta', text: t('plan.sheet_note') }),
      plan.changed ? problem(t('plan.changed')) : null,
      el('div', { class: 'plain' }, table([['', 'l'], [t('report.stock'), 'l'], [t('plan.col_amount')], [t('plan.col_shares')], ['']], a.waiting.map((o) => {
        const stop = plan.stopped.get(o.id) ?? o.stop
        return el('tr', { 'data-id': o.id },
          el('td', { class: `l ${o.side === 'buy' ? 'up' : 'down'}`, text: t('plan.' + o.side) }),
          el('td', { class: 'l' }, stockName(o.name, o.ticker), stop ? el('span', { class: 'why', text: stopText(stop, a) }) : null),
          el('td', {}, money(o.amount, a.currency), el('small', { class: 'muted', style: 'display: block; font-size: 11px', text: t('plan.after', { pct: share(o.weight_after) }) })),
          el('td', { text: units(o.shares) }),
          el('td', { class: 'acts' }, el('div', { class: 'row' },
            el('button', { class: 'outline sm', disabled: plan.busy, text: t('plan.refuse'), onclick: () => decide([o.id], false) }),
            el('button', { class: 'sm', disabled: plan.busy, text: t('plan.approve'), onclick: () => decide([o.id], true) }))))
      }))))
  }

  function splitCard(a) {
    const f = plan.form
    const set = (key) => (e) => { f[key] = e.target.value; if (plan.preview) { plan.preview = null; renderPlan() } }
    const input = (id, key, label, props) => el('label', {}, label, el('input', { id, type: 'number', inputmode: 'decimal', value: f[key], oninput: set(key), ...props }))
    const option = (value, text, on) => el('option', { value, text, selected: value === on })
    return el('form', { class: 'card', novalidate: true, onsubmit: (e) => { e.preventDefault(); preview() } },
      el('h3', { text: t('plan.split') }),
      el('div', { class: 'fields' },
        el('label', { class: 'follow' }, t('plan.budget'), el('div', { class: 'money-in' },
          el('input', { id: 'b-budget', type: 'number', inputmode: 'decimal', min: '0', step: 'any', value: f.budget, oninput: set('budget') }),
          el('select', { id: 'b-currency', 'aria-label': t('plan.currency'), disabled: settled(a), onchange: set('currency') }, ...CURRENCIES.map((c) => option(c, c, f.currency))))),
        el('label', { class: 'follow' }, t('plan.from'), el('select', { id: 'b-from', onchange: (e) => { set('from')(e); renderPlan() } },
          ...(people.list ?? []).map((p) => option(p.cik, p.id ? `${person(p)} · ${p.name}` : p.name, f.from)), option('watchlist', t('plan.from_watchlist'), f.from))),
        f.from === 'watchlist' ? null : input('b-top', 'top', t('plan.top'), { min: '1', max: '30' }),
        input('b-max', 'max_pct', t('plan.max_pct'), { min: '1', max: '100' }),
        input('b-cash', 'cash_pct', t('plan.cash_pct'), { min: '0', max: '90' })),
      el('div', { class: 'row', style: 'margin-top: 12px' }, el('button', { class: plan.preview ? 'outline' : '', disabled: plan.busy, text: t(plan.busy ? 'plan.working' : 'plan.preview') })),
      problem(plan.error),
      plan.preview ? previewTable(plan.preview) : null)
  }

  function previewTable(p) {
    const most = Math.max(...p.rows.map((r) => r.weight), 1)
    const left = p.unpriced.filter((ticker) => !p.rows.some((r) => r.kept && r.ticker === ticker))
    return el('div', {},
      el('div', { class: 'plain' }, table([[t('report.stock'), 'l'], [t('plan.col_share')], [t('plan.col_amount')], [t('plan.col_shares')]], [
        ...p.rows.map((r) => el('tr', {},
          el('td', { class: 'l' }, stockName(r.name, r.ticker)),
          el('td', {}, el('div', { class: 'weight' }, el('i', { style: `width: ${(r.weight / most) * 100}%` }), share(r.weight)), r.capped || r.kept ? el('small', { class: 'muted', style: 'font-size: 11px', text: t(r.capped ? 'plan.capped' : 'plan.kept') }) : null),
          el('td', { text: money(r.amount, p.currency) }), el('td', { text: units(r.shares) }))),
        el('tr', {}, el('td', { class: 'l muted', text: t('plan.cash') }), el('td', { text: share((p.cash / p.total) * 100) }), el('td', { text: money(p.cash, p.currency) }), el('td', { text: '-' })),
      ])),
      left.length ? el('p', { class: 'note', text: t('plan.unpriced', { tickers: left.join(', ') }) }) : null,
      p.unlisted ? el('p', { class: 'note', text: t('plan.unlisted', { count: nf(p.unlisted) }) }) : null,
      p.orders
        ? el('div', { class: 'row', style: 'margin-top: 12px' }, el('button', { type: 'button', disabled: plan.busy, text: t('plan.draft'), onclick: draft }), el('span', { class: 'muted', text: t('plan.sheet_note') }))
        : p.idle === 'unpriced' ? null : el('p', { class: 'note', text: t(p.idle === 'small' ? 'plan.too_small' : 'plan.matches') }))
  }

  function holdings(a) {
    return el('section', { class: 'card' }, el('h3', { text: t('plan.holdings') }),
      a.positions.length
        ? el('div', { class: 'plain', style: 'margin-top: 0' }, table([[t('report.stock'), 'l'], [t('plan.col_share')], [t('inv.col_value')], [t('plan.col_paid')], [t('plan.ret')]], a.positions.map((p) => el('tr', {},
          el('td', { class: 'l' }, stockName(p.name, p.ticker)), el('td', { text: share(p.weight) }), el('td', { text: money(p.value, a.currency) }),
          el('td', { text: money(p.cost, a.currency) }), el('td', { class: dir(flat(p.ret)), text: pct(flat(p.ret)) })))))
        : el('p', { class: 'muted', style: 'margin: 0', text: t('plan.no_positions') }))
  }

  function historyCard(a) {
    if (!a.history.length) return null
    return el('details', { class: 'card', style: 'margin-top: 0', open: plan.historyOpen, ontoggle: (e) => { plan.historyOpen = e.target.open } }, el('summary', { text: t('plan.history') }),
      el('div', { class: 'plain' }, table([['', 'l'], [t('report.stock'), 'l'], [t('plan.col_amount')], ['']], a.history.map((o) => el('tr', {},
        el('td', { class: `l ${o.side === 'buy' ? 'up' : 'down'}`, text: t('plan.' + o.side) }),
        el('td', { class: 'l' }, stockName(o.name, o.ticker), o.from ? el('small', { class: 'muted', style: 'font-size: 11px', text: t('plan.like', { name: o.from }) }) : null),
        el('td', {}, money(o.amount, o.amount_currency || a.currency), o.gain == null ? null : el('small', { class: dir(o.gain), style: 'display: block; font-size: 11px', text: t('plan.gain', { amount: money(o.gain, o.amount_currency || a.currency) }) })),
        el('td', { class: 'muted' }, t('plan.' + o.status), el('small', { style: 'display: block; font-size: 11px', text: when(o.at) })))))))
  }

  function side(a) {
    return el('aside', { class: 'stack' },
      el('section', { class: 'card' }, el('h3', { text: t('plan.total') }),
        el('p', { class: 'big', text: money(a.total, a.currency) }),
        el('dl', { style: 'margin-top: 8px' },
          ...pair(t('plan.budget'), money(a.budget, a.currency)),
          ...pair(t('plan.ret'), el('span', { class: dir(flat(a.ret)), text: pct(flat(a.ret)) })),
          ...pair(t('plan.cash'), `${money(a.cash, a.currency)} (${share(a.cash_weight)})`)),
        a.priced_at && a.positions.length ? el('p', { class: 'note', text: t('plan.priced', { time: when(a.priced_at) }) }) : null,
        a.budget ? el('p', { class: 'note' }, el('button', { class: 'danger sm', disabled: plan.busy, text: t('plan.reset'), onclick: reset })) : null),
      a.budget ? el('form', { class: 'card hand', onsubmit: (e) => { e.preventDefault(); addByHand() } }, el('h3', { text: t('plan.by_hand') }),
        seg([['buy', t('plan.buy')], ['sell', t('plan.sell')]], plan.side, (v) => { plan.side = v; renderPlan() }),
        el('input', { id: 'o-ticker', autocomplete: 'off', spellcheck: 'false', value: plan.hand.ticker, oninput: (e) => { plan.hand.ticker = e.target.value }, placeholder: t('ui.ticker_placeholder'), 'aria-label': t('ui.ticker_placeholder') }),
        el('input', { id: 'o-amount', type: 'number', inputmode: 'decimal', min: '0', step: 'any', value: plan.hand.amount, oninput: (e) => { plan.hand.amount = e.target.value }, placeholder: t('plan.amount_placeholder', { currency: a.currency }), 'aria-label': t('plan.amount_placeholder', { currency: a.currency }) }),
        plan.side === 'sell' ? el('p', { class: 'muted', style: 'margin: 0; font-size: 12px', text: t('plan.sell_all_hint') }) : null,
        el('button', { class: 'outline', disabled: plan.busy, text: t('ui.add') }),
        problem(plan.stop ? stopText(plan.stop, a) : plan.handError)) : null)
  }

  function renderPlan() {
    if (later(renderPlan)) return
    const a = plan.account
    if (!a) {
      draw('tab-plan', el('div', { class: 'card', style: 'margin-top: 16px' }, plan.failed ? problem(errorText(plan.failed)) : null, problem(plan.error),
        plan.failed === 'error.bad_account' ? el('button', { class: 'danger sm', disabled: plan.busy, text: t('plan.reset'), onclick: reset }) : null))
      return
    }
    draw('tab-plan',
      el('p', { class: 'warn', style: 'margin-top: 16px', text: t('plan.note') }),
      el('div', { class: 'layout money' }, el('div', { class: 'stack' }, sheet(a), splitCard(a), holdings(a), historyCard(a)), side(a)))
  }

  return { render, read, show, place, lead }
})()
