// How a deck looked before: the list at the left, one of them at the right, only to read.
const VERSIONS = (() => {
  let V = null
  async function open(deck) {
    const mine = V = { deck, rows: null, id: 0, slides: [], count: 0, busy: false }
    put('app', h('div', { class: 'loading' }, spin()))
    try { mine.rows = (await call('versions', { deck })).rows } catch (e) { sayError(e); mine.rows = [] }
    if (mine !== V) return
    draw()
    if (V.rows[0]) show(V.rows[0].id)
  }
  function draw() {
    const row = V.rows.find((r) => r.id === V.id)
    put('app', h('div', { class: 'screen edit versions' },
      h('header', {}, icoBtn('back', t('common.back'), () => goTo(`decks/${V.deck}`)), h('h1', { class: 'line1' }, t('deck.versions')), h('span', { class: 'gap' }),
        V.rows.length > 0 && [btn([svg('copy'), h('span', { class: 'long' }, t('versions.copy'))], (e) => run(e, 'version.copy'), 'quiet', { disabled: !row, 'aria-label': t('versions.copy'), title: t('versions.copy') }), btn([svg('restore'), t('versions.restore')], (e) => run(e, 'version.restore'), 'accent', { disabled: !row, id: 'version-restore' })]),
      V.rows.length ? h('div', { class: 'work' },
        h('nav', { class: 'olds', 'aria-label': t('deck.versions') }, h('ol', { id: 'olds' }, V.rows.map((r) => h('li', { 'data-id': r.id }, h('button', { type: 'button', 'aria-current': r.id === V.id, onclick: () => show(r.id) }, h('b', {}, when(r.at)), h('span', { class: 'hint' }, `${t(r.why)} · ${t('common.slides', { n: r.slides })}`)))))),
        h('main', { class: 'stage', id: 'old-stage', tabindex: 0, 'aria-label': row ? when(row.at) : null, onscroll: more }))
        : h('div', { class: 'work' }, h('p', { class: 'nothing hint' }, t('versions.none')))))
    fill()
  }
  function fill() {
    const stage = byId('old-stage')
    if (!stage) return
    const have = stage.querySelectorAll('.leaf').length
    stage.querySelector('.loading')?.remove()
    for (const [n, v] of V.slides.entries()) if (n >= have) stage.append(h('section', { class: 'leaf', 'aria-label': `${t('deck.slide_n', { n: n + 1 })}: ${RUNS.plain(v.slide.title)}` }, paperOf(v.scene)))
    if (V.busy || V.slides.length < V.count) stage.append(h('p', { class: 'loading' }, spin()))
  }
  async function show(id) {
    if (V.id === id) return
    Object.assign(V, { id, slides: [], count: 0, busy: false })
    byId('olds')?.querySelectorAll('button').forEach((b) => b.setAttribute('aria-current', b.parentNode.dataset.id === String(id)))
    document.querySelectorAll('.versions > header .btn').forEach((b) => { b.disabled = false })
    byId('old-stage').replaceChildren()
    byId('old-stage').scrollTop = 0
    await read()
  }
  async function read() {
    if (V.busy) return
    const mine = V, { id } = V
    V.busy = true
    fill()
    try {
      const r = await call('version.view', { id, from: V.slides.length })
      if (mine !== V || V.id !== id) return
      V.slides.push(...r.slides)
      V.count = r.count
    } catch (e) { if (mine === V && V.id === id) V.count = V.slides.length; sayError(e) }
    if (mine !== V || V.id !== id) return
    V.busy = false
    fill()
    more()
  }
  function more() {
    const s = byId('old-stage')
    if (s && V.slides.length < V.count && s.scrollHeight - s.scrollTop - s.clientHeight < 900) read()
  }
  async function run(e, method) {
    const all = [...document.querySelectorAll('.versions > header .btn')], deck = V.deck
    all.forEach((b) => { b.disabled = true })
    try {
      const r = await call(method, { id: V.id })
      await goTo(`decks/${method === 'version.copy' ? r.deck : deck}`)
      if (method === 'version.copy') say(t('versions.copied'))
      else { await refresh(); say(t('versions.restored'), { act: [t('common.undo'), () => DECK.undo('undo')] }) }
    } catch (x) { sayError(x); all.forEach((b) => { b.disabled = false }) }
  }
  async function reload() {
    const mine = V, { rows } = await call('versions', { deck: V.deck })
    return () => { if (mine !== V || JSON.stringify(rows) === JSON.stringify(V.rows)) return; V.rows = rows; if (!rows.some((r) => r.id === V.id)) { V.id = 0; V.slides = [] } draw(); if (!V.id && rows[0]) show(rows[0].id) }
  }
  return { open, draw, reload }
})()
