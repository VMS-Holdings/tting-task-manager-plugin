// The dialogs of a calculation: ports of a pool, the contract clause, proposed percentages, what a term leaves out, and holidays.
const foot = (...right) => [h('span', { class: 'gap' }), btn(t('do.cancel'), leaveWin, 'quiet'), right]
const waiting1 = (text, stop, sent) => h('div', { class: 'wait' }, h('div', { class: 'bar', 'aria-hidden': true }, h('i')), h('p', { role: 'status' }, text), sent && h('p', { class: 'hint' }, sent), btn(t('do.stop'), stop, 'small', { id: 'stop' }))
const warnBox = (text, ...more) => h('div', { class: 'warn', role: 'alert' }, h('span', {}, text), more)

// ---------- which ports are settled together ----------
function poolWin(g) {
  const old = g?.id ? g : null
  const W = { way: old?.way ?? 'reversible', on: new Set(S.view.calc.ports.filter((p) => (old ? p.pool === old.id : !p.pool)).map((p) => p.id)), bad: false, touched: false }
  openWin({ id: 'pool-win', title: t(old ? 'pool.ports' : 'port.pool_add'), dirty: () => W.touched, body: () => h('div', { class: 'pad' },
    seg(t('sum.way'), ['average', 'reversible'].map((w) => [w, t(`pool.${w}`)]), W.way, (v) => { W.way = v; W.touched = true; drawWin() }), h('h3', {}, t('pool.ports')),
    S.view.calc.ports.map((p) => h('label', { class: 'check line' }, h('input', { type: 'checkbox', checked: W.on.has(p.id), 'data-first': p === S.view.calc.ports[0], onchange: (e) => { W.on[e.target.checked ? 'add' : 'delete'](p.id); W.touched = true; W.bad = false } }), h('span', { class: 'pin' }, ic(p.kind, 15)), h('span', {}, portName(p.id)), p.pool && p.pool !== old?.id && h('span', { class: 'sub' }, poolName(pool(p.pool))))),
    W.bad && h('p', { class: 'bad', role: 'alert' }, t('pool.need'))),
  foot: () => foot(btn(t('do.save'), async () => {
    if (!W.on.size) { W.bad = true; return drawWin() }
    const v = await change('pool.save', { ...(old && { pool: old.id }), way: W.way, ports: S.view.calc.ports.map((p) => p.id).filter((id) => W.on.has(id)) })
    if (!v) return
    shutWin()
    if (v.added) choose(v.added)
  }, 'main')) })
}

