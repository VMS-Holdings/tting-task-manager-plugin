// What the model writes about a record: a summary, answers, next steps, a mail and values to change. Always read by the person first.
const AI_WAIT = 65_000
/** What is being asked about the open record. Going to another record drops answers that are still on their way. */
let ASKED = { id: null }
const askedFor = (id) => { if (ASKED.id !== id) ASKED = { id, open: new Set([0]), asking: false, q: '' }; return ASKED }
/** Asks the model and keeps the answer in `box[name]`. The person can stop waiting; a late answer is thrown away. */
async function askModel(box, name, method, args, show) {
  const job = box[name] = { busy: true, last: box[name]?.answer }
  show()
  let timer
  try {
    const answer = await Promise.race([call(method, args), new Promise((_, no) => { timer = setTimeout(() => no(new Error('error.ai_late')), AI_WAIT) })])
    if (box[name] !== job) return
    box[name] = { answer }
  } catch (e) {
    if (box[name] !== job) return
    box[name] = { answer: job.last, error: errorText(e) }
  } finally { clearTimeout(timer) }
  show()
}
const stopAsking = (box, name, show) => { box[name] = { answer: box[name]?.last }; show() }
const waitBox = (text, stop) => h('div', { class: 'ai-wait', role: 'status' }, h('div', { class: 'ai-wait-line' }, spin(), h('span', { class: 'gap' }, text), btn(t('do.cancel'), stop, 'small')), h('div', { class: 'wait-line' }), h('div', { class: 'wait-line w80' }), h('div', { class: 'wait-line w55' }))
const aiFailed = (text, again) => h('p', { class: 'ai-note' }, svg('bang', 14), h('span', { class: 'gap' }, text), btn(t('do.retry'), again, 'small'))
/** The newer of what the plugin keeps and what has just been answered. */
const latest = (kept, job) => (job?.answer && (!kept || (job.answer.at ?? 0) > kept.at || job.answer.by === 'rules') ? job.answer : kept)

// ---------- sentences and where they come from ----------
/** Numbers for the activities behind the sentences, in the order they appear. */
function numberRefs() {
  const seen = []
  return (record, refs) => refs.map((id) => { if (!seen.includes(id)) seen.push(id); const n = seen.indexOf(id) + 1; return h('button', { class: 'ref', type: 'button', 'aria-label': t('ai.source', { n }), title: t('ai.source', { n }), onclick: () => showActivity(record, id) }, n) })
}
const sayings = (record, says) => { const refs = numberRefs(); return h('p', { class: 'says' }, says.map((s) => [s.text, refs(record, s.refs), ' '])) }

