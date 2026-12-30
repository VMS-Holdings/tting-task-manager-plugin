// One work: its state, plan, parts, time and costs, what was done, and the window that closes it.
/** The summaries of old records asked for so far, by work. */
const BRIEFS = {}
const briefJob = aiJob(() => redraw())
let briefOf = null

function workDetail(w) {
  const a = assetOf(w.asset), shut = !ACTIVE.includes(w.status), request = byIdIn(S.requests, w.request), alert = byIdIn(S.alerts, w.alert)
  const four = ['open', 'hold', 'doing', 'done'].map((s) => h('button', { type: 'button', class: s, id: 'status-' + s, 'aria-pressed': w.status === s, onclick: () => setStatus(w, s) }, svg(WORK_LOOK[s][1], 18), t('work_status.' + s)))
  const order = () => { const rows = w.parts.filter((p) => !p.gone && p.state !== 'issued'), short = rows.filter((p) => !p.ready); FORMS.order({ items: (short.length ? short : rows).map((p) => ({ part: p.part, qty: p.qty })) }) }
  return [h('div', { class: 'dhead' }, backBtn(), h('h2', {}, w.title), sampled(w), btn([svg('edit', 14), t('common.edit')], () => FORMS.work(w), '', { id: 'edit' }), commentBtn(),
    moreBtn([{ text: t('common.copy'), icon: 'copy', act: () => FORMS.work({ ...copyOf(w, WORK_KEYS.filter((k) => !['start', 'due', 'due_time'].includes(k))), parts: w.parts.filter((p) => !p.gone), copy: w.id }) }, { text: t('work.pdf'), icon: 'file', act: () => { say(t('work.pdf_making')); call('export.work', { id: w.id }).then(saveOut).catch(sayError) } }, { text: t('work.order'), icon: 'orders', act: order },
      !shut && { text: t('work.cancel'), icon: 'x', act: () => cancelWork(w) }, { text: t('common.delete'), icon: 'trash', danger: true, act: () => deleteWorks([w.id]) }], { id: 'work-more' })),
  h('div', { class: 'scroll' },
    h('div', { class: 'sec' }, h('div', { class: 'four', role: 'group', 'aria-label': t('common.status') }, four),
      w.status === 'cancelled' && h('div', { class: 'note wide-note' }, svg('x'), h('span', { class: 'gap pre' }, h('b', {}, t('work_status.cancelled')), w.reason && ' ' + w.reason)),
      h('dl', { class: 'kv after' }, kv(t('common.due'), shut ? dueText(w) : workDue(w)), kv(t('common.priority'), prio(w.priority)), kv(t('common.number'), '#' + w.number),
        kv(t('common.assignees'), w.assignees.length > 0 && h('div', { class: 'col' }, w.assignees.map(personOf))),
        kv(t('common.asset'), a && h('div', { class: 'col' }, assetLink(a.id), h('button', { class: 'plainpill', type: 'button', id: 'asset-status', 'aria-label': t('work.asset_state', { state: stateLook(a)[1] }), onclick: () => FORMS.assetStatus(a.id) }, statePill(a), svg('down', 12)))),
        kv(t('common.location'), nameOf('locations', w.location)),
        w.start != null && kv(t('work.start'), dayText(w.start)), w.estimate != null && kv(t('work.estimate'), lasting(w.estimate * 6e4)), kv(t('work.kind'), t('kind.' + w.kind)),
        w.categories.length > 0 && kv(t('work.category'), w.categories.map((id) => nameOf('categories', id)).join(', ')), w.vendor != null && kv(t('common.vendor'), nameOf('vendors', w.vendor)),
        w.started != null && kv(t('work.started'), when(w.started)), w.done != null && kv(t('work.done'), when(w.done), w.done_by != null && h('div', { class: 'sub' }, nameOf('people', w.done_by))), w.took != null && kv(t('work.took'), lasting(w.took)))),
    !shut && h('div', { class: 'sec' }, briefBox(w)),
    (w.about || w.files.length > 0) && h('div', { class: 'sec' }, w.about && [h('h3', {}, t('common.about')), h('p', { class: 'pre' }, w.about)], w.files.length > 0 && h('div', { class: 'who wraps after' }, fileTiles(w.files))),
    h('div', { class: 'sec' }, partsBox(w)), h('div', { class: 'sec' }, moneyBox(w)),
    h('div', { class: 'sec' }, writtenBox(w)), h('div', { class: 'sec' }, causesBox(w)),
    (w.request || w.alert || w.rule) && h('div', { class: 'sec' }, h('h3', {}, t('work.linked')), h('div', { class: 'lines' },
      w.request && h('button', { type: 'button', onclick: () => go('requests', w.request) }, svg('requests'), h('span', { class: 'cut gap' }, `#${w.request_number} ${request?.title ?? ''}`), request && requestPill(request.status)),
      w.alert && h('button', { type: 'button', onclick: () => go('alerts', w.alert) }, svg('alerts'), h('span', { class: 'gap' }, t('work.linked_alert')), alert && alertPill(alert.status)),
      w.rule && h('div', {}, svg('meters'), h('span', { class: 'gap' }, t('requests.by_rule'))))),
    h('div', { class: 'sec' }, storyBox('work', w)))]
}
const cancelWork = (w) => askReason({ title: t('work.cancel_title', { number: w.number }), text: t(w.request ? 'work.cancel_body_request' : 'work.cancel_body'), word: t('work.cancel'), need: false, send: (reason) => call('work.cancel', { id: w.id, reason }) })

