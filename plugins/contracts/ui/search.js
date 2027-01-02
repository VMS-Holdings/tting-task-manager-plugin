// Finds a word in the papers themselves.
const Search = { q: '', asked: '', folder: null, type: null, filter: null, data: null, few: false, turn: 0 }
const SEARCH_PAGE = 20
const searchAsk = (offset) => call('search', { q: Search.asked, folder: Search.folder, type: Search.type, filter: Search.filter, offset })

SCREENS.search = {
  full: true,
  async load(args) {
    if (args.q != null) { Search.q = Search.asked = args.q.trim(); Search.data = null; delete args.q }
    if (Search.asked.length < 2) { Search.data = null; Search.asked = ''; return }
    // Coming back shows as many cards as before.
    const want = Math.max(SEARCH_PAGE, Search.data?.rows.length ?? 0), d = await searchAsk(0)
    while (d.more && d.rows.length < want) { const next = await searchAsk(d.rows.length); if (!next.rows.length) break; d.rows.push(...next.rows); d.more = next.more }
    Search.data = d
  },
  draw() {
    Search.scope = h('div', { class: 'row searchscope' })
    Search.out = h('div', { class: 'searchout' })
    const input = h('input', { id: 'search-q', value: Search.q, maxlength: 100, autofocus: true, placeholder: t('search.placeholder'), 'aria-label': t('search.placeholder'), oninput: (e) => { Search.q = e.target.value; clear.hidden = !Search.q }, onkeydown: (e) => { if (entered(e)) searchGo() } })
    const clear = icoBtn('x', t('search.clear'), () => { input.value = Search.q = ''; clear.hidden = true; input.focus() }, 's', { hidden: !Search.q })
    searchScope()
    searchOut()
    return [h('header', { class: 'top centered' }, btn(t('common.exit'), () => back('list'), 's', { icon: 'left' }), h('h1', {}, t('search.title')), h('span')),
      h('div', { class: 'searchtop' }, h('div', { class: 'searchin' }, h('div', { class: 'searchline' }, h('span', { class: 'quick' }, svg('search', 15), input, clear), btn(t('search.go'), searchGo, 'main', { id: 'search-go' })), Search.scope)), h('div', { class: 'body searchbody' }, Search.out)]
  },
  shown: () => { if (document.activeElement === document.body) byId('search-q').focus() },
}
function searchScope() {
  const pick = (k, all, none, icon) => tool(icon, all.find((x) => x.id === Search[k])?.name ?? none, (e) => menu(e.currentTarget, [{ text: none, on: !Search[k], run: () => set(k, null) }, null, ...all.map((x) => ({ icon: k === 'folder' ? 'box' : undefined, text: x.name, on: x.id === Search[k], run: () => set(k, x.id) }))]), { on: !!Search[k], id: 'search-' + k })
  const set = (k, v) => { Search[k] = v; searchScope(); if (Search.asked) searchRun() }
  putIn(Search.scope, pick('folder', S.folders, t('search.all_folders'), 'box'), pick('type', S.types, t('list.all_types'), 'pick'), filterTool(Search.filter, (f) => set('filter', f), { id: 'search-filter' }))
}
function searchGo() {
  Search.few = Search.q.trim().length < 2
  if (Search.few) { Search.data = null; Search.asked = ''; searchOut(); return byId('search-q').focus() }
  Search.asked = Search.q.trim()
  return searchRun()
}
async function searchRun(offset = 0) {
  const mine = ++Search.turn
  if (!offset) { Search.data = null; putIn(Search.out, h('div', { class: 'empty' }, wait(t('search.finding')))) }
  let d
  try { d = await searchAsk(offset) } catch (e) { if (mine === Search.turn) offset ? sayError(e) : putIn(Search.out, h('div', { class: 'empty' }, h('p', {}, errorText(e)), btn(t('common.again'), () => searchRun()))); return }
  if (mine !== Search.turn) return
  if (offset) { Search.data.rows.push(...d.rows); Search.data.more = d.more } else Search.data = d
  searchOut()
  if (offset) Search.out.querySelectorAll('.found')[offset]?.focus()
}
function searchOut() {
  const d = Search.data
  if (!d) return putIn(Search.out, h('div', { class: 'empty', role: 'status' }, svg('search', 28), h('p', { class: Search.few ? 'bad' : null }, t(Search.few ? 'error.find_short' : 'search.first'))))
  if (!d.rows.length) return putIn(Search.out, h('div', { class: 'empty', role: 'status' }, seal(56), h('h2', {}, t('search.none', { q: Search.asked })), h('p', {}, t('search.none_text')), btn(t('menu.ask'), () => openAsk(Search.folder ? { kind: 'folder', id: Search.folder } : { kind: 'all' }), '', { icon: 'spark', id: 'search-ask' })))
  putIn(Search.out, h('h3', { role: 'status' }, t('search.found', { q: Search.asked, n: d.total })), d.rows.map((r) => h('button', { type: 'button', class: 'card found', 'data-contract': r.contract, 'data-id': `${r.contract}:${r.file}:${r.place}`, onclick: () => go('detail', { id: r.contract, quote: r.quote, file: r.file }) },
    h('span', { class: 'foundhead' }, h('b', { class: 'clip', title: r.name }, r.name), h('span', { class: 'gap' }), h('span', { class: 'tiny num' }, t('detail.created', { date: iso(new Date(r.created)) }))),
    h('span', { class: 'foundtext' }, r.place && h('b', {}, r.place, ' '), r.bits.map((b) => (b.hit ? h('mark', {}, b.x) : b.x))), h('span', { class: 'tiny' }, S.folders.find((f) => f.id === r.folder)?.name ?? ''))),
  d.more && h('div', { class: 'morefound' }, btn(t('common.more'), (e) => { e.currentTarget.disabled = true; searchRun(d.rows.length) })))
}
