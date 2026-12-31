// One article: what was written, its short, where it came from, and others like it.
/** The open article: `d` what the plugin gave, how long and how far it was read, its player, and where the list stood. */
let D = null
/** The article that is being opened, from the press until it is there. */
let wanted = ''

const cardOf = (id) => S.items.find((i) => i.id === id) ?? A?.items.find((i) => i.id === id) ?? shorts?.items.find((i) => i.id === id)
async function openArticle(id, { play = false } = {}) {
  wanted = id
  let d
  try { d = await call('item', { id }) } catch (e) {
    if (wanted !== id) return
    wanted = ''
    sayError(e)
    draw()
    return renew()
  }
  if (wanted !== id) return
  wanted = ''
  const back = D ? D.back : { y: scrollY, id: document.activeElement?.id }
  leaveArticle()
  D = { d, back, stay: 0, told: 0, progress: 0, short: 0, first: play }
  note(id, { open: true })
  const mine = cardOf(id)
  if (mine) mine.opened = true
  D.player = d.scenes.length ? newPlayer(d) : null
  draw()
  scrollTo(0, 0)
  byId('back').focus({ preventScroll: true })
  if (play) D.player?.play()
}
const newPlayer = (d) => player(d, { onprogress: (n) => { if (D && n > D.short) { D.short = n; if (n >= 90 || n % 10 === 0) note(d.id, { short: n }) } } })
function closePlayer() {
  D?.player?.stop()
}
/** Tells how long and how far the open article was read, also when another one takes its place. */
function leaveArticle() {
  if (!D) return
  closePlayer()
  const { d, progress, short, told, stay } = D
  if (stay > told || progress) note(d.id, { seconds: stay - told, progress, short })
  const mine = cardOf(d.id)
  if (mine) { mine.progress = Math.max(mine.progress, progress); mine.finished ||= progress >= 90; mine.short_progress = Math.max(mine.short_progress, short) }
}
function closeArticle() {
  if (!D) return
  leaveArticle()
  const { d, back } = D
  D = null
  draw()
  scrollTo(0, back.y)
  // A click does not focus a button in WebKit, so the card of the article is where it goes back to.
  const from = back.id ? byId(back.id) : byId(`${U.tab === 'shorts' ? 'short' : 'open'}-${d.id}`)
  from?.focus({ preventScroll: true })
  flush().then(() => renew())
}
setInterval(() => {
  if (!D || !present()) return
  if (D.player?.playing()) lastMove = Date.now()
  if (Date.now() - lastMove > AWAY_MS) return
  D.stay++
  const body = byId('body')
  if (body && D.d.article_html) D.progress = Math.max(D.progress, readSoFar(body, D.stay, D.d.minutes))
  if (D.stay - D.told >= 10) { note(D.d.id, { seconds: D.stay - D.told, progress: D.progress }); D.told = D.stay }
}, 1000)

/** What is on the screen about an article that is being worked on. */
async function renewArticle() {
  const { id } = D.d
  let d
  try { d = await call('item', { id }) } catch (e) { return D?.d.id === id && cannotRead(e) }
  await released()
  if (D?.d.id === id) showAnew(d)
}
/** An article that is gone closes. Anything else leaves on the screen what is there. */
function cannotRead(e) {
  sayError(e)
  if (/error\.not_found/.test(e?.message)) closeArticle()
}
function showAnew(d) {
  const same = JSON.stringify(d.scenes) === JSON.stringify(D.d.scenes)
  D.d = d
  if (!same) { closePlayer(); D.player = d.scenes.length ? newPlayer(d) : null }
  drawArticle()
}
/** One thing done with the open article. */
async function act(method, then) {
  const { id } = D.d
  U.doing = method
  drawArticle()
  try {
    const got = await call(method, { id })
    if (got?.started === false) throw new Error('error.busy')
    U.doing = ''
    if (then) return await then(got)
  } catch (e) { U.doing = ''; sayError(e) }
  await renew()
  if (D?.d.id === id) await renewArticle()
}
async function writeAgain() {
  if (await confirmAsk(t('card.remake'), t('card.remake_note'), t('detail.again'), true)) await act('regenerate')
}
const saveArticle = () => act('save', async ({ path }) => { say(t('detail.saved_to', { path }), { ms: 6000 }); await renew(); if (D) await renewArticle() })
async function deleteArticle() {
  if (!(await confirmAsk(t('card.delete'), t('card.delete_note'), t('detail.delete'), true))) return
  const { id } = D.d
  try { await call('delete', { id }) } catch (e) { return sayError(e) }
  // The lists stay where they are without it until they are read again.
  if (A) A.items = A.items.filter((i) => i.id !== id)
  if (shorts) Object.assign(shorts, { items: shorts.items.filter((i) => i.id !== id), of: '' })
  closeArticle()
}

