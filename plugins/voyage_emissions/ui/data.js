// The data screen: the reports, what has to be put right in them, and the fuels' factors.
const DATA_TABS = ['reports', 'checks', 'fuels']
const REPORTS_AT_ONCE = 200
let reportPages = { of: '', n: 1 }
/** Reasons being typed, by check: { ship, text }. The screen may be read again meanwhile. */
const checkReasons = new Map()

function drawData() {
  const tab = U.dataTab
  const read = { reports: readReports, checks: async () => null, fuels: async () => (await call('fuels')).fuels }[tab]
  return show(async () => {
    const [{ ships }, body] = await Promise.all([call('checks', { ship: U.ship }), read()])
    // A check that something else settled takes its reason with it.
    const open = new Set(ships.flatMap((s) => s.items.map((c) => c.key)))
    for (const [key, { ship }] of checkReasons) if (!open.has(key) && (U.ship == null || U.ship === ship)) checkReasons.delete(key)
    return { ships, body }
  }, ({ ships, body }) => {
    const left = ships.reduce((n, s) => n + s.items.length, 0)
    const turnTo = (x) => { byId('view').dataset.key = ''; go('data', { dataTab: x }) }
    return h('div', { class: 'data' },
      h('div', { class: 'data-tabs' }, DATA_TABS.map((x) => h('button', { type: 'button', id: 'tab-' + x, 'data-tab': x, 'aria-current': x === tab ? 'page' : null, onclick: () => turnTo(x) }, t('data.' + x), x === 'checks' && left > 0 && ` ${comma(left)}`))),
      { reports: () => reportTable(body, ships), checks: () => checkList(ships), fuels: () => fuelTable(body) }[tab]())
  })
}

/** Up and down move between the buttons that open a row. */
function arrowsMove(box, selector) {
  box.addEventListener('keydown', (e) => {
    if ((e.key !== 'ArrowDown' && e.key !== 'ArrowUp') || !e.target.matches(selector)) return
    const all = [...box.querySelectorAll(selector)]
    e.preventDefault()
    all[all.indexOf(e.target) + (e.key === 'ArrowDown' ? 1 : -1)]?.focus()
  })
  return box
}