// ---------- conditions out of the contract ----------
const clauseFields = (id) => ['rate', 'term', 'uu', 'begin', 'dem', 'des', 'half'].map((k) => `port/${id}/${k}`).concat('way', 'once', 'cap')
function clauseWin() {
  const target = port()?.id ?? portsOf()[0].id
  const W = { text: S.view.calc.clause ?? '', busy: false, rows: null, failed: false, v: S.view.calc.v, turn: 0, error: null }
  const was = W.text
  const plain = (at1, v) => (v == null ? null : at1.endsWith('/term') ? (typeof v === 'string' ? { key: v } : v) : v)
  const nowOf = (at1) => (at1 === 'way' ? wayNow() || 'port' : valueAt(at1))
  const lay = (fields) => { W.rows = fields.map((f) => { const value = plain(f.at, f.value); return { at: f.at, now: nowOf(f.at), value, text: value == null ? '' : typeof value === 'string' && ['rate', 'dem', 'des', 'cap'].includes(f.at.split('/').at(-1)) ? numText(value) : value, quote: f.quote ?? '', on: value != null && !same(value, nowOf(f.at)) } }) }
  async function read() {
    if (!W.text.trim()) { W.error = 'error.nothing'; return drawWin() }
    const mine = ++W.turn
    Object.assign(W, { busy: true, error: null, failed: false })
    drawWin()
    try {
      const r = await call('clause.read', { id: U.id, port: target, text: W.text })
      if (mine !== W.turn) return
      W.v = r.v
      lay(r.fields)
    } catch (e) {
      if (mine !== W.turn) return
      if (keyOf(e) === 'error.no_ai') { W.failed = true; byHand() } else W.error = keyOf(e)
    }
    W.busy = false
    drawWin()
  }
  /** Every condition with nothing found, to be chosen by hand beside the text. */
  const byHand = () => { W.v = S.view.calc.v; lay(clauseFields(target).map((k) => ({ at: k, value: null }))) }
  const chosen = () => (W.rows ?? []).filter((r) => r.on && r.value != null && !r.bad)
  const setRow1 = (r, value) => { r.value = value; r.on = value != null; r.bad = false; settled().then(drawWin) }
  function box(r) {
    const last = r.at.split('/').at(-1), label = nameOfField(r.at)
    const pick1 = (all, of, to) => h('select', { class: 'sel', id: `new-${last}`, 'aria-label': `${t('clause.value')} · ${label}`, onchange: (e) => setRow1(r, e.target.value === '' ? null : to(e.target.value)) }, options([['', '—'], ...all], r.value == null ? '' : of(r.value)))
    const key = (set, all) => pick1(all.map((k) => [k, t(`${set}.${k}`)]), (v) => v, (v) => v)
    if (last === 'term') return pick1(termList(r.value), termValue, termSent)
    if (last === 'uu') return key('uu', ['none', 'all', 'half', 'own'])
    if (last === 'begin') return key('begin', BEGINS)
    if (last === 'way') return pick1([['port', t('pool.per_port')], ['average', t('pool.average')], ['reversible', t('pool.reversible')]], (v) => v, (v) => v)
    if (last === 'half' || last === 'once') return pick1([['1', t('clause.yes')], ['0', t('clause.no')]], (v) => (v ? '1' : '0'), (v) => v === '1')
    const node = h('input', { class: 'in num', id: `new-${last}`, value: r.text, 'aria-label': `${t('clause.value')} · ${label}`, inputmode: 'decimal', autocomplete: 'off', 'aria-invalid': r.bad ? 'true' : null,
      oninput: () => { r.text = node.value }, onblur: () => { if (drawing) return; const { value, error } = readNum(r.text); if (error) { r.bad = true; r.on = false; return settled().then(drawWin) } if (!same(value, r.value)) setRow1(r, value) } })
    return node
  }
  async function apply() {
    const mine = W.turn
    try {
      const v = await change('clause.apply', { port: target, v: W.v, text: W.text, fields: chosen().map((r) => ({ at: r.at, value: r.value })) }, { quietly: true })
      if (v && mine === W.turn) shutWin()
    } catch (e) {
      if (keyOf(e) === 'error.stale') { await reopen(); W.v = S.view.calc.v; for (const r of W.rows ?? []) r.now = nowOf(r.at) }
      W.error = keyOf(e)
      drawWin()
    }
  }
  const area = () => { const n = h('textarea', { class: 'in clause', id: 'clause-text', 'data-first': true, 'aria-label': t('clause.text'), placeholder: t('clause.text'), maxlength: 20000, readOnly: W.busy, oninput: () => { W.text = n.value } }, W.text); n.value = W.text; return n }
  openWin({ id: 'clause-win', title: t('clause.title'), wide: true, dirty: () => W.text !== was || !!W.rows?.some((r) => r.on), gone: () => { W.turn++ },
    body: () => h('div', { class: `sides ${W.rows || W.busy ? '' : 'one'}` }, h('div', { class: 'src' }, area(), !W.rows && !W.busy && h('p', { class: 'hint' }, t('clause.sent')), W.error && h('p', { class: 'bad', role: 'alert' }, t(W.error))),
      W.busy ? waiting1(t('clause.reading'), () => { W.turn++; W.busy = false; byHand(); drawWin() }, t('clause.sent'))
        : W.rows && h('div', { class: 'found' }, W.failed && warnBox(t('clause.failed')),
          h('div', { class: 'cl head' }, h('span'), ['field', 'now', 'value'].map((k) => h('span', {}, t(`clause.${k}`)))),
          W.rows.map((r) => h('div', { class: `cl ${r.on ? 'on' : ''}`, 'data-key': r.at }, h('input', { type: 'checkbox', checked: r.on, disabled: r.value == null, 'aria-label': nameOfField(r.at), onchange: (e) => { r.on = e.target.checked; drawWin() } }),
            h('span', { class: 'field' }, nameOfField(r.at)), h('span', { class: 'now num' }, said(r.at, r.now)), box(r), r.quote ? h('q', {}, r.quote) : !W.failed && r.value == null && h('em', {}, t('clause.missing')))))),
    foot: () => W.busy ? null : foot(btn(t(W.rows ? 'import.again' : 'clause.read'), () => { if (W.rows) { W.rows = null; drawWin(); byId('clause-text').focus() } else read() }, W.rows ? '' : 'main', { id: W.rows ? 'clause-again' : 'clause-read' }),
      W.rows && (chosen().length || W.text === was ? btn(chosen().length ? t('clause.apply', { n: chosen().length }) : t('clause.none'), apply, 'main', { id: 'clause-apply', disabled: !chosen().length }) : btn(t('do.save'), apply, 'main', { id: 'clause-apply' }))) })
}

