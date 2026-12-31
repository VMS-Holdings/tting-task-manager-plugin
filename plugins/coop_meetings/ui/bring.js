// The dialog that brings many rows in at once: paste or a file, look at what was read, put it in.
const BRING_NAMES = {
  member: { no: 'member.no', name: 'member.name', kind: 'member.kind', rep: 'member.rep', contact: 'member.contact', joined: 'member.joined', left: 'member.left', status: 'member.status', role: 'member.role' },
  proxy: { principal: 'record.principal', principal_no: 'record.principal_no', holder: 'record.holder', holder_no: 'record.holder_no', relation: 'record.relation', paper: 'record.paper', given_date: 'record.given_date', given_time: 'record.given_time', revoked: 'record.revoked', revoked_on: 'record.revoked_on', memo: 'record.memo' },
  attend: { name: 'record.name', no: 'record.no', how: 'record.how', role: 'record.role', memo: 'record.memo', sign: 'record.sign' },
  account: { section: 'account.section', item: 'account.item', amount: 'account.amount' },
}
/** What the values with a fixed set are called. */
const BRING_VALUES = {
  kind: (v) => t(`member.${v}`), status: (v) => t(`member.${v}`), relation: (v) => t(`record.${v}`), how: (v) => t(`record.${v}`), paper: (v) => t(v ? 'record.paper' : 'record.no_paper'), revoked: (v) => (v ? t('record.revoked') : ''),
  role: (v, what) => (what === 'attend' ? t(v === 'guest' ? 'record.guest' : 'record.member') : v ? t(`member.${v}`) : ''), amount: (v) => (typeof v === 'number' ? comma(v) : ''),
}
const BRING_DATES = ['joined', 'left', 'given_date', 'revoked_on']
const SHOWN = 200
/** Cells that could not be read, with what a person can say instead. */
const BRING_ASK = {
  how: () => [['direct', t('record.direct')], ['proxy', t('record.proxy')]], status: () => [['ok', t('member.ok')], ['pending', t('member.pending')]],
  paper: () => [['yes', t('record.paper')], ['no', t('record.no_paper')]], revoked: () => [['yes', t('sheet.yes')], ['no', t('sheet.no')]],
}
/** Who did not come stays out unless a person ticks the row. */
const BRING_AWAY = ['absent', 'no_sign']
const bringSays = (i) => (i.startsWith('unsure_') ? t('bring.unsure', { name: t(i === 'unsure_status' ? 'member.status' : `record.${i.slice(7)}`) }) : t(`bring.${i}`))

