// The papers: statements for one voyage or a period, and the yearly returns.
const STATUS_STEPS = { draft: [['sent', 'mark_sent']], sent: [['settled', 'mark_settled'], ['draft', 'mark_draft']], settled: [['sent', 'mark_unsettled']] }

/** The server's own page: it has escaped every value in it. */
function paperOf(html) {
  const box = h('div', { class: 'sheet-of-paper' })
  box.innerHTML = html
  return box
}
const statusText = (x) => t('statements.' + (x.replaced || x.replaced_by ? 'replaced' : x.status))
/** Whose share it is, how many allowances and how much money. */
function netLine(party, net) {
  return [h('span', { class: 'dim' }, party ? t('statements.share', { name: party }) : t('statements.party_all')), h('b', { class: 'net' }, t('common.pieces', { n: num(net.eua, 3) })), net.money_eur != null && h('b', { class: 'net sea' }, money(net.money_eur, 'EUR')),
    net.uka > 0 && h('span', { class: 'net-uk' }, `${t('paper.uk')} `, h('b', {}, t('common.pieces', { n: num(net.uka, 3) })), net.money_gbp != null && [' ', h('b', {}, money(net.money_gbp, 'GBP'))]),
    net.fueleu != null && h('span', {}, `${t('paper.fueleu')} `, h('b', { class: net.fueleu < 0 ? 'neg' : 'pos' }, `${signed(net.fueleu, 3)} t`), net.penalty > 0 && [' ', h('b', {}, money(net.penalty, 'EUR'))])]
}

