// Similar past work: what to look by, the cards that were found, and one of them beside them.
const LOOK = { part: null, criteria: null, found: null, busy: false, stale: false, pick: null, job: null, turn: 0, saved: null, failed: null }
const AXES = ['s', 'm', 'l', 'volume', 'area']

const matchTag = (bp) => h('span', { class: `match ${bp >= 10000 ? 'full' : bp >= 9500 ? 'near' : ''}` }, t('similar.match', { rate: percent(bp) }))

async function findSimilar(more = false) {
  const mine = ++LOOK.turn, part = LOOK.part
  LOOK.busy = true
  draw()
  try {
    const a = await call('similar', { part, criteria: LOOK.criteria, offset: more ? LOOK.found.items.length : 0 })
    if (mine !== LOOK.turn) return
    Object.assign(LOOK, { found: more ? { ...a, items: [...LOOK.found.items, ...a.items] } : a, criteria: structuredClone(a.criteria), stale: false, failed: null })
  } catch (e) { if (mine !== LOOK.turn) return; LOOK.failed = errorText(e) }
  LOOK.busy = false
  draw()
}
async function pickWork(id) {
  Object.assign(LOOK, { pick: id, job: null })
  draw()
  if (id == null) return document.querySelector('#cards [data-id]')?.focus()
  try {
    const a = await call('job', { id })
    if (LOOK.pick !== id) return
    LOOK.job = a.job
    draw()
  } catch (e) { LOOK.pick = null; draw(); sayError(e) }
}

