// The parts at the left, the page before there is any, and a new part from past work.

const THUMBS = new Map()
/** The small pictures come after the list is drawn, forty at a time, and go into the list that is there by then. */
let thumbsAsked = false
async function loadThumbs() {
  if (thumbsAsked) return
  const need = [...new Set([...document.querySelectorAll('[data-thumb]')].map((i) => Number(i.dataset.thumb)))].filter((id) => !THUMBS.has(id)).slice(0, 40)
  if (!need.length) return
  thumbsAsked = true
  try {
    const got = await call('thumbs', { files: need })
    for (const id of need) THUMBS.set(id, got[id] ?? null)
    for (const i of document.querySelectorAll('[data-thumb]')) { const src = THUMBS.get(Number(i.dataset.thumb)); if (src && !i.firstChild) i.append(h('img', { src, alt: '' })) }
  } catch (e) { console.error(e); for (const id of need) THUMBS.set(id, null) }
  thumbsAsked = false
  loadThumbs()
}
/** The small picture of a file, or an empty paper. */
const thumb = (file) => h('span', { class: 'thumb', 'data-thumb': file, 'aria-hidden': 'true' }, file && THUMBS.get(file) ? h('img', { src: THUMBS.get(file), alt: '' }) : !file && svg('file', 16))

const filtered = () => !!(U.q || U.status || U.customer)
let typing
function filter(set) { Object.assign(U, set, { limit: PAGE }); load(true) }
function listPane() {
  const own = U.view === 'drawing' && !asksToRead(U.part)
  return h('aside', { class: 'list', 'aria-label': t('app.tab.parts') },
    h('header', {},
      h('div', { class: 'new' },
        btn([svg('up'), t('list.upload')], () => pickFiles(), own ? 'main' : '', { id: 'upload' }),
        icoBtn('down', t('list.other_ways'), (e) => menu(e.currentTarget, [{ icon: 'plus', text: t('list.blank'), act: addBlank, id: 'blank' }, { icon: 'history', text: t('list.from_history'), act: fromHistoryDialog, id: 'from-history' }]), { 'aria-haspopup': 'menu', id: 'ways' }, 'line')),
      h('div', { class: 'search' }, svg('search', 14), h('input', { class: 'field', type: 'search', id: 'q', value: U.q, maxlength: 200, 'aria-label': t('list.find'), placeholder: t('list.find'), oninput: (e) => { const q = e.target.value; clearTimeout(typing); typing = setTimeout(() => q !== U.q && filter({ q }), 200) } })),
      h('div', { class: 'find' },
        pick(t('list.status'), [['', t('list.any_status')], ...['new', 'active', 'hold', 'done', 'no_quote'].map((s) => [s, `${t(`part.status.${s}`)} ${num(S.counts[s])}`])], U.status, (status) => filter({ status }), { id: 'filter-status' }),
        (S.known.customers.length > 0 || U.customer) && pick(t('list.customer'), [['', t('list.any_customer')], ...S.known.customers.map((c) => [c.name ?? c, c.name ?? c])], U.customer, (customer) => filter({ customer }), { id: 'filter-customer' }))),
    h('div', { class: 'rows', id: 'part-list' }, !listHidden() && uploadBox(),
      S.parts.map(partRow),
      !S.parts.length && h('div', { class: 'none' }, h('p', {}, t(filtered() ? 'list.no_match' : 'list.empty')), filtered() && btn(t('list.clear'), () => { byId('q').value = ''; filter({ q: '', status: '', customer: '' }) }, '', { id: 'clear-filter' })),
      S.more && btn(t('list.more'), (e) => pressed(e, () => { U.limit = S.parts.length + PAGE; return load(true) }), 'quiet wide', { id: 'list-more' })))
}
const whyClass = (key) => (key === 'price' || key === 'done' ? 'ok' : key === 'hold' || key === 'no_quote' ? 'rest' : key === 'reading' ? 'ai' : '')
function partRow(r) {
  return h('button', { class: 'part', type: 'button', 'data-id': r.id, 'aria-current': String(r.id === U.id), onclick: () => openPart(r.id, r.id === U.id ? U.view : 'drawing') },
    thumb(r.file),
    h('span', { class: 'text' }, h('b', {}, h('span', { class: r.number ? 'mono' : '', title: nameOf(r) }, nameOf(r)), r.revision && h('span', { class: 'tag', title: r.revision }, r.revision)),
      h('small', {}, h('span', { title: r.name || null }, r.number ? r.name || t('part.no_name') : r.file ? '' : t('list.no_drawing')), r.why && h('span', { class: `why ${whyClass(r.why.key)}` }, r.why.key === 'reading' && spin(), t(`list.why.${r.why.key}`, { n: r.why.n ?? 0 })))))
}
async function addBlank() {
  const answer = await send('part.add')
  if (!answer?.part) return
  Object.assign(U, { q: '', status: '', customer: '', ...freshSide(answer.part.id, 'info'), focus: '#f-number' })
  openPart(answer.part.id)
}