// ---------- the list and one statement ----------
function drawStatements() {
  if (U.statement === 'new') { ASK ??= freshAsk(); return drawNewStatement() }
  return show(async () => {
    const { rows } = await call('statements', { ship: U.ship, year: U.year })
    const first = rows[0]?.id
    let one = null
    if (U.statement ?? first) try { one = await call('statement', { id: U.statement ?? first }) } catch (e) {
      if (!/no_statement/.test(e.message) || U.statement == null) throw e
      U.statement = null
      lost = true
      if (first) one = await call('statement', { id: first })
    }
    return { rows, one }
  }, ({ rows, one }) => {
    if (!one) return h('div', { class: 'nothing papers-none' }, h('p', {}, t('statements.empty')), btn(t('statements.new'), () => newStatement(), 'accent', { id: 'new-statement' }))
    const row = (x) => h('button', { type: 'button', class: 'p-row', 'data-id': x.id, 'data-statement': x.id, id: 'statement-' + x.id, 'aria-current': x.id === one.id ? 'true' : null, onclick: () => go('statements', { statement: x.id }) },
      h('b', { class: 'num' }, x.no, x.version > 1 && ` · ${t('statements.version', { n: x.version })}`), h('b', { class: 'num right' }, num(x.eua, 3)),
      h('span', { class: 'dim num' }, [x.ship_names.join(', '), x.title, x.party ?? t('statements.party_all')].join(' · ')),
      h('span', { class: 'right' }, x.changed && !x.replaced ? h('span', { class: 'ck-tag c' }, t('statements.data_changed')) : h('span', { class: 'dim' }, statusText(x))))
    return h('div', { class: 'papers', 'data-picked': U.statement != null }, h('div', { class: 'p-list', 'data-scroll': 'papers' }, h('div', { class: 'p-top' }, btn(t('statements.new'), () => newStatement(), 'accent', { id: 'new-statement' })), arrowsMove(h('div', {}, rows.map(row)), '.p-row')), statementDesk(one))
  })
}
function statementDesk(one) {
  const old = !!one.replaced_by, draft = one.status === 'draft' && !old
  async function mark(status) {
    const r = await mutate('statement.set', { id: one.id, rev: one.rev, status }, { said: t('statements.' + status) })
    if (r?.gone) return tellGone(r)
    if (r && !r.ok) { say(t('report.conflict'), { error: true }); reload() }
  }
  async function renew() {
    const r = await mutate('statement.renew', { id: one.id }, { said: (x) => t('statements.renewed', { n: x.version }), kept: (x) => { U.statement = x.id } })
    if (r?.blocks) say(t('statements.blocked', { n: r.blocks.length }), { error: true, ms: 8000, act: [t('common.edit'), () => goFix(r.blocks[0], blockShip(r.blocks[0]))] })
  }
  async function remove() {
    if (!(await confirmAsk(t('statements.delete_ask', { no: one.no }), t('statements.delete_body'), t('common.delete'), true))) return
    tellGone(await mutate('statement.delete', { id: one.id }, { said: t('common.deleted'), kept: () => { U.statement = null } }))
  }
  async function copy() { try { copyText((await call('statement.summary', { id: one.id })).text) } catch (e) { sayError(e) } }
  const [next, ...back] = old ? [] : STATUS_STEPS[one.status]
  return h('div', { class: 'desk', 'data-scroll': 'desk-' + one.id },
    h('div', { class: 'deskhead num' }, btn([svg('left', 14), t('common.back')], () => go('statements', { statement: null }), 'small to-list'), netLine(one.party, one.net), h('span', { class: 'gap' }), h('span', { class: 'ck-tag n', id: 'st-status' }, statusText(one))),
    old && h('p', { class: 'desk-note' }, link(t('paper.replaced'), () => go('statements', { statement: one.replaced_by }))),
    one.changed && !old && h('div', { class: 'desk-note warn num', role: 'status' }, h('span', {}, t('statements.changed_body', { was: num(one.changed.was, 3), now: num(one.changed.now, 3) })), h('span', { class: 'gap' }), btn(t('statements.renew'), renew, 'small', { id: 'st-renew' })),
    paperOf(one.html),
    h('div', { class: 'deskfoot' }, next && btn(t('statements.' + next[1]), () => mark(next[0]), next[0] === 'sent' && one.status === 'settled' ? '' : 'accent', { id: next[0] === 'settled' ? 'st-settle' : 'st-send' }),
      btn(t('statements.html'), () => saveFile({ what: 'statement', format: 'html', id: one.id }), '', { id: 'st-html' }), btn(t('statements.csv'), () => saveFile({ what: 'statement', format: 'csv', id: one.id }), '', { id: 'st-csv' }), btn(t('statements.summary'), copy, '', { id: 'st-summary' }),
      h('div', { class: 'rest' }, back.map(([status, key]) => btn(t('statements.' + key), () => mark(status), 'quiet', { id: 'st-back' })),
      btn(t('statements.explain'), () => editNote(one), 'quiet', { id: 'st-explain', disabled: !draft, title: draft ? null : t('statements.note_locked') }), btn(t('common.delete'), remove, 'quiet danger', { id: 'st-delete' }))))
}
/** The explanation: a draft is written into the field, a person changes and saves it. */
function editNote(one) {
  let drafted = one.note, turn = 0
  const area = h('textarea', { rows: 12, maxlength: 4000, value: one.note })
  const state = h('p', { class: 'busy', role: 'status' }), bar = h('div')
  const box = h('div', {}, bar, field(t('statements.note'), area, { name: 'note' }), state)
  async function write() {
    if (area.value.trim() && !(await confirmAsk(t('common.unsaved'), t('common.unsaved_body'), t('common.discard'), true))) return
    const mine = ++turn, was = area.value
    state.replaceChildren(spin(), t('statements.explaining'))
    try {
      const r = await call('statement.explain', { id: one.id })
      if (mine !== turn) return
      state.replaceChildren(r.by === 'model' ? '' : t('statements.explained_rules'))
      if (area.value === was) area.value = drafted = r.text
    } catch (e) { if (mine === turn) state.replaceChildren(h('span', { class: 'bad' }, errorText(e))) }
  }
  async function save(force = false) {
    if (await trySave({ box, method: 'statement.set', args: { id: one.id, rev: one.rev, note: area.value.trim(), force }, said: t('common.saved'), other })) pane.close()
  }
  function other(answer) {
    bar.replaceChildren(conflictBar(answer, { diff: answer.conflict ? [[t('statements.note'), answer.conflict.note || '–']] : [], show: () => leaveFor(async () => { try { editNote(await call('statement', { id: one.id })) } catch (e) { sayError(e) } }), mine: () => save(true) }))
    bar.querySelector('button')?.focus()
  }
  const pane = openSide({ id: 'note', title: `${t('statements.note')}: ${one.no}`, body: () => box, dirty: () => area.value !== one.note, onclose: () => { turn++ },
    gone: () => notThere('statement', { id: one.id }, /no_statement/), stay: () => other({ gone: true }),
    foot: () => [btn(t('statements.explain'), write, 'quiet', { id: 'note-write' }), h('span', { class: 'gap' }), btn(t('common.close'), () => closeSide()), btn(t('common.save'), () => save(), 'accent', { id: 'save' })] })
  if (!one.note) write()
}