// ---------- the reports ----------
async function readReports() {
  const of = [U.ship, U.year].join()
  if (reportPages.of !== of) reportPages = { of, n: 1 }
  const ask = (n) => call('reports', { ship: U.ship, year: U.year, offset: n * REPORTS_AT_ONCE })
  const all = await ask(0)
  for (let n = 1; n < reportPages.n && all.rows.length < all.total; n++) all.rows.push(...(await ask(n)).rows)
  return all
}
function reportTable({ total, last, rows }, ships) {
  const mine = last.filter((s) => U.ship == null || s.ship === U.ship)
  const any = mine.some((s) => s.n > 0)
  const flagged = new Set(ships.flatMap((s) => s.items.map((c) => c.report)))
  const oneShip = U.ship != null
  const row = (r) => h('tr', { class: 'opens', 'data-id': r.id, onclick: () => editReport(r.id) },
    h('td', { class: 'num' }, h('button', { type: 'button', class: 'row-open', id: 'report-' + r.id }, flagged.has(r.id) && h('i', { class: 'flagged', role: 'img', 'aria-label': t('band.fix') }), dayTime(r.at))),
    !oneShip && h('td', {}, shipName(r.ship)), h('td', {}, t('event.' + r.kind)),
    h('td', {}, [portName(r.port), portName(r.to_port)].filter(Boolean).join(' → ')),
    h('td', { class: 'n' }, amount(r.dist, 1)), h('td', { class: 'num' }, fuelText(r.used)), h('td', { class: 'dim via' }, t('via.' + r.via)))
  return [
    h('div', { class: 'data-bar' }, h('ul', { class: 'last num' }, mine.map((s) => h('li', {}, s.at == null ? t('data.last_none', { name: s.name }) : t('data.last', { name: s.name, date: day(s.at) })))),
      any && h('div', { class: 'data-acts' }, btn(t('data.export'), () => saveFile({ what: 'reports', format: 'csv', ship: U.ship, year: U.year }), '', { id: 'export-reports', disabled: !total }), btn(t('data.range'), openRange, '', { id: 'range' }))),
    !rows.length ? h('div', { class: 'nothing' }, h('p', {}, t(any ? 'data.empty_year' : 'data.empty')), h('div', { class: 'nothing-acts' }, btn(t('top.put_one'), () => editReport(null, { ship: U.ship }), 'accent'), btn(t('top.put_file'), () => openCsv())))
      : h('div', { class: 'sheet' }, arrowsMove(h('table', { class: 'reports' }, h('thead', {}, h('tr', {}, h('th', {}, t('data.time')), !oneShip && h('th', {}, t('data.ship')), h('th', {}, t('data.event')), h('th', {}, t('data.port')),
        h('th', { class: 'n' }, `${t('data.dist')} (${t('common.unit_nm')})`), h('th', {}, `${t('data.fuel')} (t)`), h('th', { class: 'via' }, t('data.via')))), h('tbody', {}, rows.map(row))), '.row-open')),
    rows.length < total && h('p', { class: 'more-rows' }, btn(t('common.more', { n: Math.min(REPORTS_AT_ONCE, total - rows.length) }), () => { reportPages.n++; drawData() }, '', { id: 'more-reports' })),
  ]
}
/** Deletes the reports of a ship between two days, after saying how many. */
function openRange() {
  const ask = { ship: U.ship ?? S.ships[0].id, from: '', to: '' }
  let n = null, turn = 0
  const said = h('p', { class: 'range-said', role: 'status' })
  const button = btn(t('data.range'), remove, 'danger', { id: 'range-delete', disabled: true })
  const from = h('input', { type: 'date', required: true, oninput: (e) => { ask.from = e.target.value; count() } })
  const to = h('input', { type: 'date', required: true, oninput: (e) => { ask.to = e.target.value; count() } })
  // The last day counts to its end.
  const span = () => ({ ship: ask.ship, from: fromParts(ask.from), to: fromParts(ask.to) == null ? null : fromParts(ask.to) + 1440 })
  async function count() {
    const mine = ++turn, x = span()
    n = null
    button.disabled = true
    said.textContent = ''
    if (x.from == null || x.to == null) return
    if (x.to <= x.from) { said.append(h('span', { class: 'bad' }, t('bad.order'))); return }
    try { const r = await call('range.count', x); if (mine === turn) n = r.n } catch (e) { return sayError(e) }
    if (mine !== turn) return
    said.textContent = n ? t('data.range_count', { n }) : t('data.range_none')
    button.disabled = !n
  }
  async function remove() {
    const x = span()
    if (!(await confirmAsk(t('data.range_ask', { name: shipName(x.ship), n }), t('data.range_body', { from: day(x.from), to: day(x.to - 1440) }), t('common.delete'), true))) return
    const r = await mutate('range.delete', x, { said: (a) => t('data.deleted', { n: a.n }) })
    if (r?.ok) pane.close()
    else if (r?.errors) showErrors(box, r.errors)
  }
  const box = h('div', {}, shipSelect(ask.ship, (v) => { ask.ship = v; count() }), h('div', { class: 'two' }, field(t('data.range_from'), from, { name: 'from' }), field(t('data.range_to'), to, { name: 'to' })), said)
  const pane = openSide({ id: 'range', title: t('data.range'), body: () => box, foot: () => [btn(t('common.close'), () => closeSide()), button], gone: () => !S.ships.some((s) => s.id === ask.ship) })
}

