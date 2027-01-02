// The person's own experiences: what the answers are made of.
const expSearch = h('input', { id: 'exp-search', type: 'search', autocomplete: 'off', spellcheck: 'false' })
expSearch.addEventListener('input', () => { U.expQ = expSearch.value.trim().toLowerCase(); drawExperienceList() })
const tagSlot = h('div', {}), expActs = h('div', { class: 'acts' })

function drawExperiences() {
  const all = S.experiences, bar = byId('exp-tools')
  if (!expSearch.isConnected) into(bar, expSearch, tagSlot, h('span', { class: 'gap' }), expActs)
  expSearch.hidden = tagSlot.hidden = !all.length
  expSearch.placeholder = t('exp.search')
  expSearch.setAttribute('aria-label', t('exp.search'))
  const tags = [...new Set(all.flatMap((x) => x.tags))]
  if (U.tag && !tags.includes(U.tag)) U.tag = null
  paint(tagSlot, [tags, U.tag], () => tags.length > 0 && select(U.tag ?? '', [['', t('exp.all_tags')], ...tags.map((x) => [x, x])], (v) => { U.tag = v || null; drawExperienceList() }, { id: 'exp-tag', 'aria-label': t('field.tags') }))
  paint(expActs, !!U.careers, () => [U.careers && btn(t('exp.careers'), takeCareers, '', { id: 'take-careers' }), btn(t('exp.many'), manyExperiences, '', { id: 'many-exp' }), btn([svg('plus', 15), t('exp.add')], () => experienceForm(), 'accent', { id: 'add-exp' })])
  drawExperienceList()
}
function drawExperienceList() {
  const q = U.expQ, rows = S.experiences.filter((x) => (!U.tag || x.tags.includes(U.tag)) && (!q || [x.title, x.period, x.body, ...x.tags].some((s) => s.toLowerCase().includes(q))))
  paint('experiences', [rows, S.experiences.length > 0, [...U.freshExp]], () => rows.length ? rows.map((x) => h('article', { class: 'exp' + (U.freshExp.has(x.id) ? ' fresh' : ''), 'data-id': x.id, 'data-exp': x.id, onclick: () => experienceForm(x) },
    h('div', { class: 'line' }, h('button', { type: 'button', class: 'open', 'data-k': 'exp' + x.id }, x.title), x.period && h('span', { class: 'hint' }, x.period)),
    h('p', { class: 'cut two' }, x.body), x.tags.length > 0 && h('div', { class: 'tags' }, x.tags.map((s) => h('span', { class: 'tag' }, s)))))
    : S.experiences.length ? h('div', { class: 'none' }, h('p', {}, t('exp.no_match')))
      : h('div', { class: 'none' }, h('p', {}, t('exp.empty')), h('div', { class: 'acts' }, btn(t('exp.add'), () => experienceForm(), 'accent', { id: 'first-exp' }), btn(t('draft.need_sample'), () => run(async () => { await call('sample.load', { only: 'experiences' }) }), '', { id: 'sample-exp' }))))
}
const tagsOf = (text) => [...new Set(text.split(/[,，、]/).map((x) => x.trim()).filter(Boolean))].map((x) => [...x].slice(0, 20).join('')).slice(0, 5)

async function experienceForm(x = null) {
  const pick = ({ title, period, body, tags }) => ({ title, period, body, tags })
  const was = x ? pick(x) : { title: '', period: '', body: '', tags: [] }
  const note = h('div', {})
  const title = h('input', { id: 'exp-title', value: was.title, maxlength: 60, autocomplete: 'off', placeholder: t('exp.title_hint') })
  const period = h('input', { id: 'exp-period', value: was.period, maxlength: 30, autocomplete: 'off', placeholder: t('exp.period_hint') })
  const body = h('textarea', { id: 'exp-body', rows: 9, value: was.body, maxlength: 3000, placeholder: t('exp.guide'), oninput: () => body.removeAttribute('aria-invalid') })
  const tags = h('input', { id: 'exp-tags', value: was.tags.join(', '), autocomplete: 'off', placeholder: t('exp.tags_hint') })
  const read = () => ({ title: title.value.trim(), period: period.value.trim(), body: body.value, tags: tagsOf(tags.value) })
  const field = (name, el) => h('label', { class: 'field' }, h('span', { class: 'name' }, t('field.' + name)), el)
  const finish = async (id) => {
    shutSheet()
    if (id) markFreshExp([id])
    await load()
    if (W) await readDraft()
    say(t('exp.saved'))
  }
  const add = async () => finish((await call('experience.add', { rows: [read()] })).ids[0])
  const change = x ? formSaver({ method: 'experience.update', id: x.id, was, read, note, done: () => finish(x.id), names: { title: 'field.title', period: 'field.period', body: 'field.body', tags: 'field.tags' },
    fill: (v) => { if ('title' in v) title.value = v.title; if ('period' in v) period.value = v.period; if ('body' in v) body.value = v.body; if ('tags' in v) tags.value = v.tags.join(', ') },
    renew: async () => [t('clash.save_new'), () => once('form', add), 'save-new'] }) : add
  const save = () => once('form', async () => {
    if (!body.value.trim()) { body.setAttribute('aria-invalid', 'true'); body.focus(); return say(t('error.body'), { error: true }) }
    return change()
  })
  const remove = () => once('form', async () => {
    const { removed } = await call('experience.delete', { ids: [x.id] })
    shutSheet()
    await load()
    undoable(t('exp.deleted'), async () => { await call('experience.restore', { removed }); markFreshExp([x.id]) })
  })
  await openSheet({ id: 'exp-form', title: x ? x.title : t('exp.add'), back: x ? `[data-k="exp${x.id}"]` : null, first: x ? null : body,
    leave: async () => same(read(), was) || confirmAsk(t('common.discard_title'), t('common.discard_body'), t('common.discard'), true),
    body: [note, field('body', body), field('title', title), h('div', { class: 'pair' }, field('period', period), field('tags', tags))],
    foot: [x && btn(t('common.delete'), remove, 'quiet danger', { id: 'delete-exp' }), h('span', { class: 'gap' }), btn(t('common.save'), save, 'accent', { id: 'save-exp' })] })
}

