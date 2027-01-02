// Requests: what people report, from the first words to the work that comes of it.
const RF = { asset: [], location: [], priority: [], status: [] }
const REQUEST_PICKS = new Set()
const REQUEST_GROUPS = [['pending', ['pending']], ['approved', ['approved']], ['closed', ['done', 'rejected', 'cancelled']]]
const PRIORITIES = ['high', 'medium', 'low', 'none']
/** `#12` or `12`: the number that is looked for, or null. */
const numberIn = (words) => { const m = /^#?(\d+)$/.exec(words.trim()); return m ? Number(m[1]) : null }
/** Opens the requests with only these filters on: { priority: ['high'] }. */
function showRequests(filter = {}) {
  for (const k in RF) RF[k] = [...(filter[k] ?? [])]
  U.words.requests = ''
  go('requests')
}
const clearRequests = () => showRequests()

/** The requests the filters leave. With a number: that one first, then those with it in their text. */
function foundRequests() {
  const words = (U.words.requests ?? '').trim(), no = numberIn(words)
  const left = S.requests.filter((r) => Object.keys(RF).every((k) => !RF[k].length || RF[k].includes(r[k])))
  if (!words) return left
  if (no != null) {
    const same = (r) => r.number === no || r.work_number === no
    return [...left.filter(same).sort((a, b) => (b.number === no) - (a.number === no)), ...left.filter((r) => !same(r) && has(String(no), r.title, r.about))]
  }
  return left.filter((r) => { const a = assetOf(r.asset); return has(words, r.title, r.about, a?.name, a?.code, nameOf('locations', r.location), nameOf('people', r.person), '#' + r.number) })
}
const requestPlace = (x) => assetOf(x.asset)?.name || nameOf('locations', x.location) || t('requests.no_place')
const requestRow = (r) => listRow('request', r, {
  cls: r.read || r.status !== 'pending' ? '' : 'unread', picks: REQUEST_PICKS, picture: picture(r, 'round'),
  mid: [rowTitle(r, r.title, !r.read && r.status === 'pending' && h('span', { class: 'dot blue', role: 'img', 'aria-label': t('requests.unread') })), h('span', { class: 'sub cut' }, requestPlace(r)), h('span', { class: 'tiny cut' }, [nameOf('people', r.person), ago(r.created)].filter(Boolean).join(' · '))],
  end: [requestPill(r.status), h('span', { class: 'who' }, sampled(r), h('span', { class: 'tiny num' }, '#' + r.number)), prio(r.priority)],
})

VIEWS.requests = {
  head: () => [headBar('requests', { make: [t('requests.new'), () => FORMS.request()] }), S.requests.length > 0 && h('div', { class: 'filters' },
    filterChip(t('common.asset'), 'assets', assetOptions(), RF.asset, redraw), filterChip(t('common.location'), 'pin', optionsOf('locations'), RF.location, redraw),
    filterChip(t('common.priority'), 'late', enumOptions('priority', PRIORITIES), RF.priority, redraw), filterChip(t('common.status'), 'pending', enumOptions('request_status', ['pending', 'approved', 'done', 'rejected', 'cancelled']), RF.status, redraw),
    Object.values(RF).some((x) => x.length) && btn(t('common.clear_filters'), clearRequests, 'small plain'))],
  body() {
    if (!S.requests.length) return nothing('request', t('requests.empty'), t('requests.empty_text'), btn(t('requests.new'), () => FORMS.request(), 'tall ' + (S.sample ? 'main' : '')), !S.sample && sampleBtn('main'), S.empty && btn(t('requests.first_asset'), () => FORMS.asset(), 'tall'), S.empty && btn(t('requests.first_import'), () => FORMS.import('assets'), 'tall'))
    const found = foundRequests()
    for (const id of REQUEST_PICKS) if (!found.some((r) => r.id === id)) REQUEST_PICKS.delete(id)
    const rows = !found.length ? nothingFound(clearRequests) : numberIn(U.words.requests ?? '') != null ? someRows('requests', found, requestRow)
      : REQUEST_GROUPS.map(([id, states]) => { const some = found.filter((r) => states.includes(r.status)); return some.length > 0 && group('requests-' + id, t('requests.group_' + id), some.length, someRows('requests-' + id, some, requestRow)) })
    const picked = [...REQUEST_PICKS]
    return split('request', [h('div', { class: 'scroll' }, rows), pickBar(REQUEST_PICKS, picked.length > 1 && picked.length < 5 && btn(t('requests.compare'), () => compareRequests(picked), 'small'), btn(t('common.delete'), () => deleteRequests(picked), 'small danger'))], requestDetail)
  },
  opened(data) {
    const row = byIdIn(S.requests, data.id)
    if (!row || row.read || U.auto) return
    row.read = true
    if (row.status === 'pending') S.counts.requests = Math.max(0, S.counts.requests - 1)
    call('request.read', { id: data.id, read: true }).catch((e) => console.error(e))
    redraw()
  },
}

// ---------- one request ----------
function requestDetail(r) {
  // Its work was deleted: then it can be decided again.
  const lost = r.status === 'approved' && r.work_deleted, pending = r.status === 'pending', a = assetOf(r.asset), work = workOf(r.work)
  return [h('div', { class: 'dhead' }, backBtn(), h('h2', {}, r.title), sampled(r), commentBtn(), moreBtn([pending && { text: t('common.edit'), icon: 'edit', act: () => FORMS.request(r) }, { text: t('common.copy'), icon: 'copy', act: () => FORMS.request(copyOf(r, ['title', 'about', 'priority', 'asset', 'location', 'person', 'contact'])) }, { text: t('common.delete'), icon: 'trash', danger: true, act: () => deleteRequests([r.id]) }])),
    h('div', { class: 'scroll' },
      h('div', { class: 'sec' }, h('dl', { class: 'kv' }, kv(t('common.status'), requestPill(r.status)), kv(t('common.priority'), prio(r.priority)), kv(t('common.number'), '#' + r.number)),
        r.work && h('button', { class: 'note blue wide-note', type: 'button', onclick: () => go('work', r.work), 'aria-label': t('requests.to_work', { number: r.work_number }) }, svg('work'), h('span', { class: 'gap' }, h('b', {}, '#' + r.work_number), work && ' ' + work.title), r.work_status && workPill(r.work_status), svg('right', 14)),
        r.work_deleted && h('div', { class: 'note wide-note' }, svg('trash'), t('requests.work_deleted')),
        r.reason && h('div', { class: 'note wide-note' }, svg('comment'), h('span', { class: 'gap pre' }, h('b', {}, t('common.reason')), ' ' + r.reason)),
        r.similar?.length > 0 && h('div', { class: 'note amber wide-note' }, svg('copy'), h('span', { class: 'gap' }, h('b', {}, t('requests.similar', { n: r.similar.length })), h('span', { class: 'cut' }, `#${r.similar[0].number} ${r.similar[0].title}`)), btn(t('requests.compare'), () => compareRequests([r.id, ...r.similar.slice(0, 3).map((x) => x.id)]), 'small', { id: 'compare' }))),
      r.about && h('div', { class: 'sec' }, h('h3', {}, t('common.about')), h('p', { class: 'pre' }, r.about)),
      r.files.length > 0 && h('div', { class: 'sec' }, h('h3', {}, t('common.files')), h('div', { class: 'who wraps' }, fileTiles(r.files))),
      h('div', { class: 'sec' }, h('dl', { class: 'kv two' },
        kv(t('common.asset'), a && h('span', { class: 'who' }, picture(a), h('span', { class: 'col' }, assetLink(a.id), statePill(a))), !a && goneAsset(r.asset)),
        kv(t('common.location'), r.location && h('span', { class: 'who' }, svg('pin'), nameOf('locations', r.location))),
        kv(t('requests.person'), personOf(r.person), r.contact && h('div', { class: 'sub' }, r.contact)),
        kv(t('requests.created'), when(r.created)), r.reviewer && kv(t('requests.reviewer'), personOf(r.reviewer)), r.rule && kv(t('requests.source'), t('requests.by_rule')))),
      h('div', { class: 'sec' }, storyBox('request', r))),
    pending || lost ? h('div', { class: 'foot-bar' }, btn(t('requests.reject'), () => decideRequest(r, 'reject'), 'tall danger', { id: 'reject' }), btn(t('common.cancel'), () => decideRequest(r, 'cancel'), 'tall', { id: 'cancel' }), gap(), btn([svg('done'), t('requests.approve')], () => approveRequest(r), 'main tall', { id: 'approve' }))
      : r.status === 'rejected' && h('div', { class: 'foot-bar' }, gap(), btn(t('requests.approve_again'), async () => { if (await confirmAsk(t('requests.again_title'), t('requests.again_body'), t('requests.approve_again'))) approveRequest(r, true) }, 'tall', { id: 'approve' }))]
}
/** The values of a record that a new one starts with. */
const copyOf = (x, keys) => Object.fromEntries(keys.map((k) => [k, Array.isArray(x[k]) ? [...x[k]] : x[k]]))
const approveRequest = (r, again = false) => FORMS.work({ ...copyOf(r, ['title', 'about', 'priority', 'asset', 'location', 'files']), request: { id: r.id, number: r.number, again } })
/** A small window for a reason. */
const askReason = ({ title, text = null, word, need = true, send }) => openForm({ title, v: { reason: '' }, kind: 'dialog', need: need ? ['reason'] : [], word, before: () => text && h('p', { class: 'sub' }, text), fields: (f) => f.area('reason', t('common.reason'), { first: true, max: 1000 }), save: (v) => send(v.reason.trim()) })
const decideRequest = (r, what) => askReason({ title: t(what === 'reject' ? 'requests.reject_title' : 'requests.cancel_title', { number: r.number }), word: t(what === 'reject' ? 'requests.reject' : 'requests.cancel_word'), send: (reason) => call('request.decide', { id: r.id, act: what, reason }) })
async function deleteRequests(ids) {
  const some = S.requests.filter((r) => ids.includes(r.id)), works = some.filter((r) => r.work).map((r) => '#' + r.work_number)
  const body = works.length ? t('requests.delete_with_work', { works: works.slice(0, 20).join(', ') + (works.length > 20 ? ' …' : '') }) : t('requests.delete_body')
  if (!(await confirmAsk(some.length === 1 ? t('requests.delete_one', { number: some[0].number }) : t('requests.delete_many', { n: some.length }), body, t('common.delete'), true))) return
  if (await act(() => call('request.delete', { ids }))) REQUEST_PICKS.clear()
  redraw()
}

// ---------- a new request ----------
/** What to do before anything else when there is smoke, fire, a shock, gas or somebody hurt. */
const dangerNote = () => h('div', { class: 'note red', role: 'alert' }, svg('warn', 20), h('div', {}, h('b', {}, t('requests.danger')), h('div', {}, t('requests.danger_text'))))
const stateChoice = (f) => {
  const { v } = f
  return h('div', { class: 'boxed' }, f.choose('stopping', t('requests.asset_state'), [[false, t('requests.state_keep')], [true, t('requests.state_stop')]]),
    v.stopping && [f.choose('planned', t('requests.stop_kind'), [[false, t('requests.stop_unplanned')], [true, t('requests.stop_planned')]]),
      h('div', { class: 'pair' }, f.pick('stop_reason', t('common.reason'), () => optionsOf('reasons'), namePick('reasons')), f.moment('since', t('requests.since')))])
}
FORMS.request = (base = {}) => {
  const editing = base.id != null
  const v = { ...(editing ? { id: base.id, version: base.version } : { tell: '' }), title: '', about: '', priority: 'none', asset: null, location: null, person: S.prefs.me ?? null, contact: '', ...copyOf(base, ['title', 'about', 'priority', 'asset', 'location', 'person', 'contact'].filter((k) => base[k] != null)), files: [...(base.files ?? [])], ...(editing ? {} : { stopping: false, planned: false, stop_reason: null, since: Date.now() }) }
  let said = null, danger = false, blank = false
  /** Given by the screen this was opened from: the AI does not change it. */
  const chosen = ['asset', 'location'].filter((k) => base[k] != null)
  const job = aiJob(() => { if (WINDOWS.includes(win)) win.draw() })
  const take = (f, out, skip = []) => {
    said = out
    danger ||= !!out.danger
    const values = { title: out.title, about: out.about, asset: assetOf(out.asset) ? out.asset : null, location: nameOf('locations', out.location) ? out.location : null, priority: danger ? 'high' : out.priority }
    if (out.stop && (values.asset ?? v.asset) != null) Object.assign(values, { stopping: true, planned: !!out.stop.planned, since: out.stop.since })
    for (const k of [...skip, ...chosen]) delete values[k]
    f.suggest(values, out.by)
    place()
  }
  const place = () => { if (v.location == null && v.asset != null) v.location = assetOf(v.asset)?.location ?? null; win.draw() }
  const told = () => { blank = !v.tell.trim(); if (blank) { win.draw(); byId('tell')?.focus() } return !blank }
  const fill = (f, skip) => job.run(() => call('ai.request', { text: v.tell.trim() }), (out) => take(f, out, skip))
  const check = (f) => checkFirst({ text: v.tell.trim(), asset: v.asset, solved: () => { win.close(true); say(t('requests.solved')) }, report(out) {
    danger ||= out.danger
    const told2 = v.tell.trim(), found = out.about.startsWith(told2) ? out.about.slice(told2.length).trim() : out.about
    if (v.about.trim()) { if (found) f.set('about', `${v.about.trim()}\n\n${found}`); if (danger) f.suggest({ priority: 'high' }, 'rules') } else f.suggest({ about: out.about, ...(danger ? { priority: 'high' } : {}) }, 'rules')
    if (!v.title.trim()) fill(f, ['about'])
  } })
  const win = openForm({
    title: t(editing ? 'requests.edit' : 'requests.new'), v, need: ['title'],
    before: (f) => !editing && [danger && dangerNote(), h('div', { class: 'ask-ai' },
      h('label', { class: 'strong', for: 'tell' }, t('requests.tell')),
      h('textarea', { class: 'input', id: 'tell', rows: 4, maxlength: 4000, 'data-first': true, placeholder: t('requests.tell_hint'), value: v.tell, oninput: (e) => { v.tell = e.target.value; if (blank) { blank = false; win.draw() } } }),
      blank && h('span', { class: 'redtext sub', role: 'alert' }, t('requests.tell_first')),
      job.on ? aiWaiting(job, t('requests.filling')) : h('div', { class: 'who wraps' }, btn([svg('ai', 14), t('requests.fill')], () => { if (told()) fill(f) }, 'line', { id: 'fill' }), btn(t('requests.check'), () => { if (told()) check(f) }, '', { id: 'check' })),
      byRules(said))],
    fields: (f) => [f.text('title', t('common.title')), f.area('about', t('common.about')), f.choose('priority', t('common.priority'), PRIORITIES.toReversed().map((p) => [p, t('priority.' + p)])),
      h('div', { class: 'pair' }, f.pick('asset', t('common.asset'), assetOptions, { change: place }), f.pick('location', t('common.location'), () => optionsOf('locations'), namePick('locations'))),
      !editing && v.asset != null && stateChoice(f),
      h('div', { class: 'pair' }, f.pick('person', t('requests.person'), peopleOptions, { ...namePick('people'), change: () => { if (!v.contact) { v.contact = byIdIn(S.names.people, v.person)?.contact ?? ''; win.draw() } } }), f.text('contact', t('requests.contact'))),
      f.files('files', t('common.files'))],
    save({ tell, stopping, planned, stop_reason, since, files, ...rest }, force) {
      if (stopping && v.asset != null && (since == null || since > Date.now())) { win.f.wrong.since = t('requests.since_wrong'); return false }
      if (!editing && !rest.about.trim()) rest.about = tell.trim()
      return call('request.save', { ...rest, files: files.map((x) => x.id), force, ...(stopping && v.asset != null ? { stop: { planned, reason: stop_reason, since } } : {}) })
    },
    done(out) { if (editing || !out) return; go('requests', out.id); say(t('requests.made', { number: out.number })) },
  })
  return win
}

/**
 * Questions before a request is written, one at a time. `solved()` when nothing is left to report,
 * `report({ about, danger })` with what was found out.
 */
function checkFirst({ text, asset, solved, report }) {
  const asked = []
  let now = null, own = '', failed = false
  const job = aiJob(() => { if (WINDOWS.includes(win)) win.draw() })
  const written = () => [text, ...asked.filter((x) => x.answer).map((x) => `- ${x.question} ${x.answer}`)].join('\n')
  const finish = async (out) => { job.stop(); await win.close(true); report({ about: out?.about || written(), danger: !!out?.danger }) }
  const ask = (unsafe = false) => {
    now = null
    failed = true
    job.run(() => call('ai.check', { text, asset, asked, unsafe }), (out) => {
      failed = false
      if (unsafe || out.danger) return finish({ ...out, danger: true })
      if (out.done || !out.question || asked.length >= 6) return finish(out)
      now = out
      own = ''
    })
  }
  const answer = (words) => { asked.push({ question: now.question, answer: words }); ask() }
  const source = (x) => h('li', { class: 'who' }, svg(x.kind === 'manual' ? 'file' : 'work', 13), h('span', { class: 'cut' }, x.kind === 'manual' ? (x.page ? t('requests.source_page', { name: x.name, page: x.page }) : x.name) : `#${x.number} ${x.name}`))
  const win = openWindow({
    title: t('requests.check_title'), kind: 'dialog', size: 'check', dirty: () => asked.length > 0, closed: () => job.stop(),
    body: () => [asked.length > 0 && h('ol', { class: 'asked' }, asked.map((x) => h('li', {}, h('div', { class: 'sub' }, x.question), h('div', {}, x.answer || t('requests.skipped'))))),
      job.on ? aiWaiting(job, t('requests.checking')) : now ? h('div', { class: 'question' }, h('p', { class: 'strong', role: 'status' }, now.question),
        h('div', { class: 'options' }, now.options.map((o) => btn(o, () => answer(o)))),
        h('form', { class: 'who', onsubmit: (e) => { e.preventDefault(); if (own.trim()) answer(own.trim()) } }, h('input', { class: 'input', type: 'text', id: 'answer', maxlength: 500, 'aria-label': t('requests.own_answer'), placeholder: t('requests.own_answer'), value: own, oninput: (e) => { own = e.target.value } }), h('button', { class: 'btn', type: 'submit' }, t('requests.answer'))),
        now.sources?.length > 0 && h('div', {}, h('div', { class: 'tiny' }, t('requests.sources')), h('ul', { class: 'sub' }, now.sources.map(source))), byRules(now))
        : failed && h('div', { class: 'who' }, h('span', { class: 'gap sub' }, t('requests.check_stopped')), btn(t('common.retry'), () => ask(), 'small')),
      h('button', { class: 'btn danger', type: 'button', id: 'unsafe', onclick: () => { job.stop(); ask(true) } }, svg('warn', 15), t('requests.unsafe'))],
    foot: () => [btn(t('requests.fixed'), async () => { job.stop(); await win.close(true); solved() }, 'tall', { id: 'solved' }), gap(), btn(t('requests.skip'), () => answer(''), 'tall', { disabled: !now || job.on, id: 'skip' }), btn(t('requests.report_now'), () => finish(null), 'main tall', { id: 'report' })],
  })
  ask()
}

// ---------- comparing ----------
async function compareRequests(ids) {
  let list = null, keep = null, said = null
  const job = aiJob(() => { if (WINDOWS.includes(win)) win.draw() })
  const verdict = (r) => said?.rows?.find((x) => x.id === r.id)
  const LOOK = { same: ['green', 'done'], other: ['', 'x'], unknown: ['amber', 'pending'] }
  const lines = [['title', (r) => h('b', {}, r.title)], ['number', (r) => '#' + r.number, false], ['status', (r) => requestPill(r.status), false], ['about', (r) => h('span', { class: 'pre' }, r.about || '–')], ['asset', (r) => assetOf(r.asset)?.name ?? '–'], ['location', (r) => nameOf('locations', r.location) || '–'], ['priority', (r) => prio(r.priority)],
    ['person', (r) => nameOf('people', r.person) || '–'], ['created', (r) => when(r.created), false], ['files', (r) => r.files.length ? h('div', { class: 'who wraps' }, fileTiles(r.files)) : '–', false]]
  const label = (k) => t(k === 'person' ? 'requests.person' : k === 'created' ? 'requests.created' : 'common.' + k)
  const win = openWindow({
    title: t('requests.compare_title'), kind: 'dialog', size: 'wide', dirty: () => keep != null, closed: () => job.stop(),
    body: () => !list ? h('div', { class: 'wait', style: 'height:240px' }) : [
      job.on ? aiWaiting(job, t('requests.same_reading')) : byRules(said),
      h('div', { class: 'compare', role: 'table', 'aria-label': t('requests.compare_title'), style: `grid-template-columns:repeat(${list.length}, minmax(180px, 1fr))` },
        h('div', { role: 'row', class: 'flat' }, list.map((r, i) => h('div', { role: 'columnheader', class: 'cell' }, keep === r.id ? pill(t('requests.kept'), 'green', 'done') : keep != null ? pill(t('requests.will_reject'), '', 'x') : verdict(r) ? [pill(t('requests.' + verdict(r).verdict), ...LOOK[verdict(r).verdict]), h('p', { class: 'tiny' }, verdict(r).why)] : h('span', { class: 'tiny' }, i ? t('requests.candidate') : t('requests.base'))))),
        lines.map(([k, show, marks = true]) => { const differs = marks && new Set(list.map((r) => JSON.stringify(r[k]))).size > 1; return h('div', { role: 'row', class: 'flat' }, list.map((r) => h('div', { role: 'cell', class: 'cell' + (differs ? ' differs' : '') + (keep != null && keep !== r.id ? ' gone' : '') }, h('div', { class: 'tiny' }, label(k)), show(r)))) }),
        h('div', { role: 'row', class: 'flat' }, list.map((r) => h('div', { role: 'cell', class: 'cell' }, btn(t('requests.keep'), () => { keep = r.id; win.draw() }, keep === r.id ? 'main' : 'line', { 'aria-pressed': keep === r.id, 'aria-label': t('requests.keep_named', { number: r.number }) })))))],
    foot: () => list && [h('span', { class: 'sub gap' }, keep == null ? t('requests.compare_hint') : t('requests.reject_as', { number: list.find((r) => r.id === keep).number })), keep != null && btn(t('requests.choose_again'), () => { keep = null; win.draw() }, 'tall', { id: 'again' }),
      btn(t('common.apply'), (e) => busy(e.currentTarget, async () => { await call('request.merge', { keep, reject: list.filter((r) => r.id !== keep).map((r) => r.id) }); await win.close(true); REQUEST_PICKS.clear(); await load(); go('requests', keep) }), 'main tall', { disabled: keep == null, id: 'apply' })],
  })
  try { list = await Promise.all(ids.map((id) => call('detail', { kind: 'request', id }))) } catch (e) { win.close(true); return sayError(e) }
  win.draw()
  job.run(() => call('ai.same', { ids }), (out) => { said = out })
}
