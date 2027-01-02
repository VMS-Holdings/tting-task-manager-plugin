// One contract: its paper at the left, what it says at the right.
const Detail = { id: null }
const detailPics = new Map()
const DETAIL_FILES = 40
const detailKept = (k) => { try { return localStorage.getItem('contracts.' + k) } catch { return null } }
const detailKeep = (k, v) => { try { localStorage.setItem('contracts.' + k, v) } catch { /* only for now */ } }
const detailHas = () => Detail.c.has_text

SCREENS.detail = {
  full: true,
  async load(args) {
    const c = await call('contracts.get', { id: args.id })
    if (Detail.id !== c.id) { Detail.form?.stop?.(); for (const k of Object.keys(Detail)) delete Detail[k]; Object.assign(Detail, { id: c.id, view: 'real', zoom: 1, side: 'paper', marks: null, bad: {}, list: false }) }
    Detail.c = c
    if (args.file && c.files.some((f) => f.id === args.file)) { if (Detail.fileId !== args.file) Detail.marks = null; Detail.fileId = args.file }
    delete args.file
    if (!c.files.some((f) => f.id === Detail.fileId)) { Detail.fileId = c.files[0]?.id ?? null; Detail.marks = null }
    Detail.file = Detail.fileId ? await call('files.get', { id: Detail.fileId }) : null
    return c
  },
  draw(c) {
    const left = h('section', { class: 'dleft', 'aria-label': t('detail.tab_paper') }), right = h('aside', { class: 'fields', 'aria-label': t('detail.tab_fields') })
    Object.assign(Detail, { left, right, rows: new Map(), edit: null })
    right.style.setProperty('--fname', (Number(detailKept('fname')) || 104) + 'px')
    const page = split(left, right, { key: 'detail' })
    const tab = (id) => h('button', { class: 'tab', type: 'button', 'aria-pressed': String(Detail.side === id), 'data-side': id, onclick: () => detailTab(id) }, t('detail.tab_' + id))
    page.dataset.side = Detail.side
    detailLeft()
    detailRight()
    return [detailTop(c), h('div', { class: 'tabs dtabs' }, tab('paper'), tab('fields')), page]
  },
  shown(page, c, args) {
    if (args.quote) { const q = args.quote; delete args.quote; detailFind(q, Detail.fileId) }
    for (const j of c.jobs.filter((x) => x.state === 'run' && x.id !== Detail.watch)) detailWatch(j)
  },
  ask: (c) => ({ kind: 'contract', id: c.id, name: c.name }),
  quiet: () => !!Detail.edit || !!Detail.form,
  leave: async () => { if (Detail.edit && Detail.dirty?.() && !(await confirmAsk(t('common.leave'), t('common.leave_text'), t('common.leave_ok'), true))) return false; if (Detail.form && !(await Detail.form.may())) return false; Detail.edit = Detail.form = null; return true },
  drop: (files) => detailAttach(files),
}
function detailTab(id) {
  Detail.side = id
  document.querySelector('.split').dataset.side = id
  document.querySelectorAll('.dtabs .tab').forEach((x) => x.setAttribute('aria-pressed', String(x.dataset.side === id)))
  if (id === 'paper') detailShowMark()
}
/** Work the contract is in, seen to its end. */
async function detailWatch(j) {
  const id = Detail.id
  Detail.watch = j.id
  const bar = () => Detail.right?.querySelector('.meter i')
  try { await job(j.id, (x) => { const b = bar(); if (b) b.style.width = `${x.step / Math.max(1, x.steps) * 100}%` }) } catch { /* the contract itself tells what went wrong */ }
  if (Detail.id === id && R.name === 'detail' && !SCREENS.detail.quiet()) reread()
}

function detailTop(c) {
  const folder = S.folders.find((f) => f.id === c.folder), words = (x) => h('span', { class: 'lbl' }, x)
  return h('header', { class: 'top dtop' }, btn(t('common.exit'), () => back('list'), 's', { icon: 'left', id: 'detail-exit' }),
    h('nav', { class: 'crumb', 'aria-label': t('detail.place') }, folder && h('button', { class: 'link clip', type: 'button', title: folder.name, onclick: () => go('list', { folder: folder.id }) }, folder.name), h('span', { class: 'tiny', 'aria-hidden': 'true' }, '›'), h('b', { class: 'clip', title: c.name }, c.name)),
    h('span', { class: 'gap' }), h('span', { class: 'tiny num dday0' }, t('detail.created', { date: iso(new Date(c.created)) })),
    btn(words(t('detail.review')), (e) => detailReview(e.currentTarget), '', { icon: 'scale', id: 'to-review', 'aria-label': t('detail.review'), title: t('detail.review') }),
    c.state === 'ok' && btn(words(t('detail.renew')), detailRenew, '', { icon: 'renew', id: 'to-renew', 'aria-label': t('detail.renew'), title: t('detail.renew') }),
    icoBtn('more', t('detail.more'), (e) => menu(e.currentTarget, [{ icon: 'spark', text: t('detail.reread'), off: !detailHas(), run: () => rereadOpen([c.id]) }, { icon: 'in', text: t('detail.save_files'), off: !c.files.length, run: () => contractsKeep([c.id]) }, null,
      { icon: 'trash', text: t('detail.delete'), danger: true, id: 'detail-delete', run: async () => { if (await contractsDelete([c.id], c.name)) { Detail.edit = Detail.form = null; back('list') } } }], { right: true }), '', { id: 'detail-more' }))
}
async function detailReview(anchor) {
  const c = Detail.c, start = async () => { const out = await act(() => call('reviews.start', { contract: c.id, file: Detail.fileId })); if (out) go('review', { id: out.id }) }
  if (c.reviews.length) return menu(anchor, [...c.reviews.map((r) => ({ icon: 'scale', text: r.name, run: () => go('review', { id: r.id }) })), null, { icon: 'plus', text: t('detail.review_new'), off: !detailHas(), run: start }], { right: true })
  if (!detailHas()) return say(t(Detail.c.why === 'error.short_text' || Detail.file?.doc?.b?.length ? 'error.short_text' : 'error.no_text'), { error: true, ms: 7000 })
  start()
}
async function detailRenew() {
  const id = Detail.c.work ?? (await act(() => call('works.make', { contract: Detail.id })))?.id
  if (id) openWork(id)
}