// ---------- the summary ----------
function summaryBox({ rec, total, summary }) {
  const box = askedFor(rec.id)
  const job = box.summary
  const answer = latest(summary, job)
  const make = () => askModel(box, 'summary', 'ai.summary', { id: rec.id }, repaint)
  const head = (...more) => h('header', {}, h('h2', {}, svg('spark'), t('ai.summary')), more)
  if (!total || answer?.none) return h('section', { class: 'ai-box none' }, head(), h('p', { class: 'hint' }, t('ai.no_activity')))
  if (job?.busy) return h('section', { class: 'ai-box' }, head(), waitBox(t('ai.reading'), () => stopAsking(box, 'summary', repaint)))
  if (!answer) return h('section', { class: 'ai-box none' }, head(h('span', { class: 'gap' }), btn([svg('spark', 14), t('ai.make_summary')], make, 'ai small', { id: 'summary' })), h('p', { class: 'hint' }, t('ai.summary_about')), job?.error && aiFailed(job.error, make))
  const text = answer.by === 'rules' ? null : answer.says.map((s) => s.text).join(' ')
  return h('section', { class: 'ai-box' }, head(h('span', { class: 'hint' }, t('ai.made_at', { when: momentText(answer.at) })), h('span', { class: 'gap' }), text && icoBtn('copy', t('ai.copy'), () => copyText(text), { class: 'small' }), icoBtn('redo', t('ai.again'), make, { class: 'small', id: 'summary' })),
    answer.stale && h('p', { class: 'ai-note' }, h('span', { class: 'gap' }, t('ai.stale')), btn(t('ai.again'), make, 'small')), job?.error && aiFailed(job.error, make),
    answer.by === 'rules' ? [aiFailed(t('ai.by_rules'), make), factLines(rec, answer.facts)] : sayings(rec.id, answer.says),
    askBox(rec, box))
}
/** What is certain without a model: the last activity, the next one and how many there are. */
const factLines = (rec, { last, next, n }) => h('ul', { class: 'fact-lines' }, last && h('li', {}, h('span', { class: 'hint' }, t('ai.last')), actLink(rec, last)), h('li', {}, h('span', { class: 'hint' }, t('ai.next_one')), next ? actLink(rec, next) : t('ai.nothing_planned')), h('li', {}, h('span', { class: 'hint' }, t('field.activities_n')), comma(n)))
const actLink = (rec, a) => h('button', { class: 'link', type: 'button', onclick: () => showActivity(rec.id, a.id) }, `${actTitle(a)} · ${actWhen(a)}`)
function askBox(rec, box) {
  const job = box.answer
  if (!box.asking) return btn([svg('spark', 14), t('ai.ask')], () => { box.asking = true; repaint(); byId('ai-q')?.focus() }, 'small', { id: 'ai-ask' })
  const send = () => { if (box.q.trim() && !box.answer?.busy) askModel(box, 'answer', 'ai.ask', { id: rec.id, q: box.q.trim() }, repaint) }
  const input = h('input', { id: 'ai-q', value: box.q, maxlength: 500, placeholder: t('ai.ask_hint'), 'aria-label': t('ai.ask'), oninput: () => { box.q = input.value }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); send() } } })
  const got = !job?.busy && job?.answer
  return h('div', { class: 'ai-ask' }, h('div', { class: 'ai-ask-line' }, input, btn(t('ai.send'), send, 'ai small', { disabled: !!job?.busy }), icoBtn('x', t('do.close'), () => { box.asking = false; box.q = ''; box.answer = null; repaint() }, { class: 'small' })),
    job?.busy && waitBox(t('ai.searching'), () => stopAsking(box, 'answer', repaint)), job?.error && aiFailed(job.error, send),
    got && h('div', { class: 'ai-answer', role: 'status' }, !got.says?.length && got.found?.length > 0 && h('p', { class: 'hint' }, t(got.by === 'rules' ? 'ai.found_by_words' : 'ai.found_older')),
      got.says?.length ? sayings(rec.id, got.says) : got.found?.length ? h('ul', { class: 'fact-lines' }, got.found.map((a) => h('li', {}, actLink(rec, a), h('span', { class: 'hint cut' }, a.body)))) : h('p', {}, t('ai.not_written'))))
}

// ---------- what to do next ----------
function nextBox({ rec, recent, next, total }) {
  const box = askedFor(rec.id)
  const job = box.next
  const answer = latest(next, job)
  const make = () => { box.open = new Set([0]); return askModel(box, 'next', 'ai.next', { id: rec.id }, repaint) }
  const last = recent.find((a) => a.type !== 'auto' && (a.type !== 'task' || a.done_at) && (a.done_at ?? a.at) <= S.now)
  const coming = rec.calc.next
  const refs = numberRefs()
  const step = (s, i) => {
    const open = box.open.has(i)
    return h('div', { class: 'advice' }, h('button', { type: 'button', 'aria-expanded': open, onclick: () => { if (open) box.open.delete(i); else box.open.add(i); repaint() } }, svg(open ? 'up' : 'down', 15), h('span', {}, s.title)),
      open && h('div', { class: 'in' }, h('p', {}, s.why, refs(rec.id, s.refs)), s.due && h('p', { class: 'hint' }, t('ai.by_day', { day: dayText(s.due) })),
        !rec.deleted_at && h('div', { class: 'ai-acts' }, btn([svg('task', 14), t('ai.make_task')], () => openComposer('task', [rec.id], { title: s.title, due: s.due, task_type: s.task_type }), 'small'), btn([svg('spark', 14), t('ai.mail')], () => openMail(rec, s.title), 'small ai'))))
  }
  return h('section', { class: 'ai-box' + (answer || job?.busy ? '' : ' none') }, h('header', {}, h('h2', {}, svg('spark'), t('ai.next')), answer && h('span', { class: 'hint' }, t('ai.made_at', { when: momentText(answer.at) })), h('span', { class: 'gap' }),
    !rec.deleted_at && total > 0 && btn(t('ai.find_values'), () => openValues(rec.id), 'small', { id: 'values' }), !job?.busy && (answer ? icoBtn('redo', t('ai.next_again'), make, { class: 'small', id: 'next' }) : btn([svg('spark', 14), t('ai.make_next')], make, 'ai small', { id: 'next' }))),
  h('div', { class: 'last-next' }, h('div', {}, h('span', { class: 'hint' }, t('ai.last')), last ? actLink(rec, last) : h('span', {}, t('none'))), h('div', {}, h('span', { class: 'hint' }, t('ai.next_one')), coming ? h('button', { class: 'link', type: 'button', onclick: () => showActivity(rec.id, coming.id) }, `${coming.title || t(`kind.${coming.type}`)} · ${plain('deal', 'next_activity', coming)}`) : h('span', {}, t('ai.nothing_planned')))),
  job?.busy ? waitBox(t('ai.thinking'), () => stopAsking(box, 'next', repaint)) : [
    job?.error && aiFailed(job.error, make), answer?.stale && h('p', { class: 'ai-note' }, h('span', { class: 'gap' }, t('ai.stale')), btn(t('ai.again'), make, 'small')),
    answer?.by === 'rules' && aiFailed(t('ai.by_rules'), make), answer && (answer.steps.length ? answer.steps.map(step) : h('p', { class: 'hint' }, t('ai.no_steps')))])
}

