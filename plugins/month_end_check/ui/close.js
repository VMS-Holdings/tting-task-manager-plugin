// Closing the month: its figures, the rows behind each, other documents, the report and the history.
/** What is open on the page. Another organization or month starts anew. */
let CLOSE = { scope: '' }
const newClose = (scope) => ({ scope, asking: null, reason: '', balance: null, clash: null, doc: null, report: null, older: [], more: null })
const closeChanged = () => (CLOSE.balance != null && CLOSE.balance !== savedBalance()) || !!CLOSE.reason.trim() || (!!CLOSE.doc && (CLOSE.doc.doc !== CLOSE.doc.was.doc || CLOSE.doc.value !== CLOSE.doc.was.value))
const savedBalance = () => (D?.book_balance == null ? '' : comma(D.book_balance))

SCREENS.close = {
  async read() {
    if (!(S.org > 0)) return null
    const [figures, log, evidence] = await Promise.all([call('figures'), call('log'), U.at ? call('evidence', { figure: U.at }).catch((e) => { if (String(e.message).includes('error.gone')) return null; throw e }) : null])
    return { ...figures, log, evidence }
  },
  draw(d) {
    if (S.org === 0) { put('main', orgChoice(t('close.all_orgs'))); return }
    if (!d) { put('main', h('div', { class: 'blank' }, h('p', {}, t('close.no_data')), btn(t('top.import'), () => openImport(), 'go'))); return }
    const scope = [S.org, S.month].join()
    // Another function there means what was typed has been let go. The report is kept: it is not asked about.
    if (CLOSE.scope !== scope) CLOSE = newClose(scope)
    else if (U.dirty !== closeChanged) Object.assign(CLOSE, { asking: null, reason: '', balance: null, clash: null, doc: null })
    U.dirty = closeChanged
    if (!d.evidence || !d.figures.some((f) => f.id === U.at)) U.at = null
    drawClose()
  },
}
function drawClose() {
  const had = document.activeElement?.id
  const kept = byId('closing')?.scrollTop ?? 0
  const before = byId('evidence')?.dataset.of
  put('main', h('div', { class: 'withside closing-split' + (U.at ? ' open' : '') },
    h('div', { class: 'page', id: 'closing' }, closingBox(), figuresPart(), logPart()),
    U.at && evidenceSide()))
  byId('closing').scrollTo(0, kept)
  if (U.at && before !== U.at) byId('evidence').querySelector('button').focus()
  else if (!U.at && before) document.querySelector(`#figures [data-id="${CSS.escape(before)}"] .evidence`)?.focus()
  else if (had && document.activeElement === document.body) byId(had)?.focus({ preventScroll: true })
}
/** Draws after a press on this page, without asking the server. The focus goes to what has opened. */
function redrawClose(focus) {
  drawAround(drawClose)
  const to = focus && document.querySelector(focus)
  to?.focus({ preventScroll: true })
  to?.scrollIntoView({ block: 'nearest' })
}

