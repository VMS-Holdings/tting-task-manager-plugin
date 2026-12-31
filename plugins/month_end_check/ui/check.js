// The first screen: the strip, the list of items, and the table of organizations.
const SCREENS = {}
const GROUPS = ['shares', 'spending', 'signs', 'book', 'docs']
/** Lines drawn at once in one group of the list. */
const LIST_STEP = 200
/**
 * What this screen remembers while it is open. `soft`: the item shown when no place names one. `leaving`: the item just dealt with and the
 * one after it. `many`: the ids picked together. `unfolded`: which folded groups are open. `focus`: where the keyboard goes next:
 * 'item', 'detail', or the key of a line.
 */
const HERE = { matched: null, soft: null, leaving: null, many: null, unfolded: new Set(), steps: {}, focus: null }
const isNarrow = () => matchMedia('(max-width: 860px)').matches
const isStill = () => matchMedia('(prefers-reduced-motion: reduce)').matches

const inFilter = (i) => !U.filter || i.group === U.filter
const issuesIn = (state) => GROUPS.flatMap((g) => S.issues.filter((i) => i.group === g && i.state === state && inFilter(i)))
const isOpen = (key) => S.issues.some((i) => i.key === key && i.state === 'open')
function openAfter(key) {
  const all = issuesIn('open')
  const n = all.findIndex((i) => i.key === key)
  return (n < 0 ? all[0] : all[n + 1] ?? all[n - 1])?.key ?? null
}

SCREENS.check = {
  async read() {
    if (S.empty || !S.org) return {}
    await leave()
    if (U.at) HERE.matched = null
    if (HERE.matched) return { matched: await call('matched', { group: HERE.matched }) }
    const known = (key) => S.issues.some((i) => i.key === key && inFilter(i))
    const key = U.at ?? (known(HERE.soft) ? HERE.soft : issuesIn('open')[0]?.key ?? null)
    if (!key) return { key: null }
    try { return { key, item: await call('issue', { key }) } } catch (e) {
      if (!String(e.message).includes('error.gone')) throw e
      return { key, item: null }
    }
  },
  draw(d) {
    if (S.empty) return put('main', firstScreen())
    if (!S.org) return put('main', orgTable())
    const at = byId('list')?.scrollTop ?? 0
    const same = WORK.key === d.key
    const read = same ? document.querySelector('#detail .body')?.scrollTop ?? 0 : 0
    if (d.key) HERE.soft = d.key
    beginWork(d.key)
    put('main', checkHead(), checkStrip(), HERE.matched ? matchedPanel(d.matched) : checkSplit(d))
    if (byId('list')) byId('list').scrollTop = at
    const body = document.querySelector('#detail .body')
    if (body) body.scrollTop = read
    placeFocus()
    // The frame is still hidden during the first drawing, and what nobody sees is not sent to a model.
    queueMicrotask(() => afterDetail(d))
  },
}

/** Folds the line of an item that is no longer open, and settles on the next one. */
async function leave() {
  const { leaving } = HERE
  HERE.leaving = null
  if (!leaving || isOpen(leaving.key)) return
  const line = document.querySelector(`#list [data-id="${CSS.escape(leaving.key)}"]`)
  if (line && !isStill()) {
    line.classList.add('leaves')
    await new Promise((r) => setTimeout(r, 200))
  }
  const next = isOpen(leaving.next) ? leaving.next : issuesIn('open')[0]?.key ?? null
  HERE.soft = next
  HERE.focus = 'item'
  if (!U.at) return
  U.at = next
  markPlace(placeNow(), true)
}
function placeFocus() {
  const to = HERE.focus
  HERE.focus = null
  if (!to) return
  const key = ['item', 'detail'].includes(to) ? HERE.soft : to
  const line = key && document.querySelector(`#list [data-id="${CSS.escape(key)}"]`)
  const seen = (el) => el && el.getClientRects().length > 0
  const el = [to !== 'detail' && line, document.querySelector('#detail h2'), byId('done')].find(seen)
  el?.focus({ preventScroll: el !== line })
}
async function openItem(key) {
  HERE.matched = null
  if (isNarrow()) HERE.focus = 'detail'
  await go(`check/${key}`)
}
async function backToList() {
  HERE.focus = U.at ?? 'item'
  await go('check')
}
async function setFilter(group) {
  if (!await mayLeave()) return
  Object.assign(U, { filter: group, at: null })
  Object.assign(HERE, { matched: null, many: null })
  await load()
}
async function setMatched(group) {
  if (!await mayLeave()) return
  U.at = null
  HERE.matched = group
  await load()
}