// ---------- what to put right ----------
/** A check as a sentence. */
function checkText({ kind, vars = {} }) {
  const words = { ...vars }
  for (const [key, digits] of Object.entries({ hours: 1, miles: 1, knots: 1, daily: 1, usual: 1, said: 3, should: 3 })) if (typeof vars[key] === 'number') words[key] = amount(vars[key], digits)
  if (vars.year != null) words.year = String(vars.year)
  if (vars.machine) words.machine = t('machine.' + vars.machine)
  return t('check.' + kind, words)
}
/** Goes to where a check is put right. */
async function goFix(check, ship) {
  const { kind, vars = {} } = check
  const fuel = S.fuels.find((f) => f.name === vars.fuel)
  if (kind === 'no_engine') return editShip(S.ships.find((s) => s.id === ship))
  if (kind === 'no_slip' || (kind === 'no_proof' && fuel?.own)) return editFuel(fuel)
  if (kind === 'year_end') return editReport(null, { ship, kind: 'noon', at: Date.UTC(vars.year + 1, 0, 1) / 60000 })
  let name = { no_distance: 'dist', fast: 'dist', fast_zero: 'dist', port_differs: 'port', no_region: 'port.region', future: 'at', missing_arr: 'at', missing_dep: 'at', missing_anchor: 'at' }[kind] ?? 'used.0.t'
  if (kind === 'left' || kind === 'no_region') try {
    const r = await call('report', { id: check.report })
    if (kind === 'left') name = `rob.${Math.max(0, r.rob.findIndex((x) => x.fuel === fuel?.id))}.t`
    else if (r.port?.region !== '') name = 'to_port.region'
  } catch (e) { return sayError(e) }
  return editReport(check.report, { field: name })
}
const MISSING = { missing_arr: 'arr', missing_dep: 'dep', missing_anchor: 'anchor' }
function checkList(ships) {
  if (!ships.length) return h('div', { class: 'nothing' }, h('p', {}, h('b', {}, t('check.none'))), h('p', { class: 'dim' }, t('check.none_body')))
  const after = async (work) => tellGone(await work)
  const item = (c, ship) => {
    const note = h('input', { name: 'reason-' + c.key, maxlength: 300, placeholder: t('check.ok_reason'), 'aria-label': t('check.ok_reason'), value: checkReasons.get(c.key)?.text ?? '', oninput: (e) => checkReasons.set(c.key, { ship, text: e.target.value }) })
    const why = !c.block && h('div', { class: 'ck-why', hidden: !checkReasons.has(c.key) }, note)
    const ok = () => after(mutate('check.confirm', { key: c.key, reason: (checkReasons.get(c.key)?.text ?? '').trim() }, { said: t('check.ok_done'), kept: () => checkReasons.delete(c.key) }))
    note.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !composing(e)) ok() })
    return h('li', { class: 'ck', 'data-id': c.key, 'data-check': c.kind }, h('span', { class: 'ck-tag ' + (c.block ? 'b' : 'c') }, t(c.block ? 'check.block' : 'check.confirm')),
      h('div', {}, h('b', { class: 'num' }, checkText(c)), h('p', { class: 'dim num ck-where' }, [t('check.where', { time: dayTime(c.at), event: c.event ? t('event.' + c.event) : '' }), c.from_name && c.to_name && `${c.from_name} → ${c.to_name}`].filter(Boolean).join(' · '),
        !c.block && [' · ', link(t('check.ok_reason'), () => { why.hidden = !why.hidden; if (!why.hidden) note.focus() }, { class: 'link do-why' })]), why),
      h('div', { class: 'ck-acts' }, c.fix && btn(t('check.fix_to', { value: amount(c.fix.value) }), () => after(mutate('check.fix', { key: c.key }, { said: t('check.fixed') })), 'accent do-fix'),
        MISSING[c.kind] && btn(t('report.new'), () => editReport(null, { ship, kind: MISSING[c.kind], onDay: toParts(c.at).date }), 'do-new'),
        btn(t('common.edit'), () => goFix(c, ship), 'do-edit'), !c.block && btn(t('check.ok'), ok, 'do-ok')))
  }
  return ships.map((s) => h('section', { class: 'checks' }, h('header', {}, h('b', {}, s.name), h('span', { class: 'gap' }), btn(t('check.mail'), () => openMail(s), '', { id: 'mail-' + s.ship })), h('ul', {}, s.items.map((c) => item(c, s.ship)))))
}

