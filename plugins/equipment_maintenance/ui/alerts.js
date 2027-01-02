// Alerts: what is unusual in the readings, what the person makes of it and the work that comes from it.
const AL = { chips: { asset: [], status: [] }, rows: null, of: null, key: null, ai: new Map() }
const alertTitle = (l) => { const m = byIdIn(S.meters, l.meter); return t(`unusual.${l.kinds[0] ?? 'shift'}_${l.high ? 'high' : 'low'}`, { name: m?.name ?? '' }) }
const alertOpen = (l) => !['solved', 'dismissed'].includes(l.status)

VIEWS.alerts = {
  head: () => [headBar('alerts'), h('div', { class: 'filters' }, filterChip(t('common.asset'), 'assets', assetOptions(), AL.chips.asset, redraw), filterChip(t('common.status'), 'pending', enumOptions('alert_status', ['review', 'needed', 'open', 'watching', 'checking', 'solved', 'dismissed']), AL.chips.status, redraw))],
  body() {
    const c = AL.chips, words = U.words.alerts ?? ''
    if (!S.alerts.length) {
      const learning = S.meters.filter((m) => m.watch && m.kind === 'gauge' && m.learning > 0)
      return h('div', { class: 'board' }, nothing('sensor', t('alerts.empty'), S.meters.length ? t('alerts.empty_more') : t('alerts.no_meters'), !S.meters.length && btn(t('meters.new'), () => FORMS.meter(), 'main tall'), !S.sample && sampleBtn()),
        learning.length > 0 && h('div', { class: 'panel', style: 'width:min(480px,100%);align-self:center' }, h('h3', {}, t('alerts.learning')), h('div', { class: 'lines', style: 'margin-top:8px' }, learning.map((m) => h('button', { type: 'button', 'data-id': 'meter' + m.id, onclick: () => go('meters', m.id) }, h('span', { class: 'gap cut' }, m.name), h('span', { class: 'sub' }, t('meters.learning', { n: m.learning })))))))
    }
    const rows = S.alerts.filter((l) => (!c.asset.length || c.asset.includes(l.asset)) && (!c.status.length || c.status.includes(l.status)) && has(words, alertTitle(l), assetOf(l.asset)?.name))
    return split('alert', h('div', { class: 'scroll' }, rows.length ? rows.map((l) => listRow('alert', l, {
      picture: art(l.art), cls: l.status === 'review' ? 'unread' : '',
      mid: [rowTitle(l, alertTitle(l)), h('span', { class: 'sub cut' }, assetOf(l.asset)?.name ?? ''), h('div', { class: 'foot' }, alertPill(l.status), gap(), h('span', { class: 'tiny' }, ago(l.created)))],
    })) : nothingFound(() => { c.asset.length = c.status.length = 0; U.words.alerts = ''; redraw() })), alertDetail)
  },
  opened(d) { readAlert(d).catch(sayError) },
}
async function readAlert(d) {
  const key = `${d.id}/${S.rev}`
  if (AL.key !== key) {
    AL.key = key
    try {
      const all = await Promise.all(d.finds.map((x) => call('readings', { meter: x.meter, days: Math.max(60, Math.ceil((Date.now() - x.since) / 864e5) + 45) })))
      if (AL.key !== key) return
      AL.rows = Object.fromEntries(d.finds.map((x, i) => [x.meter, all[i].rows]))
      AL.of = d.id
      redraw()
    } catch (e) { if (AL.key === key) AL.key = null; throw e }
  }
  if (d.status === 'review' && ['', 'rules'].includes(d.written) && !AL.ai.has(d.id)) explain(d)
}
/** Asks the AI what the curve may mean. The words the server wrote by its numbers stay until the answer is there. */
async function explain(d) {
  const mine = { waits: true }
  AL.ai.set(d.id, mine)
  redraw()
  const out = await call('ai.alert', { id: d.id }).catch((e) => { console.error(e); return null })
  if (AL.ai.get(d.id) !== mine) return
  AL.ai.set(d.id, out?.by === 'model' ? out : { failed: true })
  if (U.view === 'alerts') redraw()
}
const alertWords = (d) => { const ai = AL.ai.get(d.id); return ai?.observed && ['', 'rules'].includes(d.written) ? ai : d }
function usualText(x) { return t('alerts.usual', { m: reading(Number(x.m.toFixed(2)), x.unit), value: reading(x.value, x.unit) }) }

