// Seafarers: the list at the left, one person at the right.
const M = { id: null, tab: 'basic', q: '', status: null, rank: null, person: null, edit: null, base: null, errors: {}, clash: null, busy: false, quiet: false }
const TABS = ['basic', 'certs', 'moves', 'planned', 'copies']
VIEWS.people = {
  async load() {
    const list = await call('people', { q: M.q, status: M.status, rank: M.rank })
    if (!M.id && innerWidth > 900) M.id = list.rows[0]?.id ?? null
    if (M.id !== 'new') await readPerson()
    return list
  },
  draw: (X) => h('div', { class: 'folk' + (M.id ? ' one' : '') }, manList(X), h('div', { class: 'right' }, onePerson())),
  leave: leavePerson,
  set: (o) => { if ('status' in o || o.id) forget(); if ('status' in o) Object.assign(M, { status: o.status, q: '', rank: null, id: null }); if (o.id) Object.assign(M, { id: o.id, tab: o.tab ?? 'basic', q: '', status: null, rank: null }); if ('man' in o) Object.assign(M, { id: o.man, tab: o.tab }, o.man === 'new' && { person: nobody() }) },
  at: () => (M.id === 'new' ? ['new'] : M.id ? [M.id, M.tab] : []),
  to: ([id, tab]) => ({ man: id === 'new' ? id : Number(id) || null, tab: TABS.includes(tab) ? tab : 'basic' }),
}
const nobody = () => ({ id: null, name: '', name_en: '', rank: '', certs: [] })
async function readPerson() {
  let p = null
  if (M.id) try { p = await call('person', { id: M.id }) } catch (e) { if (!String(e.message).includes('error.gone')) throw e }
  // Removed elsewhere while it was being changed: what was typed stays in sight to be copied.
  if (!p && M.edit) { M.clash = { gone: true }; return }
  if (!p && !M.quiet && M.person?.id === M.id) say(t('error.gone'), { error: true, ms: 6000 })
  M.quiet = false
  M.person = p
  if (!p) M.id = null
}
const findMan = () => call('people', { q: M.q, status: M.status, rank: M.rank })
function manList(X) {
  const find = (o) => { Object.assign(M, o); reread() }
  return h('div', { class: 'left' },
    h('div', { class: 'tools' },
      h('div', {}, h('input', { type: 'search', id: 'p-q', value: M.q, placeholder: t('filter.who'), 'aria-label': t('filter.who'), oninput: later((e) => { M.q = e.target.value; relist(findMan, 'p-found', manRows) }) }), icoBtn('plus', t('person.add'), () => newPerson(), { id: 'person-add' }), icoBtn('sheet', t('common.excel'), () => exportSheet('people', { q: M.q, status: M.status, rank: M.rank }), { id: 'people-excel' })),
      select(M.status ?? '', [['', t('filter.status')], ...['aboard', 'planned', 'idle'].map((x) => [x, t('status.' + x)])], (v) => find({ status: v || null }), { id: 'p-status', 'aria-label': t('filter.status'), class: M.status ? 'set' : null }),
      select(M.rank ?? '', [['', t('filter.rank')], ...S.ranks.map((r) => [r.id, rankFull(r.id)])], (v) => find({ rank: v || null }), { id: 'p-rank', 'aria-label': t('filter.rank'), class: M.rank ? 'set' : null })),
    h('div', { class: 'part', id: 'p-found' }, manRows(X)))
}
const manRows = ({ rows, total }) => [
  h('div', { class: 'names' }, rows.length ? rows.map((p) => h('button', { type: 'button', class: 'man pick' + (p.id === M.id ? ' on' : ''), id: 'man-' + p.id, 'data-man': p.id, 'data-id': p.id, 'aria-current': p.id === M.id ? 'true' : null, onclick: () => pickPerson(p.id) },
    h('span', { class: 'cut' }, h('span', { class: 'strong' }, p.name || p.name_en), p.urgent && h('span', { class: 'red', title: t('person.urgent') }, ' •')), h('span', { class: 'hint cut' }, [rankFull(p.rank), p.vessel].filter(Boolean).join(' · ')), statusTag(p.status))) : h('p', { class: 'none' }, t('person.nobody'))),
  h('p', { class: 'hint count' }, t('common.people', { n: total }))]
