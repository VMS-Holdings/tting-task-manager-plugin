// The list of the day, the earlier articles, their filters, and the shorts.
const NO_FILTER = { scope: 'today', topic: null, read: '', bucket: '', genre: '', source: '', tag: '', added: false, short: false, q: '' }
const BUCKETS = ['fresh', 'usual', 'deep']
const SCOPES = ['today', 'earlier', 'saved']
const READS = ['unopened', 'opened', 'finished']
const PAGE = 60
let F = { ...NO_FILTER }
/** Articles that left the list. Read when they are asked for. */
let A = null
let shownRows = PAGE
const wide = matchMedia('(min-width: 1000px)')

// ---------- pictures ----------
const hash = (s) => [...s].reduce((a, c) => (a * 31 + c.codePointAt(0)) >>> 0, 7)
const noIcon = new Set()
const noImage = new Set()
/** The first letter of a source, with the icon of its site over it when there is one. */
function logo(name, url, cls = '') {
  const box = h('span', { class: `logo ${cls}`, 'aria-hidden': 'true' }, ([...(name || '?')][0] ?? '?').toUpperCase())
  let origin = ''
  try { ({ origin } = new URL(url)) } catch { return box }
  if (!origin.startsWith('https:') || noIcon.has(origin)) return box
  box.append(h('img', { src: `${origin}/favicon.ico`, alt: '', loading: 'lazy', referrerpolicy: 'no-referrer', onload: () => box.classList.add('has'), onerror: (e) => { noIcon.add(origin); e.target.remove() } }))
  return box
}
/** The picture of the post, or its title on the color of its source. */
function cover(i, cls = '') {
  const own = () => h('div', { class: `cover own c${hash(i.source || i.site || '') % 5} ${cls}`, 'aria-hidden': 'true' }, h('span', {}, i.title))
  if (!i.image || noImage.has(i.image)) return own()
  const box = h('div', { class: `cover ${cls}`, 'aria-hidden': 'true' })
  box.append(h('img', { src: i.image, alt: '', loading: 'lazy', referrerpolicy: 'no-referrer', onerror: () => { noImage.add(i.image); box.replaceWith(own()) } }))
  return box
}

// ---------- what a card says ----------
const topicName = (id) => (id && S.topics.find((x) => x.id === id)?.name) || t('topic.other')
const published = (i) => i.published_at || i.fetched_at
const isToday = (i) => !!published(i) && dayOf(published(i)) === S.today
/** The day the newest articles came on the list, when others were there before them. */
let lastCame = null
function seeWhatCame(items) {
  const days = [...new Set(items.map((i) => i.listed_on).filter(Boolean))].sort()
  lastCame = days.length > 1 ? days.at(-1) : null
}
const isAdded = (i) => i.listed && !!lastCame && i.listed_on === lastCame
const dayTag = (i) => (isAdded(i) ? h('span', { class: 'tag added' }, t('card.added')) : isToday(i) && h('span', { class: 'tag today' }, t('card.today')))
const readText = (i) => (i.finished ? t('seen.all') : i.opened ? (i.progress >= 5 ? percent(i.progress, 100) : t('seen.yes')) : t('seen.no'))
const readIcon = (i) => (i.finished ? 'done' : 'eye')
const bucketTag = (b) => (b === 'fresh' || b === 'deep') && h('span', { class: `tag ${b}` }, svg(b, 12), t(`bucket.${b}`))
/** Where a card stands when it cannot be read yet. */
function standing(i) {
  if (i.making) return h('span', { class: 'standing' }, spin(), t('state.making'))
  if (i.status === 'queued' || i.status === 'working') return h('span', { class: 'standing' }, svg('clock', 14), t('state.queued'))
  if (i.status === 'failed') return h('span', { class: 'standing bad' }, svg('warn', 14), t('state.failed'))
  return null
}
const facts = (i) => h('span', { class: 'facts num' },
  h('span', { class: i.opened ? 'did' : '' }, svg(readIcon(i), 14), readText(i)),
  i.minutes > 0 && h('span', { title: t('card.minutes') }, svg('clock', 14), unit(i.minutes, 'minute')),
  i.short_ms > 0 && h('span', { title: t('card.short') }, svg('short', 14), clock(i.short_ms)),
  i.saved && h('span', { title: t('card.saved'), class: 'did' }, svg('save', 14), h('span', { class: 'away' }, t('card.saved'))))