// ---------- the paper ----------
const detailReal = () => Detail.file && Detail.file.view !== 'paper' && Detail.view === 'real'
function detailLeft() {
  const { c, file, left } = Detail
  if (!file) return putIn(left, h('div', { class: 'desk' }, h('div', { class: 'empty' }, seal(56), h('h2', {}, t('detail.no_file')), h('p', {}, t('detail.no_file_text')), h('div', { class: 'row' }, btn(t('detail.pick_file'), async () => detailAttach(await pickFiles()), 'main', { icon: 'in' }), btn(t('detail.write'), detailWrite, '', { icon: 'pen' })))))
  const real = detailReal(), pages = file.view === 'image' ? 1 : Math.max(1, file.pages)
  const desk = Detail.desk = h('div', { class: 'desk', tabindex: 0, 'aria-label': file.title })
  const zoomed = h('span', { class: 'num' })
  const zoom = (by) => {
    const at = desk.scrollTop / Math.max(1, desk.scrollHeight)
    Detail.zoom = by ? Math.max(0.5, Math.min(3, Math.round((Detail.zoom + by) * 4) / 4)) : 1
    fit()
    desk.style.scrollBehavior = 'auto'; desk.scrollTop = at * desk.scrollHeight; desk.style.scrollBehavior = ''
  }
  const fit = () => { desk.style.setProperty('--z', Detail.zoom); putIn(zoomed, new Intl.NumberFormat(lang, { style: 'percent' }).format(Detail.zoom)) }
  const seg = (k) => h('button', { type: 'button', 'aria-pressed': String((Detail.view === 'real') === (k === 'real')), id: 'view-' + k, onclick: () => { Detail.view = k; detailLeft(); detailShowMark() } }, t('detail.view_' + k))
  const place = real && pages > 1 && h('span', { class: 'row1 pages' }, icoBtn('up', t('detail.page_prev'), () => detailPage(Detail.page - 1), 's'), h('input', { id: 'detail-page', inputmode: 'numeric', value: 1, 'aria-label': t('detail.page'), onchange: (e) => detailPage(Number(e.target.value) || 1) }), h('span', { class: 'tiny num' }, `/ ${comma(pages)}`), icoBtn('low', t('detail.page_next'), () => detailPage(Detail.page + 1), 's'))
  putIn(left, h('div', { class: 'tools dbar' }, h('button', { class: 'tool', type: 'button', id: 'detail-files', 'aria-expanded': String(Detail.list), onclick: () => { Detail.list = !Detail.list; detailLeft(); detailShowMark(false); byId('detail-files').focus() } }, svg('side', 15), t('detail.files', { n: c.files.length })),
    clip(file.title || file.name, { class: 'tiny' }), file.label && file.label !== file.title && h('span', { class: 'pill low' }, clip(file.label)), h('span', { class: 'gap' }), askHere(), place, file.view !== 'paper' && file.has_text && h('span', { class: 'seg small' }, seg('real'), seg('text')),
    h('span', { class: 'zoom' }, icoBtn('minus', t('detail.zoom_out'), () => zoom(-0.25), 's'), h('button', { type: 'button', class: 'zoomed', title: t('detail.zoom_none'), 'aria-label': t('detail.zoom_none'), onclick: () => zoom(0) }, zoomed), icoBtn('plus', t('detail.zoom_in'), () => zoom(0.25), 's'))),
  h('div', { class: 'dwork' }, Detail.list && detailFiles(), h('div', { class: 'dpaper' }, desk)))
  fit()
  const words = file.doc?.b?.some((b) => b.t === 'table' || b.s?.some((s) => s.x.trim()))
  const noText = !file.has_text && h('div', { class: 'confirm dnotext' }, h('span', { class: 'gap' }, t(words ? 'detail.short_text' : 'detail.no_text')), btn(t('detail.paste'), detailPaste, 's', { id: 'detail-paste' }))
  if (real) { putIn(desk, noText, Array.from({ length: pages }, (_, i) => h('div', { class: 'dpage', 'data-page': i + 1 }, h('span', { class: 'spin' })))); detailLazy(desk, file, place) }
  else putIn(desk, noText, words && detailSheet())
}
const detailSheet = () => paper(Detail.file.doc, { marks: Detail.marks?.at?.length ? [{ at: Detail.marks.at, cls: 'src' }] : [] })
/** Pictures of pages are asked for only when they come near. */
function detailLazy(desk, file, place) {
  const load = async (box) => {
    const n = Number(box.dataset.page), width = Math.min(2400, Math.ceil(box.clientWidth * (devicePixelRatio || 1) / 300) * 300), key = `${file.id}:${n}:${width}`
    if (box.dataset.got === key) return
    box.dataset.got = key
    try {
      let pic = detailPics.get(key)
      if (!pic) { pic = await call('files.page', { id: file.id, n, width }); detailPics.set(key, pic); if (detailPics.size > 40) detailPics.delete(detailPics.keys().next().value) }
      if (box.dataset.got !== key) return
      box.style.aspectRatio = `${pic.w} / ${pic.h}`
      putIn(box, h('img', { src: pic.src, alt: t('detail.page_n', { n }), draggable: 'false' }), detailBoxes(n))
    } catch (e) { box.dataset.got = ''; putIn(box, h('p', { class: 'sub' }, errorText(e)), btn(t('common.again'), () => { putIn(box, h('span', { class: 'spin' })); load(box) }, 's'), file.has_text && btn(t('detail.view_text'), () => { Detail.view = 'text'; detailLeft() }, 's')) }
  }
  const near = new IntersectionObserver((all) => all.forEach((x) => x.isIntersecting && load(x.target)), { root: desk, rootMargin: '500px' })
  const sized = new ResizeObserver(() => { if (!desk.isConnected) return sized.disconnect(); clearTimeout(desk.wait); desk.wait = setTimeout(() => desk.querySelectorAll('.dpage').forEach((b) => { near.unobserve(b); near.observe(b) }), 200) })
  desk.querySelectorAll('.dpage').forEach((b) => near.observe(b))
  sized.observe(desk.querySelector('.dpage'))
  Detail.page = 1
  if (place) desk.addEventListener('scroll', () => {
    const mid = desk.getBoundingClientRect().top + desk.clientHeight / 2
    const now = [...desk.querySelectorAll('.dpage')].find((b) => b.getBoundingClientRect().bottom > mid)
    if (now) { Detail.page = Number(now.dataset.page); const input = byId('detail-page'); if (input && input !== document.activeElement) input.value = Detail.page }
  }, { passive: true })
}
function detailPage(n) {
  const all = Detail.desk.querySelectorAll('.dpage')
  n = Math.max(1, Math.min(all.length, n))
  Detail.page = n
  byId('detail-page').value = n
  Detail.desk.scrollTo({ top: all[n - 1].offsetTop - 12, behavior: calm() ? 'auto' : 'smooth' })
}
const detailBoxes = (n) => (Detail.marks?.page === n ? Detail.marks.boxes ?? [] : []).map(([x, y, w, k]) => h('i', { class: 'srcbox', style: `left:${x * 100}%;top:${y * 100}%;width:${w * 100}%;height:${k * 100}%` }))
/** Puts the mark where it belongs in what is shown now, and goes there. */
function detailShowMark(move = true) {
  const { desk, marks } = Detail
  if (!desk?.isConnected) return
  if (detailReal()) {
    desk.querySelectorAll('.srcbox').forEach((x) => x.remove())
    if (!marks?.boxes?.length) return
    const page = desk.querySelector(`[data-page="${marks.page}"]`)
    page?.append(...detailBoxes(marks.page))
    if (move) showIn(desk, page?.querySelector('.srcbox') ?? page)
  } else if (desk.querySelector('.sheet')) {
    desk.querySelector('.sheet').replaceWith(detailSheet())
    if (move) showIn(desk, desk.querySelector('.src'))
  }
}
/** Brings the words a value came from into view, in the file they are in. */
async function detailFind(quote, file) {
  const turn = Detail.finding = (Detail.finding ?? 0) + 1, id = Detail.id, mine = () => turn === Detail.finding && Detail.id === id
  if (!quote) { if (Detail.marks) { Detail.marks = null; detailShowMark(false) } return }
  if (file && file !== Detail.fileId && Detail.c.files.some((f) => f.id === file)) {
    const got = await act(() => call('files.get', { id: file }))
    if (!got || !mine()) return
    Object.assign(Detail, { fileId: file, file: got, marks: null })
    detailLeft()
  }
  if (!Detail.fileId) return
  const found = await act(() => call('files.find', { id: Detail.fileId, quote }))
  if (!found || !mine()) return
  Detail.marks = found
  if (!found.at?.length && !found.boxes?.length) { detailShowMark(false); return say(t('detail.not_found')) }
  if (detailReal() && !found.boxes?.length && Detail.file.doc) { Detail.view = 'text'; detailLeft() }
  detailShowMark()
}