// ---------- the head and the strip ----------
function checkHead() {
  const { open, waiting, reason, reason_amount } = S.counts
  const unfold = (name) => async () => {
    HERE.unfolded.add(name)
    if (HERE.matched || U.filter || U.at) await setFilter(null)
    else draw()
    byId(`fold-${name}`)?.scrollIntoView({ block: 'nearest' })
    byId(`fold-${name}`)?.focus()
  }
  return h('div', { class: 'head' },
    h('h1', {}, t('check.title'), ' ', h('span', { class: `count ${open ? '' : 'none'}` }, comma(open))),
    btn(t('check.matched', { n: S.matched.total }), () => setMatched(HERE.matched ? null : GROUPS.find((g) => S.matched[g]) ?? 'shares'), 'quiet', { id: 'matched', 'aria-expanded': !!HERE.matched }),
    waiting ? btn(t('check.waiting', { n: waiting }), unfold('waiting'), 'quiet') : h('span', { class: 'hint' }, t('check.waiting', { n: 0 })),
    reason > 0 && btn(t('check.reason', { n: reason, amount: money(reason_amount) }), unfold('reason'), 'quiet'),
    h('span', { class: 'gap' }), sampleBox())
}
function sampleBox() {
  if (!S.has_sample || (S.org && !S.orgs.find((o) => o.id === S.org)?.sample)) return null
  return h('span', { class: 'sampled' }, t('sample.tag'), btn(t('sample.clear'), clearSample, 'quiet', { id: 'clear-sample' }))
}
async function clearSample() {
  if (!await confirmAsk(t('ask.sample_title'), t('ask.sample_body'), t('sample.clear'), true)) return
  await run(async () => {
    await call('sample.clear')
    Object.assign(U, { org: null, month: null, at: null, filter: null })
    say(t('said.sample_gone'))
  })
}
const loadSample = () => run(async () => {
  const r = await call('sample.load')
  Object.assign(U, { org: r.org, month: r.month, at: null, filter: null })
  say(t('said.sample'))
})

/** The one line of a comparison. */
function stripValue(c) {
  switch (c.group) {
    case 'shares': return t('strip.shares', { have: c.have, want: money(c.want) })
    case 'spending': return c.diff ? t(c.diff > 0 ? 'strip.over' : 'strip.under', { amount: money(Math.abs(c.diff)) }) : t('strip.spending_fit', { amount: money(c.shared) })
    case 'signs': return c.needed ? t('strip.signs', c) : t('strip.signs_none')
    case 'book': return c.balance_diff == null ? t('strip.book_no_balance', { n: c.pairs }) : t('strip.book', { n: c.pairs, amount: money(c.balance_diff) })
  }
}
/** A comparison with nothing left to look at still does not fit while someone's answer or a reason stands for the difference. */
function stripState(c, waits = 0, reasons = 0) {
  if (c.state === 'none') return ['off', t('state.none')]
  if (c.open) return ['look', t('state.look', { n: c.open })]
  if (waits) return ['off', t('state.waits', { n: waits })]
  if (reasons || c.state === 'look') return ['off', t('state.reason')]
  return ['fit', t('state.fit')]
}
function checkStrip() {
  const count = (g, state) => S.issues.filter((i) => i.group === g && i.state === state).length
  return h('div', { class: 'strip' }, S.strip.map((c) => {
    const [kind, text] = stripState(c, count(c.group, 'waiting'), count(c.group, 'reason'))
    const back = c.refunds ? t('strip.refunds', { amount: money(c.refunds) }) : ''
    const top = h('span', { class: 'top-line' }, h('span', { class: 'cut' }, [t(`group.${c.group}`), back].filter(Boolean).join(', ')), stateTag(kind, text))
    if (c.state === 'none') return h('button', { class: 'cell empty', type: 'button', id: `cell-${c.group}`, onclick: () => openImport() }, top, h('span', { class: 'need' }, svg('bring', 14), h('span', { class: 'cut' }, c.need ? t(`strip.need.${c.need}`) : t('top.import'))))
    const value = stripValue(c)
    return h('button', { class: 'cell', type: 'button', id: `cell-${c.group}`, 'aria-pressed': U.filter === c.group, title: [value, back].filter(Boolean).join(', '), onclick: () => setFilter(U.filter === c.group ? null : c.group) },
      top, h('span', { class: `value cut ${kind === 'look' ? 'amber' : ''}` }, value))
  }))
}