// ---------- closing and opening again ----------
function closingBox() {
  const left = D.open + D.waiting
  const done = D.closed
  const lead = done ? [h('h2', {}, t('close.done', { at: when(done.at) })), done.reason && h('p', { class: 'hint' }, t('close.done_reason', { reason: done.reason }))]
    : D.no_data ? h('h2', {}, t('close.no_data'))
      : [h('h2', {}, left ? t('close.left', { n: left }) : t('close.all')), h('p', { class: 'hint' }, [D.waiting > 0 && t('close.waiting', { n: D.waiting }), t(left ? 'close.left_hint' : 'close.all_hint')].filter(Boolean).join('. '))]
  const ask = (what) => { CLOSE.asking = CLOSE.asking === what ? null : what; redrawClose(CLOSE.asking && '#close-reason') }
  return h('section', { class: 'closing' + (done || (!left && !D.no_data) ? ' done' : ''), 'aria-label': t('tab.close') },
    h('div', { class: 'outcome' }, lead), balanceField(),
    done ? btn(t('close.reopen'), () => ask('reopen'), '', { id: 'reopen', 'aria-expanded': CLOSE.asking === 'reopen' })
      : btn(t('close.do'), () => (left ? ask('close') : closeMonth('')), 'go', { id: 'close-month', disabled: D.no_data, ...(left > 0 && { 'aria-expanded': CLOSE.asking === 'close' }) }),
    CLOSE.asking && reasonBox(CLOSE.asking),
    CLOSE.clash && h('div', { class: 'wholeline' }, clash([[t('close.balance'), ...['now', 'mine'].map((k) => (CLOSE.clash[k] == null ? t('unit.empty') : money(CLOSE.clash[k])))]], () => saveBalance(true), () => { CLOSE.clash = null; CLOSE.balance = null; redrawClose('#balance') })))
}
function reasonBox(what) {
  const items = what === 'close' ? S.issues.filter((i) => i.state !== 'reason') : []
  const send = async () => {
    const reason = CLOSE.reason.trim()
    if (!reason) { CLOSE.lacking = true; return redrawClose('#close-reason') }
    if (what === 'close') return closeMonth(reason)
    await run(async () => { const r = await call('reopen', { reason }); Object.assign(CLOSE, { asking: null, reason: '' }); sayDone(t('said.reopened', { month: monthName(S.month) }), r.undo) })
  }
  const { lacking } = CLOSE
  CLOSE.lacking = false
  return h('div', { class: 'wholeline reasons' },
    items.length > 0 && h('ul', { class: 'leftover' }, items.map((i) => {
      const w = issueWords(i)
      return h('li', {}, h('button', { class: 'leftone', type: 'button', onclick: () => go(`check/${i.key}`) }, h('span', { class: 'cut' }, w.title), i.state === 'waiting' && h('span', { class: 'pill' }, t('decide.wait')), h('span', { class: 'num strong' }, w.diff)))
    })),
    h('label', { class: 'field' }, h('span', {}, t(what === 'close' ? 'close.reason' : 'close.reopen_reason')),
      h('textarea', { id: 'close-reason', rows: 2, value: CLOSE.reason, placeholder: what === 'close' ? t('close.reason_hint') : null, 'aria-invalid': lacking ? true : null, 'aria-required': true, oninput: (e) => { CLOSE.reason = e.target.value } }),
      lacking && h('small', { class: 'bad', role: 'alert' }, t('error.need_reason'))),
    h('div', { class: 'acts' }, btn(t(what === 'close' ? 'close.confirm' : 'close.reopen'), send, 'go', { id: 'close-confirm' }), btn(t('edit.cancel'), () => { Object.assign(CLOSE, { asking: null, reason: '' }); redrawClose(what === 'close' ? '#close-month' : '#reopen') }, 'quiet')))
}
async function closeMonth(reason) {
  await run(async () => {
    const r = await call('close', reason ? { reason } : {})
    Object.assign(CLOSE, { asking: null, reason: '' })
    document.querySelector('.page')?.scrollTo(0, 0)
    sayDone(t('said.closed', { month: monthName(S.month) }), r.undo)
  })
}
function balanceField() {
  const text = CLOSE.balance ?? savedBalance()
  const apart = S.strip.find((c) => c.group === 'book')?.balance_diff
  const save = btn(t('edit.save'), () => saveBalance(), '', { id: 'balance-save', hidden: text === savedBalance() })
  const input = moneyInput(text, (v) => { CLOSE.balance = v; save.hidden = v === savedBalance(); input.removeAttribute('aria-invalid') }, {
    id: 'balance', readOnly: !!D.closed, 'aria-label': t('close.balance'), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); saveBalance() } },
  })
  return h('div', { class: 'balance' }, h('span', { class: 'hint' }, t('close.balance')), input, save,
    save.hidden && apart != null && (apart === 0 ? stateTag('fit', t('state.fit')) : stateTag('look', `${t('field.diff')} ${money(Math.abs(apart))}`)))
}
async function saveBalance(over = false) {
  if (CLOSE.balance == null || CLOSE.balance === savedBalance()) return
  const value = readNumber(CLOSE.balance)
  if (Number.isNaN(value)) { byId('balance').setAttribute('aria-invalid', 'true'); byId('balance').focus(); return say(t('error.bad_amount'), { error: true, ms: 6000 }) }
  await run(async () => {
    const r = await call('save', { table: 'months', rows: [{ rev: over ? CLOSE.clash.rev : D.month_rev, values: { book_balance: value } }], ...(over && { over: true }) })
    if (r.conflict) { CLOSE.clash = { now: r.conflict.now?.book_balance ?? null, mine: value, rev: r.conflict.now?.rev }; return }
    Object.assign(CLOSE, { balance: null, clash: null })
    sayDone(t('said.saved'), r.undo)
  })
}

