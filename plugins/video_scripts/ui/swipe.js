// New ideas one at a time: to the right it is kept, to the left it is put away.

/** { channel, queue, gone, past, kept, made, line, hand, stale }. Begins anew each time the person comes in. */
let SWIPE = null
let swipeAuto = null
const autoMakes = () => swipeAuto ?? S.prefs.swipe_auto ?? true
const PAST_MOST = 20
const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches

PAGES.swipe = {
  full: true,
  async load() {
    const channel = S.channel?.id ?? null
    const w = SWIPE && byId('swipe') && SWIPE.channel === channel ? SWIPE : { channel, queue: [], gone: new Set(), past: [], kept: 0, made: 0, line: Promise.resolve(), hand: null, stale: false }
    await w.line
    const rows = []
    for (let got = { more: !!channel }; got.more;) {
      got = await call('ideas.list', { channel, q: '', status: 'new', source: '', sort: 'added', limit: 60, offset: rows.length })
      rows.push(...got.rows)
      if (!got.rows.length) break
    }
    return () => {
      SWIPE = w
      const now = new Map(rows.filter((x) => x.status === 'new' && !w.gone.has(x.id)).map((x) => [x.id, x]))
      const stay = w.queue.filter((x) => now.has(x.id)).map((x) => now.get(x.id))
      for (const x of stay) now.delete(x.id)
      w.queue = [...stay, ...now.values()]
      drawSwipe()
      swipeMore()
    }
  },
  key(e) {
    if (e.metaKey || e.ctrlKey || e.altKey || typing(e)) return
    if (e.key === 'Escape') { e.preventDefault(); return leaveSwipe() }
    if (e.repeat) return
    const what = { ArrowRight: 'keep', KeyK: 'keep', ArrowLeft: 'away', KeyS: 'away', KeyU: 'undo', KeyZ: 'undo' }[e.code]
    if (!what) return
    e.preventDefault()
    if (what === 'undo') undoSwipe()
    else decide(what)
  },
}
const leaveSwipe = () => go('ideas').then(() => (byId('deck-start') ?? byId('find') ?? byId('first-title'))?.focus({ preventScroll: true }))

function drawSwipe() {
  const w = SWIPE
  if (w.hand) { w.stale = true; return }
  w.stale = false
  if (!byId('swipe')) put('place', h('section', { id: 'swipe', 'aria-label': t('swipe.title') }, h('header', { id: 'swipe-top' }), h('div', { id: 'swipe-note', role: 'status' }), h('div', { id: 'swipe-place' }), h('div', { class: 'choose', id: 'swipe-choose' })))
  const [x, ...rest] = w.queue
  const flying = [...document.querySelectorAll('#swipe-place .fly')]
  drawAround(() => {
    put('swipe-top', h('h1', {}, t('swipe.title')), h('span', { class: 'tag new num' }, t('swipe.left', { n: w.queue.length })), h('span', { class: 'gap' }),
      onOff(t('swipe.auto'), autoMakes(), () => { swipeAuto = !autoMakes(); keepPref('swipe_auto', swipeAuto); drawSwipe(); swipeMore() }, { id: 'swipe-auto' }),
      icoBtn('x', t('common.close'), leaveSwipe, { id: 'swipe-close' }))
    put('swipe-note', FAILED ? h('div', { class: 'note err' }, svg('triangle-alert'), h('span', {}, t('swipe.failed')), btn(t('common.retry'), () => startMaking(FAILED.job), 'small')) : MAKING && x ? h('span', { class: 'hint line' }, spin(), t('swipe.making')) : null)
    const pile = x ? h('div', { class: 'pile' }, rest[1] && h('div', { class: 'b2' }), rest[0] && h('div', { class: 'b1' }), swipeCard(x)) : MAKING ? h('div', { class: 'pile' }, h('div', { class: 'front waiting', role: 'status', 'aria-label': t('swipe.making') }, ['82%', '56%', '94%', '70%'].map((s, n) => h('div', { class: 'bone' + (n < 2 ? ' tall' : ''), style: `width:${s}` })), h('p', { class: 'soft' }, t('swipe.making')))) : swipeDone()
    const place = byId('swipe-place')
    for (const el of [...place.children]) if (!flying.includes(el)) el.remove()
    place.prepend(pile)
    const choice = (id, cls, icon, size, key, work, off) => h('button', { type: 'button', id, class: cls, disabled: off, onclick: work }, h('i', {}, svg(icon, size)), t(id.replace('-', '.')), h('kbd', { 'aria-hidden': 'true' }, key))
    put('swipe-choose', choice('swipe-away', 'no', 'x', 26, '←', () => decide('away'), !x), choice('swipe-undo', 'back', 'undo-2', 18, 'U', undoSwipe, !w.past.length), choice('swipe-keep', 'yes', 'thumbs-up', 24, '→', () => decide('keep'), !x))
  })
  if (document.activeElement === document.body && !LAYERS.length) byId('swipe-place').querySelector('.front, .start h2')?.focus({ preventScroll: true })
}
function swipeCard(x) {
  const card = h('article', { class: 'front', tabindex: -1, 'aria-label': t('swipe.card', { title: x.title }) },
    h('h2', { class: 'cut4' }, ideaName(x)), x.topic && h('p', { class: 'cut4' }, x.topic), x.angle && h('p', { class: 'soft cut2' }, x.angle), h('div', { class: 'from' }, fromLine(x)))
  card.addEventListener('pointerdown', (e) => holdCard(e, card))
  return card
}
const swipeDone = () => h('div', { class: 'start' }, h('h2', { tabindex: -1 }, t('swipe.done', { n: SWIPE.kept })), h('div', { class: 'line' },
  btn(t('swipe.see_kept'), () => { Object.assign(IDEAS, { q: '', source: '', status: 'considering', lists: null }); if (ideasView() === 'board') IDEAS.view = 'grid'; go('ideas') }, SWIPE.kept ? 'main' : '', { id: 'see-kept' }),
  btn(t('swipe.make_more'), () => swipeMore(true), SWIPE.kept ? '' : 'main', { icon: 'sparkles', id: 'make-more' })))