// ---------- how much of each interruption counts ----------
function adviceWin(id = portsOf()[0].id) {
  const W = { rows: null, busy: false, failed: null, turn: 0, port: id, v: null }
  async function read() {
    const mine = ++W.turn
    Object.assign(W, { busy: true, failed: null, rows: null })
    drawWin()
    try {
      const r = await call('advice.read', { id: U.id, port: W.port })
      if (mine !== W.turn) return
      W.v = r.v
      W.rows = r.rows.map((x) => ({ ...x, text: x.pct == null ? '' : String(x.pct), on: x.pct != null && x.pct !== x.now }))
    } catch (e) {
      if (mine !== W.turn) return
      W.failed = keyOf(e) === 'error.no_ai' ? 'advice.failed' : keyOf(e)
    }
    W.busy = false
    drawWin()
  }
  const chosen = () => (W.rows ?? []).filter((r) => r.on && !readPct(r.text).error)
  async function apply() {
    try {
      if (await change('advice.apply', { port: W.port, v: W.v, rows: chosen().map((r) => ({ record: r.record, pct: readPct(r.text).value })) }, { quietly: true })) shutWin()
    } catch (e) { sayError(e); if (['error.stale', 'error.changed'].includes(keyOf(e))) { await reopen(); read() } }
  }
  const line = (r, n) => h('div', { class: `ad ${r.on ? 'on' : ''}`, 'data-key': r.record }, h('input', { type: 'checkbox', checked: r.on, disabled: r.text === '', 'aria-label': `${shortAt(r.from)} ${r.why}`, onchange: (e) => { r.on = e.target.checked; drawWin() } }),
    h('span', { class: 'when' }, h('b', { class: 'num' }, `${shortAt(r.from)} – ${shortAt(r.to, true)}`), h('span', {}, r.why)),
    h('span', { class: 'set num' }, `${r.now}%`, h('span', { class: 'sub' }, '→'), h('input', { class: 'in num pct', id: `advice-${n}`, value: r.text, placeholder: '—', maxlength: 4, inputmode: 'numeric', 'aria-label': t('advice.pct'), oninput: (e) => { r.text = e.target.value }, onblur: () => { if (drawing) return; const bad = !!r.text && !!readPct(r.text).error; r.on = !!r.text && !bad && (r.on || readPct(r.text).value !== r.pct); if (bad) say(t('error.pct'), { error: true }); settled().then(drawWin) } }), '%'),
    h('span', { class: `num r ${r.gap > 0 ? 'dem' : r.gap < 0 ? 'des' : ''}`, title: t('advice.gap') }, r.gap == null || r.text !== String(r.pct) ? '—' : `${r.gap > 0 ? '+' : ''}${money(r.gap, digits())}`),
    h('p', {}, r.pct == null ? h('em', {}, t('advice.unsure')) : r.because, r.quote && h('q', {}, r.quote)))
  openWin({ id: 'advice-win', title: t('advice.title'), wide: true, gone: () => { W.turn++ },
    body: () => h('div', { class: 'pad tall' },
      portsOf().length > 1 && h('label', { class: 'set portpick' }, h('span', { class: 'unit' }, t('port.list')), h('select', { class: 'sel', id: 'advice-port', onchange: (e) => { W.port = e.target.value; read() } }, options(portsOf().map((p) => [p.id, portName(p.id)]), W.port))),
      !S.view.calc.clause && h('div', { class: 'warn' }, h('span', {}, t('advice.no_clause')), link(t('clause.title'), clauseWin)),
      W.busy ? waiting1(t('advice.reading'), leaveWin, t('advice.sent')) : W.failed ? warnBox(t(W.failed), btn(t('do.retry'), read, 'small')) : !W.rows ? null : !W.rows.length ? h('p', { class: 'blank' }, t('advice.none'))
        : [h('div', { class: 'ad head' }, h('span'), ['advice.row', 'advice.pct', 'advice.gap'].map((k, n) => h('span', { class: n === 2 ? 'r' : '' }, t(k)))), W.rows.map(line)]),
    foot: () => !W.busy && W.rows?.length ? foot(btn(t('advice.apply', { n: chosen().length }), apply, 'main', { id: 'advice-apply', disabled: !chosen().length })) : null })
  read()
}