function lookupPage() {
  const part = U.part
  if (LOOK.part !== part.id || LOOK.seen !== part.rev) {
    const same = LOOK.part === part.id
    if (same && LOOK.criteria && LOOK.criteria.process === LOOK.process) LOOK.criteria.process = part.process_id
    Object.assign(LOOK, { part: part.id, seen: part.rev, process: part.process_id, failed: null }, same ? {} : { criteria: null, found: null, pick: null, job: null, saved: null })
    later(() => findSimilar())
  }
  return h('div', { class: `lookup ${LOOK.pick ? 'picked' : ''}`, id: 'lookup' }, criteriaPane(part), cardsPane(part), LOOK.pick && h('aside', { class: 'detail', 'aria-label': t('similar.detail') }, LOOK.job ? jobPane(LOOK.job, { close: () => pickWork(null), acts: copyActs(part, LOOK.job) }) : h('div', { class: 'blank', 'aria-busy': true }, spin())))
}
function criteriaPane(part) {
  const c = LOOK.criteria, off = LOOK.found?.off ?? {}
  const back = h('button', { class: 'btn quiet to-part', type: 'button', onclick: () => openPart(part.id, 'cost') }, svg('prev'), h('span', { class: 'nm' }, nameOf(part)))
  if (!c) return h('aside', { class: 'crits' }, back, h('h2', {}, t('similar.title')))
  const touch = () => { LOOK.stale = true; LOOK.saved = null; draw() }
  const none = !AXES.some((k) => c[k].on)
  const axis = (k) => {
    const name = t(`similar.axis.${k}`), why = off[k] && t('similar.empty_axis'), on = c[k].on && !why
    const words = h('span', { class: 'mono pct' }, `${c[k].pct}%`)
    return h('div', { class: `crit ${on ? '' : 'off'}`, 'data-id': k },
      h('input', { type: 'checkbox', id: `crit-${k}`, checked: on, disabled: !!why, onchange: (e) => { c[k].on = e.target.checked; touch() } }),
      h('label', { for: `crit-${k}` }, name),
      why ? h('span', { class: 'hint why-off' }, why) : [h('input', { type: 'range', min: '1', max: '25', step: '1', value: String(c[k].pct), disabled: !on, style: `--at:${(c[k].pct - 1) / 24 * 100}%`, 'aria-label': t('similar.width_of', { name }), 'aria-valuetext': `${c[k].pct}%`, oninput: (e) => { c[k].pct = Number(e.target.value); words.textContent = `${c[k].pct}%`; e.target.style = `--at:${(c[k].pct - 1) / 24 * 100}%`; LOOK.stale = true }, onchange: (e) => { TYPED.saved(e.target); touch() } }), words])
  }
  const process = c.process_any ? 'any' : c.process ?? 'any'
  return h('aside', { class: `crits ${LOOK.shown ? 'shown' : ''}`, 'aria-label': t('similar.criteria') }, back, h('h2', {}, t('similar.title')),
    btn([t('similar.criteria_change'), svg('down', 14)], () => { LOOK.shown = !LOOK.shown; draw() }, 'crit-toggle', { 'aria-expanded': !!LOOK.shown }), h('div', { class: 'crit-body' }, h('p', { class: 'hint' }, t('similar.by', { size: part.x == null ? t('similar.no_size') : `${len(part.x, part.unit)} × ${len(part.y, part.unit)} × ${len(part.z, part.unit)} ${part.unit}` })),
    h('div', { class: 'axes', role: 'group', 'aria-label': t('similar.width') }, AXES.map(axis)),
    none && h('p', { class: 'warn-line', role: 'alert' }, t('similar.one')),
    h('div', { class: 'fields' },
      labeled(t('cost.material'), pick(t('cost.material'), [['family', t('similar.material.family')], ['exact', t('similar.material.exact')], ['', t('similar.material.any')]], c.material, (v) => { c.material = v; touch() })),
      labeled(t('cost.process'), pick(t('cost.process'), [['any', t('similar.any_process')], ...namesFor(S.processes, U.part).map((p) => [p.id, p.name])], process, (v) => { c.process_any = v === 'any'; c.process = v === 'any' ? null : Number(v); touch() })),
      labeled(t('similar.customer'), pick(t('similar.customer'), [['', t('similar.any_customer')], ...S.known.customers.map((x) => [x, x])], c.customer, (v) => { c.customer = v; touch() })),
      h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked: c.no_exact, onchange: (e) => { c.no_exact = e.target.checked; touch() } }), t('similar.no_exact')),
      h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked: c.no_import, onchange: (e) => { c.no_import = e.target.checked; touch() } }), t('similar.no_import'))),
    h('div', { class: 'go' }, h('button', { class: 'btn', type: 'button', 'aria-haspopup': 'menu', id: 'criteria', onclick: (e) => searchMenu(e.currentTarget) }, h('span', { class: 'nm' }, LOOK.saved ?? t('similar.criteria')), svg('down', 14)),
      btn(LOOK.busy ? [spin(), t('similar.find')] : t('similar.find'), () => findSimilar(), LOOK.job ? '' : 'main', { id: 'find', disabled: none, 'aria-busy': LOOK.busy }))))
}
function searchMenu(at) {
  menu(at, [
    ...S.searches.map((s) => ({ text: s.name, on: LOOK.saved === s.name, act: () => { LOOK.criteria = structuredClone(s.criteria); LOOK.saved = s.name; findSimilar() } })),
    S.searches.length ? null : false,
    { icon: 'plus', text: t('similar.save'), act: () => nameSearch() },
    { icon: 'undo', text: t('similar.reset'), act: () => { LOOK.criteria = null; LOOK.saved = null; LOOK.found = null; findSimilar() } },
    ...(S.searches.length ? [{ icon: 'bin', text: t('similar.delete'), act: () => deleteSearches() }] : []),
  ].filter((x) => x !== false))
}
function nameSearch() {
  let name = ''
  dialog({
    title: t('similar.save'), width: 400,
    body: (d) => labeled(t('similar.save_name'), h('input', { class: 'field', maxlength: '60', autofocus: true, oninput: (e) => { name = e.target.value.trim(); d.box.querySelector('.btn.main').disabled = !name }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && name) d.box.querySelector('.btn.main').click() } })),
    foot: (d) => [h('span', { class: 'gap' }), cancelBtn(d), saveBtn(d, t('cost.do.save'), async () => { const a = await send('search.add', { name, criteria: LOOK.criteria }); if (a) { LOOK.saved = name; draw() } return a }, { disabled: !name })],
  })
}
function deleteSearches() {
  dialog({
    title: t('similar.delete'), width: 400,
    body: (d) => h('ul', { class: 'plain-list' }, S.searches.map((s) => h('li', { 'data-id': s.id }, h('span', { class: 'nm' }, s.name), icoBtn('bin', t('cost.delete_line', { name: s.name }), async () => { const a = await send('search.delete', { id: s.id }); if (!a) return; if (LOOK.saved === s.name) LOOK.saved = null; S.searches.length ? d.redraw() : d.close(); saidUndo(t('cost.deleted', { name: s.name }), 'search.add', { name: s.name, criteria: s.criteria }) })))),
    foot: (d) => [h('span', { class: 'gap' }), btn(t('app.close'), () => d.close())],
  })
}
function cardsPane(part) {
  const f = LOOK.found
  if (LOOK.failed) return h('div', { class: 'blank' }, h('p', {}, LOOK.failed), btn(t('cost.do.again'), () => findSimilar()))
  if (!f) return h('div', { class: 'cards', 'aria-busy': true, id: 'cards' }, [1, 2, 3, 4].map(() => h('div', { class: 'card ghost' })))
  if (!f.items.length) return h('div', { class: 'blank' }, S.counts.history
    ? [h('h2', {}, t('similar.nothing')), h('p', {}, f.loose ? t('similar.loose_text', { n: f.loose }) : t('similar.nothing_text')), h('div', { class: 'go' }, f.loose > 0 && btn(t('similar.loose', { n: f.loose }), () => { Object.assign(LOOK.criteria, { material: '', process: null, process_any: true, customer: '', no_exact: false, no_import: false }); findSimilar() }, '', { id: 'loosen' }), AXES.some((k) => LOOK.criteria[k].on && LOOK.criteria[k].pct < 25) && btn(t('similar.widen'), () => { for (const k of AXES) if (LOOK.criteria[k].on) LOOK.criteria[k].pct = LOOK.criteria[k].pct < 10 ? 10 : 25; findSimilar() }, '', { id: 'widen' }))]
    : [h('h2', {}, t('similar.no_past')), h('p', {}, t('similar.no_past_text')), btn(t('import.title'), () => importDialog(), 'main', { id: 'import' })])
  return h('div', { class: 'found', 'aria-busy': LOOK.busy }, h('p', { class: 'count-line', role: 'status' }, t('similar.found', { n: f.total }), LOOK.stale && h('span', { class: 'hint' }, t('similar.stale'))),
    h('div', { class: 'cards', id: 'cards' }, f.items.map((i) => h('button', { class: 'card', type: 'button', 'data-id': i.id, 'aria-pressed': LOOK.pick === i.id, onclick: () => pickWork(LOOK.pick === i.id ? null : i.id) }, pastPicture(i.file),
      h('div', {}, h('span', { class: 'inrow' }, h('b', { class: 'mono nm' }, nameOf(i)), i.revision && h('span', { class: 'tag' }, i.revision)),
        h('span', { class: 'inrow' }, matchTag(i.match_bp), i.outcome !== 'unknown' && h('span', { class: `tag ${i.outcome}` }, t(`history.outcome.${i.outcome}`))),
        h('span', { class: i.actual ? 'hint has' : 'hint' }, i.actual && svg('check', 13), t(i.actual ? 'similar.actual' : 'similar.no_actual'))))),
    f.items.length < f.total && btn(t('history.more'), () => findSimilar(true), '', { disabled: LOOK.busy })))
}
const copyActs = (part, job) => [
  isLocked(part) ? null : workBtn(t('similar.copy'), async () => {
    if (hasLines(part) && !await confirmAsk(t('similar.copy_ask'), t('similar.copy_text', { number: nameOf(job) }), t('similar.copy'))) return
    const a = await send('cost.copy', { part: part.id, from: job.id })
    if (a) { openPart(part.id, 'cost'); saidUndo(t('similar.copied', { number: nameOf(job) }), 'cost.undo', { part: part.id }) }
  }, 'main', { id: 'copy-cost' }),
  job.files?.length > 0 && btn(t('history.drawing'), () => drawingDialog(job)),
]
