// A deck on the whole window: one slide at a time and nothing else.
const SHOW = (() => {
  let S1 = null
  const slides = () => DECK.info.order.filter((id) => !DECK.D.marks[id]?.hidden)
  function open() {
    if (S1) return
    const all = slides()
    // From a hidden slide it begins at the next one that is seen.
    const order = DECK.info.order, from = order.indexOf(DECK.cur), at = Math.max(0, all.findIndex((id) => order.indexOf(id) >= from))
    const th = START.themes.find((x) => x.id === DECK.info.theme) ?? START.themes[0]
    S1 = { all, at, end: false, views: new Map(), folds: {}, dark: th }
    S1.box = h('div', { class: 'stand' })
    S1.steps = h('div', { class: 'steps', 'aria-hidden': 'true' })
    S1.word = h('p', { class: 'unseen', role: 'status' })
    const tip = h('div', { class: 'tip', 'aria-hidden': 'true' }, t('show.esc'))
    S1.node = h('div', { class: 'showing', role: 'dialog', 'aria-modal': 'true', 'aria-label': t('deck.show'), tabindex: -1, style: `background:${th.desk};color:${th.ink}`, onclick: press }, S1.box, S1.steps, S1.word, tip,
      h('div', { class: 'keys' }, btn([svg('back'), t('show.before')], (e) => { e.stopPropagation(); step(-1) }, '', { id: 'show-before' }), btn([svg('next'), t('show.next')], (e) => { e.stopPropagation(); step(1) }, '', { id: 'show-next' }), btn([svg('x'), t('show.leave')], (e) => { e.stopPropagation(); leave() }, '', { id: 'show-leave' })))
    document.body.append(S1.node)
    byId('app').inert = true
    S1.resize = new ResizeObserver(fit)
    S1.resize.observe(S1.node)
    setTimeout(() => tip.remove(), 2000)
    S1.node.focus({ preventScroll: true })
    draw()
  }
  function close() {
    if (!S1) return
    S1.resize.disconnect()
    S1.node.remove()
    byId('app').inert = false
    S1 = null
  }
  function leave() {
    const id = S1?.all[S1.at], deck = DECK.info.id
    close()
    if (id) DECK.D.cur = id
    goTo(`decks/${deck}`)
    if (id && byId('stage')) { DECK.go(id); byId('show')?.focus({ preventScroll: true }) }
  }
  async function read(ids, again = false) {
    const me = S1, need = ids.filter((id) => id && (again || !me.views.has(id)))
    if (!need.length) return
    const { slides: got } = await call('slides.view', { deck: DECK.info.id, ids: need, mode: 'show', open: me.folds })
    for (const v of got) me.views.set(v.slide.id, v)
  }
  async function draw() {
    const me = S1, { all, at } = me, id = all[at]
    me.steps.replaceChildren(...(all.length > 120 ? [h('i', { class: 'done', style: `flex:${at + 1}` }), h('i', { style: `flex:${all.length - at - 1}` })] : all.map((_, n) => h('i', { class: n <= at ? 'done' : '' }))))
    if (me.end) { me.box.replaceChildren(h('p', { class: 'the-end' }, t('show.end'))); me.word.textContent = t('show.end'); return }
    try { await read([id]) } catch (e) { return sayError(e) }
    if (me !== S1 || me.all[me.at] !== id || me.end) return
    const v = me.views.get(id)
    if (!v) return
    const p = paperOf(v.scene)
    me.paper = p
    me.scene = v.scene
    for (const x of v.scene.parts.filter((y) => y.kind === 'fold')) {
      const b = v.slide.blocks.find((y) => y.id === WRITE.where(x.part).id), is = me.folds[id] ? me.folds[id].includes(b.id) : b.open
      p.append(h('button', { type: 'button', class: 'spot tick', 'aria-expanded': is, 'aria-label': `${t('deck.part.toggle')}: ${RUNS.plain(b.title)}`, style: `left:${x.x / v.scene.w * 100}%;top:${x.y / v.scene.h * 100}%;width:${x.w / v.scene.w * 100}%;height:${x.h / v.scene.h * 100}%`, onclick: (e) => { e.stopPropagation(); fold(id, v, b.id) } }))
    }
    me.box.replaceChildren(p)
    me.box.scrollTop = 0
    me.word.textContent = t('show.at', { at: at + 1, n: all.length, title: RUNS.plain(v.slide.title) })
    fit()
    read([all[at + 1], all[at - 1]]).catch((e) => console.error(e))
  }
  async function fold(id, v, block) {
    const now = S1.folds[id] ?? v.slide.blocks.filter((b) => b.t === 'fold' && b.open).map((b) => b.id)
    S1.folds[id] = now.includes(block) ? now.filter((x) => x !== block) : [...now, block]
    const top = S1.box.scrollTop
    try { await read([id], true) } catch (e) { return sayError(e) }
    if (S1) { await draw(); if (S1) S1.box.scrollTop = top }
  }
  /** As large as the window lets it be. A slide that grows with its words takes the width, and is scrolled. */
  function fit() {
    if (!S1?.paper) return
    const { w, h: high } = S1.scene, W = S1.node.clientWidth, H = S1.node.clientHeight, grows = DECK.info.ratio === 'grow'
    const k = grows ? Math.min(W / w, H / 720) : Math.min(W / w, H / high)
    S1.paper.style.width = `${w * k}px`
    S1.box.classList.toggle('long', high * k > H + 1)
  }
  function step(by) {
    if (!S1) return
    if (S1.end) { if (by > 0) return leave(); S1.end = false; return draw() }
    if (by > 0 && S1.at === S1.all.length - 1) { S1.end = true; return draw() }
    const to = Math.max(0, S1.at + by)
    if (to === S1.at) return
    S1.at = to
    draw()
  }
  function press(e) {
    const link = e.target.closest('a')
    if (link) { e.preventDefault(); const to = link.getAttribute('href') ?? link.getAttribute('xlink:href'); if (/^(https?:|mailto:)/i.test(to ?? '')) openUrl(to); return }
    step(1)
  }
  function key(e) {
    if (!S1 || e.metaKey || e.ctrlKey || e.altKey) return
    const onButton = e.target.closest?.('button')
    if (onButton && (e.key === 'Enter' || e.key === ' ')) return
    const run = { ArrowRight: () => step(1), ' ': () => step(1), PageDown: () => step(1), ArrowLeft: () => step(-1), PageUp: () => step(-1), Home: () => to(0), r: () => to(0), R: () => to(0), End: () => to(S1.all.length - 1), Escape: leave,
      ArrowDown: () => S1.box.scrollBy({ top: 120 }), ArrowUp: () => S1.box.scrollBy({ top: -120 }) }[e.key]
    if (run) { e.preventDefault(); run() }
  }
  const to = (n) => { S1.end = false; S1.at = n; draw() }
  return { open, close, key, leave }
})()