// ---------- the list and what is beside it ----------
function checkSplit(d) {
  if (!S.has_data && !S.issues.length) return h('div', { class: 'blank' }, h('p', {}, t('check.no_data')), btn(t('first.import'), () => openImport(), 'go'))
  const others = issuesIn('waiting').length + issuesIn('reason').length
  const over = !issuesIn('open').length
  if (over && !others && !U.at) return U.filter ? nothingHere() : doneScreen()
  return h('div', { class: `split ${U.at ? 'opened' : ''} ${over && !U.at ? 'over' : ''}` }, issueList(d.key),
    d.key ? detailOf(d) : h('section', { id: 'detail', class: 'detail' }, over && !U.filter ? doneScreen() : h('div', { class: 'blank' }, h('p', { class: 'hint' }, t('check.choose')))))
}
const nothingHere = () => h('div', { class: 'blank' }, h('p', {}, t('check.nothing_here')), btn(t('check.filter_off'), () => setFilter(null)))

function issueList(current) {
  const groups = GROUPS.map((g) => [g, S.issues.filter((i) => i.group === g && i.state === 'open' && inFilter(i))]).filter(([g, all]) => all.length && (!HERE.many || g === 'signs'))
  return h('div', { id: 'list', class: 'list', role: 'group', 'aria-label': t('check.title') },
    U.filter && h('div', { class: 'group' }, h('span', { class: 'gap' }), btn(t('check.filter_off'), () => setFilter(null), 'quiet')),
    !groups.length && U.filter && h('p', { class: 'hint' }, t('check.nothing_here')),
    groups.map(([g, all]) => [
      h('div', { class: 'group' }, h('h2', {}, t(`group.${g}`)), h('span', { class: 'hint num' }, comma(all.length)), h('span', { class: 'gap' }),
        g === 'signs' && all.length > 1 && !closed() && btn(t(HERE.many ? 'check.pick_off' : 'check.pick_many'), () => pickMany(!HERE.many), 'quiet', { id: 'pick-many', 'aria-pressed': !!HERE.many })),
      g === 'signs' && HERE.many && manyBar(all),
      stepped(g, all, (i) => (HERE.many ? pickLine(i) : issueLine(i, current))),
    ]),
    !HERE.many && ['waiting', 'reason'].map((state) => foldedGroup(state, current)))
}
/** The first lines of a long group, and a button for the next ones. The open item is always among them. */
function stepped(name, all, line) {
  const at = Math.max(...[HERE.soft, HERE.focus].map((key) => all.findIndex((i) => i.key === key)))
  const n = Math.max(HERE.steps[name] ?? LIST_STEP, Math.ceil((at + 1) / LIST_STEP) * LIST_STEP)
  return [all.slice(0, n).map(line), all.length > n && btn(t('close.log_more'), () => { HERE.steps[name] = n + LIST_STEP; draw() }, 'quiet')]
}
function foldedGroup(state, current) {
  const all = issuesIn(state)
  if (!all.length) return null
  const on = HERE.unfolded.has(state) || all.some((i) => i.key === U.at)
  const text = state === 'waiting' ? t('check.waiting', { n: all.length }) : t('check.reason', { n: all.length, amount: money(all.reduce((sum, i) => sum + Math.abs(i.amount ?? 0), 0)) })
  const turn = () => { HERE.unfolded[on ? 'delete' : 'add'](state); draw() }
  return [
    h('button', { class: 'fold', type: 'button', id: `fold-${state}`, 'aria-expanded': on, onclick: turn }, svg('right', 14), text),
    on && stepped(state, all, (i) => issueLine(i, current)),
  ]
}
function issueLine(i, current) {
  const { title, diff, sub } = issueWords(i)
  return h('button', { class: `item ${i.state === 'open' ? '' : 'waits'}`, type: 'button', 'data-id': i.key, 'aria-current': i.key === current, onclick: () => openItem(i.key) },
    h('span', { class: 't cut', title }, title), h('span', { class: 'd' }, diff),
    h('span', { class: 's cut', title: sub }, i.came_back && h('b', { class: 'amber' }, `${t('check.came_back')} `), sub))
}