// ---------- files ----------
async function detailOpen(id) {
  const got = await act(() => call('files.get', { id }))
  if (!got) return
  Object.assign(Detail, { fileId: id, file: got, marks: null })
  detailLeft()
  detailRight()
  if (Detail.side !== 'paper') detailTab('paper')
}
function detailFiles() {
  const all = Detail.c.files, order = (ids) => run(() => call('files.order', { contract: Detail.id, ids }))
  const list = h('div', { class: 'dfilelist' }, all.map((f, i) => {
    const move = (by) => { const ids = all.map((x) => x.id); [ids[i], ids[i + by]] = [ids[i + by], ids[i]]; order(ids) }
    const rename = async (k, title, max) => { const v = await askName(title, f[k], { max, label: title }); if (v != null) await run(() => call('files.set', { id: f.id, [k]: v })) }
    return h('div', { class: 'dfile' + (f.id === Detail.fileId ? ' on' : ''), 'data-key': f.id, 'data-id': f.id, draggable: 'true' }, h('button', { type: 'button', class: 'dfname', 'aria-current': f.id === Detail.fileId ? 'true' : null, 'data-file': f.id, onclick: () => detailOpen(f.id) }, svg({ renew: 'renew', text: 'pen' }[f.kind] ?? (f.view === 'image' ? 'image' : 'doc'), 14), h('span', {}, h('span', { class: 'clip2', title: f.title }, f.title || f.name), f.label && h('small', { class: 'clip', title: f.label }, f.label))),
      icoBtn('more', t('detail.file_more', { name: f.title }), (e) => menu(e.currentTarget, [{ icon: 'pen', text: t('detail.file_title'), run: () => rename('title', t('detail.file_title'), 120) }, { icon: 'copy', text: t('detail.file_label'), run: () => rename('label', t('detail.file_label'), 120) }, f.label && { icon: 'x', text: t('detail.file_label_off'), run: () => run(() => call('files.set', { id: f.id, label: '' })) },
        { icon: 'up', text: t('common.up'), off: i === 0, run: () => move(-1) }, { icon: 'low', text: t('common.down'), off: i === all.length - 1, run: () => move(1) }, null, { icon: 'link', text: t('list.save'), run: () => act(async () => keep((await call('files.save', { ids: [f.id] })).files)) },
        { icon: 'trash', text: t('common.delete'), danger: true, run: async () => { if (await confirmAsk(t('detail.file_delete', { name: f.title || f.name }), t('common.no_undo'), t('common.delete'), true)) await run(() => call('files.delete', { id: f.id })) } }]), 's'))
  }))
  sortable(list, (keys) => order(keys.map(Number)))
  return h('div', { class: 'dfiles' }, list, detailAdd())
}
const detailAdd = () => h('button', { type: 'button', class: 'link addfile', onclick: (e) => menu(e.currentTarget, [{ icon: 'in', text: t('detail.pick_file'), run: async () => detailAttach(await pickFiles()) }, { icon: 'pen', text: t('detail.write'), run: detailWrite }]) }, svg('plus', 13), t('detail.file_add'))
async function detailAttach(files) {
  if (!files?.length) return
  const id = Detail.id
  if (Detail.c.files.length + files.length > DETAIL_FILES) return say(t('error.files_full'), { error: true, ms: 7000 })
  let last = null
  for (const [i, f] of files.entries()) {
    say(t('detail.sending', { name: f.name, i: i + 1, n: files.length }), { ms: 60000 })
    try {
      const up = await intakeUp(f)
      if (up.why) { say(`${f.name}: ${errorText(up.why)}`, { error: true, ms: 8000 }); last = null; break }
      if (up.same && !(await confirmAsk(t('detail.same_file', { name: up.same.name }), t('detail.same_file_text'), t('intake.still')))) { put('say'); continue }
      last = (await call('files.attach', { contract: id, up: up.up, label: '' })).id
    } catch (e) { sayError(e); break }
  }
  if (Detail.id !== id) return
  if (last) { Detail.fileId = last; Detail.marks = null; say(t('common.saved')) }
  reread()
}
/** A long text with its count. Saving is locked when it is too long. */
function longText(max, { value = '', rows = 10, label, oninput, id, autofocus }) {
  const left = h('p', { class: 'tiny num counted' }), tell = (v) => { putIn(left, `${comma(v.length)} / ${comma(max)}`); left.classList.toggle('bad', v.length > max) }
  const input = h('textarea', { rows, value, id, autofocus, 'aria-label': label, oninput: (e) => { tell(e.target.value); oninput(e.target.value) } })
  tell(value)
  return h('div', { class: 'long' }, input, left)
}
function detailTextWindow(title, { named, hint, save }) {
  const v = { title: '', label: '', body: '' }
  const ok = btn(t('common.save'), async () => { ok.disabled = true; const out = await act(() => save(v)); if (out) { w.close(); reread() } else check() }, 'main', { disabled: true, id: 'text-ok' })
  const check = () => { ok.disabled = !v.body.trim() || v.body.length > (named ? 12000 : 200000) || (named && !v.title.trim()) }
  const w = dialog(title, () => [hint && h('p', { class: 'sub' }, hint), named && field(t('detail.file_title'), h('input', { maxlength: 120, autofocus: true, oninput: (e) => { v.title = e.target.value; check() } })), named && field(t('detail.file_label'), h('input', { maxlength: 120, placeholder: t('detail.label_hint'), oninput: (e) => { v.label = e.target.value } })),
    field(t('detail.body'), longText(named ? 12000 : 200000, { label: t('detail.body'), rows: 11, autofocus: !named, oninput: (x) => { v.body = x; check() } }))],
  { width: 620, footer: (close) => [btn(t('common.cancel'), () => close(false)), ok], before: async () => !(v.title || v.body) || confirmAsk(t('common.leave'), t('common.leave_text'), t('common.leave_ok'), true) })
}
const detailWrite = () => (Detail.c.files.length >= DETAIL_FILES ? say(t('error.files_full'), { error: true }) : detailTextWindow(t('detail.write'), { named: true, save: async (v) => { const out = await call('files.write', { contract: Detail.id, ...v }); Detail.fileId = out.id; return out } }))
const detailPaste = () => detailTextWindow(t('detail.paste'), { hint: t('detail.paste_text'), save: async (v) => { await call('files.text', { id: Detail.fileId, text: v.body }); Detail.view = 'text'; return true } })