// ---------- the figures ----------
/** Hours are what a person writes, so the field takes them and the server gets minutes. */
const figureText = (unit, value) => (value == null ? '' : unit === 'minutes' ? new Intl.NumberFormat(lang, { maximumFractionDigits: 1 }).format(value / 60) : comma(value))
const figureRead = (unit, text) => {
  if (unit !== 'minutes') return readNumber(text)
  const s = text.trim().replace(',', '.')
  return !s ? null : /^\d+(\.\d+)?$/.test(s) ? Math.round(Number(s) * 60) : NaN
}
const figureWords = (f) => (f.id.startsWith('left.') && f.value < 0 ? t('data.over', { amount: money(-f.value) }) : figureValue(f))
/** Only the number, to paste into a form that has its unit already. */
const figureNumber = (f) => (f.unit === 'signs' ? figureValue(f) : figureText(f.unit, f.value))

function figuresPart() {
  const cols = [['close.item'], ['close.value', true], ['close.rows'], ['close.docs'], [null]]
  return h('section', { class: 'section', 'aria-labelledby': 'figures-title' },
    h('header', {}, h('h2', { id: 'figures-title' }, t('close.figures')), h('span', { class: 'gap' }),
      btn(t('close.copy_all'), () => copyText(D.figures.map((f) => `${figureName(f)}\t${figureWords(f)}`).join('\n')), '', { id: 'copy-all', disabled: D.no_data }),
      btn(t('close.report'), writeReport, '', { id: 'write-report', disabled: D.no_data || CLOSE.report?.busy })),
    CLOSE.report && reportBox(),
    h('div', { class: 'scroll wide', id: 'figures' }, h('table', { 'aria-labelledby': 'figures-title' },
      h('thead', {}, h('tr', {}, cols.map(([key, end]) => h('th', { scope: 'col', class: end && 'end' }, key ? t(key) : h('span', { class: 'unseen' }, t('close.copy')))))),
      h('tbody', {}, D.figures.map((f) => [figureLine(f), CLOSE.doc?.figure === f.id && h('tr', { class: 'docrow', 'data-id': `doc-${f.id}` }, h('td', { colspan: cols.length }, docForm(f)))])))))
}
function figureLine(f) {
  const name = figureName(f)
  const note = { people: 'figure.people_unit', visits: 'figure.visits_unit' }[f.id]
  const rows = t('unit.rows', { n: f.rows })
  const untimed = f.id === 'minutes' ? (D.figures.find((x) => x.id === 'visits')?.rows ?? f.rows) - f.rows : 0
  return h('tr', { 'data-id': f.id, 'aria-selected': U.at === f.id },
    h('td', {}, name, note && h('span', { class: 'hint' }, ` ${t(note)}`)),
    h('td', { class: 'end' }, h('div', { class: 'strong' + (f.id.startsWith('left.') && f.value < 0 ? ' amber' : '') }, figureWords(f)),
      f.id === 'shares_total' && f.value < 0 && h('div', { class: 'hint' }, t('figure.more_back')),
      untimed > 0 && h('div', { class: 'hint' }, t('figure.no_minutes', { n: untimed })),
      f.was != null && h('div', { class: 'hint' }, t('close.was', { was: figureValue(f, f.was), now: figureValue(f) }))),
    h('td', {}, f.rows ? h('button', { class: 'link evidence', type: 'button', 'aria-expanded': U.at === f.id, 'aria-label': `${t('close.evidence', { figure: name })} ${rows}`, onclick: () => go(U.at === f.id ? 'close' : `close/${f.id}`) }, rows) : h('span', { class: 'hint' }, rows)),
    h('td', {}, h('div', { class: 'docs' }, f.reported.map((r) => {
      const words = t(r.diff ? 'close.doc_diff' : 'close.doc_fit', { doc: r.doc, value: unitValue(f.unit, r.value, f.of), diff: unitValue(f.unit, Math.abs(r.diff)) })
      return h('button', { class: 'doc', type: 'button', onclick: () => openDoc(f, r) }, stateTag(r.diff ? 'look' : 'fit', words))
    }), lockable(!!D.closed, t('close.doc_add'), () => openDoc(f, null), 'quiet', { 'aria-label': `${name} ${t('close.docs')} ${t('close.doc_add')}` }))),
    h('td', { class: 'end' }, btn(t('close.copy'), () => copyText(figureNumber(f)), 'quiet', { 'aria-label': t('close.copy_of', { figure: name }) })))
}
async function openDoc(f, r) {
  if (D.closed) return say(t('edit.locked'))
  if (CLOSE.doc && !await mayLeave()) return
  U.dirty = closeChanged
  const was = { doc: r?.doc ?? '', value: r ? figureText(f.unit, r.value) : '' }
  CLOSE.doc = { figure: f.id, id: r?.id ?? null, rev: r?.rev, ...was, was, clash: null }
  redrawClose('.docform input')
}
function docForm(f) {
  const doc = CLOSE.doc
  const shut = () => { CLOSE.doc = null; redrawClose(`#figures [data-id="${CSS.escape(f.id)}"] .docs button`) }
  const wrong = (el, key) => { el.setAttribute('aria-invalid', 'true'); el.focus(); say(t(key), { error: true, ms: 6000 }) }
  const save = async (over = false) => {
    if (!doc.doc.trim()) return wrong(name, 'error.need_name')
    const n = figureRead(f.unit, doc.value)
    if (n == null) return wrong(value, 'error.nothing')
    if (Number.isNaN(n)) return wrong(value, 'error.bad_amount')
    await run(async () => {
      const r = await call('save', { table: 'reported', rows: [{ ...(doc.id && { id: doc.id, rev: over ? doc.clash.rev : doc.rev }), values: { doc: doc.doc.trim(), figure: f.id, value: n } }], ...(over && { over: true }) })
      if (r.conflict) { doc.clash = r.conflict.now ?? { gone: true }; return }
      CLOSE.doc = null
      sayDone(t('said.saved'), r.undo)
    })
  }
  const enter = (e) => { if (e.isComposing) return; if (e.key === 'Enter') { e.preventDefault(); save() } if (e.key === 'Escape') { e.preventDefault(); shut() } }
  const name = h('input', { value: doc.doc, list: 'doc-names', maxlength: 60, autocomplete: 'off', oninput: (e) => { doc.doc = e.target.value; name.removeAttribute('aria-invalid') } })
  const reads = h('small', { class: 'hint' })
  const tell = () => { const n = figureRead(f.unit, doc.value); reads.textContent = Number.isFinite(n) ? unitValue(f.unit === 'signs' ? 'times' : f.unit, n) : '' }
  const value = h('input', { value: doc.value, class: 'num end', inputmode: 'decimal', autocomplete: 'off', oninput: (e) => { doc.value = e.target.value; value.removeAttribute('aria-invalid'); tell() } })
  tell()
  return h('div', { class: 'docform', onkeydown: enter },
    h('label', { class: 'field' }, h('span', {}, t('close.doc_name')), name, h('datalist', { id: 'doc-names' }, t('close.doc_names').split('|').map((x) => h('option', { value: x })))),
    h('label', { class: 'field' }, h('span', {}, t('field.value')), value, reads),
    h('div', { class: 'acts' }, btn(t('edit.save'), () => save(), 'go', { id: 'doc-save' }), btn(t('edit.cancel'), shut, 'quiet'),
      doc.id && btn(t('edit.delete'), () => removeRow('reported', doc.id, () => { CLOSE.doc = null }), 'quiet danger')),
    doc.clash && (doc.clash.gone ? h('p', { class: 'note bad', role: 'alert' }, t('edit.conflict_gone'))
      : clash([[t('close.doc_name'), doc.clash.doc, doc.doc], [t('field.value'), unitValue(f.unit, doc.clash.value, f.of), doc.value]], () => save(true), () => { CLOSE.doc = null; run(async () => {}) })))
}
function evidenceSide() {
  const f = D.figures.find((x) => x.id === U.at)
  const e = D.evidence
  const title = t('close.evidence', { figure: figureName(f) })
  const unit = f.unit === 'signs' ? 'times' : f.unit
  return h('aside', { class: 'side', id: 'evidence', 'data-of': f.id, 'aria-label': title, onkeydown: (ev) => { if (ev.key === 'Escape') { ev.preventDefault(); go('close') } } },
    h('header', {}, h('h2', {}, title), icoBtn('x', t('edit.close'), () => go('close'))),
    h('ul', { class: 'body behind' }, e.rows.map((r) => h('li', {}, h('button', { class: 'behindone', type: 'button', onclick: () => go(rowPlace(r.table, r.id)) },
      h('span', { class: 'cut' }, r.label), h('span', { class: 'num strong' }, r.value == null ? '' : unitValue(unit, r.value)),
      h('span', { class: 'hint cut' }, [r.date && day(r.date), r.sub].filter(Boolean).join(' · ')))))),
    h('footer', { class: 'formfoot' }, h('span', { class: 'strong num' }, t('close.evidence_sum', { value: unitValue(f.unit, e.sum, f.of) })), e.more && h('span', { class: 'hint' }, t('matched.more'))))
}