const genreTags = (i) => i.genres.map((x) => h('button', { type: 'button', class: 'tag genre', title: t('filter.genre'), onclick: () => setFilter({ genre: x }) }, t(`genre.${x}`)))
const tagRow = (i) => i.genres.length + i.tags.length > 0 && h('div', { class: 'tags' }, genreTags(i), i.tags.map((x) => h('button', { type: 'button', onclick: () => setFilter({ tag: x }) }, `#${x}`)))
/** The name of the blog as its feed gives it, or its address when the source is gone. */
const blogOf = (i) => S.sources.find((s) => s.id === i.source)?.title || i.site
/** It lies over the button that fills the card, so that pointing at it shows the whole of a name that is cut. A press goes to the button. */
const blogName = (i) => h('span', { class: 'name', title: blogOf(i), onclick: (e) => e.target.closest('article').querySelector('.hit').click() }, blogOf(i))
const opens = (i, ...inside) => h('button', { type: 'button', class: 'hit', id: `open-${i.id}`, onclick: () => openArticle(i.id) }, ...inside)

const made = new Map()
/** A card is drawn again only when something on it changed. */
function once(kind, i, draw, n = 0) {
  const key = `${kind} ${i.id}`
  const of = JSON.stringify([i, n, blogOf(i), topicName(i.topic), isAdded(i), S.today, lang])
  if (made.get(key)?.of !== of) made.set(key, { of, node: draw() })
  const { node } = made.get(key)
  watchCard(node)
  return node
}
const card = (i) => once('card', i, () => h('article', { class: 'card', 'data-id': i.id },
  cover(i),
  h('div', { class: 'in' },
    h('div', { class: 'from' }, logo(blogOf(i), i.url),
      h('div', { class: 'who' }, blogName(i), h('span', { class: 'when' }, date(published(i)), dayTag(i))),
      h('span', { class: 'tag topic' }, topicName(i.topic))),
    h('h3', {}, opens(i, i.title)),
    h('p', { class: 'summary' }, i.summary.join(' ')),
    tagRow(i),
    h('div', { class: 'foot' }, bucketTag(i.bucket), h('span', { class: 'gap' }), standing(i) ?? facts(i)))))
const row = (i, n) => once('row', i, () => h('article', { class: 'line', 'data-id': i.id },
  h('span', { class: 'rank num' }, n),
  h('div', { class: 'in' },
    h('div', { class: 'from' }, logo(blogOf(i), i.url), blogName(i), h('span', { class: 'when' }, date(published(i))), dayTag(i), h('span', { class: 'tag topic' }, topicName(i.topic)), bucketTag(i.bucket)),
    h('h3', {}, opens(i, i.title)),
    h('p', { class: 'summary' }, i.summary.join(' ')),
    h('div', { class: 'foot' }, tagRow(i), h('span', { class: 'gap' }), standing(i) ?? facts(i))),
  cover(i, 'small')), n)