function alertDetail(d) {
  const words = alertWords(d), ai = AL.ai.get(d.id), open = ['', 'rules'].includes(d.written) && alertOpen(d), asset = assetOf(d.asset), work = workOf(d.work)
  const chart = (x) => {
    const rows = AL.of === d.id ? AL.rows[x.meter] : null
    if (!rows) return h('div', { class: 'wait', style: 'height:300px' })
    if (rows.length < 2) return h('p', { class: 'sub' }, t('meters.no_values'))
    const c = readingChart({ rows, unit: x.unit, height: d.finds.length > 1 || innerHeight < 700 ? 220 : 300, label: `${x.name}. ${usualText(x)}`, band: [x.m - 2 * x.s, x.m + 2 * x.s], zones: [{ from: x.since, until: x.until ?? null, now: true }, ...d.past.map((p) => ({ from: p.from, until: p.until }))] })
    return [h('header', { class: 'who', style: 'margin:0 0 8px;flex-wrap:wrap' }, h('h3', {}, x.name), h('span', { class: 'sub gap' }, usualText(x)), c.tools), c.box,
      h('div', { class: 'legend' }, h('span', {}, dot('blue'), t('alerts.legend_value')), h('span', {}, dot('green'), t('alerts.legend_usual')), h('span', {}, dot('red'), t('alerts.legend_unusual')), d.past.length > 0 && h('span', {}, dot(''), t('alerts.legend_past')))]
  }
  const side = asset && h('aside', { class: 'alert-side' }, h('div', { class: 'cap' }, t('common.asset')), h('div', { class: 'who' }, picture(asset), h('div', {}, assetLink(asset.id), h('div', {}, statePill(asset)))), h('dl', { class: 'kv', style: 'grid-template-columns:1fr;margin-top:14px' }, kv(t('common.location'), nameOf('locations', asset.location)), kv(t('alerts.criticality'), t('criticality.' + asset.criticality)), kv(t('alerts.open_works'), num(asset.open_works))))
  return [
    h('div', { class: 'dhead' }, backBtn(), h('h2', {}, alertTitle(d)), alertPill(d.status)),
    h('div', { class: 'scroll alert-cols' }, h('div', {},
      h('div', { class: 'sec' }, d.gone && h('div', { class: 'note', style: 'margin-bottom:12px' }, svg('undo'), t('alerts.gone')), d.status === 'checking' && h('div', { class: 'note violet', style: 'margin-bottom:12px' }, svg('clock'), h('span', {}, t('alerts.checking', { n: d.days_ok }), d.quiet && ` ${t('alerts.quiet')}`)), d.status === 'dismissed' && h('div', { class: 'note', style: 'margin-bottom:12px' }, svg('x'), `${t('dismiss.' + d.reason)}${d.note ? ` · ${d.note}` : ''}`),
        h('div', { style: 'display:grid;gap:20px' }, d.finds.map((x) => h('div', {}, chart(x))))),
      h('div', { class: 'sec' }, h('header', {}, h('h3', {}, t('alerts.meaning')), ai?.waits ? h('span', { class: 'who sub' }, spin(), t('alerts.reading'), linkBtn(t('common.stop'), () => { AL.ai.set(d.id, { stopped: true }); redraw() })) : words.by === 'model' || d.written === 'ai' ? pill(t('alerts.by_ai'), 'violet', 'ai') : null, gap(), open && !ai?.waits && !words.by && btn([svg('ai', 13), t('alerts.ask')], () => explain(d), 'small', { id: 'explain' }), btn([svg('edit', 13), t('common.edit')], () => wordsForm(d), 'small')),
        ai?.failed && h('p', { class: 'tiny', style: 'margin-bottom:8px' }, t('alerts.by_rules')),
        h('div', { class: 'pair' }, h('div', {}, h('div', { class: 'cap' }, t('alerts.observed')), h('p', { class: 'pre' }, words.observed || '–')), h('div', {}, h('div', { class: 'cap' }, t('alerts.todo')), h('p', { class: 'pre' }, words.todo || '–')))),
      work && h('div', { class: 'sec' }, h('h3', {}, t('alerts.work')), h('div', { class: 'who' }, linkBtn(`#${work.number} ${work.title}`, () => go('work', work.id)), workPill(work.status))),
      h('div', { class: 'sec' }, storyBox('alert', d))), side),
    alertOpen(d) && !['open', 'checking'].includes(d.status) && h('div', { class: 'foot-bar' }, btn(t('alerts.dismiss'), () => dismissForm(d), 'tall', { id: 'dismiss-alert' }), d.status !== 'watching' && btn([svg('eye', 15), t('alerts.watch')], () => act(() => call('alert.review', { id: d.id, act: 'watch', observed: words.observed, todo: words.todo })), 'tall', { id: 'watch-alert' }), gap(), btn([svg('done'), t('alerts.confirm')], () => confirmForm(d), 'main tall', { id: 'confirm-alert' }))]
}
const wordFields = (f) => [f.area('observed', t('alerts.observed'), { rows: 4, first: true }), f.area('todo', t('alerts.todo'), { rows: 4 })]
const wordsForm = (d) => { const w = alertWords(d); openForm({ title: t('alerts.edit_words'), v: { id: d.id, version: d.version, observed: w.observed, todo: w.todo }, fields: wordFields, save: (v, force) => call('alert.write', { ...v, force }) }) }
/** Confirms: a new work with these words, or one that is there. Closing the form of the work leaves the alert at "work needed". */
function confirmForm(d) {
  const w = alertWords(d), open = S.works.filter((x) => !['done', 'cancelled'].includes(x.status)).sort((a, b) => (b.asset === d.asset) - (a.asset === d.asset))
  const about = (v) => [v.observed, v.todo].filter(Boolean).join('\n\n')
  openForm({
    title: t('alerts.confirm_title'), v: { observed: w.observed, todo: w.todo, how: 'new', work: null }, word: t('alerts.go_on'),
    fields: (f) => [...wordFields(f), f.choose('how', t('alerts.how'), [['new', t('alerts.new_work')], ['link', t('alerts.join_work')]]), f.v.how === 'link' && f.pick('work', t('alerts.work'), () => open.map((x) => ({ id: x.id, text: `#${x.number} ${x.title}`, more: assetOf(x.asset)?.name })))],
    async save(v) {
      if (v.how === 'link' && v.work == null) throw new Error('bad.work')
      return call('alert.review', { id: d.id, act: v.how === 'link' ? 'link' : 'need', observed: v.observed, todo: v.todo, work: v.work })
    },
    done(_, v) {
      if (v.how === 'new') FORMS.work({ title: alertTitle(d), about: about(v), asset: d.asset, location: assetOf(d.asset)?.location ?? null, priority: 'high', alert: d.id }, (out) => { if (out?.id) go('work', out.id) })
    },
  })
}
const dismissForm = (d) => openForm({
  title: t('alerts.dismiss_title'), kind: 'dialog', v: { reason: null, note: '' }, need: ['reason'], word: t('alerts.dismiss'),
  fields: (f) => [h('p', { class: 'sub' }, t('alerts.dismiss_more')), f.choose('reason', t('common.reason'), ['nothing', 'known', 'minor'].map((k) => [k, t('dismiss.' + k)])), f.v.reason === 'known' && h('p', { class: 'tiny' }, t('alerts.known_more')), f.area('note', t('common.note'), { rows: 2 })],
  save: (v) => call('alert.dismiss', { id: d.id, ...v }),
})