const facePicture = () => picture(72, 88, '<circle cx="36" cy="36" r="15" fill="var(--hull)"/><path d="M8 88c0-20 11-32 28-32s28 12 28 32z" fill="var(--hull)"/><path d="M20 28q16-15 32 0l-3 4H23z" fill="var(--sea)"/>')
function onePerson() {
  const p = M.person
  if (!p) return h('div', { class: 'first' }, seaPicture(), h('p', {}, t('person.choose')), h('div', { class: 'set' }, btn(t('person.add'), () => newPerson(), 'accent'), btn(t('read.title'), () => openRead())))
  const fresh = M.id === 'new'
  const tab = { basic: basicTab, certs: certsTab, moves: movesTab, planned: plannedTab, copies: copiesTab }[fresh ? 'basic' : M.tab]
  return [h('div', { class: 'who' }, h('input', { type: 'file', id: 'photo-file', hidden: true, accept: 'image/png,image/jpeg,image/gif,image/webp', onchange: (e) => e.target.files[0] && setPhoto(e.target.files[0]) }), h('button', { type: 'button', class: 'face', id: 'person-photo', disabled: fresh, 'aria-label': t('person.photo'), title: t('person.photo'), onclick: (e) => choosePhoto(e.currentTarget) }, p.photo ? h('img', { src: p.photo, alt: '' }) : facePicture()),
    h('div', { style: 'flex:1;min-width:0' }, h('button', { class: 'link narrow-only', type: 'button', id: 'person-back', onclick: async () => { if (await leavePerson()) { M.id = null; reread() } } }, svg('left', 14), t('person.back')), fresh ? [h('h1', { class: 'cut' }, t('person.new')), h('p', { class: 'hint' }, t('person.code_later'))]
      : [h('h1', { class: 'cut' }, p.name || p.name_en, ' ', h('span', { class: 'hint num' }, p.code)), h('p', { class: 'hint' }, rankFull(p.rank)), h('p', { style: 'margin-top:6px' }, statusTag(p.status), p.vessel && h('span', { class: 'hint' }, ' ' + p.vessel))])),
  !fresh && h('div', { class: 'tabs', role: 'tablist' }, TABS.map((x) => h('button', { type: 'button', role: 'tab', class: 'tab', id: 'tab-' + x, 'aria-selected': String(M.tab === x), onclick: () => toTab(x) }, t('person.' + x)))),
  tab(p)]
}
const FIELDS = [['agency', 'joined'], ['name', 'name_en'], ['rank', 'nationality'], ['born', 'email'], ['phone', 'mobile']]
const WIDE = ['emergency', 'address', 'address_en']
const LIMIT = { note: 2000, address: 200, address_en: 200 }
function basicTab(p) {
  const E = M.edit ?? p
  const box = (key) => key === 'rank' ? select(E.rank, [...(E.rank ? [] : [['', '–']]), ...S.ranks.map((r) => [r.id, rankFull(r.id)])], (v) => change({ rank: v }), { id: 'in-rank', 'aria-label': t('person.rank') })
    : key === 'nationality' ? select(E.nationality ?? '', nations(E.nationality), (v) => change({ nationality: v }), { id: 'in-nationality', 'aria-label': t('person.nationality') })
      : ['joined', 'born'].includes(key) ? dateBox(E[key], (v) => change({ [key]: v }), { id: 'in-' + key, 'aria-label': t('person.' + key) })
      : h('input', { id: 'in-' + key, value: E[key] ?? '', type: key === 'email' ? 'email' : 'text', maxlength: LIMIT[key] ?? 60, list: key === 'agency' ? 'agencies' : null, 'aria-label': t('person.' + key), oninput: (e) => change({ [key]: e.target.value }) })
  const cell = (key, wide) => {
    const el = box(key), wrong = M.errors[key]
    if (wrong) el.setAttribute('aria-invalid', 'true')
    return [h('label', { for: 'in-' + key }, t('person.' + key), key === 'rank' && h('span', { class: 'red', 'aria-hidden': 'true' }, '\u00a0*')), h('div', { class: 'box' + (wide ? ' wide' : '') }, el, errorLine(wrong))]
  }
  const main = (key) => [h('span', { class: 'label' }, t('main.' + key)), h('div', { class: 'box num' }, mainPaper(p, key))]
  const gone = M.clash?.gone
  return [h('div', { class: 'form', onkeydown: enterSaves(savePerson) },
    M.clash && conflictBox(M.clash, (M.clash.fields ?? []).map((k) => [t('person.' + k), k === 'rank' ? rankFull(M.clash.now?.rank) : k === 'nationality' ? nation(M.clash.now?.nationality) : ['joined', 'born'].includes(k) ? d(M.clash.now?.[k]) : M.clash.now?.[k]]), { reopen: () => { forget(); reread() }, mine: savePersonMine }),
    h('datalist', { id: 'agencies' }, S.agencies.map((a) => h('option', { value: a }))),
    h('fieldset', {}, FIELDS.map((pair) => pair.map((key) => cell(key))), WIDE.map((key) => cell(key, true))),
    p.id && h('fieldset', { id: 'main-papers' }, ['license', 'seaman_book', 'radio', 'medical', 'passport', 'contract'].map(main)),
    h('fieldset', {}, h('label', { for: 'in-note' }, t('person.note')), h('div', { class: 'box wide' }, h('textarea', { id: 'in-note', rows: 3, maxlength: 2000, oninput: (e) => change({ note: e.target.value }) }, E.note ?? ''), errorLine(M.errors.note)))),
  h('div', { class: 'foot' }, gone ? btn(t('common.close'), () => { forget(); M.id = null; reread() })
    : [btn([M.busy && spin(), t('common.save')], savePerson, 'accent', { id: 'person-save', disabled: M.busy || !edited().length }), btn(t('common.cancel'), dropEdit, '', { id: 'person-cancel', disabled: M.busy || (M.id !== 'new' && !edited().length) }), h('span', { class: 'gap' }), p.id && p.status !== 'idle' && h('span', { class: 'hint wraps' }, t('person.used')), p.id && btn(t('common.delete'), () => removePerson(p), 'danger', { id: 'person-delete', disabled: M.busy || p.status !== 'idle' })])]
}
function mainPaper(p, key) {
  if (key === 'contract') { const c = p.main.contract; return c ? h('button', { type: 'button', class: 'link num', onclick: () => toTab('certs') }, h('span', { class: urgency(c.left) }, `${d(c.from)} ~ ${d(c.to)}`)) : h('span', { class: 'hint' }, '–') }
  const list = p.main[key]
  return list.length ? list.map((c) => h('button', { type: 'button', class: 'link num cut', style: 'text-align:left', onclick: () => toTab('certs') }, h('span', { class: urgency(c.left) }, `[${c.type}] ${c.number ?? ''} (${d(c.expires) || t('left.never')})`))) : h('span', { class: 'hint' }, '–')
}
const certsTab = (p) => [p.certs.length ? sheet([{ w: 27, label: t('col.type') }, { w: 15, label: t('col.issued') }, { w: 26, label: t('col.expires') }, { w: 17, label: t('col.number') }, { w: 15, label: t('col.copies') }],
  p.certs.map((c) => h('tr', { class: rowClass(c), tabindex: 0, id: 'row-c' + c.id, 'data-cert': c.id, 'data-id': c.id, onclick: (e) => { mark(e.currentTarget); openCert(c.id) } }, cutTd('strong', c.type, rowBtn(c.type)), td('date', d(c.issued)), td('date', h('span', { class: urgency(c.left) && urgency(c.left) + ' strong' }, d(c.expires)), ' ', h('span', { class: 'hint' }, daysLeft(c.left))), cutTd('', c.number), td('', copyButtons(c.copies))))) : h('div', { class: 'first' }, h('p', {}, t('person.no_certs'))),
h('div', { class: 'foot' }, btn([svg('plus', 14), t('cert.add')], () => openCertForm({ person_id: p.id, name: p.name || p.name_en }), '', { id: 'person-cert-add' }))]
const movesTab = (p) => p.moves.length ? sheet([{ w: 20, label: t('col.date') }, { w: 20, label: t('col.move') }, { w: 35, label: t('col.vessel') }, { w: 25, label: t('col.rank') }], p.moves.map((x) => h('tr', {}, td('date', d(x.date)), td('', h('span', { class: 'tag ' + (x.kind === 'on' ? 'sea' : '') }, t('move.' + x.kind))), cutTd('', x.vessel), cutTd('', rankFull(x.rank))))) : noBoarding(p, 'moves')
const plannedTab = (p) => p.planned.length ? sheet([{ w: 28, label: t('col.vessel') }, { w: 20, label: t('col.rank') }, { w: 17, label: t('col.on') }, { w: 17, label: t('col.due') }, { w: 18, label: t('col.before') }], p.planned.map((x) => h('tr', { class: 'go', tabindex: 0, 'data-id': x.id, onclick: () => openStint(x.id) }, cutTd('', x.vessel, rowBtn(x.vessel)), cutTd('', rankFull(x.rank)), td('date', d(x.on)), td('date', d(x.due)), cutTd('', x.prev_name)))) : noBoarding(p, 'planned')
const noBoarding = (p, tab) => h('div', { class: 'first' }, h('p', {}, h('span', { class: 'strong' }, t('person.no_' + tab)), h('br'), t(`person.${tab}_how`)), h('div', { class: 'set' }, S.vessels.some((v) => v.total > 0) ? btn(t('board.add'), () => openBoarding(p, null, tab === 'planned'), '', { id: 'person-board' }) : btn(t('vessels.add'), () => openVessels(), '', { id: 'person-ships' })))
const copiesTab = (p) => { const all = p.certs.flatMap((c) => c.copies.map((x) => ({ ...x, type: c.type }))); return all.length ? h('div', { class: 'form cards' }, all.map(copyCard)) : h('div', { class: 'first' }, h('p', {}, t('person.no_copies'))) }
function copyCard(x) {
  const face = h('span', { class: 'sight' }, picture(60, 60, '<rect x="10" y="4" width="38" height="50" rx="3" fill="var(--hull)"/><path d="M18 16h22M18 24h22M18 32h14" stroke="var(--sea)" stroke-width="2.4"/>'))
  if (x.image) smallCopy(x.id).then((src) => src && face.replaceChildren(h('img', { src, alt: '' })))
  return h('button', { type: 'button', class: 'panel card', 'data-copy': x.id, 'data-id': x.id, onclick: () => openCopy(x) }, face, h('span', { class: 'strong cut' }, x.type), h('span', { class: 'hint cut' }, x.name))
}
const smallCopies = new Map()
/** A copy can be 20 MB, so only a small drawing of it is kept. Empty when the picture cannot be read. */
function smallCopy(id) {
  if (!smallCopies.has(id)) smallCopies.set(id, call('copy.read', { id }).then(async ({ url }) => {
    const img = new Image()
    img.src = url
    await img.decode()
    const k = Math.min(1, 320 / Math.max(img.width, img.height))
    const paper = Object.assign(document.createElement('canvas'), { width: Math.max(1, img.width * k), height: Math.max(1, img.height * k) })
    paper.getContext('2d').drawImage(img, 0, 0, paper.width, paper.height)
    return paper.toDataURL()
  }).catch(() => { smallCopies.delete(id); return '' }))
  return smallCopies.get(id)
}
const nations = (now) => [['', '–'], ...Object.keys(raw('country') ?? {}).map((c) => [c, nation(c)]).sort((a, b) => a[1].localeCompare(b[1], lang)), ...(now && !raw('country.' + now) ? [[now, now]] : [])]