// ---------- before the work starts ----------
function briefBox(w) {
  const out = BRIEFS[w.id], on = briefJob.on && briefOf === w.id
  const ask = () => { briefOf = w.id; briefJob.run(() => call('ai.brief', { work: w.id }), (x) => { BRIEFS[w.id] = x }) }
  const links = (list) => list.map((x) => [' ', workOf(x.id) ? linkBtn('#' + x.number, () => go('work', x.id), { 'aria-label': t('story.to_work', { number: x.number }) }) : '#' + x.number])
  const parts = out?.parts?.filter((p) => p.lines.length) ?? []
  return h('section', { class: 'inner' }, h('header', {}, svg('ai'), h('h3', {}, t('work.brief')), gap(), !on && btn(t(out ? 'work.brief_again' : 'work.brief_ask'), ask, 'small', { id: 'brief' })),
    on ? aiWaiting(briefJob, t('work.brief_reading')) : !out ? h('p', { class: 'sub' }, t('work.brief_text')) : [byRules(out), !parts.length && h('p', { class: 'sub' }, t('work.brief_none')),
      parts.map((p) => h('div', { class: 'brief' }, h('div', { class: 'cap' }, t('work.brief_' + p.kind)), h('ul', {}, p.lines.map((l) => h('li', {}, l.text, links(l.works))))))])
}