// ---------- what it says ----------
function detailRight() {
  const { c, right } = Detail
  if (Detail.form) return putIn(right, Detail.form.node)
  Detail.rows = new Map()
  const group = (title, fields, i) => fields.length > 0 && h('div', { class: 'fgroup' }, h('h3', {}, title), detailNameGrip(i), fields.map((f) => { const row = detailRow(f); Detail.rows.set(f.key, row); return row }))
  const type = S.types.find((x) => x.id === c.type), folder = S.folders.find((x) => x.id === c.folder), file = c.files.find((f) => f.kind === 'up')
  const chosen = (icon, name, cls, label, all, how) => h('button', { type: 'button', class: 'pill ' + cls, title: label, 'aria-label': `${label}: ${name}`, onclick: (e) => menu(e.currentTarget, all.map((x) => ({ icon, text: x.name, on: x.name === name, run: () => contractsMove(how, [c.id], x) }))) }, icon && svg(icon, 12), clip(name), svg('down', 11))
  const extra = c.fields.filter((f) => !f.basic), renewals = c.files.filter((f) => f.kind === 'renew')
  putIn(right, detailState(), h('div', { class: 'ctitle', id: 'detail-name' }), file && clip(t('detail.from', { name: file.name || file.title }), { class: 'tiny' }),
    h('div', { class: 'row dpills' }, c.state === 'ok' && statusPill(c.status), chosen('box', folder?.name ?? '', 'navy', t('list.move_to'), S.folders, 'move'), chosen(null, type?.name ?? '', 'k' + (type?.tone ?? 6), t('list.set_type'), S.types, 'type'), c.sample && h('span', { class: 'tag' }, t('common.sample'))),
    c.files.length > 0 && detailAdd(),
    group(t('detail.basic'), c.fields.filter((f) => f.basic), 0), group(t('detail.of', { name: type?.name ?? '' }), extra.filter((f) => f.scope === 'type'), 1), group(t('detail.of', { name: folder?.name ?? '' }), extra.filter((f) => f.scope === 'folder'), 2), group(t('detail.mine'), extra.filter((f) => f.scope === 'all'), 3),
    h('div', { class: 'dmore' }, h('button', { type: 'button', class: 'wide', id: 'field-add', onclick: detailNewField }, svg('plus', 14), t('detail.field_add')), detailSuggest()),
    renewals.length > 0 && h('details', { class: 'fgroup' }, h('summary', {}, t('detail.renewals', { n: renewals.length })), renewals.map((f) => h('button', { type: 'button', class: 'logrow', onclick: () => detailOpen(f.id) }, svg('renew', 13), h('span', {}, f.title, h('small', {}, when(f.at)))))),
    c.logs.length > 0 && h('details', { class: 'fgroup' }, h('summary', {}, t('detail.logs', { n: c.logs.length })), c.logs.map((l) => h('div', { class: 'logrow' }, svg('history', 13), h('span', {}, l.text, h('small', {}, `${t('common.by.' + l.by)} · ${when(l.at)}`))))),
    h('p', { class: 'tiny dnote' }, t('common.ai_note')))
  detailName()
}
function detailState() {
  const { c } = Detail
  if (c.state === 'ok') return null
  if (c.state === 'busy') { const j = c.jobs.find((x) => x.state === 'run'); return h('div', { class: 'confirm' }, h('div', { class: 'gap' }, wait(t('detail.reading')), h('div', { class: 'meter' }, h('i', { style: `width:${j ? j.step / Math.max(1, j.steps) * 100 : 5}%` })), h('p', { class: 'tiny' }, t('detail.reading_text'))), j && btn(t('common.stop'), () => run(() => call('jobs.stop', { id: j.id })), 's')) }
  const fail = c.state === 'fail'
  return h('div', { class: 'confirm' + (fail ? ' failed' : '') }, h('div', { class: 'gap' }, h('p', {}, fail ? (c.why ? errorText(c.why) : t('error.no_ai')) : t(Object.values(c.vals).some((v) => v.by === 'ai') ? 'detail.wait' : 'detail.wait_hand')), fail && h('p', { class: 'tiny' }, t('detail.fail_text')), c.wait_n > 1 && h('p', { class: 'tiny' }, t('detail.wait_n', { n: c.wait_n }))),
    h('div', { class: 'row dconfirm' }, fail && detailHas() && btn(t('common.again'), () => rereadContract(c.id), 's'), btn(t('detail.confirm'), detailConfirm, 'main s', { id: 'confirm' })))
}
async function detailConfirm() {
  if (Detail.edit && Detail.dirty() && !(await Detail.commit())) return
  Detail.edit = null
  const out = await act(() => call('contracts.confirm', { id: Detail.id }))
  if (!out) return reread()
  if (out.next) await go('detail', { id: out.next }, { swap: true }); else await back('wait')
  say(t(out.work ? 'detail.raised' : out.next ? 'detail.confirmed_next' : 'detail.confirmed'))
}
/** The line between names and values, to be moved. */
function detailNameGrip(first) {
  const { right } = Detail, now = () => parseInt(right.style.getPropertyValue('--fname'))
  const set = (n) => { n = Math.max(70, Math.min(240, n)); right.style.setProperty('--fname', n + 'px'); detailKeep('fname', n) }
  const grip = h('div', { class: 'fgrip', role: 'separator', 'aria-orientation': 'vertical', 'aria-label': t('detail.name_width'), 'aria-valuenow': now(), tabindex: first ? -1 : 0, onpointerdown: (e) => { const from = e.clientX, was = now(); grip.setPointerCapture(e.pointerId); grip.onpointermove = (m) => set(was + m.clientX - from) }, onpointerup: () => { grip.onpointermove = null }, ondblclick: () => set(104),
    onkeydown: (e) => { const by = { ArrowLeft: -8, ArrowRight: 8 }[e.key]; if (by) { e.preventDefault(); set(now() + by) } } })
  return grip
}
/** The days left, when the end or the day for notice is near. */
function detailLeftDays(f, v) {
  const { status, dleft } = Detail.c
  const n = f.key === 'ends' ? dleft : f.key === 'notice' && v?.value ? Math.round((day(v.value) - day(S.today)) / 864e5) : null
  return n != null && n <= 30 && (f.key === 'ends' || n >= 0) && status !== 'ended' && dday(n)
}
function detailRow(f) {
  const v = Detail.c.vals[f.key], text = fieldText(f, v), editing = Detail.edit === f.key, bad = Detail.bad[f.key], ai = v && ['ai', 'app'].includes(v.by)
  return h('div', { class: 'frow', 'data-row': f.key, 'data-id': f.key }, svg(listIcon(f), 14), h('span', { class: 'k' }, f.name),
    h('div', { class: 'fv' }, editing ? detailEditor(f, v) : [h('button', { type: 'button', class: 'v', 'data-field': f.key, 'aria-label': `${f.name}: ${text || t('common.none')}`, onclick: () => detailEdit(f) }, text || listNoValue()),
      detailLeftDays(f, v),
      v?.doubt && h('button', { type: 'button', class: 'pill mid', onclick: (e) => detailSource(e.currentTarget, f, v) }, t('common.risk.ask')),
      text && h('button', { type: 'button', class: 'srcof' + (ai ? ' ai' : ''), 'aria-label': t('detail.source_of', { name: f.name }), title: t('common.by.' + v.by), onclick: (e) => detailSource(e.currentTarget, f, v) }, svg(ai ? 'spark' : v.by === 'rule' ? 'search' : v.by === 'renew' ? 'renew' : 'pen', 13))]),
    icoBtn('more', t('detail.field_more', { name: f.name }), (e) => detailMenu(e.currentTarget, f), 's'), bad && h('p', { class: 'bad', role: 'alert' }, bad))
}
function detailRedo(key) {
  const f = Detail.c.fields.find((x) => x.key === key), old = Detail.rows.get(key)
  if (!f || !old?.isConnected) return
  const row = detailRow(f)
  Detail.rows.set(key, row)
  old.replaceWith(row)
}
/** Who put a value in, from which words, and when. */
const detailSource = (anchor, f, v) => pop(anchor, (close) => h('div', { class: 'srcpop' }, h('p', { class: 'strong' }, t('common.by.' + v.by)), v.doubt && h('p', { class: 'sub' }, t('detail.doubt')), v.file && h('p', { class: 'tiny' }, Detail.c.files.find((x) => x.id === v.file)?.title ?? ''), v.quote && h('p', { class: 'quote' }, v.quote), h('p', { class: 'tiny' }, when(v.at)),
  v.quote && btn(t('detail.show'), () => { close(); if (Detail.side !== 'paper') detailTab('paper'); detailFind(v.quote, v.file) }, 's', { icon: 'eye' })), { width: 280, right: true })