// ---------- several signatures at once ----------
async function pickMany(on) {
  if (!await mayLeave()) return
  HERE.many = on ? new Set() : null
  if (on) Object.assign(U, { at: null, filter: null })
  if (on && !HERE.soft?.startsWith('sign-')) HERE.soft = issuesIn('open').find((i) => i.kind === 'sign').key
  await load()
  byId('pick-many')?.focus()
}
const idOf = (key) => Number(key.slice(key.indexOf('-') + 1))
function pickLine(i) {
  const { title, diff, sub } = issueWords(i)
  // The record and its journal open beside the list, so that nobody confirms what they have not seen.
  const turn = (e) => { HERE.many[e.target.checked ? 'add' : 'delete'](i.key); draw(); HERE.soft = i.key; load() }
  return h('label', { class: 'item pick', 'data-id': i.key }, h('input', { type: 'checkbox', checked: HERE.many.has(i.key), onchange: turn }),
    h('span', { class: 't cut' }, title), h('span', { class: 'd' }, diff), h('span', { class: 's cut' }, sub))
}
function manyBar(all) {
  const keys = all.map((i) => i.key).filter((k) => HERE.many.has(k))
  const off = { disabled: !keys.length }
  const done = async (work) => { if (await act(work)) { HERE.many = null; draw() } }
  const sign = (to) => () => done(async () => { const r = await call('sign', { ids: keys.map(idOf), to }); sayDone(t(`said.${to}`, { n: keys.length }), r.undo) })
  return h('div', { class: 'many' },
    h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: keys.length === all.length, onchange: (e) => { HERE.many = new Set(e.target.checked ? all.map((i) => i.key) : []); draw() } }), t('data.all')),
    h('span', { class: 'strong', role: 'status' }, t('check.picked', { n: keys.length })),
    h('div', { class: 'acts' }, btn(t('sign.signed'), sign('signed'), 'go', { id: 'do-signed', ...off }), btn(t('sign.cancelled'), sign('cancelled'), '', { id: 'do-cancelled', ...off }),
      btn(t('decide.wait'), () => done(async () => { const r = await call('decide', { keys, state: 'waiting', text: '', person: '' }); sayDone(t('said.waiting'), r.undo) }), 'quiet', { id: 'do-wait', ...off })))
}

// ---------- what fits ----------
function matchedPanel({ rows, more }) {
  const when = (sub) => (/^\d{4}-\d\d-\d\d$/.test(sub ?? '') ? day(sub) : sub ?? '')
  const close = () => { HERE.focus = null; setMatched(null).then(() => byId('matched')?.focus()) }
  const undo = (link) => run(async () => { const r = await call('unlink', { link }); sayDone(t('matched.unlinked'), r.undo) })
  return h('section', { id: 'matches', class: 'matches', 'aria-label': t('matched.title') },
    h('div', { class: 'tools' }, h('div', { class: 'chips' }, GROUPS.slice(0, 4).map((g) => h('button', { class: 'chip', type: 'button', 'aria-pressed': HERE.matched === g, onclick: () => setMatched(g) }, t(`matched.${g}`, { n: S.matched[g] })))),
      h('span', { class: 'gap' }), icoBtn('x', t('edit.close'), close)),
    rows.length
      ? h('div', { class: 'scroll' }, h('table', {}, h('tbody', {}, rows.map((r) => h('tr', { 'data-id': `${r.table}-${r.id}` },
        h('td', {}, h('button', { class: 'link plain', type: 'button', onclick: () => go(rowPlace(r.table, r.id)) }, r.label), h('div', { class: 'hint' }, when(r.sub))),
        h('td', { class: 'end' }, r.amount == null ? '' : money(r.amount)),
        h('td', { class: 'why' }, r.why && stateTag('fit', t(`why.${r.why}`))),
        h('td', { class: 'end' }, r.link != null && !closed() && btn(t('matched.undo'), () => undo(r.link), 'quiet', { 'aria-label': `${r.label} ${t('matched.undo')}` })))))))
      : h('div', { class: 'blank' }, h('p', { class: 'hint' }, t('data.none_found'))),
    more && h('p', { class: 'hint' }, t('matched.more')))
}