// ---------- time and costs ----------
function moneyBox(w) {
  const { sums } = w
  const remove = (method, id, title) => async () => { if (await confirmAsk(title, t('work.remove_body'), t('common.delete'), true)) await act(() => call(method, { id })) }
  const line = (id, icon, text, more, amount, open, drop) => h('div', { 'data-id': id }, svg(icon, 15), h('span', { class: 'gap col tight' }, h('span', {}, text), more && h('span', { class: 'tiny cut' }, more)), h('b', { class: 'num' }, amount), moreBtn([{ text: t('common.edit'), icon: 'edit', act: open }, { text: t('common.delete'), icon: 'trash', danger: true, act: drop }], { class: 'icon small' }))
  const rows = [w.times.map((x) => line('time' + x.id, 'clock', `${t('time_kind.' + x.kind)} ${lasting(x.minutes * 6e4)}`, [nameOf('people', x.person), dayText(x.day), x.about].filter(Boolean).join(' · '), money(x.amount), () => timeForm(w, x), remove('work.time_remove', x.id, t('work.time_remove')))),
    w.costs.map((x) => line('cost' + x.id, 'file', t('cost_kind.' + x.kind), [nameOf('people', x.person), x.about, x.files?.length ? t('work.files_n', { n: x.files.length }) : ''].filter(Boolean).join(' · '), money(x.amount), () => costForm(w, x), remove('work.cost_remove', x.id, t('work.cost_remove'))))].flat()
  return h('section', { class: 'inner' }, h('header', {}, h('h3', {}, t('work.time_cost')), gap(), linkBtn(t('work.add_time'), () => timeForm(w), { id: 'add-time' }), linkBtn(t('work.add_cost'), () => costForm(w), { id: 'add-cost' })),
    h('div', { class: 'lines' }, rows, [['parts', w.parts.length], ['times', w.times.length], ['costs', w.costs.length]].filter(([, n]) => n).map(([k]) => h('div', { class: 'sum' }, h('span', { class: 'gap' }, t('work.sum_' + k)), h('span', { class: 'num' }, money(sums[k])))),
      h('div', { class: 'total' }, h('span', { class: 'gap' }, t('common.total')), h('b', { class: 'num' }, money(sums.total)))),
    sums.unpriced > 0 && h('p', { class: 'tiny after' }, t('work.unpriced', { n: sums.unpriced })))
}
const personPick = (f) => f.pick('person', t('work.who'), peopleOptions, namePick('people'))
const timeForm = (w, x = null) => openForm({
  title: t(x ? 'work.edit_time' : 'work.add_time'), kind: 'dialog', need: ['minutes', 'day'], v: { id: x?.id, kind: x?.kind ?? 'work', minutes: x?.minutes ?? null, rate: x ? x.rate : S.prefs.rate ?? null, person: x ? x.person : S.prefs.me ?? null, about: x?.about ?? '', day: x?.day ?? S.today },
  fields: (f) => [f.choose('kind', t('work.kind'), ['work', 'inspection', 'other'].map((k) => [k, t('time_kind.' + k)])), lengthField(f, 'minutes', t('work.length'), true), h('div', { class: 'pair' }, f.number('rate', t('work.rate'), { min: 0 }), f.day('day', t('common.date'), { max: S.today })), personPick(f), f.text('about', t('common.about'))],
  save: (v) => call('work.time', { ...v, work: w.id }),
})
const costForm = (w, x = null) => openForm({
  title: t(x ? 'work.edit_cost' : 'work.add_cost'), kind: 'dialog', need: ['amount'], v: { id: x?.id, kind: x?.kind ?? 'other', amount: x?.amount ?? null, person: x ? x.person : S.prefs.me ?? null, about: x?.about ?? '', files: [...(x?.files ?? [])] },
  fields: (f) => [f.choose('kind', t('work.kind'), ['labor', 'travel', 'other'].map((k) => [k, t('cost_kind.' + k)])), f.number('amount', t('work.amount'), { min: 0, first: true }), personPick(f), f.text('about', t('common.about')), f.files('files', t('common.files'))],
  save: ({ files, ...v }) => { if (!(v.amount > 0)) throw new Error('bad.amount'); return call('work.cost', { ...v, work: w.id, files: files.map((y) => y.id) }) },
})

// ---------- what was done ----------
const WRITTEN = ['diagnosis', 'repair', 'trouble']
function writtenBox(w) {
  const some = WRITTEN.filter((k) => w[k])
  return h('section', { class: 'inner' }, h('header', {}, h('h3', {}, t('work.written')), gap(), linkBtn(t(some.length ? 'common.edit' : 'work.write'), () => writeForm(w), { id: 'write' })),
    some.length ? h('dl', { class: 'kv one' }, some.map((k) => kv(t('work.' + k), h('span', { class: 'pre' }, w[k])))) : h('p', { class: 'sub' }, t('work.written_none')))
}
/** The button that lets the AI write the three fields, and what it says while it does. */
const wrapupBox = (job, said, ask) => h('div', { class: 'ask-ai' }, job.on ? aiWaiting(job, t('work.wrapup_reading')) : h('div', { class: 'who' }, svg('ai'), h('span', { class: 'gap' }, t('work.wrapup_text')), btn(t('work.wrapup_ask'), ask, 'small', { id: 'wrapup' })), byRules(said))
function writeForm(w) {
  let said = null
  const job = aiJob(() => { if (WINDOWS.includes(win)) win.draw() })
  const win = openForm({
    title: t('work.written'), v: { id: w.id, version: w.version, ...copyOf(w, WRITTEN) },
    before: (f) => wrapupBox(job, said, () => job.run(() => call('ai.wrapup', { work: w.id }), (out) => { said = out; f.suggest(Object.fromEntries(WRITTEN.filter((k) => !f.v[k]).map((k) => [k, out[k]])), out.by) })),
    fields: (f) => WRITTEN.map((k) => f.area(k, t('work.' + k))), save: (v, force) => call('work.write', { ...v, force }),
  })
}