// ---------- changing one person ----------
const EDITS = [...FIELDS.flat(), ...WIDE, 'note']
const edited = () => (M.edit ? EDITS.filter((k) => (M.edit[k] ?? '') !== (M.base[k] ?? '')) : [])
const forget = () => Object.assign(M, { edit: null, base: null, errors: {}, clash: null })
/** True when nothing typed would be lost, or the reader lets it go. */
async function leavePerson() {
  if (edited().length && !await leave()) return false
  forget()
  if (M.id === 'new') M.id = M.person = null
  return true
}
const toTab = async (x) => { if (x !== M.tab && await leavePerson()) { M.tab = x; draw() } }
const pickPerson = async (id) => { if (id !== M.id && await leavePerson()) { M.id = id; reread() } }
/** Only the buttons and the box's own error are touched, so that typing is never cut. */
function change(o) {
  if (!M.edit) { M.base = M.person; M.edit = { ...M.person } }
  Object.assign(M.edit, o)
  for (const k of Object.keys(o)) if (M.errors[k]) {
    delete M.errors[k]
    byId('in-' + k)?.removeAttribute('aria-invalid')
    byId('in-' + k)?.parentElement.querySelector('.wrong')?.remove()
  }
  const same = !edited().length
  if (byId('person-save')) { byId('person-save').disabled = same; byId('person-cancel').disabled = same && M.id !== 'new' }
}
async function savePerson() {
  if (M.busy || !edited().length) return
  const fresh = M.id === 'new'
  const sent = sendChange(M, 'person.save', { ...(fresh ? {} : { id: M.base.id, rev: M.base.rev }), ...Object.fromEntries(edited().map((k) => [k, M.edit[k]])) })
  draw()
  const r = await sent
  if (!r) {
    draw()
    const wrong = document.querySelector('#view .form [aria-invalid=true]')
    wrong ? wrong.focus() : M.clash && document.querySelector('#view .clash')?.scrollIntoView()
    return
  }
  forget()
  if (fresh) M.id = r.id ?? null
  savedLine(t('person.saved'), r.undo)
  reread()
}
function savePersonMine() {
  const mine = Object.fromEntries(edited().map((k) => [k, M.edit[k]]))
  M.base = { ...M.base, ...M.clash.now }
  M.edit = { ...M.base, ...mine }
  M.clash = null
  if (edited().length) return savePerson()
  forget()
  reread()
}
const dropEdit = async () => { if (await leavePerson()) reread() }
async function newPerson() {
  if (!await leavePerson()) return
  Object.assign(M, { id: 'new', person: nobody() })
  U.tab === 'people' ? await reread() : await go('people')
  byId('in-name')?.focus()
}
async function removePerson(p) {
  if (!await confirmAsk(t('person.delete_ask', { name: p.name || p.name_en }), t('person.delete_body', { n: p.certs.length }), t('common.delete'), true)) return
  try {
    const r = await call('person.delete', { id: p.id, rev: p.rev })
    if (r.conflict) say(t('conflict.title'), { error: true })
    else { forget(); M.id = null; savedLine(t('common.deleted'), r.undo) }
  } catch (e) { sayError(e) }
  reread()
}
function choosePhoto(from) {
  const pick = () => byId('photo-file').click()
  M.person.photo ? popMenu(from, [[t('person.photo'), pick, { id: 'photo-pick' }], [t('person.photo_remove'), () => setPhoto(null), { id: 'photo-remove', danger: true }]]) : pick()
}
async function setPhoto(file) {
  if (file && !/^image\/(png|jpeg|gif|webp)$/.test(file.type)) return say(t('error.photo_kind'), { error: true, ms: 6000 })
  if (file && file.size > 5 * 1024 * 1024) return say(t('error.too_big'), { error: true, ms: 6000 })
  const { id, rev } = M.person
  byId('person-photo')?.setAttribute('aria-busy', 'true')
  try {
    const r = await call('photo.set', { person_id: id, rev, token: file && await sendFile(file) })
    if (r.conflict) say(t('conflict.title'), { error: true })
    else {
      // The photo is saved at once: what is typed below goes on from the new `rev`.
      if (M.base?.id === id && r.rev) M.base = { ...M.base, rev: r.rev }
      savedLine(t('person.saved'), r.undo)
    }
  } catch (e) { sayError(e) }
  reread()
}