// ---------- a new statement ----------
/** What the new statement is asked for. A party or a price that is `undefined` has not been chosen by the person. */
let ASK = null
let askTurn = 0
const freshAsk = (ask = {}) => ({ kind: 'voyage', voyage: null, ships: U.ship ? [U.ship] : S.ships.map((s) => s.id), from: `${U.year}-01-01`, to: `${U.year}-12-31`, party: undefined, eua: undefined, uka: undefined, lang, last: null, told: null, ...ask })
function newStatement(ask = {}) {
  ASK = freshAsk(ask)
  byId('view').dataset.key = ''
  return go('statements', { statement: 'new' })
}
/** What goes to the server, or null while something is missing. The last day counts to its end. */
function askArgs() {
  const { kind, voyage, ships, party } = ASK, from = fromParts(ASK.from), to = fromParts(ASK.to)
  if (kind === 'voyage' ? !voyage : !ships.length || from == null || to == null || to < from) return null
  if (Number.isNaN(ASK.eua) || Number.isNaN(ASK.uka)) return null
  return { kind, ...(kind === 'voyage' ? { voyage } : { ships, from, to: to + 1440 }), party, eua_price: ASK.eua, uka_price: ASK.uka, lang: ASK.lang }
}
function drawNewStatement() {
  // Someone is typing: only the numbers are asked for again, the fields stay.
  const at = document.activeElement
  if (ASK.again && at?.matches('.p-form input:not([type=checkbox])')) return ASK.again()
  return show(async () => {
    const { rows } = await call('voyages', { ship: U.ship, year: U.year, q: '', scope: '', status: '', sort: 'date' })
    if (ASK.voyage && !rows.some((v) => v.id === ASK.voyage)) try { rows.unshift(await call('voyage', { id: ASK.voyage })) } catch { ASK.voyage = null }
    ASK.voyage ??= (rows.find((v) => v.state === 'done' && !v.statement) ?? rows.find((v) => v.state === 'done'))?.id ?? null
    return rows
  }, paintNewStatement)
}
function paintNewStatement(voyages) {
  const mine = ASK
  const voyageName = (v) => `${v.state === 'berth' ? t('voyages.berth_only', { port: portName(v.from) || t('voyages.unknown_port') }) : `${portName(v.from) || t('voyages.unknown_port')} → ${portName(v.to) || t('voyages.unknown_port')}`}, ${span(v.start, v.end)}${v.state === 'open' ? ` (${t('voyages.open')})` : ''}${U.ship ? '' : ` · ${v.ship_name}`}`
  const party = select('', [], (v) => { mine.party = v ? Number(v) : null; ask() }, { id: 'st-party' })
  const price = (key, id) => numberInput(key + '_price', mine[key], (v) => { mine[key] = v; ask() }, { id })
  const eua = price('eua', 'st-eua'), uka = price('uka', 'st-uka')
  const blocks = h('div', { class: 'blocks', role: 'status' }), desk = h('div', { class: 'desk', 'data-scroll': 'desk-new' })
  const make = btn(t('statements.make'), create, 'accent', { id: 'st-make', disabled: true })
  const changed = () => { mine.told = null; ask() }
  const picks = h('div')
  function paintPicks() {
    const check = (s) => h('label', { class: 'tick' }, h('input', { type: 'checkbox', name: 'ships', value: s.id, checked: mine.ships.includes(s.id), onchange: (e) => { mine.ships = S.ships.map((x) => x.id).filter((id) => id === s.id ? e.target.checked : mine.ships.includes(id)); changed() } }), s.name)
    const date = (key) => field(t('statements.' + key), h('input', { type: 'date', required: true, value: mine[key], oninput: (e) => { mine[key] = e.target.value; changed() } }), { name: key })
    picks.replaceChildren(...(mine.kind === 'voyage'
      ? [field(t('statements.voyage'), select(mine.voyage ?? '', [...(mine.voyage ? [] : [['', '–']]), ...voyages.map((v) => [v.id, voyageName(v)])], (v) => { mine.voyage = v || null; changed() }, { id: 'st-voyage' }), { name: 'voyage' })]
      : [h('div', { class: 'f', role: 'group', 'aria-label': t('statements.ships'), 'data-field': 'ships' }, h('p', { class: 'f-label' }, t('statements.ships')), h('div', { class: 'ticks' }, S.ships.map(check))), h('div', { class: 'two' }, date('from'), date('to'))]))
  }
  const kinds = h('div', { class: 'seg-pick', role: 'group' }, ['voyage', 'period'].map((k) => h('button', { type: 'button', 'data-kind': k, 'aria-pressed': String(mine.kind === k), onclick: () => {
    mine.kind = k
    for (const x of kinds.children) x.setAttribute('aria-pressed', String(x.dataset.kind === k))
    paintPicks()
    changed()
  } }, t('statements.kind_' + k))))
  const form = h('div', { class: 'p-form', 'data-scroll': 'papers' }, h('div', { class: 'p-title' }, h('h2', {}, t('statements.new')), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), leave, { id: 'st-close' })),
    h('div', { class: 'p-fields' }, kinds, picks, field(t('statements.party'), party, { name: 'party' }), h('div', { class: 'two' }, field(t('statements.eua_price'), eua), field(t('statements.uka_price'), uka)), h('p', { class: 'hint under' }, t('statements.price_hint')), !S.settings.company && h('p', { class: 'hint under' }, t('paper.no_company')),
      field(t('statements.lang'), select(mine.lang, LANGUAGES.map((l) => [l, languageName(l)]), (v) => { mine.lang = v; ask() }), { name: 'lang' })),
    h('div', { class: 'p-make' }, blocks, make))
  function leave() { ASK = null; askTurn++; go('statements', { statement: null }) }

  let timer
  function ask(wait = 250) {
    askTurn++
    make.disabled = true
    clearTimeout(timer)
    timer = setTimeout(preview, wait)
  }
  async function preview() {
    const turn = askTurn, args = askArgs()
    showErrors(form, wrongNumbers(form).concat(mine.kind === 'period' && mine.from && mine.to && mine.to < mine.from ? [{ field: 'to', key: 'order' }] : []), false)
    if (!args) { mine.last = null; return paint() }
    desk.setAttribute('aria-busy', 'true')
    let p
    try { p = await call('statement.preview', args) } catch (e) {
      if (turn !== askTurn) return
      mine.last = null
      paint()
      return desk.replaceChildren(h('div', { class: 'err', role: 'alert' }, h('span', {}, errorText(e)), h('span', { class: 'gap' }), btn(t('error.retry'), () => ask(0))))
    }
    if (turn !== askTurn || ASK !== mine) return
    if (p.errors) { mine.last = null; paint(); return showErrors(form, p.errors, false) }
    // The first answer brings the parties; the first of them is what a statement is usually for.
    const wanted = mine.party === undefined || (mine.party !== null && !p.parties.some((x) => x.id === mine.party)) ? p.parties[0]?.id ?? null : mine.party
    const again = wanted !== null && wanted !== args.party
    mine.party = wanted
    mine.last = p
    paint()
    if (again) ask(0)
  }
  function paint() {
    const p = mine.last
    desk.removeAttribute('aria-busy')
    const several = new Set(p?.parties.map((x) => x.ship)).size > 1
    if (p || !party.length) party.replaceChildren(...[['', t('statements.party_all')], ...(p?.parties ?? []).map((x) => [x.id, `${x.name}, ${amount(x.share, 2)}%${several ? ` · ${shipName(x.ship)}` : ''}`])].map(([v, text]) => h('option', { value: v }, text)))
    party.value = mine.party ?? ''
    for (const [input, key] of [[eua, 'eua'], [uka, 'uka']]) if (mine[key] === undefined && p) input.value = inField(p.prices[key])
    const items = p?.blocks ?? []
    blocks.replaceChildren(...[mine.told && h('p', { class: 'note warn' }, mine.told), p?.need_arrival && h('p', { class: 'note warn' }, t('statements.need_arrival')), items.length > 0 && h('p', { class: 'blocked' }, t('statements.blocked', { n: items.length })),
      ...items.map((b) => h('button', { type: 'button', class: 'block', 'data-check': b.kind, onclick: () => goFix(b, b.ship) }, h('span', { class: 'ck-tag ' + (b.block ? 'b' : 'c') }, t(b.block ? 'check.block' : 'check.confirm')), h('span', {}, h('b', { class: 'num' }, checkText(b)), h('span', { class: 'dim num' }, `${b.ship_name}, ${dayTime(b.at)}`)), svg('right', 14)))].filter(Boolean))
    make.disabled = !p || p.need_arrival || items.length > 0
    desk.replaceChildren(...(p ? [h('div', { class: 'deskhead num' }, netLine(p.parties.find((x) => x.id === mine.party)?.name, p.net), h('span', { class: 'gap' }), h('span', { class: 'ck-tag n' }, t('statements.preview'))), paperOf(p.html)] : mine.kind === 'voyage' && !voyages.length ? [h('div', { class: 'nothing' }, h('p', {}, t('voyages.empty')))] : []))
  }
  async function create() {
    if (make.disabled) return
    make.disabled = true
    askTurn++
    const r = await mutate('statement.create', { ...askArgs(), stamp: mine.last.stamp }, { said: (x) => t('statements.made', { no: x.no }), kept: (x) => { ASK = null; U.statement = x.id } })
    if (r?.ok) return
    if (r?.changed) { mine.last = r.changed; mine.told = t('statements.changed') }
    if (r?.blocks) mine.last = { ...mine.last, blocks: r.blocks }
    paint()
    if (r?.errors) showErrors(form, r.errors)
  }
  mine.again = () => ask(0)
  paintPicks()
  paint()
  make.disabled = true
  ask(0)
  return h('div', { class: 'papers new' }, form, desk)
}