// ---------- a mail to send oneself ----------
function openMail(rec, about) {
  const box = { subject: '', body: '', touched: false }
  let win, closed = false
  const show = () => {
    if (closed) return
    const { answer } = box.mail
    if (answer && box.from !== answer) Object.assign(box, { from: answer, subject: answer.subject, body: answer.body, touched: false })
    win?.redraw()
  }
  const make = async () => { if (await mayDiscard(box.touched)) askModel(box, 'mail', 'ai.mail', { id: rec.id, about }, show) }
  const both = () => `${box.subject}\n\n${box.body}`.trim()
  make()
  win = openWindow(() => {
    const { busy, error, answer } = box.mail ?? { busy: true }
    if (busy) return { title: t('ai.mail'), body: waitBox(t('ai.writing'), () => { stopAsking(box, 'mail', show); if (!box.from) win.done() }) }
    const subject = h('input', { id: 'mail-subject', value: box.subject, maxlength: 300, oninput: () => { box.subject = subject.value; box.touched = true } })
    const body = h('textarea', { id: 'mail-body', rows: 10, maxlength: 20_000, oninput: () => { box.body = body.value; box.touched = true } }, box.body)
    return {
      title: t('ai.mail'),
      body: h('div', { class: 'form' }, error && aiFailed(error, make), answer?.by === 'rules' && aiFailed(t('ai.mail_by_rules'), make), field(t('ai.subject'), subject), field(t('ai.words'), body), h('p', { class: 'hint' }, t('ai.mail_not_sent'))),
      foot: [btn([svg('copy', 15), t('do.copy')], () => { copyText(both()); box.touched = false }, 'accent'), btn([svg('message', 15), t('ai.log_mail')], () => { win.done(); openComposer('message', [rec.id], { channel: 'email', direction: 'out', body: both() }) }), h('span', { class: 'gap' }), btn([svg('redo', 15), t('ai.again')], make, 'quiet')],
    }
  }, { dirty: () => box.touched, onclose: () => { closed = true; box.mail = null } })
}

