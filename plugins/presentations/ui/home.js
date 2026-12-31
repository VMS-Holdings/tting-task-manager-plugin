// The decks: a small pile of slides for each, what is not finished above them, and the first question when there is nothing yet.
SCREENS.home = (() => {
let H = null
const remembered = () => { try { return localStorage.getItem('presentations.view') === 'rows' ? 'rows' : 'cards' } catch { return 'cards' } }
const fresh = (show) => ({ show, find: '', sort: 'edited', view: remembered(), data: null, count: 60, drafts: 3, topic: null, busy: false, trouble: '' })
/** The first slide of each deck by id, with the time it was drawn for. */
const COVERS = new Map()
let turn = 0

const ask = (h1, before = 0) => call('decks', { find: h1.find.trim(), sort: h1.sort, show: h1.show, before, drafts: h1.drafts })
/** As many as are on the screen, in parts of what one answer gives. */
async function fetchAll(h1) {
  const data = await ask(h1)
  while (data.more && data.rows.length < h1.count) {
    const next = await ask(h1, data.rows.length)
    if (!next.rows.length) break
    data.rows.push(...next.rows)
    data.more = next.more
  }
  return data
}
/** What a list was asked for. A failure must not leave the list of another question under the new choices. */
const listed = (h1) => [h1.show, h1.sort, h1.find.trim()].join(' ')
async function load() {
  const mine = ++turn, on = H
  try {
    const data = await fetchAll(on)
    if (mine !== turn || on !== H || !shown()) return
    Object.assign(on, { data, of: listed(on), trouble: '' })
  } catch (e) {
    if (mine !== turn || on !== H || !shown()) return
    on.trouble = errorText(e)
  }
  drawAround(draw)
  covers()
}
const shown = () => H !== null && (U.place === '' || U.place === 'trash')
/** The pictures come after the list, so that a long list is there at once. */
async function covers() {
  const on = H
  const old = on.data?.rows.filter((r) => COVERS.get(r.id)?.at !== `${r.edited}/${r.making?.done ?? ''}`) ?? []
  for (let i = 0; i < old.length; i += 12) {
    const part = old.slice(i, i + 12)
    try {
      const { covers: got } = await call('covers', { ids: part.map((r) => r.id) })
      for (const r of part) COVERS.set(r.id, { at: `${r.edited}/${r.making?.done ?? ''}`, cover: got[r.id] })
    } catch (e) { return console.error(e) }
    if (on !== H || !shown()) return
    for (const r of part) byId('app').querySelector(`.shot[data-of="${r.id}"]`)?.replaceWith(shot(r))
  }
}
function shot(r) {
  const cover = COVERS.get(r.id)?.cover
  const box = h('span', { class: 'shot', 'data-of': r.id })
  if (!cover) return box
  if (cover.desk) box.style.background = cover.desk
  const paper = paperOf(cover, { small: true })
  // A slide that has grown long shows its beginning.
  if (cover.h / cover.w > 0.76) paper.firstElementChild?.setAttribute('preserveAspectRatio', 'xMidYMin slice')
  box.append(paper)
  return box
}

/** One change at a time, then the list is read again. */
async function run(work) {
  if (H.busy) return
  const on = H
  on.busy = true
  try { await work() } catch (e) { sayError(e) }
  on.busy = false
  if (on === H && shown()) await load()
}
const back = (label, work) => ({ act: [label, () => run(work)], ms: 6000 })
const trash = (r) => run(async () => { await call('deck.trash', { ids: [r.id] }); say(t('home.trashed'), back(t('common.undo'), () => call('deck.restore', { ids: [r.id] }))) })
const restore = (r) => run(async () => { await call('deck.restore', { ids: [r.id] }); say(t('home.restored'), { act: [t('home.open'), () => goTo(`decks/${r.id}`)] }) })
const purge = async (r) => { if (await confirmAsk(t('home.purge_ask', { name: r.name }), t('home.purge_body'), t('home.purge'), true)) run(async () => { await call('deck.purge', { ids: [r.id] }); say(t('home.purged')) }) }
const star = (r) => run(() => call('deck.set', { id: r.id, starred: !r.starred }))
const duplicate = (r) => run(async () => { const { deck } = await call('deck.duplicate', { id: r.id }); say(t('home.duplicated'), { act: [t('home.open'), () => goTo(`decks/${deck}`)] }) })
const blank = () => run(async () => { const { deck } = await call('deck.blank', { lang: START.langs.includes(lang) ? lang : 'en' }); goTo(`decks/${deck}`) })
const sampleIn = () => run(async () => { await call('sample.load'); say(t('home.sample_in')) })
const sampleOut = () => run(async () => { const { kept } = await call('sample.clear'); say(kept ? t('home.sample_kept', { n: kept }) : t('home.sample_out')) })
const forget = (d) => run(async () => { await call('draft.delete', { id: d.id }); say(t('home.draft_gone'), back(t('common.undo'), () => call('draft.restore', { id: d.id }))) })
function rename(r) {
  let name = r.name
  const done = async () => {
    const title = name.trim()
    if (!title) return byId('new-name').focus()
    close()
    if (title !== r.name) await run(() => call('deck.set', { id: r.id, title }))
  }
  const close = veil((shut) => [
    h('header', {}, h('h2', {}, t('home.rename')), icoBtn('x', t('common.close'), shut)),
    h('div', { class: 'in' }, h('input', { class: 'field', id: 'new-name', value: name, maxlength: START.limits.title, 'aria-label': t('home.name'), autofocus: true, onfocus: (e) => e.target.select(), oninput: (e) => { name = e.target.value }, onkeydown: (e) => { if (entered(e)) done() } })),
    h('footer', {}, btn(t('common.cancel'), shut), btn(t('home.rename_done'), done, 'accent')),
  ], { mid: true, label: t('home.rename') })
}
const choices = (r) => [
  { icon: 'eye', text: t('home.open'), run: () => goTo(`decks/${r.id}`) },
  { icon: r.starred ? 'starred' : 'star', text: t(r.starred ? 'home.unstar' : 'home.star'), run: () => star(r) },
  { icon: 'pen', text: t('home.rename'), run: () => rename(r) },
  { icon: 'copy', text: t('home.duplicate'), run: () => duplicate(r) },
  null,
  { icon: 'trash', text: t('home.trash'), run: () => trash(r) },
]

const facts = (r) => r.making ? t('home.making', r.making) : `${t('common.slides', { n: r.slides })} · ${when(H.sort === 'created' ? r.created : r.edited)}`
const tags = (r) => [r.sample && h('span', { class: 'tag' }, t('home.sample_tag'))]
const starBtn = (r) => icoBtn(r.starred ? 'starred' : 'star', t('home.star'), () => star(r), { class: 'small star', 'aria-pressed': r.starred })
const lost = (r) => [btn(t('home.restore'), () => restore(r), 'slim'), btn(t('home.purge'), () => purge(r), 'slim quiet danger')]
const moreBtn = (r) => icoBtn('more', t('home.menu', { name: r.name }), (e) => menu(e.currentTarget, choices(r)), { class: 'small' })
function card(r) {
  const gone = H.show === 'trash'
  const inside = [shot(r), h('span', { class: 'name line2', title: r.name }, r.name)]
  return h('article', { class: 'deck' + (gone ? ' gone' : ''), 'data-id': r.id },
    h('div', { class: 'body' },
      gone ? h('div', { class: 'open' }, inside) : h('button', { type: 'button', class: 'open', 'aria-label': r.name, onclick: () => goTo(`decks/${r.id}`) }, inside),
      h('div', { class: 'foot' }, h('span', { class: 'num line1' }, facts(r)), h('span', { class: 'gap' }), !gone && moreBtn(r)),
      gone && h('div', { class: 'lost' }, lost(r))),
    tags(r), !gone && starBtn(r))
}
function row(r) {
  const gone = H.show === 'trash'
  const inside = [shot(r), h('span', { class: 'line1 nm', title: r.name }, r.name)]
  return h('div', { class: 'row', 'data-id': r.id },
    gone ? h('div', { class: 'open' }, inside) : h('button', { type: 'button', class: 'open', 'aria-label': r.name, onclick: () => goTo(`decks/${r.id}`) }, inside),
    tags(r), h('span', { class: 'hint num when' }, facts(r)), gone ? lost(r) : [starBtn(r), moreBtn(r)])
}
function draftRow(d) {
  const at = d.step === 'making' ? t('home.making', d) : t(`home.step_${d.step}`)
  return h('div', { class: 'draft', 'data-id': `draft-${d.id}` },
    h('button', { type: 'button', class: 'open', onclick: () => goTo(`drafts/${d.id}`) },
      h('b', { class: 'line1' }, d.name || t('home.no_name')), h('span', { class: 'hint line1' }, `${t('home.unfinished')} · ${t(`make.way_${d.way}`)} · ${at} · ${when(d.edited)}`)),
    icoBtn('more', t('home.menu', { name: d.name || t('home.no_name') }), (e) => menu(e.currentTarget, [
      { icon: 'play', text: t('home.go_on'), run: () => goTo(`drafts/${d.id}`) },
      { icon: 'trash', text: t('common.delete'), run: () => forget(d) }]), { class: 'small' }))
}
const ART = '<svg viewBox="0 0 168 84" width="224" height="112" fill="none"><rect x="30" y="16" width="96" height="58" rx="5" transform="rotate(-9 78 45)" fill="var(--edge2)"/><rect x="36" y="14" width="96" height="58" rx="5" transform="rotate(-3 84 43)" fill="var(--edge)"/><rect x="42" y="14" width="96" height="58" rx="5" transform="rotate(4 90 43)" fill="var(--sheet)" stroke="var(--edge2)"/><g transform="rotate(4 90 43)"><rect x="52" y="24" width="38" height="7" rx="3" fill="var(--show)"/><path d="M52 40h30M52 48h34M52 56h22" stroke="var(--edge2)" stroke-width="4" stroke-linecap="round"/><circle cx="114" cy="43" r="15" fill="var(--show-soft)"/><path d="M114 43V28a15 15 0 0 1 13 22z" fill="var(--show)"/></g></svg>'
function first() {
  H.topic ??= MAKE.fresh('topic', {
    draw: () => drawAround(draw),
    way(w) { MAKE.carry(H.topic); H.topic = null; goTo(`new/${w}`) },
    done: (id, answer) => { SCREENS.drafts.arrived(id, answer); return goTo(`drafts/${id}`) },
    empty: () => h('div', { class: 'ways' },
      btn(t('make.way_text'), () => goTo('new/text'), '', { id: 'way-text' }), btn(t('home.take_file'), () => goTo('new/file'), '', { id: 'way-file' }), btn(t('home.blank'), blank, '', { id: 'blank' }),
      btn(t('home.sample'), sampleIn, 'quiet', { id: 'sample' }), H.data?.trash > 0 && btn(t('home.show_trash'), () => goTo('trash'), 'quiet')),
  })
  const art = h('span', { class: 'art', 'aria-hidden': 'true' })
  art.innerHTML = ART
  put('app', h('div', { class: 'screen wash' }, h('div', { class: 'scroll' }, h('div', { class: 'make first', id: 'make' }, h('div', { class: 'hero' }, art, h('h1', {}, t('home.first'))), MAKE.form(H.topic)))))
}
const isEmpty = () => H.data && !H.data.rows.length && !H.data.count && !H.data.drafts.length && H.show === 'all' && !H.find.trim()
let timer
function draw() {
  if (!H.data) return H.trouble
    ? put('app', h('div', { class: 'broken' }, h('h1', {}, t('name')), h('p', {}, H.trouble), btn(t('common.retry'), load, 'accent')))
    : put('app', frame(h('div', { class: 'decks', 'aria-busy': 'true' }, [1, 2, 3, 4].map(() => h('div', { class: 'deck wait' }, h('div', { class: 'body' }, h('span', { class: 'shot' }), h('span', { class: 'name' })))))))
  if (isEmpty() || H.topic?.texts.topic.trim()) return first()
  H.topic = null
  const trouble = H.trouble && h('div', { class: 'trouble', role: 'alert' }, svg('warn'), h('span', {}, t('home.not_read'), ' ', H.trouble), btn(t('common.retry'), load, 'slim', { id: 'again' }))
  if (trouble && H.of !== listed(H)) return put('app', frame(trouble))
  const { rows, drafts, drafts_more: others, more } = H.data
  const nothing = H.find.trim() ? [h('p', {}, t('home.not_found', { find: H.find.trim() })), btn(t('home.find_clear'), () => { H.find = ''; load() })]
    : [h('p', {}, t(`home.none_${H.show}`)), H.show === 'all' && btn(t('home.sample'), sampleIn, '', { id: 'sample' })]
  put('app', frame([
    trouble,
    H.show === 'all' && !H.find.trim() && drafts.length > 0 && h('section', { class: 'drafts', 'aria-label': t('home.unfinished') }, drafts.map(draftRow), others > 0 && btn(t('home.drafts_more', { n: others }), () => { H.drafts = 100; load() }, 'quiet more-drafts', { id: 'more-drafts' })),
    !rows.length ? h('div', { class: 'nothing' }, nothing) : h('div', { class: H.view === 'rows' ? 'decklist' : 'decks', id: 'decks' }, rows.map(H.view === 'rows' ? row : card)),
    more && h('div', { class: 'go' }, btn(t('home.more'), () => { H.count += 60; load() })),
  ]))
}
function frame(inside) {
  const find = h('input', { class: 'field', id: 'find', type: 'search', value: H.find, placeholder: t('home.find'), 'aria-label': t('home.find'), oninput: (e) => { H.find = e.target.value; clearTimeout(timer); timer = setTimeout(() => { H.count = 60; load() }, 200) } })
  const sort = h('select', { class: 'field', id: 'sort', 'aria-label': t('home.sort'), onchange: (e) => { H.sort = e.target.value; load() } }, ['edited', 'created', 'title'].map((x) => h('option', { value: x }, t(`home.sort_${x}`))))
  sort.value = H.sort
  return h('div', { class: 'screen home' },
    h('header', {}, h('h1', {}, t('name')), h('label', { class: 'search' }, svg('search'), find),
      segment(t('home.view'), [['cards', svg('grid'), t('home.view_cards')], ['rows', svg('list'), t('home.view_rows')]], H.view, (v) => { H.view = v; try { localStorage.setItem('presentations.view', v) } catch { /* only not remembered */ } drawAround(draw) })),
    h('div', { class: 'tools' },
      btn([svg('plus'), t('home.new')], () => goTo('new/topic'), 'accent', { id: 'new' }), btn(t('home.blank'), blank, '', { id: 'blank' }),
      segment(t('home.show'), ['all', 'starred', 'trash'].map((x) => [x, t(`home.show_${x}`)]), H.show, (x) => {
        if ((x === 'trash') !== (H.show === 'trash')) { H.next = x; return goTo(x === 'trash' ? 'trash' : '') }
        H.show = x
        load()
      }),
      h('span', { class: 'gap' }),
      H.data?.sample > 0 && btn(t('home.sample_clear'), sampleOut, 'quiet', { id: 'clear-sample' }), sort),
    h('div', { class: 'scroll', id: 'scroll' }, inside))
}
return {
  open(id) {
    H = fresh(id === 'trash' ? 'trash' : 'all')
    draw()
    load()
  },
  turn(id) {
    if (H.topic?.texts.topic.trim()) return
    H.show = id === 'trash' ? 'trash' : H.next === 'starred' ? 'starred' : 'all'
    H.next = ''
    H.count = 60
    load()
    return true
  },
  draw: () => draw(),
  async reload() {
    const on = H, mine = ++turn
    const data = await fetchAll(on)
    return () => {
      if (on !== H || mine !== turn) return
      Object.assign(on, { data, of: listed(on), trouble: '' })
      draw()
      covers()
    }
  },
  leave() {
    clearTimeout(timer)
    if (H.topic) return MAKE.leave(H.topic)
  },
  files(items) { SCREENS.new.waiting = items; goTo('new/file') },
}
})()
