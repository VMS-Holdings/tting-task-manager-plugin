// Ideas: the cards, the table and the board, and the panel one idea opens in.

/** What the list is drawn from. `lists`: by status on the board, otherwise only `all`. */
const IDEAS = { channel: null, q: '', status: '', source: '', view: null, sort: null, lists: null, sources: [], fresh: { count: 0, top: 0 }, hidden: null }
const IDEA_PAGE = 60
const BOARD = ['new', 'considering', 'scripted']
const VIEWS = [['grid', 'layout-grid'], ['table', 'table-2'], ['board', 'columns-3']]
const SORTS = ['added', 'oldest', 'updated', 'times', 'title']
const IDEA_SOURCES = { ai: 'sparkles', manual: 'pencil', video: 'video', channel: 'users-round', chat: 'message-square', calendar: 'calendar-days' }
const ideasView = () => IDEAS.view ?? S.prefs.ideas_view ?? 'grid'
const ideasSort = () => IDEAS.sort ?? S.prefs.ideas_sort ?? 'added'
const keepPref = (key, value) => { S.prefs[key] = value; call('prefs.save', { key, value }).catch(sayError) }
const shortTemplate = (id) => !!S.templates.find((x) => x.id === id)?.short
const timesText = (n) => t('strength.times', { n: new Intl.NumberFormat(lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(n) })
const filtered = () => !!(IDEAS.q.trim() || IDEAS.source || (IDEAS.status && ideasView() !== 'board'))

// ---------- reading ----------
const askIdeas = (status, offset, more = {}) => call('ideas.list', { channel: IDEAS.channel, q: IDEAS.q.trim(), status, source: IDEAS.source, sort: ideasSort(), limit: IDEA_PAGE, offset, ...more })
/** As many as the person had already scrolled to, so that a change elsewhere does not shorten the list. */
async function readIdeas(status, want = IDEA_PAGE, more = {}) {
  let got = await askIdeas(status, 0, more)
  const rows = [...got.rows]
  while (got.more && got.rows.length && rows.length < want) {
    got = await askIdeas(status, rows.length, more)
    rows.push(...got.rows)
  }
  return { rows, more: got.more, total: got.total, sources: got.sources }
}
async function moreIdeas(key) {
  const list = IDEAS.lists?.[key]
  if (!list?.more || list.busy) return
  list.busy = true
  try {
    const got = await askIdeas(key === 'all' ? IDEAS.status : key, list.rows.length)
    if (IDEAS.lists?.[key] !== list) return
    const had = new Set(list.rows.map((x) => x.id))
    list.rows.push(...got.rows.filter((x) => !had.has(x.id)))
    list.more = got.more && got.rows.length > 0
    await TYPED.composing
    if (R.page === 'ideas') drawIdeas()
  } catch (e) { sayError(e) } finally { list.busy = false }
}
function resetIdeas(channel) { Object.assign(IDEAS, { channel, q: '', status: '', source: '', lists: null }) }
function clearIdeaFilters() { Object.assign(IDEAS, { q: '', status: '', source: '', lists: null }); if (byId('find')) byId('find').value = ''; TYPED.field = null; refresh() }
function filterIdeas(change) { Object.assign(IDEAS, change, { lists: null }); byId('place').scrollTop = 0; refresh() }

PAGES.ideas = {
  async load(r) {
    const channel = S.channel?.id ?? null
    if (channel !== IDEAS.channel) resetIdeas(channel)
    const keys = ideasView() === 'board' ? BOARD : ['all']
    const nothing = { rows: [], more: false, total: 0, sources: [] }
    const [lists, fresh, idea] = await Promise.all([
      Promise.all(keys.map((k) => (channel ? readIdeas(k === 'all' ? IDEAS.status : k, IDEAS.lists?.[k]?.rows.length) : nothing))),
      channel ? call('ideas.list', { channel, q: '', status: 'new', source: '', sort: 'added', limit: 1, offset: 0 }) : nothing,
      r.id ? call('idea.get', { id: r.id }).catch((e) => { if (/error\.gone/.test(e.message)) return null; throw e }) : null,
    ])
    return () => {
      IDEAS.lists = Object.fromEntries(keys.map((k, n) => [k, lists[n]]))
      IDEAS.sources = lists[0].sources
      IDEAS.fresh = { count: fresh.total, top: fresh.rows[0]?.id ?? 0 }
      drawIdeas()
      syncPanel(r.id, idea)
    }
  },
  async leave() {
    if (!panelOpen()) return true
    if (!(await leavePanel())) return false
    dropPanel()
    return true
  },
}

// ---------- drawing ----------
const DECK_ART = '<svg width="54" height="44" viewBox="0 0 54 44"><g fill="#fff"><rect x="6" y="8" width="26" height="32" rx="4" opacity=".4" transform="rotate(-12 19 24)"/><rect x="14" y="5" width="26" height="33" rx="4" opacity=".65" transform="rotate(-2 27 21)"/><rect x="23" y="4" width="26" height="34" rx="4" transform="rotate(9 36 21)"/></g><path d="m31 21 5 5 8-10" fill="none" stroke="#c23b00" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" transform="rotate(9 36 21)"/></svg>'
const START_ART = '<svg width="168" height="112" viewBox="0 0 168 112" fill="none"><rect x="58" y="14" width="74" height="92" rx="8" fill="var(--panel)" stroke="var(--line)" stroke-width="2"/><path d="M70 34h38M70 46h50M70 58h44M70 70h30" stroke="var(--away-bar)" stroke-width="4" stroke-linecap="round"/><path d="M54 78h84" stroke="var(--act)" stroke-width="3" stroke-dasharray="2 7" stroke-linecap="round"/><path d="M36 22a20 20 0 0 1 11 36c-2 2-3 4-3 7H28c0-3-1-5-3-7a20 20 0 0 1 11-36Z" fill="var(--keep-soft)" stroke="var(--keep-bar)" stroke-width="3"/><path d="M29 72h14M31 79h10" stroke="var(--keep-bar)" stroke-width="3" stroke-linecap="round"/><path d="M36 4v8M10 20l6 4M62 20l-6 4" stroke="var(--keep-bar)" stroke-width="3" stroke-linecap="round"/></svg>'
const WRITE_ART = '<svg width="72" height="60" viewBox="0 0 72 60" fill="none"><rect x="16" y="4" width="42" height="52" rx="6" fill="var(--made-soft)" stroke="var(--made-bar)" stroke-width="2.5"/><path d="M25 18h24M25 27h18M25 36h22" stroke="var(--made-bar)" stroke-width="3" stroke-linecap="round"/><path d="m44 50 16-18 6 5-16 18-8 2z" fill="var(--act)"/></svg>'

const makingHere = () => MAKING?.args.channel === IDEAS.channel && MAKING
function drawIdeas() {
  const lists = IDEAS.lists
  const board = ideasView() === 'board'
  const none = Object.values(lists).every((l) => !l.rows.length) && !makingHere()
  const never = !S.channel?.ideas
  const failed = FAILED && !FAILED.job.quiet && (FAILED.job.args.channel ?? null) === IDEAS.channel && FAILED
  drawAround(() => {
    put('place', h('div', { class: 'page' + (board && !none ? ' boarded' : '') },
      sampleBand(),
      h('div', { class: 'top' }, menuButton(), h('h1', { class: 'gap' }, t('ideas.title')),
        btn(t('common.add'), () => openAdd(), '', { icon: 'plus', id: 'add' }),
        btn(t('ideas.make'), () => openMake(), none && never ? '' : 'main', { icon: 'sparkles', id: 'make', busy: !!MAKING })),
      failed && h('div', { class: 'note err', role: 'alert' }, svg('triangle-alert'), h('span', {}, failed.text), btn(t('common.retry'), () => startMaking(failed.job), 'small'), icoBtn('x', t('common.close'), () => { FAILED = null; drawIdeas() })),
      deckBand(),
      !(none && never) && ideaTools(board),
      none ? (filtered() ? noIdeaMatch() : startIdeas()) : board ? ideaBoard() : ideasView() === 'table' ? ideaTable() : ideaGrid()))
  })
  document.querySelectorAll('#place .morebtn').forEach((b) => MORE_SEEN.observe(b))
}
const MORE_SEEN = new IntersectionObserver((all) => { for (const x of all) if (x.isIntersecting && x.target.isConnected) moreIdeas(x.target.dataset.list) })
const moreButton = (key) => {
  const l = IDEAS.lists[key]
  return l.more && btn(t('common.show_more', { n: Math.min(IDEA_PAGE, Math.max(1, l.total - l.rows.length)) }), () => moreIdeas(key), 'quiet morebtn', { 'data-list': key })
}

function deckBand() {
  const { count, top } = IDEAS.fresh
  if (count < 3 || top <= (IDEAS.hidden ?? S.prefs.deck_hidden ?? 0)) return null
  return h('div', { class: 'deck' }, art(DECK_ART), h('div', { class: 'gap' }, h('b', {}, t('ideas.deck')), h('p', {}, t('ideas.deck_left', { n: count }))),
    btn(t('ideas.deck_start'), () => go('swipe'), '', { icon: 'arrow-right', id: 'deck-start' }),
    icoBtn('x', t('ideas.deck_hide'), () => { IDEAS.hidden = top; keepPref('deck_hidden', top); drawIdeas(); byId('find')?.focus() }))
}
let findTimer
function ideaTools(board) {
  const sources = Object.keys(IDEA_SOURCES).filter((x) => IDEAS.source === x || IDEAS.sources.includes(x))
  return [
    h('div', { class: 'tools' },
      h('label', { class: 'find' }, svg('search'), h('input', { id: 'find', type: 'search', 'aria-label': t('ideas.find'), placeholder: t('ideas.find'), value: IDEAS.q, oninput: (e) => {
        const q = e.target.value
        clearTimeout(findTimer)
        if (q !== IDEAS.q) findTimer = setTimeout(() => filterIdeas({ q }), 200)
      } })),
      !board && pick(t('ideas.status'), IDEAS.status, [['', t('ideas.all_status')], ...STATUS.map((s) => [s, t(`status.${s}`)])], (status) => filterIdeas({ status }), { id: 'filter-status' }),
      pick(t('ideas.sort'), ideasSort(), SORTS.map((s) => [s, t(`ideas.sort_${s}`)]), sortIdeas, { id: 'sort' }),
      h('div', { class: 'seg', role: 'group', 'aria-label': t('ideas.view') }, VIEWS.map(([v, icon]) => h('button', { type: 'button', id: `view-${v}`, 'aria-pressed': ideasView() === v, 'aria-label': t(`ideas.${v}`), title: t(`ideas.${v}`), onclick: () => { IDEAS.view = v; keepPref('ideas_view', v); filterIdeas({}) } }, svg(icon))))),
    sources.length > 1 && h('div', { class: 'chips', role: 'group', 'aria-label': t('ideas.col_source') }, ['', ...sources].map((s) => h('button', { class: 'chip', type: 'button', 'aria-pressed': IDEAS.source === s, onclick: () => filterIdeas({ source: s }) }, t(s ? `source.${s}` : 'ideas.all_sources')))),
  ]
}
function sortIdeas(sort) { IDEAS.sort = sort; keepPref('ideas_sort', sort); filterIdeas({}) }

const noIdeaMatch = () => h('div', { class: 'start' }, h('h2', {}, t('ideas.no_match')), btn(t('ideas.clear_filters'), clearIdeaFilters))
function startIdeas() {
  const input = h('input', { id: 'first-title', maxlength: 255, 'aria-label': t('add.idea_title'), placeholder: t('ideas.empty_example'), value: ADD.hand.title.split('\n')[0], oninput: () => { ADD.hand.title = input.value; add.disabled = !input.value.trim() } })
  const add = btn(t('common.add'), null, 'main big', { id: 'first-add', type: 'submit', disabled: !input.value.trim() })
  return h('div', { class: 'start' }, art(START_ART), h('h2', {}, t('ideas.empty_title')),
    h('form', { class: 'row', onsubmit: (e) => { e.preventDefault(); if (input.value.trim() && !add.disabled) { add.disabled = true; addTitles([{ title: input.value.trim() }]).then((ok) => { if (!ok) add.disabled = false }) } } }, input, add),
    h('div', { class: 'line' }, btn(t('ideas.empty_ai'), () => openMake(), '', { icon: 'sparkles', busy: !!MAKING }), !S.sample && btn(t('sample.load'), loadSample, 'quiet', { id: 'load-sample' })))
}

const waitCards = () => makingHere() && (!IDEAS.status || IDEAS.status === 'new' || ideasView() === 'board') ? Array.from({ length: MAKING.count }, (_, n) => h('article', { class: 'idea wait', role: n ? null : 'status', 'aria-hidden': n ? 'true' : null, 'aria-label': n ? null : t('common.working') }, ['30%', '92%', '70%', '50%'].map((w, i) => h('div', { class: 'bone' + (i % 3 ? ' tall' : ''), style: `width:${w}` })))) : []
const videoThumb = (from, id, size = 14) => h('span', { class: `thumb ${['', 'b', 'c'][id % 3]}`, 'aria-hidden': 'true' }, svg('play', size), from.thumb && h('img', { src: from.thumb, alt: '', draggable: 'false', onerror: (e) => e.target.remove() }))
const ideaName = (x) => [x.emoji ? `${x.emoji} ` : null, x.title]
const fromLine = (x) => x.from
  ? [videoThumb(x.from, x.id), h('span', { class: 'cut1' }, x.from.title), x.from.times != null && h('strong', { class: 'times num', title: t(`strength.${x.from.strength}`) }, timesText(x.from.times))]
  : [svg(IDEA_SOURCES[x.source] ?? 'lightbulb', 14), h('span', {}, t(`source.${x.source}`))]
const openIdea = (id) => go(`ideas/${id}`)

const ideaGrid = () => [h('div', { class: 'grid' }, waitCards(), IDEAS.lists.all.rows.map(ideaCard)), moreButton('all')]
function ideaCard(x) {
  return h('article', { class: `idea ${x.status}`, 'data-id': x.id },
    h('div', { class: 'bar' }, tag(x.status), h('span', { class: 'gap' }), quickButtons(x)),
    h('button', { class: 'open', type: 'button', onclick: () => openIdea(x.id) }, h('b', { class: 'cut3' }, x.emoji ? null : svg('lightbulb', 17), ideaName(x)), x.angle && h('span', { class: 'hint cut1' }, x.angle)),
    h('div', { class: 'from' }, fromLine(x)))
}
function quickButtons(x) {
  if (x.status === 'scripted') return null
  if (x.status === 'archived') return [icoBtn('undo-2', t('ideas.restore'), () => moveIdea(x, 'restore')), icoBtn('trash-2', t('ideas.delete'), () => deleteIdea(x))]
  const kept = x.status === 'considering'
  return [icoBtn('thumbs-down', t('ideas.put_away'), () => moveIdea(x, 'archived')), icoBtn('thumbs-up', t('ideas.keep'), () => moveIdea(x, kept ? 'new' : 'considering'), { 'aria-pressed': kept, title: t(kept ? 'ideas.unkeep' : 'ideas.keep') })]
}

function ideaTable() {
  const head = (key, sort) => h('th', { scope: 'col', class: `c-${key}`, 'aria-sort': sort ? (ideasSort() === sort ? (sort === 'title' ? 'ascending' : 'descending') : 'none') : null }, sort
    ? h('button', { type: 'button', onclick: () => sortIdeas(ideasSort() === sort ? 'added' : sort) }, t(`ideas.col_${key}`), ideasSort() === sort && svg(sort === 'title' ? 'chevron-up' : 'chevron-down', 14))
    : t(`ideas.col_${key}`))
  return [h('div', { class: 'tablebox', tabindex: 0, role: 'region', 'aria-label': t('ideas.title') }, h('table', { class: 'ideatable' },
    h('thead', {}, h('tr', {}, head('title', 'title'), head('status'), head('source'), head('times', 'times'), head('length'), head('updated', 'updated'))),
    h('tbody', {},
      waitCards().map(() => h('tr', { 'aria-hidden': 'true' }, h('td', { colspan: 6 }, h('div', { class: 'bone', style: 'width:46%' })))),
      IDEAS.lists.all.rows.map((x) => h('tr', { 'data-id': x.id },
        h('td', { class: 'c-title' }, h('button', { class: 'open', type: 'button', title: x.title, onclick: () => openIdea(x.id) }, h('span', { class: 'mark', 'aria-hidden': 'true' }, x.emoji || svg('lightbulb', 15)), h('b', { class: 'cut2' }, x.title))),
        h('td', {}, statusButton(x)),
        h('td', { class: 'soft' }, t(`source.${x.source}`)),
        h('td', { class: 'num c-times' }, x.from?.times != null ? h('strong', {}, timesText(x.from.times)) : h('span', { class: 'soft' }, '–')),
        h('td', { class: 'num' }, x.length_text || h('span', { class: 'soft' }, '–')),
        h('td', { class: 'num soft' }, day(x.updated))))))), moreButton('all')]
}
const statusButton = (x) => h('button', { class: `tag ${x.status}`, type: 'button', 'aria-haspopup': 'menu', 'aria-label': `${t(`status.${x.status}`)}. ${t('ideas.move_to', { title: x.title })}`, onclick: (e) => statusMenu(e.currentTarget, x) }, t(`status.${x.status}`), svg('chevron-down', 12))
function statusMenu(button, x) {
  menuAt(button, [
    ...(x.status === 'scripted' ? BOARD : STATUS).map((s) => [t(`status.${s}`), () => setIdeaStatus(x, s), { icon: x.status === s ? 'check' : 'circle', on: x.status === s }]),
    x.status === 'archived' && [t('ideas.delete'), () => deleteIdea(x), { icon: 'trash-2', danger: true }],
  ])
}

// ---------- the board ----------
function ideaBoard() {
  return h('div', { class: 'boardbox' }, BOARD.map((s) => {
    const l = IDEAS.lists[s]
    const wait = s === 'new' ? waitCards() : []
    return h('section', { class: `column ${s}`, id: `column-${s}`, 'data-status': s, 'aria-label': t(`status.${s}`) },
      h('header', {}, h('h2', {}, t(`status.${s}`)), h('span', { class: 'hint num' }, comma(l.total))),
      h('div', { class: 'stack', id: `stack-${s}` }, wait, l.rows.map(boardCard), !l.rows.length && !wait.length && h('p', { class: 'hint drop' }, t('ideas.board_empty')), moreButton(s)))
  }))
}
const boardCard = (x) => h('article', { class: `idea small ${x.status}`, 'data-id': x.id, onpointerdown: (e) => dragIdea(e, x) },
  h('button', { class: 'open', type: 'button', onclick: () => openIdea(x.id) }, h('b', { class: 'cut3' }, ideaName(x)), x.angle && h('span', { class: 'hint cut2' }, x.angle)),
  h('div', { class: 'line' }, h('span', { class: 'hint gap cut1' }, x.script ? (x.script.stage === 'script' ? x.script.length : t(`scripts.stage_${x.script.stage}`)) : t(`source.${x.source}`)), x.from?.times != null && h('strong', { class: 'times num' }, timesText(x.from.times)), icoBtn('ellipsis', t('ideas.move_to', { title: x.title }), (e) => statusMenu(e.currentTarget, x), { 'aria-haspopup': 'menu' })))
/** The listeners are on the window: the card can be drawn anew while it is held. */
function dragIdea(down, x) {
  if (down.button || down.pointerType === 'touch' || down.target.closest('.icon')) return
  const box = down.currentTarget.getBoundingClientRect()
  const stop = new AbortController()
  const on = (name, work, more) => addEventListener(name, work, { signal: stop.signal, ...more })
  let ghost = null, over = null
  const at = (e) => document.elementFromPoint(e.clientX, e.clientY)?.closest('.column')
  const end = () => {
    stop.abort()
    ghost?.remove()
    document.body.classList.remove('dragging')
    document.querySelectorAll('.column.over, .idea.held').forEach((el) => el.classList.remove('over', 'held'))
  }
  on('pointermove', (e) => {
    const dx = e.clientX - down.clientX, dy = e.clientY - down.clientY
    if (!ghost) {
      if (Math.hypot(dx, dy) < 6) return
      const card = document.querySelector(`.boardbox [data-id="${x.id}"]`)
      if (!card) return end()
      ghost = card.cloneNode(true)
      ghost.removeAttribute('data-id')
      ghost.inert = true
      ghost.classList.add('ghost')
      ghost.style.cssText = `left:${box.left}px;top:${box.top}px;width:${box.width}px;height:${box.height}px`
      byId('over').append(ghost)
      document.body.classList.add('dragging')
      getSelection()?.removeAllRanges()
    }
    document.querySelector(`.boardbox [data-id="${x.id}"]`)?.classList.add('held')
    ghost.style.transform = `translate(${dx}px, ${dy}px) rotate(1.5deg)`
    const now = at(e)
    if (now !== over) { over?.classList.remove('over'); over = now; over?.classList.add('over') }
    const wide = document.querySelector('.boardbox'), r = wide.getBoundingClientRect()
    if (e.clientX > r.right - 32) wide.scrollLeft += 12
    if (e.clientX < r.left + 32) wide.scrollLeft -= 12
  })
  on('pointerup', (e) => {
    const to = ghost && at(e)?.dataset.status
    if (ghost) {
      const quiet = (c) => { c.preventDefault(); c.stopPropagation() }
      addEventListener('click', quiet, { capture: true, once: true })
      setTimeout(() => removeEventListener('click', quiet, true))
    }
    end()
    if (to && to !== x.status) setIdeaStatus(x, to)
  })
  on('pointercancel', end)
  on('blur', end)
  on('keydown', (e) => { if (e.key === 'Escape' && ghost) { e.preventDefault(); e.stopImmediatePropagation(); end() } }, { capture: true })
}

// ---------- changing one ----------
const MOVED = { new: 'ideas.unkept', considering: 'ideas.kept', archived: 'ideas.away', restore: 'ideas.restored' }
const changing = new Set()
/** Reads again and puts the focus on what took the place of a card that is gone. */
async function afterIdea(id) {
  const spot = [...document.querySelectorAll('#place [data-id]')].findIndex((el) => el.dataset.id === String(id))
  const inside = document.activeElement?.closest(`#place [data-id="${id}"]`) || document.activeElement === document.body
  await refresh()
  if (!inside || document.activeElement !== document.body || LAYERS.length || spot < 0) return
  const all = document.querySelectorAll('#place [data-id] .open')
  ;(all[Math.min(spot, all.length - 1)] ?? byId('find') ?? byId('first-title'))?.focus({ preventScroll: true })
}
async function moveIdea(x, to) {
  if (changing.has(x.id)) return
  changing.add(x.id)
  try {
    const { moved } = await call('idea.move', { ids: [x.id], to })
    const undo = async () => { try { await call('idea.move', { ids: [x.id], to: moved[0].was }) } catch (e) { sayError(e) } refresh() }
    if (moved.length) say(t(MOVED[to]), { act: [t('common.undo'), undo] })
    else say(t('error.gone'), { error: true })
  } catch (e) { sayError(e) } finally { changing.delete(x.id) }
  await afterIdea(x.id)
}
async function setIdeaStatus(x, to) {
  if (to === x.status) return
  if (to === 'scripted') return startScript(x, { ask: true })
  if (x.status !== 'scripted') return moveIdea(x, to)
  if (!x.script || !(await confirmAsk(t('ideas.back_title'), t('ideas.back_body', { title: x.script.title, n: x.script.versions }), t('common.delete'), true))) return
  try {
    await call('script.delete', { id: x.script.id })
    if (to !== 'considering') await call('idea.move', { ids: [x.id], to })
    say(t('scripts.deleted'))
  } catch (e) { sayError(e) }
  await afterIdea(x.id)
}
async function deleteIdea(x) {
  if (!(await confirmAsk(t('ideas.delete_title'), t('ideas.delete_body', { title: x.title }), t('ideas.delete'), true))) return
  try {
    await call('idea.delete', { id: x.id })
    say(t('ideas.deleted'))
    if (panelOpen() && PANEL.id === x.id) { dropPanel(); R = first(); await show({ instead: true }) }
  } catch (e) { sayError(e) }
  await afterIdea(x.id)
}

// ---------- one idea ----------
/** { id, layer, k, word, step, gone, naming } while it is open. */
let PANEL = null
/** What was asked of the AI for an idea stays when the panel is closed meanwhile: id → { titles, titling, failed, topic, turning, turned, open } */
const ASKED = new Map()
const askedOf = (id) => ASKED.get(id) ?? ASKED.set(id, { topic: '' }).get(id)
const panelOpen = () => !!PANEL && LAYERS.includes(PANEL.layer)

function syncPanel(id, idea) {
  if (!id) return dropPanel()
  if (!panelOpen() || PANEL.id !== id) { dropPanel(); return showPanel(id, idea) }
  if (!idea) PANEL.gone = true
  else if (PANEL.k && idea.rev >= PANEL.k.row.rev) PANEL.k.take(idea)
  drawPanel()
}
function showPanel(id, idea) {
  const p = { id, step: 1, gone: !idea, naming: false }
  p.word = saveWord(() => p.k.flush())
  p.k = idea && keeper('idea.save', idea, { told: (state) => {
    p.word.show(state)
    if (state === 'gone') p.gone = true
    if ((state === 'gone' || state === 'clash') && PANEL === p) drawPanel()
  } })
  PANEL = p
  p.layer = open((l) => { p.layer = l; return panelBody(p) }, {
    cls: 'panel', label: idea?.title ?? t('idea.gone'), leave: leavePanel,
    closed() {
      if (PANEL !== p) return
      PANEL = null
      if (R.page !== 'ideas') return
      R = first()
      show().then(() => { if (!LAYERS.length && document.activeElement === document.body) (document.querySelector(`#place [data-id="${id}"] .open`) ?? byId('add'))?.focus({ preventScroll: true }) })
    },
  })
}
async function leavePanel() {
  const p = PANEL
  if (p.gone || !p.k) return true
  const kept = await p.k.flush()
  if (Object.keys(p.k.clashes).length) { p.step = 1; await drawPanel(); p.layer.box.querySelector('.note[role="alert"]')?.scrollIntoView({ block: 'center' }); return false }
  return kept
}
/** Takes the panel away without going anywhere. */
function dropPanel() {
  const p = PANEL
  PANEL = null
  p?.layer.close(true)
}
async function drawPanel() {
  await TYPED.composing
  if (panelOpen()) PANEL.layer.draw()
}

function panelBody(p) {
  const { k } = p
  const close = icoBtn('x', t('common.close'), () => p.layer.close())
  if (p.gone) {
    return [h('header', {}, h('div', { class: 'line' }, h('h2', { class: 'gap cut2' }, k?.value('title') ?? t('ideas.title')), close)),
      h('div', { class: 'body' }, h('div', { class: 'note', role: 'alert' }, svg('triangle-alert'), h('span', {}, t('idea.gone')),
        k?.dirty() && btn(t('clash.copy_mine'), () => copyText(['title', 'topic', 'angle', 'notes'].map((n) => k.value(n)).filter(Boolean).join('\n\n')), 'small', { icon: 'copy' }),
        btn(t('idea.to_list'), () => p.layer.close(true), 'small')))]
  }
  const x = k.row
  const step = (n, name) => h('button', { type: 'button', role: 'tab', id: `step-${name}`, 'aria-selected': p.step === n, 'aria-controls': 'idea-body', onclick: () => { p.step = n; p.layer.draw(); byId('idea-body').scrollTop = 0 } }, h('i', {}, n), t(`idea.step_${name}`))
  return [
    h('header', {},
      h('div', { class: 'line top-line' }, panelName(p), p.word.box, close),
      clashOf(k, 'title', drawPanel),
      h('div', { class: 'line' }, h('div', { class: 'steps', role: 'tablist' }, step(1, 'idea'), step(2, 'script')), h('span', { class: 'gap' }),
        pick(t('ideas.status'), x.status, (x.status === 'scripted' ? ['scripted'] : STATUS.filter((s) => s !== 'scripted')).map((s) => [s, t(`status.${s}`)]), (to) => setIdeaStatus(x, to), { id: 'idea-status', class: 'status', disabled: x.status === 'scripted', title: x.status === 'scripted' ? t('idea.scripted_note') : null }))),
    h('div', { class: 'body', id: 'idea-body', role: 'tabpanel', 'aria-labelledby': p.step === 1 ? 'step-idea' : 'step-script' }, p.step === 1 ? ideaStep(p) : scriptStep(p)),
  ]
}
function panelName(p) {
  const { k } = p
  if (!p.naming) return h('button', { class: 'name', type: 'button', id: 'idea-title', title: k.value('title'), 'aria-label': t('desk.rename', { title: k.value('title') }), onclick: () => { p.naming = true; p.layer.draw(); byId('idea-name').focus(); byId('idea-name').select() } }, h('span', { class: 'cut2' }, k.value('title')))
  const done = (keep) => {
    if (!p.naming) return
    p.naming = false
    const title = input.value.trim()
    if (keep && title) k.set('title', title, { now: true })
    const back = document.activeElement === input
    p.layer.draw()
    if (back) byId('idea-title')?.focus()
  }
  const input = h('input', { class: 'name', id: 'idea-name', maxlength: 255, 'aria-label': t('idea.title'), value: k.value('title'), onblur: () => { if (input.isConnected) done(true) }, onkeydown: (e) => {
    if (inLetter(e) || (e.key !== 'Enter' && e.key !== 'Escape')) return
    e.preventDefault()
    e.stopPropagation()
    done(e.key === 'Enter')
  } })
  return input
}
function ideaArea(k, name, rows, max) {
  return h('div', { class: 'grouped' }, field(t(`idea.${name}`), h('textarea', { id: `idea-${name}`, rows, maxlength: max, value: k.value(name), oninput: (e) => k.set(name, e.target.value), onblur: () => k.flush() })), clashOf(k, name, drawPanel))
}
const oneEmoji = (text) => [...new Intl.Segmenter(lang, { granularity: 'grapheme' }).segment(text.trim())].at(-1)?.segment ?? ''
function ideaStep(p) {
  const { k } = p, x = k.row, a = askedOf(p.id)
  return [
    x.status === 'archived' && h('div', { class: 'line' }, btn(t('ideas.restore'), () => moveIdea(x, 'restore'), 'small', { icon: 'undo-2' }), btn(t('ideas.delete'), () => deleteIdea(x), 'small danger', { icon: 'trash-2' })),
    h('section', { class: 'grouped' },
      h('div', { class: 'line' }, h('h2', { class: 'gap' }, t('idea.titles')),
        btn(t('idea.retopic'), () => { a.open = !a.open; drawPanel().then(() => byId('new-topic')?.focus()) }, 'small', { icon: 'refresh-cw', id: 'retopic', 'aria-expanded': !!a.open }),
        btn(t('idea.make_titles'), () => askTitles(p), 'small', { icon: 'sparkles', id: 'make-titles', busy: !!a.titling })),
      h('p', { class: 'hint' }, t('common.sent')),
      a.open && retopicBox(p, a),
      a.failed && h('div', { class: 'note err', role: 'alert' }, svg('triangle-alert'), h('span', {}, a.failed), btn(t('common.retry'), () => askTitles(p), 'small')),
      a.titling ? h('div', { class: 'titles', role: 'status', 'aria-label': t('common.working') }, [62, 48, 70, 54, 66].map((w) => h('div', {}, h('span', { class: 'bone', style: `width:${w}%` })))) : a.titles && titleRows(k, a.titles)),
    ideaArea(k, 'topic', 3, 5000),
    ideaArea(k, 'angle', 2, 1000),
    ideaArea(k, 'notes', 2, 2000),
    h('div', { class: 'pair' },
      h('div', { class: 'grouped' }, h('div', { class: 'field' }, h('span', { class: 'fieldname' }, t('idea.length')), lengthPick(k.value('length'), shortTemplate(x.template), (seconds) => { k.set('length', seconds, { now: true }) }, { none: true, id: 'idea-length' })), clashOf(k, 'length', drawPanel, (s) => (s ? lengthText(s) : ''))),
      h('div', { class: 'grouped' }, field(t('idea.emoji'), h('input', { id: 'idea-emoji', value: k.value('emoji'), onchange: (e) => { e.target.value = oneEmoji(e.target.value); k.set('emoji', e.target.value, { now: true }) } })), clashOf(k, 'emoji', drawPanel))),
    x.from && borrowed(x),
  ]
}
/** The server writes lengths; the ones it offers to choose from are in `S.lengths`. */
const lengthText = (seconds) => [...S.lengths.long, ...S.lengths.short].find((l) => l.seconds === seconds)?.time ?? (seconds % 60 ? t('time.ms', { m: Math.floor(seconds / 60), s: seconds % 60 }) : t('time.m', { m: seconds / 60 }))
function titleRows(k, titles) {
  const now = k.value('title')
  return h('div', { class: 'titles' }, titles.map(({ way, title }) => h('div', { class: title === now ? 'used' : '' }, h('b', {}, title), h('span', { class: 'hint' }, t(`way.${way}`)),
    title === now ? h('span', { class: 'usedword' }, svg('check'), t('idea.used_title')) : btn(t('idea.use_title'), () => swapFields(k, { title }), 'small quiet', { 'aria-label': `${t('idea.use_title')}: ${title}` }),
    icoBtn('copy', `${t('common.copy')}: ${title}`, () => copyText(title), { title: t('common.copy') }))))
}
function swapFields(k, set) {
  const was = Object.fromEntries(Object.keys(set).map((n) => [n, k.value(n)]))
  const give = (values) => { for (const [n, v] of Object.entries(values)) k.set(n, v, { now: true }); drawPanel() }
  give(set)
  say(t('idea.swapped'), { act: [t('common.undo'), () => give(was)] })
}
async function askTitles(p) {
  const a = askedOf(p.id)
  if (a.titling) return
  Object.assign(a, { titling: true, failed: null })
  drawPanel()
  try { await p.k.flush(); a.titles = (await call('idea.titles', { id: p.id })).titles } catch (e) { a.failed = errorText(e) } finally { a.titling = false }
  drawPanel()
}
function retopicBox(p, a) {
  const { k } = p
  const shut = () => { Object.assign(a, { open: false, turned: null, topic: '', turnFailed: null }); drawPanel().then(() => byId('retopic')?.focus()) }
  const send = async (e) => {
    e?.preventDefault()
    if (a.turning || !a.topic.trim()) return
    Object.assign(a, { turning: true, turned: null, turnFailed: null })
    drawPanel()
    try { await k.flush(); a.turned = await call('idea.retopic', { id: p.id, topic: a.topic.trim() }) } catch (err) { a.turnFailed = errorText(err) } finally { a.turning = false }
    drawPanel()
  }
  const side = (name, v) => h('div', {}, h('b', {}, t(name)), h('strong', {}, v.title), v.topic && h('p', {}, v.topic), v.angle && h('p', { class: 'soft' }, v.angle))
  const go = btn(t('idea.retopic'), null, a.turned ? '' : 'main', { type: 'submit', busy: !!a.turning, disabled: !a.topic.trim() })
  return h('div', { class: 'turn' },
    h('form', { class: 'line', onsubmit: send }, h('input', { id: 'new-topic', class: 'gap', maxlength: 500, 'aria-label': t('idea.new_topic'), placeholder: t('idea.new_topic'), value: a.topic, oninput: (e) => { a.topic = e.target.value; go.disabled = a.turning || !a.topic.trim() } }), go, icoBtn('x', t('common.cancel'), shut)),
    h('p', { class: 'hint' }, t('idea.retopic_hint')),
    a.turnFailed && h('p', { class: 'bad', role: 'alert' }, a.turnFailed),
    a.turned && [
      h('div', { class: 'ba' }, side('idea.before', { title: k.value('title'), topic: k.value('topic'), angle: k.value('angle') }), side('idea.after', a.turned)),
      h('div', { class: 'line' }, h('span', { class: 'gap' }),
        btn(t('idea.as_new'), async () => {
          const { title, topic, angle } = a.turned
          try { await call('idea.add', { channel: k.row.channel, ideas: [{ title, topic, angle, emoji: k.row.emoji }] }); shut(); say(t('idea.made_as_new')); refresh() } catch (e) { sayError(e) }
        }, '', { icon: 'plus' }),
        btn(t('idea.swap'), () => { const { title, topic, angle } = a.turned; swapFields(k, { title, topic, angle }); shut() }, 'main', { icon: 'check', id: 'retopic-swap' })),
    ])
}
function borrowed(x) {
  const f = x.from
  const inside = [videoThumb(f, x.id, 18), h('span', { class: 'gap' }, h('b', { class: 'cut2' }, f.title), h('span', { class: 'hint cut1' }, [f.channel, f.views != null ? t('idea.views', { n: f.views }) : t('idea.no_views')].filter(Boolean).join(' · '))),
    f.times != null && h('span', { class: 'strong' }, h('b', { class: 'times num' }, timesText(f.times)), h('span', { class: 'hint' }, t(`strength.${f.strength}`))), f.url && svg('external-link', 14)]
  return h('div', { class: 'field' }, h('span', { class: 'fieldname' }, t('idea.from')),
    f.url ? h('button', { class: 'borrow', type: 'button', 'aria-label': t('idea.open_video', { title: f.title }), onclick: () => openUrl(f.url) }, inside) : h('div', { class: 'borrow' }, inside),
    f.times != null && h('p', { class: 'hint' }, t('strength.about')))
}
function scriptStep(p) {
  const x = p.k.row, s = x.script
  if (s) {
    return h('div', { class: 'make' }, art(WRITE_ART), h('h2', { class: 'cut3' }, s.title), h('p', { class: 'soft' }, t(`scripts.stage_${s.stage}`), ' · ', t('scripts.length', { now: s.length, target: t('count.target', { time: s.target }) })),
      btn(t('idea.open_script'), () => go(`scripts/${s.id}`), 'main big', { icon: 'scroll-text', id: 'write' }), h('p', { class: 'path plain' }, t('idea.scripted_note')))
  }
  return h('div', { class: 'make' }, art(WRITE_ART), h('h2', {}, t('idea.make_script')), h('p', { class: 'soft' }, t('idea.carry_over')),
    btn(t('idea.write'), async () => { if (await leavePanel()) startScript(p.k.row, { ask: false }) }, 'main big', { icon: 'scroll-text', id: 'write', busy: STARTING }),
    h('div', { class: 'path' }, h('span', {}, t('idea.path_questions')), svg('arrow-right', 14), h('span', {}, t('idea.path_outline')), svg('arrow-right', 14), h('span', {}, t('idea.path_script'))))
}