// ---------- nothing yet, and nothing left ----------
function drawing(markup, label) {
  const box = h('div', label ? { role: 'img', 'aria-label': label } : { 'aria-hidden': 'true' })
  box.innerHTML = markup
  return box
}
function firstPicture() {
  const sheet = (x, y, turn, color, lines) => `<g transform="translate(${x} ${y}) rotate(${turn})"><rect width="58" height="72" rx="6" fill="var(--panel)" stroke="var(--ring)" stroke-width="1.5"/><rect x="8" y="9" width="24" height="6" rx="3" fill="${color}"/>${lines.map((w, i) => `<rect x="8" y="${24 + i * 11}" width="${w}" height="4" rx="2" fill="var(--input)"/>`).join('')}</g>`
  const line = (y, a, b) => `<rect x="139" y="${y}" width="5" height="20" fill="var(--look-band)"/><rect x="153" y="${y + 2}" width="${a}" height="6" rx="3" fill="var(--ink2)"/><rect x="153" y="${y + 13}" width="${b}" height="4" rx="2" fill="var(--input)"/>`
  return drawing(`<svg width="380" height="170" viewBox="0 0 380 170" fill="none">${sheet(8, 26, -8, 'var(--key)', [40, 32, 42, 24])}${sheet(78, 12, -3, 'var(--fit)', [42, 36, 28, 40])}${sheet(246, 10, 3, 'var(--key)', [30, 42, 38, 26])}${sheet(314, 20, 8, 'var(--fit)', [42, 26, 40, 34])}
    <path d="M44 108c10 26 50 34 88 32M112 92c4 18 12 28 26 36M270 92c-4 18-12 28-26 36M336 104c-10 28-50 38-88 36" stroke="var(--key)" stroke-opacity=".55" stroke-width="2" stroke-dasharray="4 5"/>
    <rect x="138" y="66" width="104" height="96" rx="10" fill="var(--panel)" stroke="var(--key)" stroke-width="2"/>${line(84, 54, 36)}${line(114, 46, 60)}
    <path d="m154 148 4 4 8-9" stroke="var(--fit)" stroke-width="2.5" stroke-linecap="round"/><rect x="172" y="145" width="40" height="4" rx="2" fill="var(--input)"/></svg>`, t('first.picture'))
}
const firstScreen = () => h('div', { class: 'blank' }, firstPicture(), h('p', {}, t('first.lead')),
  h('div', { class: 'acts' }, btn(t('first.import'), () => openImport(), 'go', { id: 'start-import' }), btn(t('first.sample'), loadSample, 'tall', { id: 'start-sample' })))

function doneScreen() {
  const [shares, spending, signs] = GROUPS.map((g) => S.strip.find((c) => c.group === g))
  const whole = S.strip.length === 4 && S.strip.every((c) => c.state === 'fit') && S.book_balance != null && !S.counts.waiting && !S.counts.reason
  return h('div', { class: 'blank' },
    drawing('<svg width="64" height="64" viewBox="0 0 64 64" fill="none"><circle cx="32" cy="32" r="30" fill="var(--fit-soft)" stroke="var(--fit-line)"/><path d="m20 33 8 8 17-18" stroke="var(--fit)" stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/></svg>'),
    h('h2', { id: 'done', tabindex: -1 }, t('check.done')),
    whole && h('p', { class: 'hint' }, t('check.done_sum', { shares: money(shares.have), spending: money(spending.shared), signs: stripValue(signs), balance: money(S.book_balance) })),
    !closed() && btn(t('check.done_close'), () => go('close'), 'go', { id: 'go-close' }))
}