// ---------- values that changed in a conversation ----------
const DEAL_VALUES = ['stage', 'amount', 'close', 'next_step', 'descr']
/** Suggestions for a deal, from one activity or the recent ones. Nothing is saved before the person agrees. */
async function openValues(id, activity) {
  let rec
  const read = async () => { rec = (await call('record', { id })).rec ?? rec }
  try { await read() } catch (e) { return sayError(e) }
  if (!rec) return say(t('gone.purged'), { error: true })
  const box = {}
  let win, rows = [], from = null, seen = S, closed = false, working = false, editing = null
  const show = () => {
    if (closed) return
    const { answer } = box.values
    if (answer && answer !== from) { from = answer; rows = answer.rows.map((r) => ({ ...r })) }
    win?.redraw()
  }
  const make = () => askModel(box, 'values', 'ai.values', { id, activity }, show)
  const drop = (row) => { rows = rows.filter((r) => r !== row); if (!closed) win.redraw() }
  /** Gives the batch, or null when the value stays as it is. */
  const approve = async (row, fill = {}) => {
    const answer = await run(() => call('rec.edit', { id, set: { ...fill, [row.field]: row.value }, was: { [row.field]: row.now }, how: 'ai', activity: row.activity }))
    if (!answer) return null
    if (answer.missing) { const more = await askMissing(answer, rec); return more ? approve(row, { ...fill, ...more }) : null }
    if (answer.clash) {
      Object.assign(row, { now: answer.clash.now, now_text: answer.clash.now_text, clashed: true })
      if (!closed) win.redraw()
      return null
    }
    if (!answerOk(answer)) return null
    drop(row)
    return answer.batch
  }
  const one = (work) => async (...args) => { if (working) return; working = true; try { await work(...args) } finally { working = false } }
  const yes = one(async (row) => { const batch = await approve(row); if (batch) undoable(t('say.saved'), batch) })
  const no = one(async (row) => { if (await run(() => call('ai.refuse', { id, field: row.field, activity: row.activity }))) drop(row) })
  const all = one(async () => {
    // Of two suggestions for one field the later conversation counts. The stage comes last: it may ask for the other values.
    const newest = [...rows].sort((a, b) => b.at - a.at).filter((r, i, list) => list.findIndex((x) => x.field === r.field) === i).sort((a, b) => (a.field === 'stage') - (b.field === 'stage'))
    const batches = []
    for (const row of newest) {
      const batch = await approve(row)
      if (batch) { batches.push(batch); rows = rows.filter((r) => r.field !== row.field) }
    }
    if (!closed) win.redraw()
    if (batches.length) say(t('ai.approved', { n: batches.length }), { ms: 10_000, acts: [[t('do.undo'), () => run(async () => { for (const batch of batches.reverse()) await call('undo', { batch }) })]] })
  })
  const change = (row, value, name) => {
    if (editing !== row) return h('div', { class: 'offer' }, h('span', { class: 'gap offer-text' }, row.value_text), icoBtn('pen', t('edit.title', { name }), () => { editing = row; win.redraw(); byId('v-edit')?.focus() }, { class: 'small' }))
    const c = control('deal', row.field, value, { id: 'v-edit' })
    const bad = h('span', { class: 'bad', role: 'alert' })
    const keep = () => {
      const next = c.read()
      if (next === undefined || next === null) { bad.textContent = t(next === null ? 'bad.empty' : badKey(fieldOf('deal', row.field).type)); return }
      Object.assign(row, { value: next, value_text: plain('deal', row.field, next) })
      editing = null
      win.redraw()
    }
    c.node.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing && c.node.tagName !== 'TEXTAREA') { e.preventDefault(); keep() } })
    return h('div', { class: 'offer-edit' }, c.node, bad, h('div', { class: 'edit-foot' }, btn(t('do.cancel'), () => { editing = null; win.redraw() }, 'quiet small'), btn(t('do.done'), keep, 'small')))
  }
  const line = (row, refs) => {
    const name = t(`field.${row.field}`)
    return h('tr', { 'data-id': `${row.field}-${row.activity}` }, h('th', { scope: 'row' }, name), h('td', {}, h('span', { class: 'offer-text' }, row.now_text || t('none')), row.clashed && h('p', { class: 'late' }, t('ai.changed_meanwhile'))), h('td', {}, change(row, row.value, name)),
      h('td', {}, row.activity && refs(id, [row.activity]).map((b) => { b.addEventListener('click', () => win.done(), true); return b })), h('td', { class: 'num' }, dayText(isoDay(row.at))),
      h('td', {}, h('div', { class: 'yes-no' }, icoBtn('check', t('ai.approve', { name }), () => yes(row), { class: 'yes', disabled: editing === row }), icoBtn('x', t('ai.refuse', { name }), () => no(row)))))
  }
  const byHand = () => [h('p', { class: 'says' }, t(from && from.rows.length ? 'ai.values_done' : 'ai.no_values')), h('div', { class: 'by-hand' }, DEAL_VALUES.map((key) => h('button', { class: 'fact-row', type: 'button', 'data-id': key, onclick: (e) => editValue(e.currentTarget, rec, key) }, h('span', { class: 'hint' }, t(`field.${key}`)), h('span', { class: 'value' }, showValue(rec, key)))))]
  const table = () => { const refs = numberRefs(); return h('div', { class: 'offers' }, h('table', {}, h('thead', {}, h('tr', {}, ['item', 'now', 'offer', 'source', 'day'].map((k) => h('th', { scope: 'col' }, t(`ai.col.${k}`))), h('th', { scope: 'col' }, h('span', { class: 'sr' }, t('ai.col.answer'))))), h('tbody', {}, rows.map((row) => line(row, refs))))) }
  make()
  win = openWindow(() => {
    const { busy, error } = box.values
    const title = t('ai.values_title', { name: rec.name })
    if (busy) return { title, body: waitBox(t('ai.comparing'), () => { stopAsking(box, 'values', show); win.done() }) }
    return { title, body: [(error || from?.by === 'rules') && aiFailed(error ?? t('ai.no_answer'), make), rows.length ? [h('div', { class: 'offers-top' }, h('span', { class: 'hint gap' }, t('ai.values_about')), rows.length > 1 && btn([svg('check', 14), t('ai.approve_all')], all, 'accent small', { id: 'values-all', disabled: !!editing })), table()] : byHand()], foot: [btn(t('do.close'), () => win.close())] }
  }, { size: 'wide', onclose: () => { closed = true; box.values = null; clearInterval(watch) } })
  // `S` is a new object after every change, also one made by hand in this window.
  const watch = setInterval(async () => {
    if (S === seen || editing || box.values?.busy) return
    seen = S
    await read().catch(console.error)
    if (!closed) win.redraw()
  }, 300)
}