function detailMenu(anchor, f) {
  const mine = S.fields.filter((x) => !x.basic).map((x) => x.key), near = Detail.c.fields.filter((x) => !x.basic && x.scope === f.scope).map((x) => x.key), i = near.indexOf(f.key)
  const swap = (by) => { const a = mine.indexOf(f.key), b = mine.indexOf(near[i + by]); [mine[a], mine[b]] = [mine[b], mine[a]]; run(() => call('fields.order', { keys: mine })) }
  menu(anchor, [{ icon: 'pen', text: t('detail.edit_value'), run: () => detailEdit(f) }, f.by === 'ai' && { icon: 'spark', text: t('list.reread'), off: !detailHas(), run: () => rereadOpen([Detail.id], [f.key]) },
    Detail.c.vals[f.key] && { icon: 'x', text: t('detail.clear_value'), run: () => detailSet(f.key, { value: '' }) },
    ...(f.basic ? [] : [null, { icon: 'gear', text: t('detail.field_edit'), run: () => editField(f) }, { icon: 'up', text: t('common.up'), off: i <= 0, run: () => swap(-1) }, { icon: 'low', text: t('common.down'), off: i >= near.length - 1, run: () => swap(1) }, { icon: 'trash', text: t('detail.field_delete'), danger: true, run: () => dropField(f) }])], { right: true })
}