// ---------- filters ----------
const pool = () => (F.scope === 'today' ? S.items : !A ? [] : F.scope === 'earlier' ? A.items : [...S.items, ...A.items].filter((i) => i.saved))
const readAs = { unopened: (i) => !i.opened, opened: (i) => i.opened, finished: (i) => i.finished }
function matches(i) {
  if (F.topic !== null && i.topic !== F.topic) return false
  if (F.read && !readAs[F.read](i)) return false
  if (F.bucket && i.bucket !== F.bucket) return false
  if (F.genre && !i.genres.includes(F.genre)) return false
  if (F.source && (i.source || i.site) !== F.source) return false
  if (F.tag && !i.tags.includes(F.tag)) return false
  if (F.short && !i.short_ms) return false
  if (F.added && !isAdded(i)) return false
  const words = F.q.trim().toLowerCase().split(/\s+/).filter(Boolean)
  const text = words.length ? [i.title, i.site, blogOf(i), ...i.summary, ...i.genres.map((x) => t(`genre.${x}`)), ...i.tags].join(' ').toLowerCase() : ''
  return words.every((w) => text.includes(w))
}
function setFilter(change) {
  F = { ...F, ...change }
  shownRows = PAGE
  if (U.tab !== 'articles' || D) return go('articles')
  drawArticles()
}
function clearFilters() {
  F = { ...NO_FILTER }
  box.value = ''
  shownRows = PAGE
  drawArticles()
}
/** The reading that is on its way: one is enough. */
let coming = null
const loadEarlier = () => { coming ??= readEarlier().finally(() => { coming = null }) }
async function readEarlier() {
  let got
  try { got = await call('archive') } catch (e) {
    if (A?.items.length) sayError(e)
    got = A?.items.length ? A : { items: [], total: 0, failed: errorText(e) }
  }
  A = got
  await released()
  A.of = `${S.earlier} ${S.saved}`
  if (U.tab === 'articles' && !D) drawArticles()
}
const listGoal = () => BUCKETS.reduce((a, b) => a + S.goals[b], 0)
const countOf = (items, key) => items.reduce((m, i) => { for (const k of [key(i)].flat()) m.set(k, (m.get(k) ?? 0) + 1); return m }, new Map())
const most = (counts) => [...counts].sort((a, b) => b[1] - a[1] || String(a[0]).localeCompare(String(b[0]), lang))