function shortBox(d, busy) {
  const side = S.side?.item === d.id ? S.side : null
  const inside = []
  if (D.player) {
    inside.push(D.player.el)
    inside.push(side?.kind === 'export'
      ? h('p', { class: 'standing' }, spin(), t('short.exporting', { done: side.done, total: side.total }))
      : btn([svg('video'), t('short.export')], () => act('export'), '', { id: 'export', disabled: busy || S.tools.ffmpeg === false }))
    if (d.video_path) inside.push(h('p', { class: 'sub path' }, t('detail.saved_to', { path: d.video_path })))
    if (S.tools.ffmpeg === false) inside.push(h('p', { class: 'sub' }, codeIn('note.no_ffmpeg', 'url', 'https://ffmpeg.org/download.html')))
    if (!d.voiced && S.tools.edge_tts === false) inside.push(h('p', { class: 'sub' }, codeIn('note.no_voice', 'command', 'uv tool install edge-tts')))
  } else if (d.making && d.short) inside.push(h('p', { class: 'standing' }, spin(), t('short.making')))
  else if (d.status === 'ready') inside.push(h('p', { class: 'sub' }, t('short.make_note')), btn([svg('short'), t('short.make')], () => act('make_short'), 'accent', { id: 'make-short', disabled: busy }))
  else return null
  return h('section', { class: 'box short-box' }, h('h2', {}, svg('short'), t('tab.shorts')), inside)
}
function aboutBox(d, busy) {
  const i = cardOf(d.id) ?? {}
  const source = S.sources.find((s) => s.id === d.source)
  const anew = d.article_html && (U.doing === 'regenerate' || (S.side?.item === d.id && S.side.kind === 'regenerate'))
  return h('section', { class: 'box' },
    h('div', { class: 'from big' }, logo(blogOf(d), d.url, 'big'), h('div', { class: 'who' }, h('span', { class: 'name' }, blogOf(d)), source?.about && h('span', { class: 'sub' }, source.about))),
    h('div', { class: 'parted' }, h('span', { class: 'tag topic' }, topicName(d.topic)), bucketTag(d.bucket)),
    d.genres.length + d.tags.length > 0 && h('div', { class: 'parted' }, tagRow(d)),
    source && h('div', { class: 'parted' }, h('button', { type: 'button', class: 'clear', id: 'same-source', onclick: () => { closeArticle(); setFilter({ ...NO_FILTER, source: d.source }) } }, t('detail.same_source'))),
    h('div', { class: 'parted facts num' }, h('span', {}, svg('date', 14), date(d.published_at || d.fetched_at)), d.minutes > 0 && h('span', {}, svg('clock', 14), unit(d.minutes, 'minute')), 'opened' in i && h('span', { class: 'did' }, svg(readIcon(i), 14), readText({ ...i, progress: Math.max(i.progress, D.progress), finished: i.finished || D.progress >= 90 }))),
    h('div', { class: 'parted buttons' },
      btn([U.doing === 'save' ? spin() : svg(d.saved ? 'check' : 'save'), t(d.saved ? 'card.saved' : 'detail.save')], saveArticle, '', { id: 'save', disabled: busy || d.saved || !d.article_html }),
      icoBtn('refresh', t('detail.again'), writeAgain, { id: 'again', disabled: busy, class: 'icon framed' }),
      icoBtn('trash', t('detail.delete'), deleteArticle, { id: 'delete', disabled: busy, class: 'icon framed' })),
    anew && h('p', { class: 'standing' }, spin(), t('detail.making')),
    d.saved_path && h('p', { class: 'sub path' }, t('detail.saved_to', { path: d.saved_path })),
    !d.saved && d.expires_in_days != null && h('p', { class: 'sub' }, t('detail.expires', { days: d.expires_in_days })))
}
/** Others of the list with the same tags or topic. */
function likeBox(d) {
  const tags = new Set(d.tags)
  const near = (i) => i.tags.filter((x) => tags.has(x)).length * 2 + (d.topic && i.topic === d.topic ? 1 : 0)
  const like = S.items.filter((i) => i.id !== d.id && i.status === 'ready' && near(i)).sort((a, b) => near(b) - near(a) || b.score - a.score).slice(0, 4)
  return like.length > 0 && h('section', { class: 'box' }, h('h2', {}, t('detail.like')), like.map((i) => h('article', { class: 'like' },
    h('p', { class: 'sub' }, i.tags.find((x) => tags.has(x)) ? `#${i.tags.find((x) => tags.has(x))}` : topicName(i.topic)),
    h('h3', {}, h('button', { type: 'button', class: 'hit', id: `like-${i.id}`, onclick: () => openArticle(i.id) }, i.title)),
    h('p', { class: 'sub one' }, i.summary[0]),
    h('div', { class: 'foot sub' }, logo(blogOf(i), i.url, 'tiny'), h('span', {}, blogOf(i)), h('span', { class: 'gap' }), h('span', { class: 'facts num' }, svg(readIcon(i), 14), readText(i))))))
}
function drawArticle() {
  const { d } = D
  const busy = d.making || !!U.doing
  const shows = (d.title || d.original_title || '').trim()
  const original = d.original_title && d.original_title !== shows ? d.original_title : ''
  const waits = !d.article_html && (d.making ? h('p', { class: 'standing' }, spin(), t('detail.making'))
    : d.status === 'failed' ? h('div', { class: 'failed' }, h('p', { class: 'bad' }, errorText(d.error)), btn(t('detail.try_again'), () => act('regenerate'), '', { id: 'try-again', disabled: busy }))
    : h('p', { class: 'standing' }, svg('clock'), t('detail.queued')))
  fill('detail',
    h('button', { type: 'button', class: 'back', id: 'back', onclick: closeArticle }, svg('back'), t(U.tab === 'shorts' ? 'detail.back_shorts' : 'detail.back')),
    h('div', { class: 'page' + (D.first ? ' short-first' : '') },
      h('article', { class: 'paper' }, cover({ ...d, source: d.source }, 'wide'),
        h('div', { class: 'text' },
          h('div', { class: 'badges' }, h('span', { class: 'tag topic' }, topicName(d.topic)), bucketTag(d.bucket)),
          h('h1', {}, shows, ' ', h('button', { type: 'button', class: 'icon', 'aria-label': t('detail.original'), title: t('detail.original'), id: 'original', onclick: () => { note(d.id, { origin: true }); openOut(d.url) } }, svg('out', 18))),
          original && h('p', { class: 'sub original' }, original),
          h('hr'),
          d.summary.length > 0 && h('div', { class: 'gist' }, h('h2', {}, t('detail.summary')), d.summary.map((x) => h('p', {}, x))),
          waits || body(d),
          d.article_html && d.error && !d.making && h('p', { class: 'bad' }, errorText(d.error)),
          d.article_html && d.cut && h('p', { class: 'note' }, t('detail.cut'), ' ', link(t('detail.original'), () => { note(d.id, { origin: true }); openOut(d.url) })))),
      h('aside', { class: 'beside' }, shortBox(d, busy), aboutBox(d, busy), likeBox(d))))
}
function body(d) {
  const box = h('div', { class: 'body', id: 'body', onclick: (e) => { const a = e.target.closest('a'); if (a) { e.preventDefault(); openOut(a.href) } } })
  box.innerHTML = d.article_html
  return box
}
document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && D && !e.defaultPrevented) closeArticle() })