// ---------- changing a value ----------
/** The paper goes to the words at once, while the value turns into a box. */
async function detailEdit(f) {
  const v = Detail.c.vals[f.key]
  if (Detail.edit && Detail.edit !== f.key && !(await Detail.commit())) return
  Detail.edit = f.key
  Detail.bad = {}
  detailRedo(f.key)
  const input = Detail.rows.get(f.key)?.querySelector('input, select')
  input?.focus({ preventScroll: true })
  if (input?.matches('input:not([type=date])')) input.select()
  detailFind(v?.quote, v?.file)
}
function detailStop(focus) {
  const key = Detail.edit
  Detail.edit = null
  if (key === 'name') detailName(); else detailRedo(key)
  if (focus) document.querySelector(`[data-field="${key}"]`)?.focus({ preventScroll: true })
  return true
}
/** The box, its two buttons once something changed, and the keys. `sent()` gives what is to be saved. */
function detailBox(key, inputs, { dirty, sent, now = false }) {
  const tools = h('div', { class: 'row dsave', hidden: true }, btn(t('common.cancel'), () => detailStop(true), 's'), btn(t('common.save'), () => detailSet(key, sent()), 'main s', { id: 'value-save' }))
  const bad = h('p', { class: 'bad', role: 'alert', hidden: true })
  const box = h('div', { class: 'dedit', onkeydown: (e) => {
    if (entered(e) && e.target.matches('input')) { e.preventDefault(); dirty() || key === 'name' ? detailSet(key, sent()) : detailStop(true) }
    if (e.key === 'Escape' && !e.isComposing) { e.preventDefault(); e.stopPropagation(); detailStop(true) }
  }, onfocusout: () => setTimeout(() => { if (Detail.edit === key && box.isConnected && !box.contains(document.activeElement) && document.hasFocus() && !dirty() && !popFrom) detailStop() }, 150),
  oninput: () => { bad.hidden = true; tools.hidden = !dirty() || now }, onchange: () => { if (now && dirty()) detailSet(key, sent()); else tools.hidden = !dirty() } }, h('div', { class: 'dinputs' }, inputs), tools, bad)
  Object.assign(Detail, { dirty, commit: () => (dirty() ? detailSet(key, sent()) : detailStop()), tell: (m) => { putIn(bad, m); bad.hidden = false; tools.hidden = false } })
  return box
}
const DETAIL_MONEY = ['KRW', 'USD', 'EUR', 'JPY', 'CNY', 'GBP', 'BRL', 'CAD', 'AUD', 'SGD']
function detailEditor(f, v) {
  const was = v?.value ?? '', label = { 'aria-label': f.name, id: 'edit-' + f.key }
  let value = was
  const set = (x) => { value = x }, dirty = () => value !== was, plain = { dirty, sent: () => ({ value: value.trim() }) }
  if (f.key === 'notice') return detailNotice(f, v)
  if (f.kind === 'check' || f.kind === 'choice') {
    const options = f.kind === 'check' ? [['1', t('common.yes')], ['0', t('common.no')]] : [...new Set([...f.options, ...(was ? [was] : [])])].map((o) => [o, o])
    return detailBox(f.key, select(was, [['', t('common.none')], ...options], set, label), { ...plain, now: true })
  }
  if (f.kind === 'date') return detailBox(f.key, h('input', { type: 'date', max: '9999-12-31', value: was, oninput: (e) => set(e.target.value), ...label }), plain)
  if (f.key === 'amount') {
    const first = v?.cur ?? S.currency
    let cur = first
    return detailBox(f.key, [numberBox(was, set, label), select(cur, [...new Set([cur, S.currency, ...DETAIL_MONEY])].map((c) => [c, c]), (c) => { cur = c }, { class: 'cur', 'aria-label': t('detail.currency') })], { dirty: () => dirty() || (value !== '' && cur !== first), sent: () => ({ value, cur }) })
  }
  if (f.kind === 'number') return detailBox(f.key, numberBox(was, set, label), plain)
  return detailBox(f.key, h('input', { value: was, maxlength: f.key === 'party' ? 120 : 1000, oninput: (e) => set(e.target.value), ...label }), plain)
}
/** The last day to tell the other side: so long before the end, or a day of its own. */
function detailNotice(f, v) {
  const was = { how: v?.n ? v.unit : v?.value ? 'day' : 'm', n: v?.n ? String(v.n) : '', day: v?.value ?? '' }, now = { ...was }, body = h('span', { class: 'dnotice' })
  const draw = () => putIn(body, now.how === 'day' ? h('input', { type: 'date', max: '9999-12-31', value: now.day, 'aria-label': f.name, oninput: (e) => { now.day = e.target.value } }) : h('input', { inputmode: 'numeric', value: now.n, maxlength: 3, 'aria-label': t('detail.notice_n'), id: 'edit-notice', oninput: (e) => { now.n = e.target.value = e.target.value.normalize('NFKC').replace(/\D/g, '') } }))
  draw()
  const how = select(now.how, [['m', t('detail.notice_m')], ['d', t('detail.notice_d')], ['day', t('detail.notice_day')]], (x) => { now.how = x; draw(); body.firstChild.focus() }, { 'aria-label': t('detail.notice_how') })
  const box = detailBox(f.key, [body, how], { dirty: () => (now.how === 'day' ? was.how !== 'day' || now.day !== was.day : now.n !== was.n || (now.n !== '' && now.how !== was.how)), sent: () => {
    if (now.how === 'day') return { value: now.day }
    const n = Number(now.n), ends = Detail.c.vals.ends?.value
    return n ? { value: ends ? detailBefore(ends, n, now.how) : '', n, unit: now.how } : { value: '' }
  } })
  if (Detail.c.vals.auto?.value !== '1') box.append(h('p', { class: 'tiny' }, t('detail.notice_auto')))
  return box
}
/** `n` months or days before a day. A month without that day ends on its last. */
function detailBefore(s, n, unit) {
  if (unit === 'd') return plusDays(s, -n)
  const d = day(s), last = new Date(d.getFullYear(), d.getMonth() - n + 1, 0)
  return iso(new Date(last.getFullYear(), last.getMonth(), Math.min(d.getDate(), last.getDate())))
}
const detailVal = (key) => (key === 'name' ? Detail.c.name : Detail.c.vals[key]?.value ?? '')
async function detailSet(key, sent, was = detailVal(key)) {
  const id = Detail.id, f = Detail.c.fields.find((x) => x.key === key) ?? { key, kind: 'text' }, words = (x) => (x && typeof x === 'object' ? fieldText(f, x) : fieldText(f, { value: x ?? '' }))
  if (key === 'name' && !sent.value.trim()) { Detail.tell(t('error.name_empty')); setTimeout(() => { if (Detail.edit === 'name' && Detail.right.querySelector('.ctitle .bad')) Detail.right.querySelector('.ctitle .bad').hidden = true }, 3000); return false }
  if (Detail.saving) return false
  Detail.saving = true
  try {
    const out = await call('contracts.set', { id, key, ...sent, was })
    if (out.conflict) {
      const now = out.conflict.now, plain = now && typeof now === 'object' ? now.value ?? '' : now ?? ''
      Detail.saving = false
      if (await clash(words(now), words(sent))) return detailSet(key, sent, plain)
    }
    const c = out.contract?.fields ? out.contract : await call('contracts.get', { id })
    S = await call('state')
    if (Detail.id !== id) return true
    Object.assign(Detail, { c, edit: null, bad: {} })
    if (key === 'name') document.querySelector('.dtop').replaceWith(detailTop(c))
    const top = Detail.right.scrollTop
    detailRight()
    Detail.right.scrollTop = top
    document.querySelector(`[data-field="${key}"]`)?.focus({ preventScroll: true })
    if (!out.conflict) say(t('common.saved'), { ms: 1800 })
    return true
  } catch (e) {
    const m = String(e?.message ?? e)
    if (m.includes('error.gone')) { detailGone(words(sent)); return false }
    if (m.includes('error.date_order')) { const other = key === 'starts' ? 'ends' : 'starts'; Detail.bad = { [other]: errorText(e) }; detailRedo(other) }
    Detail.edit === key ? Detail.tell(errorText(e)) : sayError(e)
    return false
  } finally { Detail.saving = false }
}
/** Deleted meanwhile: what was being written can still be taken along. */
function detailGone(text) {
  Detail.edit = Detail.form = null
  const w = dialog(t('detail.gone'), () => [h('p', { class: 'sub' }, t('detail.gone_text')), text && h('p', { class: 'sum' }, text)], { footer: (close) => [text && btn(t('detail.copy'), () => copyText(text), '', { icon: 'copy' }), btn(t('detail.to_list'), () => close(), 'main')] })
  w.box.addEventListener('close', () => back('list'))
}
function detailName() {
  const at = Detail.right.querySelector('#detail-name'), was = Detail.c.name
  if (!at) return
  if (Detail.edit !== 'name') return putIn(at, h('button', { type: 'button', class: 'dname', 'data-field': 'name', onclick: detailNameEdit }, was), icoBtn('pen', t('detail.name_edit'), detailNameEdit, 's'))
  let value = was
  putIn(at, detailBox('name', h('input', { value: was, maxlength: 120, 'aria-label': t('base.field.name'), id: 'edit-name', oninput: (e) => { value = e.target.value } }), { dirty: () => value !== was, sent: () => ({ value: value.trim() }) }))
}
async function detailNameEdit() {
  if (Detail.edit && !(await Detail.commit())) return
  Detail.edit = 'name'
  detailName()
  byId('edit-name').select()
}