// ---------- the organizations ----------
async function openOrg(org, group = null) {
  if (!await mayLeave()) return
  Object.assign(U, { org, filter: group, at: null })
  Object.assign(HERE, { matched: null, many: null, soft: null })
  await load()
}
function orgTable() {
  const cell = (o, c) => {
    const name = t(`group.${c.group}`)
    const [kind, text] = stripState(c, 0, 0)
    return h('td', { 'data-label': name }, h('button', { class: 'state-cell', type: 'button', 'aria-label': [o.name, name, text, c.state !== 'none' && stripValue(c)].filter(Boolean).join(', '), onclick: () => openOrg(o.org, c.state === 'none' ? null : c.group) },
      stateTag(kind, text), c.state !== 'none' && h('span', { class: 'hint num' }, stripValue(c))))
  }
  return [
    h('div', { class: 'head' }, h('h1', {}, t('org.table')), h('span', { class: 'hint' }, t('org.table_hint')), h('span', { class: 'gap' }), sampleBox(), btn([svg('plus'), t('top.new_org')], () => editOrg(null), '', { id: 'org-new' })),
    h('div', { class: 'scroll orgs', id: 'orgs' }, h('table', {},
      h('thead', {}, h('tr', {}, h('th', {}, t('top.org')), GROUPS.slice(0, 4).map((g) => h('th', {}, t(`group.${g}`))), h('th', { class: 'end' }, t('check.title')), h('th', {}, t('org.month')))),
      h('tbody', {}, (S.table ?? []).map((o) => h('tr', { 'data-id': o.org },
        h('td', { class: 'who' }, h('button', { class: 'state-cell', type: 'button', onclick: () => openOrg(o.org) }, h('b', {}, o.name), o.owner && h('span', { class: 'hint' }, t('org.in_charge', { name: o.owner })))),
        o.strip.map((c) => cell(o, c)),
        h('td', { class: 'end left' }, h('span', { class: `pill ${o.open ? 'look' : ''}` }, t('unit.times', { n: o.open })), o.waiting > 0 && h('div', { class: 'hint' }, t('state.waits', { n: o.waiting }))),
        h('td', { class: 'shut' }, h('span', { class: 'hint lock' }, o.closed && svg('lock', 12), t(o.closed ? 'state.closed_month' : 'state.open_month')))))))),
  ]
}
/** Adds an organization, or changes `org`. Gives back its id, or null when the person closed the dialog. */
function editOrg(org) {
  return new Promise((resolve) => {
    let id = null
    const name = h('input', { id: 'org-name', value: org?.name ?? '', maxlength: 60, placeholder: t('org.name_hint'), 'aria-required': true, autocomplete: 'off' })
    const owner = h('input', { id: 'org-owner', value: org?.owner ?? '', maxlength: 60, autocomplete: 'off' })
    const wrong = h('p', { class: 'wrong', role: 'alert' })
    const fail = (text) => { wrong.textContent = text; name.setAttribute('aria-invalid', !name.value.trim()); name.focus() }
    const changed = () => name.value !== (org?.name ?? '') || owner.value !== (org?.owner ?? '')
    const save = async (over = false) => {
      if (!name.value.trim()) return fail(t('error.need_name'))
      let r
      const ok = await inDialog(fail, async () => {
        r = await call('save', { table: 'orgs', rows: [{ ...(org && { id: org.id, rev: org.rev }), values: { name: name.value.trim(), owner: owner.value.trim() } }], ...(over && { over }) })
        if (r.conflict) return
        id = org?.id ?? r.ids[0]
        U.org = id
        dialog.close(true)
        sayDone(t('said.saved'), r.undo)
      })
      if (!ok || !r.conflict) return
      wrong.replaceChildren(r.conflict.now ? `${t('edit.conflict')}. ${t('edit.now')}: ${r.conflict.now.name}, ${r.conflict.now.owner || t('unit.empty')} ` : t('edit.conflict_gone'), r.conflict.now ? btn(t('edit.use_mine'), () => save(true)) : '')
    }
    const remove = async () => {
      if (!await confirmAsk(t('ask.org_title', { name: org.name }), t('ask.org_body'), t('ask.delete_yes'), true)) return
      await inDialog(fail, async () => {
        const r = await call('org.delete', { org: org.id })
        Object.assign(U, { org: null, at: null, filter: null })
        dialog.close(true)
        say(t('said.deleted', { n: r.removed }))
      })
    }
    const form = h('form', { onsubmit: (e) => { e.preventDefault(); save() } }, field(t('org.name'), name), field(t('org.owner'), owner), wrong, h('button', { hidden: true }))
    const dialog = openDialog({
      id: 'org-edit', title: org ? t('top.edit_org') : S.orgs.length ? t('top.new_org') : t('org.first'), body: form, dirty: changed, onclose: () => resolve(id),
      foot: [org && btn(t('org.delete'), remove, 'quiet danger', { id: 'org-delete' }), h('span', { class: 'gap' }), btn(t('edit.cancel'), () => dialog.close()), btn(t('org.save'), () => save(), 'go', { id: 'org-save' })],
    })
    dialog.box.classList.add('small')
    name.focus()
  })
}

// ---------- the keyboard ----------
addEventListener('keydown', (e) => {
  if (U.tab !== 'check' || !S || e.isComposing || e.defaultPrevented || document.querySelector('dialog[open]')) return
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    if (!e.target.closest?.('#list') || e.target.matches('input:not([type=checkbox])')) return
    const lines = [...document.querySelectorAll('#list .item, #list .fold')].map((x) => x.querySelector('input') ?? x)
    const to = lines[lines.indexOf(e.target) + (e.key === 'ArrowDown' ? 1 : -1)]
    if (!to) return
    e.preventDefault()
    to.focus()
  } else if (e.key === 'Escape') {
    if (HERE.many) pickMany(false)
    else if (HERE.matched) setMatched(null).then(() => byId('matched')?.focus())
    else if (e.target.closest?.('#detail')) {
      if (isNarrow()) backToList()
      else document.querySelector('#list [aria-current="true"]')?.focus()
    }
  }
})