const LANGUAGES = ['en', 'ko', 'ja', 'zh-Hans', 'es', 'fr', 'pt-BR']
const languageName = (code) => { try { return new Intl.DisplayNames([code], { type: 'language' }).of(code) } catch { return code } }
/** A draft of what to ask the crew. It is copied, never sent. */
function openMail(ship) {
  let to = 'en', drafted = '', turn = 0
  const area = h('textarea', { id: 'mail-text', rows: 16 })
  const state = h('p', { class: 'busy', role: 'status' })
  async function write(before = to) {
    if (area.value.trim() && area.value !== drafted && !(await confirmAsk(t('common.unsaved'), t('common.unsaved_body'), t('common.discard'), true))) { to = before; pick.value = to; return }
    const mine = ++turn, was = area.value
    state.replaceChildren(spin(), t('mail.writing'))
    try {
      const r = await call('mail', { ship: ship.ship, lang: to })
      if (mine !== turn) return
      state.replaceChildren(r.by === 'model' ? '' : t('mail.by_rules'))
      // Someone who began to write meanwhile keeps their words.
      if (area.value === was) area.value = drafted = r.text
    } catch (e) { if (mine === turn) state.replaceChildren(h('span', { class: 'bad' }, errorText(e))) }
  }
  const pick = select(to, LANGUAGES.map((l) => [l, languageName(l)]), (v) => { const before = to; to = v; write(before) })
  openSide({ id: 'mail', title: `${t('mail.title')}: ${ship.name}`, dirty: () => !!area.value.trim() && area.value !== drafted, onclose: () => { turn++ },
    body: () => [field(t('mail.lang'), pick, { name: 'lang' }), field(t('mail.title'), area, { name: 'text', hint: t('mail.hint') }), state],
    foot: () => [btn(t('mail.write'), () => write(), 'quiet', { id: 'mail-write' }), h('span', { class: 'gap' }), btn(t('common.close'), () => closeSide()), btn([svg('copy'), t('common.copy')], () => { drafted = area.value; copyText(area.value) }, 'accent', { id: 'mail-copy' })] })
  write()
}