// ---------- by hand ----------
function holdCard(down, card) {
  const w = SWIPE
  if (down.button || w.hand) return
  w.hand = card
  card.setPointerCapture(down.pointerId)
  card.classList.add('held')
  let x = 0
  const trail = [[down.timeStamp, down.clientX]]
  const move = (e) => {
    x = e.clientX - down.clientX
    trail.push([e.timeStamp, e.clientX])
    while (trail.length > 2 && e.timeStamp - trail[0][0] > 80) trail.shift()
    card.style.transform = `translateX(${x}px) rotate(${x / 22}deg)`
    card.style.borderColor = `color-mix(in oklab, var(${x > 0 ? '--yes' : '--no'}) ${Math.min(100, Math.abs(x))}%, var(--line))`
  }
  const end = (e) => {
    for (const [name, work] of [['pointermove', move], ['pointerup', end], ['pointercancel', end]]) card.removeEventListener(name, work)
    w.hand = null
    card.classList.remove('held')
    const [at, from] = trail[0]
    const speed = (e.clientX - from) / Math.max(1, e.timeStamp - at)
    const flick = Math.abs(x) > 30 && Math.abs(speed) > 0.6 && Math.sign(speed) === Math.sign(x)
    if (e.type === 'pointerup' && (Math.abs(x) > 100 || flick)) return decide(x > 0 ? 'keep' : 'away')
    card.classList.add('back-home')
    card.style.transform = card.style.borderColor = ''
    if (w.stale) setTimeout(drawSwipe, calm() ? 0 : 300)
  }
  card.addEventListener('pointermove', move)
  card.addEventListener('pointerup', end)
  card.addEventListener('pointercancel', end)
}
function flyAway(card, to) {
  if (!card || calm()) return
  const place = byId('swipe-place')
  const start = card.style.transform || 'none'
  card.style.transform = 'none'
  const home = card.getBoundingClientRect(), base = place.getBoundingClientRect()
  card.classList.add('fly')
  card.inert = true
  card.removeAttribute('aria-label')
  card.style.cssText += `;left:${home.left - base.left}px;top:${home.top - base.top}px;width:${home.width}px;height:${home.height}px;transform:${start}`
  place.append(card)
  card.offsetWidth
  card.style.transform = `translateX(${to === 'keep' ? '' : '-'}${innerWidth / 2 + 260}px) rotate(${to === 'keep' ? 18 : -18}deg)`
  card.style.opacity = '0'
  setTimeout(() => card.remove(), 220)
}

// ---------- deciding ----------
const isChanged = (e) => /error\.(gone|scripted)/.test(String(e?.message))
function decide(what) {
  const w = SWIPE, x = w?.queue[0]
  if (!x || w.hand) return
  const card = document.querySelector('#swipe-place .front')
  const step = { x, what }
  w.queue.shift()
  w.gone.add(x.id)
  w.past.push(step)
  if (w.past.length > PAST_MOST) w.past.shift()
  if (what === 'keep') w.kept++
  flyAway(card, what)
  drawSwipe()
  const forget = () => { w.past = w.past.filter((s) => s !== step); if (what === 'keep') w.kept-- }
  w.line = w.line.then(async () => {
    try {
      const { moved } = await call('idea.move', { ids: [x.id], to: what === 'keep' ? 'considering' : 'archived' })
      if (moved.length) return
      forget()
      say(t('swipe.skipped'))
    } catch (e) {
      forget()
      if (isChanged(e)) say(t('swipe.skipped'))
      else { w.gone.delete(x.id); w.queue.unshift(x); sayError(e) }
    }
    if (SWIPE === w && byId('swipe')) drawSwipe()
  })
  w.line.then(() => swipeMore())
}
function undoSwipe() {
  const w = SWIPE
  if (!w || w.hand) return
  w.line = w.line.then(async () => {
    let skipped = false
    for (let step; (step = w.past.pop());) {
      try {
        const { moved } = await call('idea.move', { ids: [step.x.id], to: 'new' })
        if (moved.length) {
          if (step.what === 'keep') w.kept--
          w.gone.delete(step.x.id)
          w.queue.unshift(step.x)
          break
        }
        skipped = true
      } catch (e) {
        if (!isChanged(e)) { w.past.push(step); sayError(e); break }
        skipped = true
      }
    }
    if (skipped) say(t('swipe.skipped'))
    if (SWIPE === w && byId('swipe')) drawSwipe()
  })
}
/** Three times at most by itself, and never after a failure. */
function swipeMore(asked = false) {
  const w = SWIPE, c = S.channel
  if (MAKING || !c || !byId('swipe')) return
  if (!c.about.trim()) { if (asked) openMake(); return }
  if (!asked) {
    if (!autoMakes() || FAILED || w.made >= 3 || w.queue.length >= 3 || !c.ideas) return
    w.made++
  }
  startMaking({ method: 'ideas.make', args: { channel: c.id, count: 5, wish: '' }, count: 5, quiet: true })
  drawSwipe()
}