// ---------- before there is any part ----------
const ART = `<svg width="264" height="164" viewBox="0 0 264 164" fill="none" aria-hidden="true"><rect x="8" y="8" width="248" height="148" rx="6" fill="#fff" stroke="var(--line)" stroke-width="1.500"/><path d="M52 38h20v46a8 8 0 0 0 8 8h66v20H52z" stroke="#4b5563" stroke-width="2"/><circle cx="124" cy="102" r="4.500" stroke="#4b5563" stroke-width="1.500"/><path d="M52 126h94M52 120v12M146 120v12M34 38v74M28 38h12M28 112h12" stroke="#9ca3af"/><rect x="82" y="118" width="34" height="16" rx="3" fill="#d9f3f7" stroke="#23a6ba"/><path d="M90 126h18" stroke="#0b7285" stroke-width="2"/><rect x="20" y="66" width="28" height="16" rx="3" fill="#d9f3f7" stroke="#23a6ba"/><path d="M27 74h14" stroke="#0b7285" stroke-width="2"/><path d="m128 98 26-34h8" stroke="#9ca3af"/><rect x="162" y="55" width="72" height="18" rx="3" fill="#ffeed9" stroke="#e8892b"/><path d="M170 64h30m6 0h20" stroke="#a34d00" stroke-width="2"/><rect x="172" y="118" width="70" height="26" rx="2" stroke="#9ca3af"/><rect x="177" y="123" width="40" height="16" rx="3" fill="#dff5e4" stroke="#3fae5f"/><path d="M184 131h26" stroke="#22713a" stroke-width="2"/></svg>`
function firstPage() {
  const art = h('div')
  art.innerHTML = ART
  return h('main', { class: 'first blank' }, art, h('h1', {}, t('list.first.title')), h('p', {}, t('list.first.body')), uploadBox(),
    h('div', { class: 'go' }, btn([svg('up'), t('list.upload')], () => pickFiles(), 'main', { id: 'upload' }), btn(t('list.sample'), (e) => pressed(e, loadSample), '', { id: 'sample' }), btn(t('list.blank'), addBlank, 'quiet', { id: 'blank' })))
}
async function loadSample() { const answer = await send('sample.load'); if (answer) openPart(answer.part?.id ?? answer.part) }

// ---------- a new part from past work ----------
function fromHistoryDialog() {
  let q = '', items = null, asked = 0, later
  const find = async () => {
    const mine = ++asked
    try { const got = await call('history', { q, outcome: '', no_actual: false, archived: false, offset: 0 }); if (mine === asked) { items = got.items; fill() } } catch (e) { sayError(e) }
  }
  const box = h('div', { class: 'picks', id: 'past-list' })
  const fill = () => {
    box.replaceChildren(...(items ?? []).map((p) => h('button', { type: 'button', 'data-id': p.id, onclick: (e) => pressed(e, () => use(p)) }, thumb(p.file),
      h('span', { class: 'text' }, h('b', {}, h('span', { class: 'mono' }, nameOf(p)), p.revision && h('span', { class: 'tag' }, p.revision)), h('small', {}, [p.name, p.material, when(p.at)].filter(Boolean).join(' · '))))))
    if (items && !items.length) box.append(h('p', { class: 'none' }, t(q ? 'list.past.no_match' : 'list.past.empty')))
    loadThumbs()
  }
  const use = async (p) => { const answer = await send('part.from_history', { id: p.id }); if (!answer?.part) return; it.close(); await openPart(answer.part.id, 'cost'); say(t('list.past.made', { name: nameOf(p) })) }
  const field = h('input', { class: 'field', type: 'search', autofocus: true, maxlength: 200, 'aria-label': t('list.past.find'), placeholder: t('list.past.find'), oninput: () => { clearTimeout(later); later = setTimeout(() => { q = field.value.trim(); find() }, 200) } })
  const it = dialog({ title: t('list.past.title'), width: 520, id: 'past', body: () => [h('div', { class: 'search' }, svg('search', 14), field), box] })
  find()
}