// ---------- the fuels ----------
const isLpg = (f) => f.id.startsWith('LPG')
function fuelTable(fuels) {
  const cell = (x, digits) => h('td', { class: 'n' }, x == null ? h('span', { class: 'dim' }, '–') : amount(x, digits))
  const percent = (x) => x == null ? null : x * 100
  return [
    h('div', { class: 'sheet' }, arrowsMove(h('table', { class: 'fuels' }, h('thead', {}, h('tr', {}, h('th', {}, t('fuels.name')), h('th', {}, t('fuels.class')), ['co2', 'ch4', 'n2o', 'slip', 'lcv', 'e', 'ghg'].map((k) => h('th', { class: 'n' }, t('fuels.' + k))))),
      h('tbody', {}, fuels.map((f) => {
        const open = f.own || isLpg(f)
        // The slip of LNG, and with it the intensity, comes from each ship's engine.
        const lng = f.id === 'LNG'
        return h('tr', { class: open ? 'opens' : null, 'data-id': f.id, 'data-fuel': f.id, onclick: open ? () => editFuel(f) : null }, h('td', {}, open ? h('button', { type: 'button', class: 'row-open', id: 'fuel-' + f.id }, f.name, ' ', svg('edit', 13)) : f.name, f.own && h('span', { class: 'ck-tag n' }, t('fuels.own'))),
          h('td', {}, t('class.' + f.class)), cell(f.co2, 6), cell(f.ch4, 6), cell(f.n2o, 6), cell(lng ? null : percent(f.slip), 4), cell(f.lcv, 6), cell(f.e, 4), cell(lng ? null : f.ghg, 4))
      }))), '.row-open')),
    h('p', { class: 'below' }, btn([svg('plus', 14), t('fuels.new')], () => editFuel(null), '', { id: 'add-fuel' })),
    h('div', { class: 'fuel-notes dim' }, h('p', {}, t('fuels.lng')), h('p', {}, t('fuels.source')), h('p', {}, t('fuels.left_out'))),
  ]
}
/** A fuel of the person's own, or only the slip of a built-in LPG. */
function editFuel(fuel) {
  const own = !fuel || fuel.own
  const f = fuel ? { ...fuel } : { id: null, name: '', class: 'fossil', co2: null, ch4: null, n2o: null, slip: null, lcv: null, e: null, certified: false, own: true }
  const whole = (x) => x == null || Number.isNaN(x) ? x : Number(x.toFixed(9))
  const set = (key) => (v) => { f[key] = v }
  const bar = h('div')
  const slip = field(t('fuels.slip'), numberInput('slip', whole(f.slip == null ? null : f.slip * 100), (v) => { f.slip = v == null ? null : whole(v / 100) }))
  const number = (key) => field(t('fuels.' + key), numberInput(key, f[key], set(key)))
  const proof = h('label', { class: 'tick', 'data-field': 'certified' }, h('input', { type: 'checkbox', name: 'certified', checked: f.certified, onchange: (e) => { f.certified = e.target.checked } }), t('fuels.certified'))
  const showProof = () => { proof.hidden = f.class === 'fossil' }
  const fields = own ? [field(t('fuels.name'), h('input', { value: f.name, maxlength: 60, autocomplete: 'off', oninput: (e) => set('name')(e.target.value) }), { name: 'name' }),
    field(t('fuels.class'), select(f.class, ['fossil', 'bio', 'synth'].map((c) => [c, t('class.' + c)]), (v) => { f.class = v; showProof() }), { name: 'class' }),
    h('div', { class: 'two' }, number('co2'), number('lcv'), number('ch4'), number('n2o'), slip, number('e')), proof] : [slip]
  showProof()
  const box = enterSaves(h('div', {}, bar, fields), () => save())
  const first = snapshot(f)
  async function save(force = false) {
    const args = own ? { ...f, certified: f.class !== 'fossil' && f.certified } : { id: f.id, slip: f.slip, rev: f.rev }
    if (await trySave({ box, method: 'fuel.save', args: { fuel: args, force }, said: t('common.saved'), other })) pane.close()
  }
  function other(answer, focus = true) {
    const now = answer.conflict
    const keys = own ? ['name', 'co2', 'ch4', 'n2o', 'slip', 'lcv', 'e'] : ['slip']
    const text = (x, k) => k === 'slip' ? amount(x.slip == null ? null : x.slip * 100, 4) : typeof x[k] === 'number' ? amount(x[k], 6) : x[k] ?? ''
    bar.replaceChildren(conflictBar(answer, { diff: now ? keys.filter((k) => now[k] !== fuel[k]).map((k) => [t('fuels.' + k), text(now, k) || '–']) : [], show: () => leaveFor(() => editFuel(now)), mine: () => save(true), add: own && (() => { f.id = null; save() }) }))
    if (focus) bar.querySelector('button')?.focus()
  }
  async function remove() {
    const r = await mutate('fuel.delete', { id: f.id }, { said: t('common.deleted') })
    if (r?.ok || r?.gone) pane.close()
    tellGone(r)
    if (r?.in_use) bar.replaceChildren(h('div', { class: 'err', role: 'alert' }, t('fuels.in_use')))
  }
  const pane = openSide({ id: 'fuel', title: t(fuel ? own ? 'fuels.edit' : 'fuels.slip_edit' : 'fuels.new', { name: f.name }), body: () => box, foot: () => saveFoot(() => save(), fuel?.own && remove), dirty: () => snapshot(f) !== first,
    gone: fuel && (() => !S.fuels.some((x) => x.id === fuel.id)), stay: () => other({ gone: true }, false) })
}