// ---------- fields that are added ----------
function detailNewField() {
  const c = Detail.c
  const node = fieldForm({ contract: c, done: (key) => { Detail.form = null; detailRight(); if (key) reread().then(() => document.querySelector(`[data-field="${key}"]`)?.focus()); else byId('field-add')?.focus() } })
  Detail.form = { node, may: node.may, stop: node.stop }
  detailRight()
  Detail.right.scrollTop = 0
  byId('field-name').focus()
}
/**
 * The form for a new field: a node to put anywhere. done(key), or done() when it was given up.
 * Without a contract the person picks one to try on. node.may() asks when something was written.
 */
function fieldForm({ contract = null, done }) {
  let on = contract, tried = null, state = '', bad = '', jobId = null, step = ''
  const v = { by: contract && !contract.has_text ? 'me' : 'ai', name: '', kind: 'text', about: '', scope: contract ? 'type:' + contract.type : 'all', options: ['', ''] }
  const box = h('div', { class: 'fform' })
  const written = () => !!(v.name || v.about || v.options.some(Boolean))
  const options = () => v.options.map((x) => x.trim()).filter(Boolean)
  const stop = () => { if (state === 'run' && jobId) call('jobs.stop', { id: jobId }).catch(() => {}); state = '' }
  const change = (k, x) => { v[k] = x; if (tried || state === 'fail') { tried = null; state = ''; result() } foot() }
  const why = () => (!v.name.trim() ? t('error.name_empty') : v.kind === 'choice' && !options().length ? t('detail.need_options') : v.by === 'ai' && on && !tried && state !== 'fail' ? t('detail.need_try') : '')
  const result = () => { const at = box.querySelector('.ftry'); if (at) putIn(at, tryBox()) }
  const foot = () => { const at = box.querySelector('.ffoot'); if (at) putIn(at, h('span', { class: 'tiny gap' }, why()), btn(t('common.cancel'), async () => { if (await box.may()) { stop(); done() } }), btn(t(v.by === 'ai' && !tried && (state === 'fail' || !on) ? 'detail.add_untried' : 'common.add'), add, 'main', { id: 'field-ok', disabled: !!why() || state === 'run' })) }
  const attempt = async () => {
    if (!v.name.trim()) return byId('field-name').focus()
    state = 'run'; tried = null; bad = ''; result(); foot()
    try {
      jobId = (await call('fields.try', { contract: on.id, name: v.name.trim(), kind: v.kind, about: v.about, options: options() })).job
      const out = (await job(jobId, (j) => { step = j.step })).result
      if (state !== 'run') return
      tried = out; state = 'ok'
      if (contract && out.quote) detailFind(out.quote, out.file)
    } catch (e) { if (state !== 'run') return; state = 'fail'; bad = errorText(e) }
    result(); foot()
    box.querySelector('.tried')?.scrollIntoView({ block: 'nearest' })
  }
  const add = async () => {
    const [scope, id] = v.scope.split(':')
    const out = await act(() => call('fields.add', { name: v.name.trim(), kind: v.kind, by: v.by, about: v.about, scope, scope_id: id ? Number(id) : null, options: v.kind === 'choice' ? options() : [], ...(on && tried?.value ? { contract: on.id, value: tried.value, quote: tried.quote } : {}) }))
    if (!out) return
    done(out.key)
    say(t('detail.field_added', { name: v.name.trim() }))
    if (v.by === 'ai' && out.others > 0) fieldFill(out, v.name.trim())
  }
  const tryBox = () => [on || contract ? null : h('p', { class: 'tiny' }, t('detail.try_pick_text')),
    !contract && h('button', { type: 'button', class: 'btn chooser', id: 'try-contract', onclick: (e) => contractChoose(e.currentTarget, (c) => { on = c; tried = null; state = ''; result(); foot() }) }, clip(on?.name ?? t('detail.try_pick')), svg('down', 13)),
    btn(t('detail.try'), attempt, 'wide1b', { icon: 'spark', id: 'field-try', disabled: !on || state === 'run' }),
    state === 'run' && h('div', { class: 'row' }, wait(t('detail.trying')), h('span', { class: 'gap' }), btn(t('common.stop'), () => { stop(); state = 'fail'; bad = t('error.stopped'); result(); foot() }, 's')),
    state === 'fail' && [h('p', { class: 'bad', role: 'alert' }, bad), h('p', { class: 'tiny' }, t('detail.try_failed'))],
    tried && h('div', { class: 'card tried' }, h('span', { class: 'tiny' }, v.name.trim()), h('b', {}, fieldText({ key: '', kind: v.kind }, { value: tried.value ?? '' }) || listNoValue()), tried.quote ? h('p', { class: 'quote' }, tried.quote) : h('p', { class: 'tiny' }, t('detail.try_none'))),
    h('p', { class: 'tiny' }, t('common.ai_note'))]
  const choices = (focus) => {
    const at = box.querySelector('.fchoices')
    if (!at) return
    putIn(at, v.kind === 'choice' && h('div', { class: 'field' }, h('span', { class: 'lab' }, t('detail.options')), v.options.map((o, i) => h('div', { class: 'row1' }, h('input', { value: o, maxlength: 80, 'aria-label': t('detail.option_n', { n: i + 1 }), oninput: (e) => { v.options[i] = e.target.value; change('options', v.options) }, onkeydown: (e) => { if (entered(e) && v.options.length < 50) { e.preventDefault(); v.options.splice(i + 1, 0, ''); choices(i + 1) } } }), icoBtn('x', t('common.delete'), () => { v.options.splice(i, 1); change('options', v.options); choices() }, 's', { disabled: v.options.length < 2 }))), v.options.length < 50 && h('button', { type: 'button', class: 'link', onclick: () => { v.options.push(''); choices(v.options.length - 1) } }, '+ ' + t('detail.option_add'))))
    if (focus != null) at.querySelectorAll('input')[focus]?.focus()
  }
  const places = contract ? [['type:' + contract.type, t('detail.scope_type', { name: S.types.find((x) => x.id === contract.type)?.name ?? '' })], ['folder:' + contract.folder, t('detail.scope_folder', { name: S.folders.find((x) => x.id === contract.folder)?.name ?? '' })], ['all', t('detail.scope_all')]]
    : [['all', t('detail.scope_all')], ...S.types.map((x) => ['type:' + x.id, t('detail.scope_type', { name: x.name })]), ...S.folders.map((x) => ['folder:' + x.id, t('detail.scope_folder', { name: x.name })])]
  const draw = () => {
    const ai = v.by === 'ai', no = contract && !contract.has_text
    const seg = (by) => h('button', { type: 'button', 'aria-pressed': String(v.by === by), disabled: by === 'ai' && no, id: 'field-by-' + by, onclick: () => { stop(); v.by = by; draw(); byId('field-by-' + by).focus() } }, t('detail.by_' + by))
    putIn(box, contract && h('h2', {}, t('detail.field_add')), h('div', { class: 'field' }, h('div', { class: 'seg wideseg' }, seg('ai'), seg('me')), h('p', { class: 'tiny' }, t(no ? 'detail.by_no_text' : ai ? 'detail.by_ai_text' : 'detail.by_me_text'))),
      field(t('detail.field_name'), h('input', { id: 'field-name', value: v.name, maxlength: 40, autofocus: true, oninput: (e) => change('name', e.target.value) })),
      field(t('detail.kind'), select(v.kind, Object.keys(KIND_ICON).map((k) => [k, t('set.kind_' + k)]), (k) => { change('kind', k); choices(0) }, { id: 'field-kind' })), h('div', { class: 'fchoices' }),
      field(t(ai ? 'detail.about_ai' : 'detail.about_me'), h('textarea', { id: 'field-about', rows: 3, value: v.about, maxlength: 1000, placeholder: ai ? t('detail.about_hint') : null, oninput: (e) => change('about', e.target.value) })),
      field(t('detail.scope'), select(v.scope, places, (x) => { v.scope = x }, { id: 'field-scope' })), ai && h('div', { class: 'ftry' }, tryBox()), h('div', { class: 'ffoot' }))
    choices()
    foot()
  }
  box.may = async () => !written() || confirmAsk(t('common.leave'), t('common.leave_text'), t('common.leave_ok'), true)
  box.stop = stop
  draw()
  return box
}
/** The same field in the other contracts, filled behind the screen after a yes. */
async function fieldFill({ key, others }, name) {
  if (!(await confirmAsk(t('detail.fill', { n: others }), t('detail.fill_text', { name }), t('detail.fill_go')))) return
  const out = await act(() => call('fields.fill', { key }))
  if (!out) return
  say(t('detail.filling'), { ms: 6000 })
  const done = await act(() => job(out.job))
  if (done) { say([t('detail.filled', { n: done.result.done }), done.result.skipped > 0 && t('list.skipped', { n: done.result.skipped })].filter(Boolean).join(' ')); if (!SCREENS[R.name].quiet?.()) reread() }
}
/** A box to find one contract by name: contractChoose(anchor, (contract) => …) */
function contractChoose(anchor, onPick) {
  const list = h('div', { class: 'choices' })
  let timer, turn = 0
  const find = async (q) => {
    const mine = ++turn, d = await act(() => call('contracts.list', { state: 'ok', q, sort: [{ key: 'created', dir: 'down' }], page: 1, size: 20 }))
    if (mine === turn) putIn(list, d?.rows.length ? d.rows.map((c) => h('button', { type: 'button', class: 'mi', onclick: () => { closePop(); onPick(c) } }, svg('doc', 14), h('span', { class: 'clip', title: c.name }, c.name))) : h('p', { class: 'sub', style: 'padding:8px 10px' }, t('list.not_found')))
  }
  pop(anchor, () => h('div', { class: 'choosebox' }, h('input', { autofocus: true, placeholder: t('list.quick'), 'aria-label': t('list.quick'), oninput: (e) => { clearTimeout(timer); timer = setTimeout(() => find(e.target.value.trim()), 200) } }), list), { width: 320 })
  find('')
}