// ---------- the yearly returns ----------
function drawAnnual() {
  if (U.ship == null) return show(async () => null, () => h('div', { class: 'nothing' }, h('p', {}, t('annual.pick_ship')), h('div', { class: 'nothing-acts' }, S.ships.map((s) => btn(s.name, () => go('annual', { ship: s.id }), '', { 'data-ship': s.id })))))
  const args = { ship: U.ship, year: U.year, scheme: U.scheme }
  return show(() => call('annual', args), (r) => {
    const keep = (format) => () => saveFile({ what: 'annual', format, ...args })
    return h('div', { class: 'desk whole', 'data-scroll': 'annual' },
      h('div', { class: 'deskhead' }, h('div', { class: 'seg-pick', role: 'group', 'aria-label': t('annual.scheme') }, ['dcs', 'mrv'].map((x) => h('button', { type: 'button', id: 'scheme-' + x, 'data-scheme': x, 'aria-pressed': String(U.scheme === x), onclick: () => go('annual', { scheme: x }) }, t('annual.' + x)))),
        h('span', { class: 'gap' }), btn(t('statements.html'), keep('html'), '', { id: 'an-html' }), btn(t('statements.csv'), keep('csv'), '', { id: 'an-csv' })),
      r.checks > 0 && h('div', { class: 'desk-note warn' }, h('span', {}, t('annual.warn', { n: r.checks })), h('span', { class: 'gap' }), btn(t('data.checks'), () => go('data', { dataTab: 'checks' }), 'small')),
      U.scheme === 'mrv' && !r.covered && h('p', { class: 'desk-note' }, t('annual.small')), paperOf(r.html))
  })
}