const box = h('input', { type: 'search', id: 'q', autocomplete: 'off', spellcheck: 'false', maxlength: 100, oninput: (e) => { if (!e.isComposing) { F.q = box.value; shownRows = PAGE; drawPicked(); drawFeed() } }, oncompositionend: () => { F.q = box.value; drawPicked(); drawFeed() } })
const choice = (id, on, text, n, onclick) => h('button', { type: 'button', class: 'choice', id, 'aria-pressed': String(on), onclick }, text, n != null && h('span', { class: 'num' }, comma(n)))
const group = (title, ...inside) => h('section', { class: 'box' }, h('h2', {}, title), h('div', { class: 'choices' }, inside))
function drawFilters() {
  const items = pool()
  const one = (name, value) => () => setFilter({ [name]: F[name] === value ? NO_FILTER[name] : value })
  const sources = most(countOf(items, (i) => i.source || i.site))
  const nameOf = (id) => { const i = items.find((x) => (x.source || x.site) === id); return i ? blogOf(i) : id }
  const genres = most(countOf(items, (i) => i.genres))
  if (F.genre && !genres.some(([x]) => x === F.genre)) genres.push([F.genre, 0])
  const every = most(countOf(items, (i) => i.tags))
  const shared = every.filter(([, n]) => n > 1)
  const tags = (shared.length > 3 ? shared : every).slice(0, 14)
  if (F.tag && !tags.some(([x]) => x === F.tag)) tags.push([F.tag, 0])
  const scopeCount = { today: S.items.length, earlier: S.earlier, saved: S.saved }
  fill('filters',
    group(t('filter.scope'), SCOPES.map((x) => choice(`scope-${x}`, F.scope === x, t(`scope.${x}`), scopeCount[x], () => setFilter({ scope: x, added: false }))),
      F.scope === 'today' && (lastCame || F.added) && choice('added-only', F.added, t('filter.added'), items.filter(isAdded).length, () => setFilter({ added: !F.added }))),
    group(t('filter.read'), READS.map((x) => choice(`read-${x}`, F.read === x, t(`read.${x}`), items.filter(readAs[x]).length, one('read', x)))),
    group(t('filter.bucket'), BUCKETS.map((x) => choice(`bucket-${x}`, F.bucket === x, t(`bucket.${x}`), items.filter((i) => i.bucket === x).length, one('bucket', x))),
      choice('short-only', F.short, t('filter.short'), items.filter((i) => i.short_ms > 0).length, () => setFilter({ short: !F.short }))),
    genres.length > 0 && group(t('filter.genre'), genres.map(([x, n]) => choice(`genre-${x}`, F.genre === x, t(`genre.${x}`), n || null, one('genre', x)))),
    group(t('filter.source'), select(F.source, [['', t('filter.all_sources')], ...sources.map(([id, n]) => [id, `${nameOf(id)} (${comma(n)})`])], (v) => setFilter({ source: v }), { id: 'source-pick', 'aria-label': t('filter.source') })),
    tags.length > 0 && group(t('filter.tag'), tags.map(([x, n]) => choice(`tag-${x}`, F.tag === x, `#${x}`, n || null, one('tag', x)))))
}
function drawBar() {
  const counts = countOf(pool(), (i) => i.topic)
  const topics = S.topics.filter((x) => counts.has(x.id) || x.id === F.topic)
  const known = new Set(S.topics.map((x) => x.id))
  const chip = (id, value, text) => h('button', { type: 'button', class: 'chip', id, 'aria-pressed': String(F.topic === value), onclick: () => setFilter({ topic: value }) }, text)
  fill('topics', chip('topic-all', null, t('topic.all')), topics.map((x) => chip(`topic-${x.id}`, x.id, x.name)), [...counts.keys()].some((id) => !known.has(id)) && counts.size > 1 && chip('topic-none', '', t('topic.other')))
  const pick = (id, icon, label, on, onclick) => h('button', { type: 'button', id, 'aria-label': label, title: label, 'aria-pressed': String(on), onclick }, svg(icon, 18))
  const asList = V.view === 'list'
  const side = wide.matches ? V.side : U.filters
  fill('view', pick('as-list', 'list', t('view.list'), asList, () => keepView({ view: 'list' })), pick('as-card', 'grid', t('view.card'), !asList, () => keepView({ view: 'card' })), h('i'),
    pick('side-toggle', wide.matches ? 'panel' : 'filter', t(side ? 'view.hide_filters' : 'view.show_filters'), side, () => { if (wide.matches) keepView({ side: !V.side }); else { U.filters = !U.filters; drawArticles() } }))
  byId('cols').dataset.side = side ? 'on' : 'off'
}
const sourceName = () => { const i = pool().find((x) => (x.source || x.site) === F.source); return i ? blogOf(i) : (S.sources.find((s) => s.id === F.source)?.title ?? F.source) }
function drawPicked() {
  const on = [
    F.scope !== 'today' && [t(`scope.${F.scope}`), { scope: 'today' }], F.added && [t('filter.added'), { added: false }], F.read && [t(`read.${F.read}`), { read: '' }], F.bucket && [t(`bucket.${F.bucket}`), { bucket: '' }], F.short && [t('filter.short'), { short: false }],
    F.genre && [t(`genre.${F.genre}`), { genre: '' }], F.source && [sourceName(), { source: '' }], F.tag && [`#${F.tag}`, { tag: '' }], F.q.trim() && [`“${F.q.trim()}”`, { q: '' }],
  ].filter(Boolean)
  const some = on.length > 0 || F.topic !== null
  fill('picked', on.length > 0 && h('span', { class: 'pill num' }, t('filter.count', { n: on.length })),
    on.length ? on.map(([text, off], n) => h('button', { type: 'button', class: 'pill off', id: `off-${n}`, 'aria-label': t('filter.remove', { name: text }), onclick: () => { if ('q' in off) box.value = ''; setFilter(off) } }, text, svg('x', 12))) : h('span', { class: 'sub' }, t('filter.none')),
    h('span', { class: 'gap' }), h('span', { class: 'sub num', id: 'found-count' }), some && h('button', { type: 'button', class: 'clear', id: 'clear', onclick: clearFilters }, t('filter.clear')))
}
function drawFeed() {
  const all = pool()
  const items = all.filter(matches)
  byId('found-count').textContent = items.length === all.length ? t('list.count', { n: all.length }) : t('list.some', { n: items.length, all: all.length })
  if (F.scope !== 'today' && !A) return fill('feed', h('p', { class: 'empty' }, spin(), t('list.loading')))
  if (F.scope !== 'today' && A.failed) return fill('feed', notRead(A.failed, () => { A = null; drawArticles() }))
  if (!all.length) return fill('feed', F.scope === 'today' ? noList() : h('div', { class: 'empty' }, h('p', {}, t(`list.none_${F.scope}`))))
  if (!items.length) return fill('feed', h('div', { class: 'empty' }, h('p', {}, t('list.no_match')), btn(t('filter.clear'), clearFilters, 'small')))
  const asList = V.view === 'list'
  fill('feed', h('div', { class: asList ? 'lines' : 'cards' }, items.slice(0, shownRows).map((i, n) => (asList ? row(i, n + 1) : card(i)))),
    items.length > shownRows && h('div', { class: 'more' }, btn(t('list.more', { n: Math.min(PAGE, items.length - shownRows) }), () => { shownRows += PAGE; drawFeed() }, '', { id: 'more' })),
    F.scope === 'today' && items.length === all.length && few() && askPanel(t('list.few', { n: all.length, all: listGoal() }), t('list.few_note')))
}
/** The person's own sources do not fill the list, and none were looked for yet. */
const few = () => !S.job && S.items.length < listGoal() && !S.sources.some((s) => s.origin === 'found')
/** Why the list of the day is empty, and what fills it. */
function noList() {
  if (S.job) return h('div', { class: 'empty' }, h('p', {}, t('list.coming')))
  if (few()) return askPanel(t('list.none_today'), t('list.few_note'))
  return h('div', { class: 'empty' }, h('p', {}, t('list.none_today')), btn([svg('refresh'), t('head.refresh')], refill, 'accent'))
}
function drawArticles() {
  const old = !A || A.of !== `${S.earlier} ${S.saved}`
  if (old && F.scope === 'today') A = null
  else if (old) loadEarlier()
  box.placeholder = t('filter.search')
  box.setAttribute('aria-label', t('filter.search'))
  if (!box.isConnected) byId('search').replaceChildren(svg('search'), box)
  drawBar()
  drawPicked()
  drawFilters()
  drawFeed()
}
// The start stands in the place of the articles, so what is drawn again is the page that is there.
wide.addEventListener('change', () => { if (S && U.tab === 'articles' && !D) draw() })