// ---------- what a term leaves out ----------
const WEEK = 10_080
/** The listed terms, so that one can be looked at before it is chosen. The server copies its own into the port. */
const WINDOWS = { shinc: [], cqd: [], sun: [[8640, WEEK]], sat12: [[7920, WEEK]], sat12_mon8: [[7920, 480]], satsun: [[7200, WEEK]], fri17: [[6780, WEEK]], satsun_mon8: [[7200, 480]], fri17_mon8: [[6780, 480]], fri: [[5760, 7200]], wed17_sat8: [[3900, 7680]], fri15_sat2230: [[6660, 8550]] }
function termsWin() {
  const id = port()?.id ?? portsOf()[0].id
  const now = valueAt(`port/${id}/term`)
  const W = { pick: '', name: '', windows: [], holidays: true, dirty: false, bad: null }
  const show = (value) => {
    const mine = value.startsWith('own:') && U.terms.find((x) => `own:${x.id}` === value)
    const kept = value === 'kept' && now
    Object.assign(W, { pick: value, dirty: false, bad: null, name: mine ? mine.name : kept ? kept.name : '', windows: structuredClone(mine ? mine.windows : kept ? kept.windows : WINDOWS[value] ?? []), holidays: mine ? mine.holidays : kept ? kept.holidays : value !== 'shinc' })
  }
  show(termValue(now) || 'shinc')
  const touch = () => { W.dirty = true; W.bad = null; settled().then(drawWin) }
  const minutes = () => W.windows.reduce((n, [a, b]) => n + (b > a ? b - a : WEEK - a + b), 0)
  const mineId = () => (W.pick.startsWith('own:') ? U.terms.find((x) => `own:${x.id}` === W.pick)?.id : undefined)
  async function keep() {
    if (!W.name.trim()) { W.bad = 'terms.need_name'; drawWin(); byId('term-name').focus(); return null }
    if (!W.windows.length || W.windows.length > 7) { W.bad = 'error.windows'; drawWin(); return null }
    try {
      const r = await call('term.save', { ...(mineId() != null && { term: mineId() }), name: W.name.trim(), windows: W.windows, holidays: W.holidays })
      U.terms = r.rows
      show(`own:${r.term}`)
      drawWin()
      return r.term
    } catch (e) { W.bad = keyOf(e); drawWin(); return null }
  }
  async function use() {
    if (W.dirty && await keep() == null) return
    if (W.pick !== 'kept') save(`port/${id}/term`, termSent(W.pick))
    shutWin()
  }
  async function forget(x) {
    if (!await confirmAsk(t('terms.delete'), t('terms.delete_body', { name: x.name }), t('do.delete'), true)) return
    try { U.terms = (await call('term.delete', { terms: [x.id] })).rows; if (W.pick === `own:${x.id}`) show('shinc'); drawWin(); setAgain() } catch (e) { sayError(e) }
  }
  const row = (value, label, x) => h('div', { class: 'termline', 'data-key': value }, h('button', { type: 'button', class: 'choose', 'aria-current': W.pick === value, onclick: () => { show(value); drawWin() } }, label), x && icon('x', `${t('do.delete')} ${x.name}`, () => forget(x), { size: 13 }))
  const day = (n, v, on, label) => h('select', { class: 'sel', id: `${label}-d${n}`, 'aria-label': t(label === 'from' ? 'time.from' : 'time.to'), onchange: (e) => on(+e.target.value) }, options(Array.from({ length: 7 }, (_, i) => [String(i), weekday(i)]), String(v)))
  /** The end of a window is written as 24:00 of the day before, as in the time sheet. */
  const edge = (n, i) => {
    const v = W.windows[n][i], last = i === 1 && v % 1440 === 0
    const d = last ? (v / 1440 + 6) % 7 : Math.floor(v / 1440) % 7, clock = last ? '24:00' : `${pad(Math.floor((v % 1440) / 60))}:${pad(v % 60)}`
    const set = (dd, cc) => { const [hh, mm] = cc.split(':').map(Number); let x = dd * 1440 + hh * 60 + mm; if (i === 0) x %= WEEK; else if (x > WEEK) x -= WEEK; W.windows[n][i] = x; touch() }
    const box = h('input', { class: 'in num t', id: `${i ? 'to' : 'from'}-t${n}`, value: clock, 'aria-label': t('times.clock', { name: t(i ? 'time.to' : 'time.from') }), autocomplete: 'off', onkeydown: (e) => { if (e.key === 'Enter') { e.preventDefault(); box.blur() } }, onblur: () => { if (drawing || box.value === clock) return; const c = readClock(box.value); if (!c) { W.bad = 'error.date'; return settled().then(drawWin) } set(d, c) } })
    return [day(n, d, (x) => set(x, clock), i ? 'to' : 'from'), box]
  }
  openWin({ id: 'terms-win', title: t('terms.title'), wide: true, dirty: () => W.dirty, body: () => h('div', { class: 'sides terms' },
    h('div', { class: 'src' }, U.terms.length > 0 && h('h3', {}, t('terms.mine')), U.terms.map((x) => row(`own:${x.id}`, x.name, x)), W.pick === 'kept' && row('kept', termName(now)), h('h3', {}, t('terms.listed')), TERMS.map((k) => row(k, t(`term.${k}`)))),
    h('div', { class: 'found' }, h('p', { class: 'per num' }, t('terms.per_week', { hours: numText(String(minutes() / 60)) })), weekGrid(W.windows),
      h('div', { class: 'set spread' }, h('h3', {}, t('terms.windows')), W.windows.length < 7 && link(t('terms.window_add'), () => { W.windows.push([7200, WEEK]); touch() }, { id: 'window-add' })),
      W.windows.map((_, n) => h('div', { class: 'set window', 'data-key': `w${n}` }, edge(n, 0), h('span', { class: 'unit' }, '–'), edge(n, 1), icon('x', `${t('do.delete')} ${n + 1}`, () => { W.windows.splice(n, 1); touch() }, { size: 13 }))),
      h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'term-holidays', checked: W.holidays, onchange: (e) => { W.holidays = e.target.checked; touch() } }), h('span', {}, t('terms.holidays'))),
      h('div', { class: 'set name' }, h('input', { class: 'in', id: 'term-name', value: W.name, placeholder: t('terms.name'), 'aria-label': t('terms.name'), maxlength: 120, oninput: (e) => { W.name = e.target.value; W.dirty = true } }), btn(t('terms.save'), keep, 'small', { id: 'term-save' })),
      W.bad && h('p', { class: 'bad', role: 'alert' }, t(W.bad)))),
  foot: () => foot(btn(t('terms.use'), use, 'main', { id: 'term-use' })) })
}
function weekGrid(windows) {
  const spans = windows.flatMap(([a, b]) => (b > a ? [[a, b]] : [[a, WEEK], [0, b]]))
  return h('div', { class: 'week', role: 'img', 'aria-label': t('terms.grid') }, h('div', { class: 'hours num' }, [0, 6, 12, 18, 24].map((x) => h('span', { style: `left:${x / 0.24}%` }, pad(x)))),
    Array.from({ length: 7 }, (_, d) => h('div', { class: 'wday' }, h('span', { class: d === 6 ? 'sun' : '' }, weekday(d)), h('div', {}, spans.map(([a, b]) => [Math.max(0, a - d * 1440), Math.min(1440, b - d * 1440)]).filter(([a, b]) => b > a).map(([a, b]) => h('i', { style: `left:${a / 14.4}%;width:${(b - a) / 14.4}%` }))))))
}