// ---------- fields the AI suggests ----------
function detailSuggest() {
  const s = Detail.sug
  if (!s) return h('button', { type: 'button', class: 'wide', id: 'field-suggest', onclick: detailAsk }, svg('spark', 14), t('detail.suggest'))
  const close = () => { if (s.state === 'run' && s.job) call('jobs.stop', { id: s.job }).catch(() => {}); Detail.sug = null; detailRight(); byId('field-suggest')?.focus() }
  const add = async (r) => {
    const out = await act(() => call('fields.add', { name: r.name, kind: r.kind, by: detailHas() ? 'ai' : 'me', about: '', scope: 'type', scope_id: Detail.c.type, options: [], ...(r.value ? { contract: Detail.id, value: r.value, quote: r.quote } : {}) }))
    if (!out) return
    s.rows = s.rows.filter((x) => x !== r)
    await reread()
    say(t('detail.field_added', { name: r.name }))
    if (detailHas() && out.others > 0) fieldFill(out, r.name)
  }
  return h('section', { class: 'card suggest', 'aria-label': t('detail.suggest') }, h('header', {}, svg('spark', 14), h('b', { class: 'gap' }, t('detail.suggest')), s.state !== 'run' && detailHas() && link(t('detail.suggest_again'), detailAsk), icoBtn('x', t('common.close'), close, 's')),
    s.state === 'run' && h('div', { class: 'row sugwait' }, wait(t('detail.suggesting')), h('span', { class: 'gap' }), btn(t('common.stop'), close, 's')),
    s.why && h('p', { class: 'tiny sugwhy' }, s.why, ' ', t('detail.suggest_failed')),
    s.state !== 'run' && (s.rows.length ? s.rows.map((r) => h('div', { class: 'sugrow', 'data-id': r.name }, svg(KIND_ICON[r.kind], 14), h('span', { class: 'sugname' }, r.name), r.value ? h('button', { type: 'button', class: 'sugval clip2', title: r.value, onclick: () => detailFind(r.quote, Detail.fileId) }, valText({ key: '', kind: r.kind }, { value: r.value })) : h('span', { class: 'gap' }), btn(t('common.add'), () => add(r), 's', { 'aria-label': `${r.name} ${t('common.add')}` }))) : h('p', { class: 'sub sugwait' }, t('detail.suggest_none'))))
}
async function detailAsk() {
  const id = Detail.id, s = Detail.sug = { state: 'run', rows: [], job: null, why: '' }, now = () => Detail.id === id && Detail.sug === s
  const show = () => { if (now() && !Detail.form && Detail.right.isConnected) { const at = Detail.right.querySelector('.dmore').lastChild; at.replaceWith(detailSuggest()); Detail.right.querySelector('.suggest')?.scrollIntoView({ block: 'nearest' }) } }
  show()
  const have = new Set(Detail.c.fields.map((f) => f.name.trim().toLowerCase()))
  try {
    if (!detailHas()) throw new Error('error.no_text')
    s.job = (await call('fields.suggest', { contract: id })).job
    s.rows = (await job(s.job)).result.rows
  } catch (e) {
    if (!now()) return
    s.why = errorText(e)
    const common = await act(() => call('fields.common', { type: Detail.c.type }))
    s.rows = Array.isArray(common) ? common : common?.rows ?? []
  }
  s.rows = s.rows.filter((r) => !have.has(r.name.trim().toLowerCase()))
  s.state = 'ok'
  show()
}