/** Closing a work: what was done, the parts that leave the stock, and whether the machine runs again. */
FORMS.complete = async (id) => {
  let w
  try { w = await call('detail', { kind: 'work', id }) } catch (e) { return sayError(e) }
  const a = assetOf(w.asset), v = { ...copyOf(w, WRITTEN), up: false }, first = JSON.stringify(v), byAi = new Set(), typed = new Set()
  const parts = w.parts.filter((p) => p.state !== 'issued'), used = {}
  for (const p of parts) used[p.part] = (used[p.part] ?? 0) + p.qty
  let said = null
  const job = aiJob(() => { if (WINDOWS.includes(win)) win.draw() })
  const area = (k) => field(t('work.' + k), h('textarea', { class: 'input' + (byAi.has(k) ? ' byai' : ''), id: 'done-' + k, rows: 2, maxlength: 4000, value: v[k], oninput: (e) => { v[k] = e.target.value; typed.add(k); byAi.delete(k) } }), { extra: byAi.has(k) && pill(t('common.by_ai'), 'violet', 'ai') })
  const finish = (button) => busy(button, async () => {
    // Only what was written here: somebody else may have filled the other fields meanwhile.
    const written = Object.fromEntries(WRITTEN.filter((k) => typed.has(k) || byAi.has(k)).map((k) => [k, v[k]]))
    const out = await call('work.complete', { id, up: v.up, ...written })
    job.stop()
    await win.close(true)
    await load()
    say(out?.issued?.length ? t('work.finished_parts', { number: w.number, parts: out.issued.slice(0, 3).map((x) => `${partOf(x.part)?.name ?? ''} ${qty(x.stock, partOf(x.part)?.unit)}`).join(', ') }) : t('work.finished', { number: w.number }))
  })
  const win = openWindow({
    title: t('work.finish_title', { number: w.number }), size: '', dirty: () => JSON.stringify(v) !== first, closed: () => job.stop(), submit: () => finish(byId('finish')),
    body: () => [h('p', { class: 'strong' }, w.title),
      wrapupBox(job, said, () => job.run(() => call('ai.wrapup', { work: id }), (out) => { said = out; for (const k of WRITTEN) if (!typed.has(k) && !v[k] && out[k]) { v[k] = out[k]; byAi.add(k) } })),
      WRITTEN.map(area),
      h('div', { class: 'field' }, h('div', { class: 'lab' }, t('work.parts_leave')), parts.length ? h('div', { class: 'lines' }, parts.map((p) => { const part = partOf(p.part), left = part && part.stock - used[p.part]; return h('div', {}, art(p.art, 'soft'), h('span', { class: 'cut gap' }, p.gone ? t('work.gone_part', { name: p.name }) : p.name), h('b', { class: 'num' }, `−${qty(p.qty, p.unit)}`), part && h('span', { class: 'sub num' + (left < 0 ? ' redtext' : '') }, t('work.stock_after', { from: num(part.stock), to: num(left) }))) })) : h('p', { class: 'sub' }, t('work.parts_none'))),
      a?.state === 'down' && h('div', { class: 'note amber' }, h('label', { class: 'who gap' }, h('input', { type: 'checkbox', id: 'asset-up', checked: v.up, onchange: (e) => { v.up = e.target.checked } }), h('span', {}, h('b', {}, t('work.back_up', { name: a.name })), h('span', { class: 'sub block' }, `${stateLook(a)[1]}${a.reason ? `: ${a.reason}` : ''} · ${when(a.since)}`)))),
      (w.request || w.alert) && h('p', { class: 'sub' }, [w.request && t('work.request_too', { number: w.request_number }), w.alert && t('work.alert_too')].filter(Boolean).join(' '))],
    foot: () => [gap(), btn(t('common.cancel'), () => win.close(), 'tall'), btn([svg('done'), t('work.finish')], (e) => finish(e.currentTarget), 'main tall', { id: 'finish' })],
  })
}