/** `what`: member, proxy, attend or account, the last with `side`. */
function openBring({ what, side }) {
  const B = { text: '', file: null, out: null, rows: [], busy: false, run: 0, error: null, mode: what === 'account' ? 'replace' : 'add' }
  const names = BRING_NAMES[what]
  const args = () => ({ what, meeting: U.id, side, ...(B.file ? { name: B.file.name, data: B.file.data } : { text: B.text }) })
  const away = (r) => r.issues.some((i) => BRING_AWAY.includes(i))
  const rank = (r) => (r.issues.some((i) => !BRING_AWAY.includes(i)) ? 2 : r.issues.length ? 1 : 0)
  const take = (out) => {
    Object.assign(B, { out, unit: out.unit })
    // What cannot go in yet comes first, so that it is seen.
    B.rows = out.rows.map((r) => ({ ...r, row: { ...r.row }, on: !(r.known && ['proxy', 'attend'].includes(what)) && !away(r), issues: [...r.issues], said: {} })).sort((a, b) => rank(b) - rank(a) || a.line - b.line)
  }
  const send = async (method, more = {}) => {
    const run = ++B.run
    Object.assign(B, { busy: method, error: null })
    draw()
    try {
      const out = await call(method, { ...args(), ...more })
      if (run !== B.run) return
      take(out)
    } catch (e) { if (run === B.run) B.error = errorText(e) }
    if (run !== B.run) return
    B.busy = false
    draw()
  }
  const read = () => { if (!B.file && !B.text.trim()) return byId('paste')?.focus(); send('import.read') }
  const pick = async (f) => {
    if (!f) return
    if (f.size > 5e6) { B.error = t('error.file_big'); return draw() }
    try { B.file = { name: f.name, data: await readBase64(f) } } catch (e) { B.error = errorText(e); return draw() }
    read()
  }
  const file = h('input', { type: 'file', class: 'away', id: 'bring-file', accept: '.xlsx,.csv,.tsv,.txt', tabindex: -1, 'aria-hidden': 'true', onchange: (e) => { pick(e.target.files[0]); e.target.value = '' } })

  // ---------- first: paste or a file ----------
  const first = () => [
    h('div', { class: 'drop', id: 'drop', ondragover: (e) => { e.preventDefault(); e.currentTarget.classList.add('over') }, ondragleave: (e) => e.currentTarget.classList.remove('over'), ondrop: (e) => { e.preventDefault(); e.currentTarget.classList.remove('over'); pick(e.dataTransfer.files[0]) } },
      h('textarea', { id: 'paste', rows: 9, 'aria-label': t('bring.paste'), placeholder: t('bring.paste'), value: B.text, oninput: (e) => { B.text = e.target.value } }),
      h('div', { class: 'line' }, svg('file'), h('span', { class: 'dim small' }, t('bring.drop')), btn(t('bring.choose'), () => file.click(), 's', { id: 'bring-choose' }), file, h('span', { class: 'gap' }), link(t('member.template'), () => download('template', { what, meeting: U.id }), { id: 'template' }))),
    B.error && note('stop', B.error),
  ]

  // ---------- then: what was read ----------
  const dup = (r) => what === 'member' && r.row.no && B.rows.some((x) => x !== r && x.on && x.row.no === r.row.no)
  /** What still keeps a row out after the person has corrected it. */
  const wrong = (r) => r.issues.filter((i) => {
    if (i === 'no_name') return ['name', 'principal', 'holder', 'item'].some((k) => k in names && !r.row[k])
    if (i === 'no_double') return dup(r)
    if (i === 'no_role') return !r.row.role
    if (i === 'bad_amount') return typeof r.row.amount !== 'number'
    if (i === 'bad_date') return !r.dated
    if (i === 'bad_time') return !r.timed
    if (i.startsWith('unsure_')) return !(i.slice(7) in r.said)
    if (BRING_AWAY.includes(i)) return false
    return true
  })
  const chips = (r) => [wrong(r).map((i) => chip(bringSays(i), 'stop')), r.issues.filter((i) => BRING_AWAY.includes(i)).map((i) => chip(bringSays(i), 'wait')), h('span', { class: 'dim small block' }, r.source)]
  const going = () => B.rows.filter((r) => r.on && !wrong(r).length)
  const cell = (r, key) => {
    const v = r.row[key]
    if (!r.issues.length || key === 'sign') return key in BRING_VALUES ? BRING_VALUES[key](v, what) : BRING_DATES.includes(key) ? fmtDate(v) : v ?? ''
    const label = `${t(names[key])} ${r.line}`
    const set = (x) => { r.row[key] = x; foot() }
    if (r.issues.includes(`unsure_${key}`)) return select(r.said[key] ?? '', [['', '–'], ...BRING_ASK[key]()], { 'aria-label': label, onchange: (e) => { const x = e.target.value; if (x) r.said[key] = x; else delete r.said[key]; set(['paper', 'revoked'].includes(key) ? x === 'yes' : x || r.row[key]) } })
    if (BRING_DATES.includes(key)) return input(v, { type: 'date', 'aria-label': label, onchange: (e) => { r.dated = true; set(e.target.value || null) } })
    if (key === 'given_time') return input(v, { type: 'time', 'aria-label': label, onchange: (e) => { r.timed = true; set(e.target.value || null) } })
    if (key === 'role' && what === 'member') return select(v ?? '', [['', t('member.role_none')], ...['chair', 'director', 'auditor'].map((x) => [x, t(`member.${x}`)])], { 'aria-label': label, onchange: (e) => set(e.target.value) })
    if (key in BRING_VALUES && key !== 'amount') return BRING_VALUES[key](v, what)
    return input(v, { 'aria-label': label, inputmode: key === 'amount' ? 'numeric' : null, oninput: (e) => { const x = e.target.value; const n = Number(x.replace(/[,\s]/g, '')); set(key === 'amount' ? (x.trim() && Number.isSafeInteger(n) ? n : null) : x.trim()) } })
  }
  const second = () => {
    const { out } = B
    const cols = out.columns.length ? out.columns : null
    const used = out.fields.filter((f) => B.rows.some((r) => ![null, undefined, '', false].includes(r.row[f])) || (out.columns ?? []).some((c) => c.as === f))
    const bad = B.rows.filter((r) => wrong(r).length).length
    const reread = (more) => send('import.read', { sheet: out.sheet ?? undefined, columns: cols?.map((c) => c.as), unit: B.unit, ...more })
    return [
      B.error && note('stop', B.error), out.failed && note('stop', t('bring.ai_failed')),
      (out.sheets.length > 1 || what === 'account') && h('div', { class: 'grid' }, out.sheets.length > 1 && field(t('bring.sheet'), select(out.sheet, out.sheets.map((x) => [x, x]), { id: 'sheet', onchange: (e) => send('import.read', { sheet: e.target.value, unit: B.unit }) })),
        what === 'account' && field(t('bring.unit'), select(B.unit, [1, 1000, 1000000].map((n) => [n, t(`bring.unit_${n}`)]), { id: 'unit', onchange: (e) => { B.unit = Number(e.target.value); reread({ unit: B.unit }) } }))),
      out.by !== 'model' && cols?.some((c) => c.head) && h('div', { class: 'cols' }, cols.map((c, i) => field(c.head || t('bring.column', { name: i + 1 }), select(c.as, [['', t('bring.ignore')], ...out.fields.map((f) => [f, t(names[f] ?? f)])], { id: `col-${i}`, onchange: (e) => reread({ columns: cols.map((x, k) => (k === i ? e.target.value : x.as === e.target.value ? '' : x.as)) }) })))),
      out.skipped.length > 0 && h('p', { class: 'dim small' }, t('bring.skipped', { names: out.skipped.join(', ') })),
      bad > 0 && note('wait', t('bring.bad', { n: bad })),
      out.unread > 0 && out.by !== 'model' && !B.file && note('calm', h('span', {}, t('bring.ai_sent')), h('span', { class: 'gap' }), btn([svg('spark', 14), t('bring.ai')], () => send('import.ai', { unit: B.unit }), 's', { id: 'ai-read' })),
      !B.rows.length ? empty(t('bring.none')) : table(['', ...used.map((f) => t(names[f] ?? f)), t('bring.issue')], B.rows.slice(0, SHOWN).map((r) => h('tr', { 'data-id': `line-${r.line}`, class: rank(r) > 1 ? 'odd' : '' },
        h('td', {}, h('input', { type: 'checkbox', checked: r.on, 'aria-label': t('bring.include', { name: r.row.name ?? r.row.principal ?? r.row.item ?? r.line }), onchange: (e) => { r.on = e.target.checked; foot() } })),
        used.map((f) => h('td', { class: f === 'amount' ? 'num r' : f in BRING_VALUES ? 'set' : '' }, cell(r, f))),
        h('td', {}, r.issues.length ? chips(r) : r.known && chip(t('bring.known'))))), 'brought'),
      B.rows.length > SHOWN && h('p', { class: 'dim small' }, t('bring.rest', { n: B.rows.length - SHOWN })),
      what === 'member' && M.tally.voters > 0 && h('div', { class: 'line' }, ['add', 'replace'].map((x) => h('label', { class: 'tick' }, h('input', { type: 'radio', name: 'mode', checked: B.mode === x, onchange: () => { B.mode = x } }), t(x === 'add' ? 'bring.append' : 'bring.replace')))),
    ]
  }
  const save = async () => {
    const rows = going().map((r) => r.row)
    if (what === 'member' && B.mode === 'replace' && !(await confirmAsk(t('bring.replace_ask'), t('bring.replace_body', { old: M.tally.voters, n: rows.length }), t('bring.replace'), true))) return
    let failed = null
    const out = await change(async () => {
      try { return await call('import.save', { what, meeting: U.id, mode: B.mode, rows, side }) } catch (e) { failed = errorText(e); throw e }
    }, { said: (x) => t('said.added', { n: x.n }) })
    if (out?.undo || (out && !failed)) box.close(true)
  }
  const feet = () => {
    if (B.busy) return [btn(t('act.stop'), () => { B.run++; B.busy = false; draw() }, '', { id: 'bring-stop' })]
    if (!B.out) return [btn(t('act.cancel'), () => box.close()), btn(t('bring.read'), read, 'main', { id: 'read' })]
    const n = going().length
    return [btn(t('bring.again'), () => { Object.assign(B, { out: null, rows: [], file: null, error: null }); draw() }, '', { id: 'again' }), h('span', { class: 'gap' }), btn(t('bring.save', { n }), save, 'main', { id: 'import-save', disabled: !n })]
  }
  const foot = () => {
    for (const r of B.rows.slice(0, SHOWN)) if (r.issues.length) {
      const at = box.el.querySelector(`[data-id="line-${r.line}"] td:last-child`)
      at?.replaceChildren(...chips(r).flat())
    }
    box.el.querySelector('footer').replaceChildren(...feet())
  }
  const draw = () => box.redraw(B.busy ? note('calm', spin(), t(B.busy === 'import.ai' ? 'bring.ai_busy' : 'bring.reading')) : B.out ? second() : first(), feet())
  const box = dialog({ title: t(`bring.${what === 'account' ? `account_${side}` : what}`), wide: true, body: first(), foot: feet(), dirty: () => !!B.text.trim() || !!B.out })
}