async function takeCareers() {
  const { rows, read_on: readOn } = U.careers, here = new Set(S.experiences.filter((x) => x.from?.plugin === 'resume').map((x) => x.from.id)), picked = new Set()
  const count = () => { go.textContent = t('exp.careers_add', { n: picked.size }); go.disabled = !picked.size || picked.size > 50 }
  const go = btn('', () => once('careers', async () => {
    const { ids } = await call('careers.take', { ids: rows.map((x) => x.id).filter((id) => picked.has(id)) })
    shutSheet()
    markFreshExp(ids)
    await load()
    undoable(t('exp.added', { n: ids.length }), () => call('experience.delete', { ids }))
  }), 'accent', { id: 'save-careers' })
  const row = (x) => h('label', { class: 'pick career' }, h('input', { type: 'checkbox', disabled: here.has(x.id), onchange: (e) => { picked[e.target.checked ? 'add' : 'delete'](x.id); count() } }),
    h('span', { class: 'what' }, h('span', { class: 'line' }, h('b', {}, x.title), here.has(x.id) && h('span', { class: 'tag' }, t('exp.careers_here'))), x.period && h('span', { class: 'hint' }, x.period),
      h('span', { class: 'cut two' }, x.body), x.cut && h('span', { class: 'hint' }, t('exp.careers_cut'))))
  count()
  await openSheet({ id: 'careers-form', title: t('exp.careers'), back: '#take-careers', foot: [h('span', { class: 'gap' }), go],
    body: [h('p', { class: 'hint' }, t('exp.careers_hint'), readOn && ` ${t('exp.careers_read', { date: dayText(readOn) })}`), h('div', {}, rows.map(row))],
    leave: async () => !picked.size || confirmAsk(t('common.discard_title'), t('common.discard_body'), t('common.discard'), true) })
}

async function manyExperiences() {
  const area = h('textarea', { id: 'many-text', rows: 10, 'aria-label': t('exp.many'), placeholder: t('exp.guide') })
  const found = h('div', { class: 'found' }), go = btn(t('exp.many_add', { n: 0 }), () => once('many', async () => {
    const { ids } = await call('experience.add', { rows: rows.map(({ title, body }) => ({ title, body, period: '', tags: [] })) })
    shutSheet()
    markFreshExp(ids)
    await load()
    say(t('exp.added', { n: ids.length }))
  }), 'accent', { id: 'save-many', disabled: true })
  let rows = [], timer, turn = 0
  const split = async () => {
    const mine = ++turn
    let r
    try { r = await call('experience.split', { text: area.value }) } catch (e) { return sayError(e) }
    if (mine !== turn) return
    ({ rows } = r)
    into(found, rows.map((x, n) => h('div', { class: 'found-row' }, h('span', { class: 'n num' }, comma(n + 1)), h('span', { class: 'what' }, h('b', {}, x.title), h('span', { class: 'hint cut' }, x.body)))))
    go.textContent = t('exp.many_add', { n: rows.length })
    go.disabled = !rows.length || rows.length > 50
  }
  area.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(split, 300) })
  await openSheet({ id: 'many-form', title: t('exp.many'), back: '#many-exp', first: area, body: [h('p', { class: 'hint' }, t('exp.many_hint')), area, found], foot: [h('span', { class: 'gap' }), go],
    leave: async () => !area.value.trim() || confirmAsk(t('common.discard_title'), t('common.discard_body'), t('common.discard'), true) })
}