// ---------- the report ----------
async function writeReport() {
  if (CLOSE.report?.busy) return
  if (CLOSE.report && CLOSE.report.text !== CLOSE.report.first && !await confirmAsk(t('ask.leave_title'), t('ask.leave_body'), t('ask.leave_yes'), true)) return
  const mine = CLOSE
  const shown = () => CLOSE === mine && U.tab === 'close' && byId('closing')
  mine.report = { busy: true }
  redrawClose()
  try {
    const { by, text } = await call('ai.report')
    mine.report = { by, text, first: text }
    if (shown()) redrawClose('#report')
  } catch (e) {
    mine.report = null
    if (shown()) redrawClose()
    sayError(e)
  }
}
function reportBox() {
  const r = CLOSE.report
  if (r.busy) return h('div', { class: 'report' }, h('p', { class: 'reading', role: 'status' }, spin(), t('ai.writing')))
  return h('div', { class: 'report' },
    h('header', {}, h('h3', {}, t('close.report_title')), r.by.startsWith('rule') ? h('span', { class: 'hint' }, t(S.ai ? 'ai.rules' : 'ai.off')) : aiTag(), h('span', { class: 'gap' }), icoBtn('x', t('edit.close'), async () => {
      if (r.text !== r.first && !await confirmAsk(t('ask.leave_title'), t('ask.leave_body'), t('ask.leave_yes'), true)) return
      CLOSE.report = null
      redrawClose('#write-report')
    })),
    h('textarea', { id: 'report', rows: 6, value: r.text, 'aria-label': t('close.report_title'), oninput: (e) => { r.text = e.target.value } }),
    h('div', { class: 'acts' }, btn(t('close.copy'), () => copyText(r.text), 'go', { id: 'report-copy' }), h('span', { class: 'hint' }, t('close.report_hint'))))
}