// ---------- shorts ----------
let shorts = null
/** It has a short, or gets one. */
const hasShort = (i) => i.short || i.short_ms > 0
const shortCard = (i) => once('short', i, () => h('article', { class: 'short', 'data-id': i.id },
  (() => { const box = h('div', { class: 'thumb', 'aria-hidden': 'true' }); const failed = i.status === 'failed'; if (i.thumb) box.innerHTML = i.thumb; else box.append(h('span', {}, i.making ? spin() : svg(failed ? 'warn' : 'clock', 22))); box.append(h('span', { class: 'length num' }, i.short_ms ? [svg('play', 12), clock(i.short_ms)] : t(i.making ? 'state.making' : failed ? 'state.failed' : 'state.queued'))); return box })(),
  h('h3', {}, h('button', { type: 'button', class: 'hit', id: `short-${i.id}`, onclick: () => openArticle(i.id, { play: true }) }, i.title)),
  h('p', { class: 'sub' }, [blogOf(i), date(published(i))].filter(Boolean).join(' · ')),
  i.short_progress > 0 && h('p', { class: 'sub num did' }, svg(i.short_progress >= 90 ? 'done' : 'eye', 14), i.short_progress >= 90 ? t('seen.all') : percent(i.short_progress, 100))))
async function loadShorts() {
  const of = `${S.earlier} ${S.items.filter((i) => i.short_ms).length}`
  if (shorts?.of === of) return
  try { shorts = { ...(await call('shorts')), of } } catch (e) { return sayError(e) }
  await released()
  if (U.tab === 'shorts' && !D) drawShorts()
}
function drawShorts() {
  const today = S.items.filter(hasShort)
  const earlier = (shorts?.items ?? []).filter((i) => !i.listed)
  fill('shorts',
    S.tools.edge_tts === false && h('p', { class: 'note' }, codeIn('note.no_voice', 'command', 'uv tool install edge-tts')),
    h('h2', { class: 'part-title' }, t('short.today'), h('span', { class: 'sub num' }, comma(today.length))),
    today.length ? h('div', { class: 'reels' }, today.map(shortCard)) : h('p', { class: 'empty' }, t(S.job ? 'list.coming' : 'short.none')),
    earlier.length > 0 && [h('h2', { class: 'part-title' }, t('short.earlier'), h('span', { class: 'sub num' }, comma(earlier.length))), h('div', { class: 'reels' }, earlier.map(shortCard))])
  loadShorts()
}