// ---------- holidays ----------
const COUNTRIES = 'AD AL AM AR AT AU AX BA BB BE BG BJ BO BR BS BW BY BZ CA CH CL CN CO CR CU CY CZ DE DK DO EC EE EG ES FI FO FR GA GB GD GE GG GI GL GM GR GT GY HK HN HR HT HU ID IE IM IS IT JE JM JP KE KR KZ LI LS LT LU LV MA MC MD ME MG MK MN MS MT MX MZ NA NE NG NI NL NO NZ PA PE PG PH PL PR PT PY RO RS RU SE SG SI SJ SK SM SR SV TN TR UA US UY VA VE VN ZA ZW'.split(' ')
const countries = () => { const of = intl('DisplayNames', { type: 'region' }); const all = COUNTRIES.map((c) => [c, of.of(c)]); return [['', t('holidays.country')], ...all.sort((a, b) => intl('Collator', {}).compare(a[1], b[1]))] }
function holidaysWin(id = portsOf()[0].id) {
  const W = { port: id, busy: false, note: null, bad: null, date: '', name: '', turn: 0 }
  const reset = () => { W.country = port(W.port).country || ''; W.days = structuredClone(port(W.port).holidays); W.dirty = false }
  reset()
  async function load() {
    if (!W.country) { W.bad = 'holidays.country'; drawWin(); return byId('holiday-country').focus() }
    const mine = ++W.turn
    const by = new Map(W.days.map((d) => [d.date, d]))
    const changed = W.dirty
    Object.assign(W, { busy: true, note: null, bad: null })
    drawWin()
    try {
      const v = await change('holidays.load', { port: W.port, country: W.country }, { quietly: true })
      if (mine !== W.turn || !v) return
      const got = port(W.port).holidays
      // What the person had already ticked here stays as they left it.
      W.days = changed ? [...got.map((d) => ({ ...d, ...(by.has(d.date) && { on: by.get(d.date).on }) })), ...[...by.values()].filter((d) => !got.some((x) => x.date === d.date))] : structuredClone(got)
      W.note = v.got === 'kept' ? t('holidays.kept', { date: v.got_at ? dateText(String(v.got_at)) : '' }) : v.got === 'none' ? t('holidays.failed') : null
    } catch (e) { if (mine !== W.turn) return; W.bad = keyOf(e) }
    W.busy = false
    drawWin()
  }
  const add = () => {
    const date = readDate(W.date, sumOf(W.port).start ?? undefined)
    if (!date) { W.bad = 'error.date'; drawWin(); return byId('holiday-date').focus() }
    W.days = [...W.days.filter((d) => d.date !== date), { date, name: W.name.trim(), on: true, from: 'hand', part: false }]
    Object.assign(W, { date: '', name: '', dirty: true, bad: null })
    drawWin()
    byId('holiday-date').focus()
  }
  const enter = (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); add() } }
  openWin({ id: 'holidays-win', title: t('holidays.title'), dirty: () => W.dirty || !!W.date, gone: () => { W.turn++ }, body: () => h('div', { class: 'pad' },
    portsOf().length > 1 && h('label', { class: 'set portpick' }, h('span', { class: 'unit' }, t('port.list')), h('select', { class: 'sel', id: 'holiday-port', disabled: W.dirty, onchange: (e) => { W.port = e.target.value; reset(); drawWin() } }, options(portsOf().map((p) => [p.id, portName(p.id)]), W.port))),
    h('div', { class: 'set wrap' }, h('select', { class: 'sel country', id: 'holiday-country', 'aria-label': t('holidays.country'), onchange: (e) => { W.country = e.target.value; W.bad = null } }, options(countries(), W.country)), btn([W.busy && spin(), t(W.busy ? 'holidays.loading' : 'holidays.load')], load, 'small', { id: 'holiday-load', disabled: W.busy }), h('span', { class: 'hint' }, t('holidays.sent'))),
    W.note && h('p', { class: 'warn' }, W.note), W.bad && h('p', { class: 'bad', role: 'alert' }, t(W.bad)),
    h('div', { class: 'days' }, W.days.length ? W.days.toSorted((a, b) => (a.date < b.date ? -1 : 1)).map((d) => h('div', { class: 'dayline', 'data-key': d.date }, h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: d.on, onchange: (e) => { d.on = e.target.checked; W.dirty = true } }), h('b', { class: 'num' }, dayText(d.date, { year: 'numeric', month: 'short', day: 'numeric', weekday: 'short' })), h('span', { class: 'cut', title: d.name }, d.name)), d.part && badge(t('holidays.part')),
      d.from === 'hand' && icon('x', `${t('do.delete')} ${dateText(d.date)}`, () => { W.days = W.days.filter((x) => x !== d); W.dirty = true; drawWin() }, { size: 13 }))) : h('p', { class: 'hint' }, t('holidays.none'))),
    h('div', { class: 'set wrap' }, h('input', { class: 'in num d', id: 'holiday-date', value: W.date, placeholder: 'YYYY-MM-DD', 'aria-label': t('holidays.date'), autocomplete: 'off', oninput: (e) => { W.date = e.target.value }, onkeydown: enter }), h('input', { class: 'in grow', id: 'holiday-name', value: W.name, placeholder: t('holidays.name'), 'aria-label': t('holidays.name'), maxlength: 120, oninput: (e) => { W.name = e.target.value }, onkeydown: enter }), btn(t('holidays.add'), add, 'small', { id: 'holiday-add' }))),
  foot: () => foot(btn(t('do.save'), async () => { if (W.date.trim()) { const n = W.days.length; add(); if (W.bad || W.days.length < n) return } if (await change('holidays.set', { port: W.port, days: W.days })) shutWin() }, 'main', { id: 'holiday-save', disabled: W.busy })) })
}