// ---------- the history ----------
function logPart() {
  const seen = new Map([...D.log.rows, ...CLOSE.older].map((r) => [r.id, r]))
  const rows = [...seen.values()].sort((a, b) => b.id - a.id)
  const more = CLOSE.older.length ? CLOSE.more : D.log.more
  const dayOf = (at) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium' }).format(at)
  const days = []
  for (const r of rows) { if (days.at(-1)?.[0] !== dayOf(r.at)) days.push([dayOf(r.at), []]); days.at(-1)[1].push(r) }
  const clock = new Intl.DateTimeFormat(lang, { timeStyle: 'short' })
  return h('section', { class: 'section', id: 'log', 'aria-labelledby': 'log-title' }, h('header', {}, h('h2', { id: 'log-title' }, t('close.log'))),
    !rows.length && h('p', { class: 'hint' }, t('close.log_empty')),
    days.map(([name, list]) => [h('h3', {}, name), h('ol', { class: 'history' }, list.map((r) => h('li', {}, h('span', { class: 'hint num' }, clock.format(r.at)), h('span', { class: 'pill' }, t(`by.${r.by}`)), h('span', {}, logWords(r)))))]),
    more && btn(t('close.log_more'), async () => {
      const mine = CLOSE
      try {
        const next = await call('log', { before: rows.at(-1).id })
        if (CLOSE !== mine || U.tab !== 'close') return
        Object.assign(mine, { older: [...mine.older, ...next.rows], more: next.more })
        redrawClose()
      } catch (e) { sayError(e) }
    }, '', { id: 'log-more' }))
}
