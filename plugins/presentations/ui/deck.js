// The editor: the list of slides at the left, the slides below each other in the middle, and what the server answers put in both.
const DECK = (() => {
  let D = null
  /** Slides copied here, to be put into any deck. */
  let CLIP = []
  const narrow = matchMedia('(max-width: 640px)')
  const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches

  const view = (id) => D?.views.get(id)
  const leaf = (id) => D?.leaves.get(id)
  const paper = (id) => { const l = leaf(id); return l?.classList.contains('full') ? l.querySelector(':scope > .paper') : null }
  const palette = () => { const th = START.themes.find((x) => x.id === D.info.theme) ?? START.themes[0]; return ['', th.ink, th.pale, th.accent, th.second, th.third] }
  const position = (id) => D.info.order.indexOf(id) + 1
  const nameOf = (id) => t('deck.slide_n', { n: position(id) })
  const shape = () => D.info.ratio === '4:3' ? '4 / 3' : '16 / 9'

  async function open(id, rest) {
    const old = D?.id === id ? D : null
    D = { id, rest, info: null, views: old?.views ?? new Map(), marks: old?.marks ?? {}, stale: new Set(old?.views.keys()), wanted: new Set(), leaves: new Map(), frames: new Map(), near: new Set(), cur: old?.cur ?? 0, picked: old?.picked ?? new Set(), words: old?.words ?? false,
      notes: old?.notes ?? new Set(), noted: old?.noted ?? new Map(), titled: old?.titled ?? null, lost: old?.lost ?? new Map(), pending: 0, sug: null, sugOld: false, showNew: true, overs: 0, fitted: false, job: null, asking: null, lastPart: null, gone: '' }
    const mine = D
    put('app', h('div', { class: 'loading' }, spin()))
    try { take0(await call('deck.get', { id })) } catch (e) {
      if (mine !== D) return
      return put('app', h('div', { class: 'broken' }, h('p', {}, errorText(e)), btn(t('deck.to_list'), () => goTo(''), 'accent')))
    }
    if (mine !== D) return
    turn(id, rest, true)
  }
  let turns = 0
  /** The first answer, or a whole new reading of the deck. */
  function take0({ slides, marks, ...info }) {
    const was = D.info
    keepLost(info.order)
    if (was && look(was) !== look(info)) for (const id of D.views.keys()) D.stale.add(id)
    D.info = info
    for (const [id, m] of Object.entries(marks)) { const v = view(+id); if (v && v.slide.rev !== m.rev) D.stale.add(+id); D.marks[id] = m }
    for (const v of slides) keepView(v)
    for (const id of [...D.views.keys()]) if (!info.order.includes(id) && !D.lost.has(id)) D.views.delete(id)
    if (!info.order.includes(D.cur)) D.cur = info.order[0] ?? 0
    D.picked = new Set([...D.picked].filter((x) => info.order.includes(x)))
    if (!D.picked.size && D.cur) D.picked.add(D.cur)
  }
  /** A slide that is gone while the person writes on it stays on the screen with what they wrote. */
  function keepLost(order) {
    const was = D.info?.order
    if (!was) return
    const left = unsaved(), gone = (id) => !order.includes(id) && was.includes(id) && !D.lost.has(id)
    for (const w of WRITE.fields()) if (gone(w.slide) && !left.includes(w)) WRITE.drop(w)
    for (const id of new Set(left.map((u) => u.slide))) if (gone(id)) lose(id, was)
  }
  function lose(id, order) {
    for (const u of unsaved()) if (u.slide === id) u.stuck = 'slide_gone'
    D.lost.set(id, { after: order[order.indexOf(id) - 1] ?? 0 })
    queueMicrotask(() => { refill(id); drawSaved() })
  }
  const look = (i) => JSON.stringify([i.theme, i.ratio, i.header, i.lang, i.amount, numbered(i) && i.order])
  const numbered = (i) => Object.values(i.header ?? {}).some((c) => c?.kind === 'number') || i.header?.skip_last
  function keepView(v, sure = false) {
    const old = view(v.slide.id)
    if (!sure && old && old.slide.rev > v.slide.rev) return
    v.turn = ++turns
    D.views.set(v.slide.id, v)
    D.stale.delete(v.slide.id)
    D.marks[v.slide.id] = { ...D.marks[v.slide.id], title: RUNS.plain(v.slide.title), hidden: v.slide.hidden, over: v.scene.over, state: v.slide.state, no: v.no, rev: v.slide.rev }
  }
  /** Another place of the same deck. */
  function turn(id, rest, fresh = false) {
    if (!D?.info || D.id !== id) return
    if (rest === 'versions' && unsaved().length && !D.warned) {
      mayLeave().then((ok) => { if (ok) goTo(`decks/${id}/versions`) })
      return false
    }
    if (rest === 'show' && allHidden()) {
      say(t('deck.show_none'), { error: true })
      if (!fresh) return false
      D.rest = ''
      draw()
      setTimeout(() => goTo(`decks/${id}`, true))
      return true
    }
    if (!fresh && rest !== 'show') closeAside()
    if (D.rest === 'show' && rest !== 'show') SHOW.close()
    const was = D.rest
    D.rest = rest
    if (rest === 'versions') { WRITE.close(); stopWatching(); put('app'); VERSIONS.open(id); return true }
    if (fresh || was === 'versions') draw()
    if (rest === 'show') { WRITE.close(); SHOW.open() }
    return true
  }

  // Words on a slide, notes, the table of a chart and the title are kept until the server has them. Each has `slide`, `what`,
  // `stuck` (the name of the error), `store(force)`: true when it is saved, `toss()` and `words()`.
  const unsaved = () => D ? [D.titled, ...WRITE.fields().filter((w) => w.dirty || w.saving), ...D.noted.values(), ...PANELS.tables()].filter(Boolean) : []
  /** The person has to say what becomes of it before it can be saved. */
  const needsAnswer = (u) => ['changed_elsewhere', 'slide_gone', 'deck_trashed', 'deck_gone'].includes(u.stuck)
  /** Everything written is saved before anything else changes the deck. What cannot be is said, and shown. */
  async function settle(quiet = false) {
    for (const u of unsaved()) await u.store()
    const left = unsaved()[0]
    if (!left) { if (D) D.warned = false; return true }
    if (!quiet) showUnsaved(left)
    return false
  }
  function showUnsaved(u) {
    const l = leaf(u.slide), text = { changed_elsewhere: 'deck.answer_first', slide_gone: 'deck.answer_gone', deck_trashed: 'error.deck_trashed', deck_gone: 'error.deck_gone' }[u.stuck] ?? 'deck.save_first'
    say(t(text, { retry: t('common.retry') }), { error: true, ms: 7000 })
    if (u.what === 'title') return byId('deck-title')?.focus()
    if (!l) return
    if (u.what === 'note') D.notes.add(u.slide)
    if (D.info.order.includes(u.slide)) go(u.slide)
    ready(u.slide)
    refill(u.slide)
    ;(l.querySelector(':scope > .tolds .bad-told') ?? l).scrollIntoView({ block: 'center', behavior: 'instant' })
  }
  /** Going away with something unsaved is stopped once. */
  async function mayLeave() {
    if (await settle(D.gone === 'gone' || D.warned) || D.gone === 'gone' || D.warned) return true
    D.warned = true
    say(t('deck.leave_unsaved'), { error: true, ms: 7000 })
    return false
  }
  /** Keeps what was written and says what the server refused. */
  function fail(e, u) {
    u.stuck = /error\.([a-z_]+)/.exec(String(e?.message ?? e))?.[1] ?? 'failed'
    if (u.stuck === 'deck_trashed' || u.stuck === 'deck_gone') { D.gone = u.stuck === 'deck_trashed' ? 'trashed' : 'gone'; drawBands() }
    else if (u.stuck === 'slide_gone') { if (!D.lost.has(u.slide)) { lose(u.slide, D.info.order); refresh() } }
    else if (u.stuck === 'changed_elsewhere') { want(u.slide); drawTold(u.slide) }
    else sayError(e)
    drawSaved()
    PANELS.told(u)
  }
  function noteTyped(id, el) {
    let n = D.noted.get(id)
    if (!n) {
      if (el.value === el.was) return
      const d = D
      n = { what: 'note', slide: id, was: el.was, text: '', stuck: null, saving: null, timer: 0, store: (force) => saveNote(n, force), toss: () => { clearTimeout(n.timer); d.noted.delete(id) }, words: () => n.text }
      D.noted.set(id, n)
    }
    n.text = el.value
    clearTimeout(n.timer)
    if (!needsAnswer(n)) n.timer = setTimeout(() => saveNote(n), 800)
  }
  async function saveNote(n, force = false) {
    const mine = D
    clearTimeout(n.timer)
    if (n.saving) await n.saving
    if (mine.noted.get(n.slide) !== n) return true
    if (needsAnswer(n) && !force) return false
    const { text } = n
    n.saving = (async () => {
      try {
        await send('slide.set', { slides: [n.slide], set: { notes: text }, was: n.was, force })
        Object.assign(n, { stuck: null, was: text })
        if (n.text === text) n.toss()
        const el = noteField(n.slide)
        if (el) { el.was = text; TYPED.saved(el, text) }
      } catch (e) { if (mine === D) fail(e, n) } finally { n.saving = null }
    })()
    await n.saving
    if (mine === D) { drawSaved(); if (view(n.slide)) refill(n.slide) }
    return mine.noted.get(n.slide) !== n
  }
  const noteField = (id) => leaf(id)?.querySelector('.notes textarea')
  function titleTyped(value) {
    const mine = D, u = { what: 'title', slide: 0, stuck: null, text: value, toss: () => { if (mine.titled === u) mine.titled = null }, words: () => value, async store() {
      if (mine.titled !== u) return true
      try { await send('deck.set', { id: mine.id, title: value }); u.toss() } catch (e) { if (mine === D) fail(e, u) }
      if (mine === D) drawSaved()
      return mine.titled !== u
    } }
    D.titled = u
    u.store()
  }

  /** One change, sent as it is. Throws what the server says. */
  async function send(method, args) {
    const mine = D
    D.pending++
    drawSaved()
    try {
      const c = await call(method, { deck: D.id, ...args })
      if (mine === D) take(c)
      return c
    } finally { mine.pending--; if (mine === D) drawSaved() }
  }
  /** A change of the person: what is being written is saved first. Null when it did not work, which is said. */
  async function change(method, args, { inField = false } = {}) {
    if (!inField && !(await settle())) return null
    try { return await send(method, args) } catch (e) { trouble(e); return null }
  }
  function take(c) {
    if (!c?.deck?.order) return
    const was = D.info
    keepLost(c.deck.order)
    D.info = c.deck
    const all = c.all || (was && look(was) !== look(c.deck))
    if (all) for (const id of D.views.keys()) D.stale.add(id)
    for (const v of c.slides ?? []) keepView(v, true)
    for (const id of c.gone ?? []) { D.picked.delete(id); if (!D.lost.has(id)) D.views.delete(id) }
    sync()
    for (const v of c.slides ?? []) refill(v.slide.id)
    if (all) wantNear()
    followJob()
  }
  /** Reads slides, up to 40 at a time. */
  let asking = null
  function want(id) {
    D.wanted.add(id)
    asking ??= setTimeout(async () => {
      asking = null
      const mine = D, ids = [...D.wanted].filter((x) => D.info.order.includes(x)).slice(0, 40)
      for (const x of ids) D.wanted.delete(x)
      if (ids.length) try {
        const { slides } = await call('slides.view', { deck: D.id, ids })
        if (mine !== D) return
        for (const v of slides) { keepView(v); refill(v.slide.id) }
      } catch (e) { if (mine === D) sayError(e) }
      if (mine === D && D.wanted.size) want([...D.wanted][0])
    }, 20)
  }
  function wantNear() { for (const el of D.near) { const id = +el.dataset.id; if (D.stale.has(id) || !view(id)) want(id) } }
  async function reload() {
    if (!D?.info) return
    const mine = D
    let r
    try { r = await call('deck.get', { id: D.id }) } catch (e) { if (/deck_gone/.test(String(e?.message))) return () => { D.gone = 'gone'; drawBands() }; throw e }
    if (D.rest === 'versions') { take0(r); return VERSIONS.reload() }
    return () => {
      if (mine !== D || !byId('stage')) return
      take0(r)
      D.gone = r.trashed ? 'trashed' : ''
      sync()
      for (const v of r.slides) refill(v.slide.id)
      wantNear()
      followJob()
      loadSuggestion()
    }
  }
  function trouble(e) {
    const why = /error\.(deck_trashed|deck_gone)/.exec(String(e?.message ?? e))?.[1]
    if (why) { D.gone = why === 'deck_trashed' ? 'trashed' : 'gone'; drawBands() }
    else if (/error\.(changed_elsewhere|slide_gone)/.test(String(e?.message ?? e))) refresh()
    sayError(e)
  }

  /** Shows the slides in another look without saving it: `{ theme }`, or null for what is saved. */
  function preview(look1) {
    if (!D || (!look1 && !D.look)) return
    D.look = look1
    D.looks = new Map()
    for (const id of D.leaves.keys()) fillLeaf(id, true)
  }
  let looking = null
  const lookFor = new Set()
  function wantLook(id) {
    lookFor.add(id)
    looking ??= setTimeout(async () => {
      looking = null
      const { look: asked } = D, ids = [...lookFor].slice(0, 40)
      lookFor.clear()
      try {
        const { slides } = await call('deck.look', { id: D.id, ...asked, ids })
        if (D.look !== asked) return
        for (const v of slides) { D.looks.set(v.slide.id, v); fillLeaf(v.slide.id, true) }
      } catch (e) { sayError(e) }
    }, 20)
  }

  function draw() {
    closeAside()
    WRITE.close()
    WRITE.clear(true)
    stopWatching()
    D.leaves.clear()
    D.frames.clear()
    D.near.clear()
    put('app', h('div', { class: 'screen edit' }, h('header', { id: 'deck-head' }), h('div', { id: 'deck-bands' }),
      h('div', { class: 'work' },
        h('nav', { class: 'film', 'aria-label': t('deck.list') }, h('div', { class: 'top' },
          btn([svg('plus'), t('deck.add')], (e) => addMenu(e.currentTarget, D.cur), '', { id: 'add', 'aria-haspopup': 'menu' }),
          icoBtn(D.words ? 'slide' : 'list', t(D.words ? 'deck.as_pictures' : 'deck.as_words'), () => { D.words = !D.words; drawFilm() }, { class: 'small', id: 'as-words', 'aria-pressed': D.words })),
          h('ol', { id: 'film', role: 'listbox', 'aria-multiselectable': 'true', 'aria-label': t('deck.list') })),
        h('main', { class: 'stage', id: 'stage', tabindex: -1 }))))
    watchPlaces()
    drawHead()
    sync()
    if (D.cur) { setCur(D.cur, true); leaf(D.cur)?.scrollIntoView({ block: 'start', behavior: 'instant' }) }
    followJob()
    loadSuggestion()
    D.gone = D.info.trashed ? 'trashed' : ''
    drawBands()
  }
  function drawFilm() {
    const b = byId('as-words')
    b.replaceChildren(svg(D.words ? 'slide' : 'list'))
    b.setAttribute('aria-pressed', D.words)
    b.setAttribute('aria-label', t(D.words ? 'deck.as_pictures' : 'deck.as_words'))
    b.title = t(D.words ? 'deck.as_pictures' : 'deck.as_words')
    byId('film').classList.toggle('words', D.words)
    for (const id of D.info.order) fillFrame(id, true)
    D.frames.get(D.cur)?.scrollIntoView({ block: 'nearest' })
  }
  const allHidden = () => D.info.order.every((x) => D.marks[x]?.hidden)
  function drawHead() {
    const head = byId('deck-head')
    if (!head) return
    const i = D.info, small = narrow.matches, none = allHidden()
    if (!head.childNodes.length || head.dataset.small !== String(small)) {
      head.dataset.small = small
      const title = h('input', { class: 'title', id: 'deck-title', value: i.title, maxlength: START.limits.title, 'aria-label': t('deck.title'), onkeydown: (e) => { if (entered(e)) e.target.blur(); if (e.key === 'Escape') { D.titled?.toss(); e.target.value = D.info.title; e.target.blur() } }, onchange: (e) => titleTyped(e.target.value.trim()) })
      const fold = !small && [btn([svg('spark'), h('span', { class: 'long' }, t('deck.ask'))], (e) => askAll(e.currentTarget), 'quiet', { id: 'ask', 'aria-label': t('deck.ask'), title: t('deck.ask') }),
        btn([svg('theme'), h('span', { class: 'long' }, t('deck.theme'))], () => PANELS.theme(), 'quiet', { id: 'theme', 'aria-label': t('deck.theme'), title: t('deck.theme') }),
        btn([svg('out'), h('span', { class: 'long' }, t('deck.export'))], () => PANELS.exports(), 'quiet', { id: 'export', 'aria-label': t('deck.export'), title: t('deck.export') })]
      head.replaceChildren(...[icoBtn('back', t('common.back'), () => goTo('')), title, h('span', { class: 'hint saved', id: 'saved', role: 'status' }),
        !small && [icoBtn('undo', t('common.undo'), () => undo('undo'), { id: 'undo' }), icoBtn('redo', t('common.redo'), () => undo('redo'), { id: 'redo' })],
        h('span', { class: 'gap' }), fold, btn([svg('play'), t('deck.show')], startShow, 'accent', { id: 'show' }), icoBtn('more', t('common.menu'), (e) => moreMenu(e.currentTarget), { id: 'more', 'aria-haspopup': 'menu' })].flat().filter(Boolean))
    }
    const title = byId('deck-title')
    title.placeholder = i.name
    if (document.activeElement !== title) title.value = D.titled?.text ?? i.title
    // Korean, Japanese and Chinese letters take the room of two.
    title.size = Math.max(8, Math.ceil([...(title.value || i.name)].reduce((n, c) => n + (c > '\u1100' ? 1.75 : 1), 0)) + 1)
    if (!small) { byId('undo').disabled = !i.undo; byId('redo').disabled = !i.redo }
    const show = byId('show')
    show.disabled = none
    show.title = t(none ? 'deck.show_none' : 'deck.show_hint')
    drawSaved()
  }
  function drawSaved() {
    const el = byId('saved')
    if (!el) return
    const state = unsaved().some((u) => u.stuck) ? 'failed' : D.pending ? 'saving' : 'saved'
    if (el.dataset.state === state) return
    el.dataset.state = state
    el.classList.toggle('bad', state === 'failed')
    el.replaceChildren(...(state === 'failed' ? [t('deck.not_saved'), btn(t('common.retry'), retry, 'quiet')] : [t(`deck.${state}`)]))
  }
  async function retry() { if (await settle()) drawSaved() }
  let undoing = false
  async function undo(what) {
    if (undoing) return
    undoing = true
    try {
      if (!(await settle())) return
      const c = await call(what, { owner: `deck:${D.id}` })
      put('say')
      take(c)
      const id = c.slides?.[0]?.slide.id ?? null
      if (id && ![...D.near].some((el) => +el.dataset.id === id && el.classList.contains('leaf') && inSight(el))) go(id)
      loadSuggestion()
    } catch (e) { sayError(e) } finally { undoing = false }
  }
  async function startShow() {
    if (allHidden()) return say(t('deck.show_none'), { error: true })
    if (await settle()) goTo(`decks/${D.id}/show`)
  }
  function askAll(anchor) {
    const ids = D.picked.size > 1 ? D.info.order.filter((x) => D.picked.has(x)) : []
    PANELS.ask(anchor, { ids })
  }

  function moreMenu(anchor) {
    const i = D.info, small = narrow.matches
    const ratio = (value, name) => ({ text: t(`ratio.${name}`), on: i.ratio === value, run: () => change('deck.set', { id: D.id, ratio: value }) })
    const folded = small ? [['undo', 'undo', t('common.undo'), () => undo('undo'), !i.undo], ['redo', 'redo', t('common.redo'), () => undo('redo'), !i.redo], ['ask', 'spark', t('deck.ask'), () => askAll(byId('more'))], ['theme', 'theme', t('deck.theme'), () => PANELS.theme()], ['export', 'out', t('deck.export'), () => PANELS.exports()]] : []
    menu(anchor, [...folded.map(([, icon, text, run, off]) => ({ icon, text, run, off })), small ? null : false,
      ratio('16:9', 'wide'), ratio('4:3', 'classic'), ratio('grow', 'grow'), null,
      { icon: 'header', text: t('deck.header'), run: () => PANELS.header() }, { icon: 'history', text: t('deck.versions'), run: async () => { if (await mayLeave()) goTo(`decks/${D.id}/versions`) } },
      i.draft > 0 && { icon: 'doc', text: t('deck.outline'), run: () => goTo(`drafts/${i.draft}`) },
      { icon: 'copy', text: t('deck.duplicate'), run: duplicate }, null, { icon: 'trash', text: t('deck.trash'), danger: true, run: trash }].filter((x) => x !== false))
    folded.forEach(([id], n) => { document.querySelectorAll('.menu > button')[n].id = id })
  }
  async function duplicate() {
    if (!(await settle())) return
    try { const { deck } = await call('deck.duplicate', { id: D.id }); await goTo(`decks/${deck}`); say(t('deck.duplicated')) } catch (e) { sayError(e) }
  }
  async function trash() {
    const { id } = D
    if (!(await settle())) return
    try { await call('deck.trash', { ids: [id] }); await goTo(''); say(t('deck.to_trash'), { act: [t('common.undo'), async () => { try { await call('deck.restore', { ids: [id] }); goTo(`decks/${id}`) } catch (e) { sayError(e) } }] }) } catch (e) { sayError(e) }
  }

  function drawBands() {
    const box = byId('deck-bands')
    if (!box) return
    const i = D.info, out = [], job = D.job
    if (D.gone) out.push(h('div', { class: 'band warn', role: 'alert' }, h('span', { class: 'gap' }, t(`deck.${D.gone}`)),
      D.gone === 'trashed' ? btn(t('deck.restore'), restore, 'accent') : [unsaved().length > 0 && btn([svg('copy'), t('deck.copy_words')], () => copyText(unsaved().map((u) => u.words()).join('\n\n'))), btn(t('deck.to_list'), () => { tossAll(); goTo('') }, 'accent')]))
    const left = job?.done >= job?.total ? job?.pictures?.length : 0, how = job && (left ? t('deck.picturing', { n: left }) : t('deck.making', { n: job.total, done: job.done }))
    if (job?.kind === 'make') out.push(h('div', { class: 'making', role: 'status' }, spin(), h('span', { class: 'num' }, how), !left && h('progress', { max: job.total || 1, value: job.done, 'aria-label': how }), h('span', { class: 'gap' }), btn([svg('stop'), t('common.stop')], () => stopJob(job), 'quiet')))
    else if (i.waiting > 0) out.push(h('div', { class: 'band' }, h('span', { class: 'gap' }, t('deck.unfinished', { n: i.waiting })), btn([svg('spark'), t('deck.go_on')], goOn, 'accent')))
    if (job?.kind === 'ask') out.push(h('div', { class: 'band', role: 'status' }, spin(), h('span', { class: 'gap' }, t(D.asking?.add ? 'deck.writing' : 'deck.fixing', { n: D.asking?.ids.length || i.order.length })), btn([svg('stop'), t('common.stop')], () => stopJob(job), 'quiet')))
    if (D.askFailed) out.push(h('div', { class: 'band warn', role: 'alert' }, h('span', { class: 'gap' }, D.askFailed.why, ' ', t('deck.ask_kept')), D.askFailed.args && btn(t('common.retry'), () => ask(D.askFailed.args)), icoBtn('x', t('common.close'), () => { D.askFailed = null; drawBands() }, { class: 'small' })))
    if (D.sug) {
      const n = D.sug.slides.length, one = alone()
      if (!one) out.push(h('div', { class: 'band' }, h('span', { class: 'gap' }, t('deck.fixed', { n })), segment(t('deck.compare'), [[false, t('deck.before')], [true, t('deck.after')]], D.showNew, (v) => { D.showNew = v; for (const id of D.leaves.keys()) refill(id) }), takeButtons()))
      else if (D.cur !== one) out.push(h('div', { class: 'band' }, h('span', { class: 'gap' }, t('deck.fixed', { n })), btn(t('deck.look'), () => go(one))))
    }
    const sig = out.map((x) => x.textContent + x.className).join('|')
    if (box.dataset.sig === sig && !out.some((x) => x.matches('.band')) && job) { box.querySelector('progress')?.setAttribute('value', job.done); return }
    box.dataset.sig = sig
    box.replaceChildren(...out)
  }
  const copyText = (text) => navigator.clipboard?.writeText(text).then(() => say(t('deck.words_copied')), sayError)
  async function restore() {
    try {
      await call('deck.restore', { ids: [D.id] })
      D.gone = ''
      D.info.trashed = null
      for (const u of unsaved()) u.stuck = null
      drawBands()
      retry()
    } catch (e) { sayError(e) }
  }
  async function goOn() {
    try { const r = await call('make', { draft: D.info.draft, ai: START.model, again: D.id }); D.info.job = r.job ?? { key: `make:${D.id}` }; followJob() } catch (e) { sayError(e) }
  }
  async function stopJob(job) { try { await call('job.stop', { key: job.key }) } catch (e) { sayError(e) } }

  let stopWatch = null, watching = ''
  function stopWatching() { stopWatch?.(); stopWatch = null; watching = ''; if (D) D.job = null }
  function followJob() {
    const job = D.info.job
    if (!job?.key || job.key === watching || (job.state && job.state !== 'running') || !byId('stage')) return
    watch(job.key)
  }
  function watch(key) {
    if (key === watching) return
    stopWatch?.()
    watching = key
    const mine = D, kind = key.split(':')[0]
    let drawing = []
    let done = ''
    D.job = { key, kind, done: D.info.done ?? 0, total: D.info.order.length, state: 'running' }
    drawBands()
    stopWatch = watchJob(key, async (job) => {
      if (mine !== D) return
      const over = job?.state !== 'running'
      D.job = over ? null : { ...job, kind }
      if (over) { watching = ''; stopWatch = null }
      const now = `${job?.done}/${job?.pictures ?? ''}`
      if (kind === 'make' && (over || now !== done)) {
        done = now
        D.info.job = null
        await refresh()
        if (mine === D) for (const id of new Set([...drawing, ...(job?.pictures ?? [])])) refill(id)
        drawing = job?.pictures ?? []
      }
      if (kind === 'ask' && over) {
        const asked = D.asking
        D.asking = null
        for (const id of D.leaves.keys()) leaf(id).classList.remove('busy')
        if (job?.state === 'failed') D.askFailed = { why: errorText(job.error), args: asked?.args }
        D.info.job = null
        await refresh()
        await loadSuggestion()
        const first = D.sug?.slides[0]
        if (job?.state === 'done' && first && D.info.order.includes(first.of || first.after) && ![...D.near].some((el) => +el.dataset.id === (first.of || first.after) && inSight(el))) say(t('deck.fixed', { n: D.sug.slides.length }), { act: [t('deck.look'), () => go(first.of || first.after)] })
      }
      if (mine === D) drawBands()
    })
  }
  /** Asks the model. `args` is what `ask` takes without the deck. */
  async function ask(args) {
    if (!(await settle())) return false
    D.askFailed = null
    try {
      const { job } = await call('ask', { deck: D.id, ids: [], words: '', quick: null, lang: null, add_after: null, count: 1, ...args })
      D.asking = { ids: args.ids ?? [], add: args.add_after != null, args }
      for (const [id, l] of D.leaves) l.classList.toggle('busy', !D.asking.add && (!D.asking.ids.length || D.asking.ids.includes(id)))
      watch(job?.key ?? `ask:${D.id}`)
      return true
    } catch (e) { sayError(e); return false }
  }
  async function loadSuggestion() {
    const mine = D
    if (!D.info.suggestion && !D.sug) return
    let s
    try { s = await call('suggestion', { deck: D.id }) } catch (e) { return sayError(e) }
    if (mine !== D || JSON.stringify(s) === JSON.stringify(D.sug)) return
    if (s?.at !== D.sug?.at) Object.assign(D, { showNew: true, sugOld: false })
    D.sug = s
    sync()
    for (const id of D.leaves.keys()) refill(id)
    drawBands()
  }
  const alone = () => D.sug?.slides.length === 1 ? D.sug.slides[0].of || newId(0) : 0
  const newId = (n) => `new${n}`
  const suggested = (id) => D.sug?.slides.find((s, n) => (s.of ? s.of === id : newId(n) === id))
  function takeButtons() {
    if (D.sug.stale || D.sugOld) return [h('span', { class: 'bad' }, t('deck.fix_old')), btn(t('deck.take_anyway'), () => takeFix(true), '', { id: 'take' }), btn(t('deck.ask_again'), () => ask(D.sug.request)), btn(t('deck.drop'), dropFix, 'quiet', { id: 'drop' })]
    return [btn([svg('check'), t('deck.take')], () => takeFix(false), 'accent', { id: 'take' }), btn(t('deck.drop'), dropFix, 'quiet', { id: 'drop' })]
  }
  async function takeFix(force) {
    if (!(await settle())) return
    const n = D.sug.slides.length
    try {
      const c = await send('suggestion.take', { force })
      endFix()
      const ids = (c.slides ?? []).map((v) => v.slide.id)
      if (ids.length && !ids.some((id) => inSight(leaf(id)))) go(ids[0])
      say(t('deck.taken', { n }), { act: [t('common.undo'), () => undo('undo')] })
    } catch (e) {
      if (/suggestion_old/.test(String(e?.message))) { D.sugOld = true; for (const id of D.leaves.keys()) refill(id); drawBands() } else sayError(e)
    }
  }
  async function dropFix() { try { await call('suggestion.drop', { deck: D.id }); endFix() } catch (e) { sayError(e) } }
  function endFix() { D.sug = null; D.sugOld = false; D.info.suggestion = false; sync(); for (const id of D.leaves.keys()) refill(id); drawBands() }

  let sight = null, sized = null
  /** Only slides near the window are drawn. The others keep their room and nothing else. */
  function watchPlaces() {
    sight?.disconnect()
    sized?.disconnect()
    const seen = (list) => {
      for (const { target, isIntersecting } of list) {
        const id = target.dataset.id, real = +id || id
        if (isIntersecting) D.near.add(target)
        else D.near.delete(target)
        target.classList.contains('leaf') ? fillLeaf(real) : fillFrame(real)
      }
    }
    const inStage = new IntersectionObserver(seen, { root: byId('stage'), rootMargin: '900px 0px' }), inFilm = new IntersectionObserver(seen, { root: byId('film'), rootMargin: '400px' })
    sight = { stage: inStage, film: inFilm, disconnect() { inStage.disconnect(); inFilm.disconnect() } }
    sized = new ResizeObserver(() => { for (const el of D.near) if (el.classList.contains('leaf')) scale(el); WRITE.placeAll() })
    sized.observe(byId('stage'))
    byId('stage').addEventListener('scroll', () => { if (!raf) raf = requestAnimationFrame(follow) }, { passive: true })
    const film = byId('film')
    film.addEventListener('keydown', filmKey)
    film.addEventListener('pointerdown', filmDown)
    film.classList.toggle('words', D.words)
  }
  let raf = 0, held = 0
  /** The slide in the middle of the window is the one chosen in the list. */
  function follow() {
    raf = 0
    if (!D || !byId('stage') || performance.now() < held) return
    const box = byId('stage').getBoundingClientRect(), line = box.top + box.height * .4
    let best = null, far = Infinity
    for (const el of D.near) {
      if (!el.classList.contains('leaf') || !+el.dataset.id) continue
      const r = el.getBoundingClientRect(), d = line < r.top ? r.top - line : line > r.bottom ? line - r.bottom : 0
      if (d < far) { far = d; best = +el.dataset.id }
    }
    if (best && best !== D.cur) setCur(best)
  }
  function inSight(el) {
    if (!el) return false
    const r = el.getBoundingClientRect(), s = byId('stage').getBoundingClientRect()
    return r.bottom > s.top + 80 && r.top < s.bottom - 80
  }
  function setCur(id, force = false, { keep = false } = {}) {
    if (!id || (id === D.cur && !force)) return
    leaf(D.cur)?.classList.remove('on')
    D.cur = id
    leaf(id)?.classList.add('on')
    if (!keep) D.picked = new Set([id])
    drawPicked()
    D.frames.get(id)?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    drawBands()
  }
  function drawPicked() { for (const [id, li] of D.frames) { const b = li.firstChild; b.setAttribute('aria-selected', D.picked.has(id)); b.tabIndex = id === D.cur ? 0 : -1 } }
  /** To a slide, chosen by the person. */
  function go(id, opts) {
    setCur(id, true, opts)
    held = performance.now() + 500
    // At once: data read again in the middle of a smooth scroll would leave the slide halfway.
    leaf(id)?.scrollIntoView({ block: 'start', behavior: 'instant' })
  }

  /** The slides in their order, with new ones added and gone ones taken away. What stays is not touched. */
  function sync() {
    const stage = byId('stage'), film = byId('film')
    if (!stage) return
    const { order } = D.info
    for (const [id] of D.lost) if (order.includes(id)) { D.lost.delete(id); for (const u of unsaved()) if (u.slide === id) { u.stuck = null; u.store() } }
    const overs = order.filter((id) => D.marks[id]?.over).length
    if (overs) Object.assign(D, { overs, fitted: false })
    else if (D.overs) { Object.assign(D, { overs: 0, fitted: true }); if (!byId('say').firstChild) say(t('deck.all_fit')) }
    const want = []
    for (const [id, x] of D.lost) if (x.after === 0) want.push(id)
    D.sug?.slides.forEach((s, n) => { if (!s.of && !order.includes(s.after)) want.push(newId(n)) })
    for (const id of order) {
      want.push(id)
      for (const [gone, x] of D.lost) if (x.after === id) want.push(gone)
      D.sug?.slides.forEach((s, n) => { if (!s.of && s.after === id) want.push(newId(n)) })
    }
    const fit = (box, map, ids, make) => {
      for (const [id, el] of map) if (!ids.includes(id)) { sight[box.id].unobserve(el); D.near.delete(el); el.remove(); map.delete(id) }
      let at = box.firstElementChild
      for (const id of ids) {
        let el = map.get(id)
        if (!el) { el = make(id); map.set(id, el); sight[box.id].observe(el) }
        if (el !== at) box.insertBefore(el, at); else at = at.nextElementSibling
      }
      while (at) { const next = at.nextElementSibling; at.remove(); at = next }
    }
    const focus = document.activeElement
    fit(film, D.frames, order, makeFrame)
    fit(stage, D.leaves, want, makeLeaf)
    if (focus?.isConnected && focus !== document.activeElement) focus.focus({ preventScroll: true })
    if (!order.length) stage.append(h('div', { class: 'leaf blankleaf' }, h('p', {}, t('deck.empty')), h('div', {}, btn([svg('plus'), t('deck.add_blank')], () => addBlank(0), 'accent'), btn([svg('spark'), t('deck.add_ask')], (e) => PANELS.ask(e.currentTarget, { after: 0 })))))
    if (!order.includes(D.cur)) { D.cur = 0; const next = nearest(); if (next) setCur(next, true) }
    const total = order.length
    order.forEach((id, n) => { const li = D.frames.get(id); if (li.dataset.n !== `${n + 1}/${total}`) { li.dataset.n = `${n + 1}/${total}`; fillFrame(id, true) } ; leaf(id).setAttribute('aria-label', t('deck.slide_n', { n: n + 1 })) })
    drawPicked()
    drawHead()
    drawBands()
  }
  let lastAt = 0
  const nearest = () => D.info.order[Math.min(lastAt, D.info.order.length - 1)]

  // a slide in the list
  function makeFrame(id) {
    const b = h('button', { class: 'frame', type: 'button', role: 'option', 'aria-selected': 'false', tabindex: -1, onclick: (e) => { if (dragged) return; choose(id, e) }, oncontextmenu: (e) => { e.preventDefault(); if (!D.picked.has(id)) go(id); slideMenu({ x: e.clientX, y: e.clientY }, id) } })
    return h('li', { role: 'presentation', 'data-id': id }, b)
  }
  function fillFrame(id, force = false) {
    const li = D.frames.get(id)
    if (!li) return
    const b = li.firstChild, m = D.marks[id] ?? {}, v = view(id), near = D.near.has(li)
    const sig = [near, D.words, v?.turn, D.stale.has(id), li.dataset.n, m.hidden, m.over, m.state].join()
    if (!force && b.dataset.sig === sig) return
    b.dataset.sig = sig
    li.classList.toggle('hid', !!m.hidden)
    const n = position(id), title = m.title?.replace(/\n/g, ' ') || t('deck.no_title')
    b.setAttribute('aria-label', [t('deck.slide_n', { n }), title, m.hidden && t('deck.hidden'), m.over && t('deck.over')].filter(Boolean).join(', '))
    if (near && !D.words && (!v || D.stale.has(id))) want(id)
    const pic = D.words ? h('span', { class: 'line2' }, title) : near && v?.scene.svg ? paperOf(v.scene, { small: true }) : h('div', { class: 'paper', style: `aspect-ratio: ${v ? `${v.scene.w} / ${v.scene.h}` : shape()}` })
    const marks = h('span', { class: 'marks' }, m.state === 'wait' && h('span', { class: 'tag' }, D.job?.kind === 'make' ? spin() : t('deck.waiting')), m.hidden && h('span', { class: 'tag', title: t('deck.hidden') }, svg('eyeoff', 12)), m.over && h('span', { class: 'tag warn' }, t('deck.over')))
    b.replaceChildren(...(D.words ? [h('span', { class: 'no num' }, n), pic, marks] : [pic, h('span', { class: 'no num' }, n), marks]))
  }
  function refill(id) {
    fillFrame(id)
    fillLeaf(id, true)
  }

  // a slide in the middle
  function makeLeaf(id) {
    const l = h('section', { class: 'leaf', 'data-id': id, onpointerdown: () => { if (+id) setCur(id, false) } , onfocusin: () => { if (+id && D.cur !== id) setCur(id) } }, h('div', { class: 'paper', style: `aspect-ratio: ${shape()}` }))
    if (id === D.cur) l.classList.add('on')
    return l
  }
  /** Draws a slide now that the window has not come near yet, so that something on it can be used. */
  function ready(id) { const l = leaf(id); if (l && !l.classList.contains('full')) { D.near.add(l); fillLeaf(id, true) } }
  const scale = (l) => { const p = l.querySelector(':scope > .paper'); if (p?.dataset.w) p.style.setProperty('--k', p.clientWidth / p.dataset.w) }
  function fillLeaf(id, force = false) {
    const l = leaf(id)
    if (!l) return
    const near = D.near.has(l), full = l.classList.contains('full'), writes = WRITE.fields().some((w) => w.slide === id)
    if (!near && !writes) {
      if (!full || l.contains(document.activeElement)) return
      l.style.minHeight = `${l.offsetHeight}px`
      l.classList.remove('full')
      const p = l.querySelector(':scope > .paper')
      p.replaceChildren()
      l.replaceChildren(p)
      return
    }
    if (full && !force) return
    const tried = D.look && +id ? D.looks.get(id) : null
    if (D.look && +id && !tried) wantLook(id)
    const s = tried ? null : suggested(id), own = view(id), v = tried ?? (s && (D.showNew || !own) ? s.view ?? own : own)
    if (+id && (!own || D.stale.has(id))) want(id)
    if (!v) return
    l.style.minHeight = ''
    l.classList.add('full')
    l.classList.toggle('fix', !!s)
    l.classList.toggle('busy', D.job?.kind === 'ask' && !!D.asking && !D.asking.add && (!D.asking.ids.length || D.asking.ids.includes(id)))
    l.classList.toggle('hid', !!own?.slide.hidden)
    const p = l.querySelector(':scope > .paper'), wasWait = p.classList.contains('wait')
    p.style.aspectRatio = `${v.scene.w} / ${v.scene.h}`
    p.dataset.w = v.scene.w
    const drawn = paperOf(v.scene).firstElementChild, waits = v.slide.state === 'wait' && !s
    p.classList.toggle('wait', waits)
    if (wasWait && !waits && !calm()) p.animate([{ opacity: .2 }, { opacity: 1 }], 180)
    const focus = document.activeElement?.dataset?.spot && p.contains(document.activeElement) ? document.activeElement.dataset.spot : null
    for (const c of [...p.children]) if (!c.classList.contains('writing')) c.remove()
    const readOnly = tried || (s && (D.showNew || s.gone))
    p.prepend(...[drawn, ...(waits ? [h('span', { class: 'waits hint' }, D.job?.kind === 'make' ? [spin(), t('deck.making_one')] : t('deck.waiting'))] : readOnly ? [] : spots(id, v))].filter(Boolean))
    if (s?.gone && D.showNew) p.append(h('span', { class: 'struck', 'aria-label': t('deck.will_go') }))
    scale(l)
    drawAround1(id, l, v, s, waits)
    if (focus) p.querySelector(`[data-spot="${focus}"]`)?.focus({ preventScroll: true })
    if (writes) WRITE.follow(id)
    PANELS.follow(id)
  }
  const BIG = ['accent', 'picture', 'chart']
  function spots(id, v) {
    const { w, h: high, parts } = v.scene
    return [...parts].sort((a, b) => BIG.includes(b.kind) - BIG.includes(a.kind)).map((p) => {
      const pic = BIG.includes(p.kind), x = p.kind === 'list' ? p.x - 30 : p.x
      const on = p.kind === 'todo' ? { role: 'checkbox', 'aria-checked': !!WRITE.where(p.part).line != null && !!v.slide.blocks.find((b) => b.id === WRITE.where(p.part).id)?.items?.[WRITE.where(p.part).line]?.done } : p.kind === 'fold' ? { 'aria-expanded': !!v.slide.blocks.find((b) => b.id === WRITE.where(p.part).id)?.open } : {}
      const empty = pic && !picOf(v, p.part) && p.kind !== 'chart', comes = empty && D.job?.pictures?.includes(id), photo = pic && p.kind !== 'chart' && !empty ? picOf(v, p.part) : 0
      const credit = photo ? (e) => PANELS.credit(e.currentTarget, photo) : null
      return h('button', { class: `spot ${pic ? 'pic' : ''} ${['fold', 'todo'].includes(p.kind) ? 'tick' : ''}`, type: 'button', 'data-spot': p.part, 'aria-label': partName(v, p), ...on,
        style: `left:${x / w * 100}%;top:${p.y / high * 100}%;width:${(p.w + p.x - x) / w * 100}%;height:${p.h / high * 100}%`, onclick: (e) => press(id, p, e), onpointerenter: credit, onfocus: credit }, p.note === 'empty' && h('span', { class: 'btn low' }, svg('pen'), t('panels.chart.empty')), empty && h('span', { class: 'btn' }, comes ? [spin(), t('deck.picture_comes')] : [svg('image'), t('deck.put_picture')]),
        hollow(v, p) && h('span', { class: 'ghost' + (p.part === 'title' || !WRITE.where(p.part).name ? ' sure' : ''), style: `font: ${p.weight} ${p.size / w * 100}cqw/${p.lh} ${p.family}; color: ${p.color}; text-align: ${p.align}` }, t(p.part === 'title' ? 'deck.part.title' : p.kind === 'list' ? 'deck.part.list' : p.part.endsWith('.title') ? 'write.small_title' : p.part.endsWith('.by') ? 'deck.part.by' : 'deck.part.text')))
    })
  }
  const hollow = (v, p) => ['runs', 'list'].includes(p.kind) && WRITE.kept(v.slide.id, p.part).every((x) => !RUNS.plain(x.runs))
  function picOf(v, part) {
    if (part === 'accent') return v.slide.accent.pic
    const at = WRITE.where(part), b = v.slide.blocks.find((x) => x.id === at.id)
    return at.item != null ? b?.items[at.item]?.pic : b?.pic
  }
  /** What a place on the slide is called: 'Title: …'. */
  function partName(v, p) {
    const at = WRITE.where(p.part), b = v.slide.blocks.find((x) => x.id === at.id)
    const kind = p.part === 'title' ? 'title' : p.part === 'accent' ? 'accent' : p.kind === 'fold' ? 'toggle' : p.kind === 'todo' ? 'done' : at.item != null ? `item_${at.name}` : at.row != null ? 'cell' : at.name === 'by' ? 'by' : at.name === 'title' ? 'fold_title' : b?.t === 'text' && b.kind.startsWith('h') ? 'heading' : b?.t ?? 'text'
    const many = p.kind === 'list' ? b?.items.map((x) => RUNS.plain(x.runs)).join(', ') : null
    let words = BIG.includes(p.kind) ? '' : many ?? ''
    if (!many && ['runs', 'cell', 'value'].includes(p.kind)) {
      if (p.part === 'title') words = RUNS.plain(v.slide.title)
      else if (at.item != null) { const x = b?.items[at.item]?.[at.name]; words = typeof x === 'string' ? x : RUNS.plain(x ?? []) } else if (at.row != null) words = b?.rows[at.row]?.[at.col] ?? ''
      else words = RUNS.plain(b?.[at.name || 'runs'] ?? [])
    } else if (p.kind === 'todo') words = RUNS.plain(b?.items[at.line]?.runs ?? [])
    const place = at.item != null ? at.item + 1 : at.row != null ? `${at.row + 1}-${at.col + 1}` : 0
    const label = place ? t(`deck.part.${kind}`, { n: place }) : t(`deck.part.${kind}`)
    return words ? `${label}: ${words.replace(/\s+/g, ' ').slice(0, 80)}` : label
  }
  /** A place on the slide was pressed. */
  async function press(id, p, e) {
    const v = view(id), at = WRITE.where(p.part)
    if (!v) return
    setCur(id)
    D.lastPart = { id, block: at.id }
    if (p.kind === 'todo') {
      const items = structuredClone(v.slide.blocks.find((b) => b.id === at.id).items)
      items[at.line].done = !items[at.line].done
      return change('slide.part', { slide: id, part: `b${at.id}`, value: items, seen: v.slide.rev })
    }
    if (p.kind === 'fold') { const b = v.slide.blocks.find((x) => x.id === at.id); return change('slide.block', { slide: id, op: 'set', block: { ...b, open: !b.open }, seen: v.slide.rev }) }
    if (p.kind === 'chart') return PANELS.chart(id, at.id)
    if (BIG.includes(p.kind)) return PANELS.picture(id, p.part)
    WRITE.open(id, p.part, e?.detail > 0 ? { x: e.clientX, y: e.clientY } : 'end')
  }

  /** What stands around the picture of a slide: its strip, the two versions of a suggestion, what there is to know, and what can come after it. */
  function drawAround1(id, l, v, s, waits) {
    for (const c of [...l.children]) if (c.matches('.strip, .compare')) c.remove()
    const p = l.querySelector(':scope > .paper')
    if (+id && !waits && !D.lost.has(id) && !(s && D.showNew)) p.after(strip(id))
    if (s) {
      const one = alone() === id
      p.after(h('div', { class: 'compare' }, s.of ? segment(t('deck.compare'), [[false, t('deck.before')], [true, t('deck.after')]], D.showNew, (x) => { D.showNew = x; for (const y of D.leaves.keys()) refill(y); drawBands() }) : h('span', { class: 'tag show' }, t('deck.new_slide')), s.gone && h('span', { class: 'tag warn' }, t('deck.will_go')), one && takeButtons()))
    }
    drawTold(id)
    drawAfter(id, v)
  }
  function strip(id) {
    const one = (what, icon, name, run, words = true) => btn([svg(icon), words && h('span', {}, name)], run, '', { 'data-do': what, 'aria-label': name, title: name })
    return h('div', { class: 'strip', role: 'toolbar', 'aria-label': t('deck.strip', { n: position(id) }) },
      one('menu', 'grip', t('common.menu'), (e) => slideMenu(e.currentTarget, id), false), one('layout', 'layout', t('deck.layout'), () => PANELS.layout(id)), one('ground', 'ground', t('deck.ground'), () => PANELS.ground(id)),
      one('insert', 'plus', t('deck.insert'), (e) => insertMenu(e.currentTarget, id)), one('ask', 'spark', t('deck.ask_short'), (e) => PANELS.ask(e.currentTarget, { ids: [id] })))
  }
  function insertMenu(anchor, id) {
    const blank = !RUNS.plain(view(id).slide.title) && !view(id).scene.parts.some((p) => p.part === 'title')
    menu(anchor, [blank && { icon: 'title', text: t('deck.part.title'), run: async () => { if (await change('slide.part', { slide: id, part: 'title', value: [{ t: t('deck.part.title') }], seen: view(id).slide.rev })) WRITE.open(id, 'title', 'all') } },
      ...WRITE.things().flatMap((x) => [x.first && null, { icon: x.icon, text: x.name, run: () => WRITE.add(id, x, D.lastPart?.id === id ? D.lastPart.block : undefined) }].filter((y) => y !== undefined && y !== false))])
  }
  function drawTold(id) {
    const l = leaf(id)
    if (!l) return
    l.querySelector(':scope > .tolds')?.remove()
    const v = view(id), rows = []
    const row = (icon, text, ...acts) => rows.push(h('div', { class: 'told' }, svg(icon), h('span', { class: 'gap' }, text), acts))
    if (D.lost.has(id)) { row('warn', t('deck.slide_gone'), btn(t('deck.put_back'), () => putBack(id), 'accent'), btn(t('deck.leave_out'), () => { forgetLost(id); sync() }, 'quiet')); rows.at(-1).classList.add('bad-told') }
    else for (const u of unsaved()) if (u.slide === id && u.stuck === 'changed_elsewhere') {
      const word = { words: 'elsewhere', note: 'note_elsewhere', chart: 'chart_elsewhere' }[u.what]
      row('warn', t(`deck.${word}`), btn(t('deck.save_mine'), async () => { peek(u, false); if (await u.store(true)) { put('say'); if (u.what === 'words' && !WRITE.isOpen(u)) u.toss(); refill(id) } }, 'accent'),
        u.what === 'chart' || u.peek ? btn(t('deck.use_theirs'), () => { put('say'); u.toss(); refill(id); drawSaved(); PANELS.told(u) }) : btn(t('deck.see_theirs'), () => { peek(u, true); refill(id) }))
      rows.at(-1).classList.add('bad-told')
    }
    if (v && !suggested(id) && v.slide.state !== 'wait') {
      const s = v.slide
      if (s.hidden) row('eyeoff', t('deck.hidden_told'), btn(t('deck.unhide'), () => setSlides([id], { hidden: false })))
      if (s.state === 'outline') row('info', t('deck.from_outline'), btn([svg('spark'), t('deck.rewrite')], () => ask({ ids: [id], quick: 'improve' })))
      if (v.scene.over) row('warn', t('deck.over_told'), btn([svg('spark'), t('deck.fit')], () => ask({ ids: [id], quick: 'fit' })))
      if (s.numbers.length) row('info', t('deck.numbers', { list: s.numbers.join(', ') }), btn([svg('check'), t('deck.numbers_ok')], () => setSlides([id], { numbers: [] })))
      if (s.spare.length) row('image', t('deck.spare'), h('span', { class: 'spares' }, s.spare.map((pic, n) => { const img = h('img', { alt: '' }); picUrl(pic, true).then((u) => { img.src = u }); return h('button', { type: 'button', class: 'spare', 'aria-label': t('deck.spare_use', { n: n + 1 }), title: t('deck.spare_use', { n: n + 1 }), onclick: () => PANELS.useSpare(id, pic) }, img) })))
    }
    if (rows.length) l.querySelector(':scope > .paper').after(h('div', { class: 'tolds' }, rows))
  }
  /** Shows what stands there now in the place of what the person wrote, which is kept. */
  function peek(u, on) {
    u.peek = on
    if (u.what === 'words') { WRITE.close(); u.el.hidden = on }
  }
  const forgetLost = (id) => { for (const u of unsaved()) if (u.slide === id) u.toss(); D.lost.delete(id); D.views.delete(id); drawSaved() }
  /** Writes what is unsaved into a copy of the slide. */
  function putInto(slide, u) {
    if (u.what === 'note') { slide.notes = u.text; return }
    const at = WRITE.where(u.part ?? `b${u.id}`), b = slide.blocks.find((x) => x.id === at.id)
    if (u.what === 'chart') return Object.assign(b, { rows: u.rows, kind: u.kind })
    const now = u.value()
    if (u.part === 'title') slide.title = now
    else if (u.kind === 'list') b.items = now
    else if (at.item != null) b.items[at.item][at.name] = now
    else if (at.row != null) b.rows[at.row][at.col] = now
    else b[at.name || 'runs'] = now
  }
  async function putBack(id) {
    const slide = structuredClone(view(id).slide)
    for (const u of unsaved()) if (u.slide === id) putInto(slide, u)
    try {
      const c = await send('slide.add', { after: D.lost.get(id).after, slides: [slide] })
      forgetLost(id)
      sync()
      go(c.added[0])
    } catch (e) { trouble(e) }
  }
  function drawAfter(id, v) {
    const l = leaf(id), old = l.querySelector(':scope > .after'), typing = l.querySelector('.notes textarea') === document.activeElement && document.activeElement
    if (!+id || D.lost.has(id)) { old?.remove(); return }
    const on = D.notes.has(id), n = D.noted.get(id), saved = v.slide.notes
    if (!typing) l.querySelector(':scope > .notes')?.remove()
    else if (!n && !TYPED.composing) { typing.was = saved; if (typing.value !== saved) typing.value = saved }
    else if (n) typing.readOnly = !!n.peek
    old?.remove()
    const row = h('div', { class: 'after' }, btn([svg('plus'), t('deck.blank')], () => addBlank(id), 'quiet'), btn([svg('spark'), t('deck.add_ask')], (e) => PANELS.ask(e.currentTarget, { after: id }), 'quiet'),
      btn([svg('note'), t('deck.notes'), (saved || n) && h('span', { class: 'has', title: t('deck.has_notes') })], () => { on ? D.notes.delete(id) : D.notes.add(id); drawAfter(id, view(id)); if (!on) l.querySelector('.notes textarea').focus() }, 'quiet', { 'aria-expanded': on }))
    typing ? l.querySelector(':scope > .notes').before(row) : l.append(...[row, on && notes(id, saved, n)].filter(Boolean))
  }
  function notes(id, saved, n) {
    const field = h('textarea', { class: 'field', rows: 3, maxlength: START.limits.note, value: n && !n.peek ? n.text : saved, readOnly: !!n?.peek, 'aria-label': t('deck.notes_of', { n: position(id) }), placeholder: t('deck.notes_hint'), oninput: (e) => noteTyped(id, e.target), onblur: () => D.noted.get(id)?.store() })
    field.was = saved
    return h('div', { class: 'notes' }, field)
  }

  const setSlides = (slides, set) => change('slide.set', { slides, set })
  const chosen = (id) => D.picked.has(id) ? D.info.order.filter((x) => D.picked.has(x)) : [id]
  function addMenu(anchor, after) {
    menu(anchor, [{ icon: 'plus', text: t('deck.add_blank'), run: () => addBlank(after) }, { icon: 'spark', text: t('deck.add_ask'), run: () => PANELS.ask(byId('add'), { after }) }, { icon: 'paste', text: t('deck.paste'), off: !CLIP.length, run: () => pasteSlides() }])
  }
  async function addBlank(after) {
    const c = await change('slide.add', { after })
    if (c) { go(c.added[0]); requestAnimationFrame(() => { const v = view(c.added[0]); if (v?.scene.parts.some((p) => p.part === 'title')) WRITE.open(c.added[0], 'title', 'all') }) }
  }
  async function remove(ids) {
    lastAt = Math.max(0, Math.min(...ids.map((x) => D.info.order.indexOf(x))))
    if (await change('slide.delete', { ids })) say(t('deck.deleted', { n: ids.length }), { act: [t('common.undo'), () => undo('undo')] })
  }
  async function copySlides(ids) {
    if (!(await settle())) return
    try { CLIP = (await call('slide.copy', { deck: D.id, ids })).slides; say(t('deck.copied', { n: ids.length })) } catch (e) { sayError(e) }
  }
  async function pasteSlides() {
    if (!CLIP.length) return
    const last = D.info.order.filter((x) => D.picked.has(x)).at(-1) ?? D.cur
    const c = await change('slide.add', { after: last || 0, slides: CLIP })
    if (!c) return
    go(c.added[0])
    pickAll(c.added)
    say(t('deck.pasted', { n: c.added.length }), { act: [t('common.undo'), () => undo('undo')] })
  }
  function pickAll(ids) { D.picked = new Set(ids); drawPicked() }
  async function duplicateSlides(ids) { const c = await change('slide.duplicate', { ids }); if (c?.added) { go(c.added[0]); pickAll(c.added) } }
  async function move(ids, after) {
    const c = await change('slide.move', { ids, after })
    if (!c) return
    pickAll(ids)
    if (c.lost) say(t('deck.move_lost'))
    D.frames.get(ids[0])?.scrollIntoView({ block: 'nearest' })
    held = performance.now() + 300
    leaf(D.cur)?.scrollIntoView({ block: 'start', behavior: 'instant' })
  }
  function shift(ids, by) {
    const o = D.info.order, first = o.indexOf(ids[0]), last = o.indexOf(ids.at(-1))
    if (by < 0 && first > 0) move(ids, o[first - 2] ?? 0)
    if (by > 0 && last < o.length - 1) move(ids, o[last + 1])
  }
  function slideMenu(anchor, id) {
    const ids = chosen(id), o = D.info.order, n = o.indexOf(ids[0]), many = ids.length > 1, all = ids.every((x) => D.marks[x]?.hidden), blocks = view(id)?.slide.blocks ?? [], cut = D.lastPart?.id === id && blocks.findIndex((b) => b.id === D.lastPart.block) > 0 ? D.lastPart.block : blocks[1]?.id
    menu(anchor, [
      { icon: 'plus', text: t('deck.add_after'), run: () => addBlank(ids.at(-1)) }, { icon: 'copy', text: t('common.copy'), hint: key('C'), run: () => copySlides(ids) }, { icon: 'paste', text: t('deck.paste'), hint: key('V'), off: !CLIP.length, run: () => pasteSlides() }, { icon: 'slide', text: t('deck.duplicate'), hint: key('D'), run: () => duplicateSlides(ids) }, null,
      { icon: 'arrowup', text: t('deck.move_up'), off: n < 1, run: () => shift(ids, -1) }, { icon: 'arrowdown', text: t('deck.move_down'), off: o.indexOf(ids.at(-1)) >= o.length - 1, run: () => shift(ids, 1) },
      !many && { icon: 'split', text: t('deck.split'), off: !cut, hint: cut ? null : t('deck.split_no'), run: () => WRITE.splitAt(id, cut) }, !many && { icon: 'merge', text: t('deck.merge'), off: n < 1, run: async () => { const up = o[n - 1]; if (await change('slide.merge', { slide: id })) { go(up); say(t('deck.merged'), { act: [t('common.undo'), () => undo('undo')] }) } } }, null,
      { icon: all ? 'eye' : 'eyeoff', text: t(all ? 'deck.unhide' : 'deck.hide'), run: () => setSlides(ids, { hidden: !all }) }, { icon: 'out', text: t('deck.export_these', { n: ids.length }), run: () => PANELS.exports(ids) },
      { icon: 'trash', text: t('deck.delete', { n: ids.length }), danger: true, run: () => remove(ids) },
    ])
  }
  const key = (k) => (/Mac/.test(navigator.platform) ? '⌘' : 'Ctrl+') + k

  let anchor = 0
  function choose(id, e) {
    if (e.shiftKey && anchor) {
      const o = D.info.order, [a, b] = [o.indexOf(anchor), o.indexOf(id)].sort((x, y) => x - y)
      go(id, { keep: true })
      return pickAll(o.slice(a, b + 1))
    }
    if (e.metaKey || e.ctrlKey) {
      const next = new Set(D.picked)
      next.has(id) && next.size > 1 ? next.delete(id) : next.add(id)
      if (next.has(id)) go(id, { keep: true })
      return pickAll([...next])
    }
    anchor = id
    go(id)
    D.frames.get(id).firstChild.focus({ preventScroll: true })
  }
  function filmKey(e) {
    const o = D.info.order, at = o.indexOf(D.cur), by = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key]
    if (by && !e.metaKey && !e.altKey) {
      e.preventDefault()
      const next = o[at + by]
      if (!next) return
      if (e.shiftKey) { anchor ||= D.cur; go(next, { keep: true }); const [a, b] = [o.indexOf(anchor), at + by].sort((x, y) => x - y); pickAll(o.slice(a, b + 1)) } else { anchor = next; go(next) }
      D.frames.get(next).firstChild.focus({ preventScroll: true })
    } else if (by && e.altKey) { e.preventDefault(); shift(o.filter((x) => D.picked.has(x)), by) }
    if ((e.key === 'Delete' || e.key === 'Backspace') && D.picked.size) { e.preventDefault(); remove(o.filter((x) => D.picked.has(x))) }
    if (e.key === 'Enter') { e.preventDefault(); const first = view(D.cur)?.scene.parts.find((p) => p.kind === 'runs'); if (first) WRITE.open(D.cur, first.part) }
  }
  let dragged = false
  function filmDown(e) {
    const li = e.target.closest('li')
    dragged = false
    if (!li || e.button || e.pointerType === 'touch') return
    const film = byId('film'), id = +li.dataset.id, from = [e.clientX, e.clientY], flat = narrow.matches
    let ids = null, spot = null, roll = 0, last = e
    const mark = () => {
      for (const x of D.frames.values()) x.classList.remove('before', 'after')
      const list = [...D.frames.values()]
      let el = list.find((x) => { const r = x.getBoundingClientRect(); return flat ? last.clientX < r.left + r.width / 2 : last.clientY < r.top + r.height / 2 })
      spot = el ? D.info.order[D.info.order.indexOf(+el.dataset.id) - 1] ?? 0 : D.info.order.at(-1)
      if (el) el.classList.add('before')
      else { el = list.at(-1); el.classList.add('after') }
    }
    const step = () => {
      const r = film.getBoundingClientRect(), p = flat ? last.clientX - r.left : last.clientY - r.top, size = flat ? r.width : r.height
      const by = p < 40 ? -10 : p > size - 40 ? 10 : 0
      if (by) { film.scrollBy(flat ? { left: by, behavior: 'instant' } : { top: by, behavior: 'instant' }); mark() }
      roll = requestAnimationFrame(step)
    }
    const move1 = (ev) => {
      last = ev
      if (!ids) {
        if (Math.hypot(ev.clientX - from[0], ev.clientY - from[1]) < 6) return
        dragged = true
        ids = chosen(id)
        document.body.classList.add('dragging')
        for (const x of ids) D.frames.get(x).classList.add('moves')
        roll = requestAnimationFrame(step)
      }
      ev.preventDefault()
      mark()
    }
    const end = (ev) => {
      removeEventListener('pointermove', move1)
      removeEventListener('pointerup', end)
      removeEventListener('pointercancel', end)
      cancelAnimationFrame(roll)
      document.body.classList.remove('dragging')
      for (const x of D.frames.values()) x.classList.remove('before', 'after', 'moves')
      setTimeout(() => { dragged = false })
      if (!ids || ev.type === 'pointercancel') return
      while (spot && ids.includes(spot)) spot = D.info.order[D.info.order.indexOf(spot) - 1] ?? 0
      const rest = D.info.order.filter((x) => !ids.includes(x)), at = spot ? rest.indexOf(spot) + 1 : 0
      const next = [...rest.slice(0, at), ...ids, ...rest.slice(at)]
      if (next.join() !== D.info.order.join()) move(ids, spot)
    }
    addEventListener('pointermove', move1)
    addEventListener('pointerup', end)
    addEventListener('pointercancel', end)
  }

  let pasting
  function onKey(e) {
    if (!D?.info) return
    if (D.rest === 'show') return SHOW.key(e)
    if (D.rest === 'versions') { if (e.key === 'Escape') goTo(`decks/${D.id}`); return }
    const meta = e.metaKey || e.ctrlKey, field = e.target.closest?.('input, textarea, select'), writes = !!WRITE.at && e.target.closest?.('.writing, .ribbon')
    if (e.key === 'Escape') { if (WRITE.at) return WRITE.close(); if (PANELS.escape()) e.preventDefault(); return }
    if (!meta || e.isComposing) return
    const k = e.key.toLowerCase()
    if (k === 'enter' && !e.shiftKey) { e.preventDefault(); return startShow() }
    if (k === 'p' && !e.shiftKey) { e.preventDefault(); return PANELS.exports() }
    if (k === 'z' && !field) { e.preventDefault(); return undo(e.shiftKey ? 'redo' : 'undo') }
    if (field) return
    const ids = D.info.order.filter((x) => D.picked.has(x))
    if (k === 'd' && ids.length) { e.preventDefault(); return duplicateSlides(writes ? [D.cur] : ids) }
    if (writes) return
    if (k === 'c' && ids.length && getSelection().isCollapsed) { e.preventDefault(); return copySlides(ids) }
    if (k === 'v') { clearTimeout(pasting); pasting = setTimeout(pasteSlides, 80) }
  }
  document.addEventListener('paste', (e) => {
    if (U.place?.startsWith('decks/') !== true || !byId('stage') || e.target.closest?.('input, textarea, .writing')) return
    if (e.clipboardData.files.length) { clearTimeout(pasting); e.preventDefault(); PANELS.dropped(e.clipboardData.files) }
  })
  const holdsFiles = (e) => byId('stage') && e.dataTransfer?.types.includes('Files')
  document.addEventListener('dragover', (e) => { if (holdsFiles(e)) e.preventDefault() })
  document.addEventListener('drop', (e) => {
    if (!holdsFiles(e)) return
    e.preventDefault()
    const l = e.target.closest?.('.leaf[data-id]'), spot = e.target.closest?.('.spot.pic')
    if (l && +l.dataset.id) setCur(+l.dataset.id)
    PANELS.dropped(e.dataTransfer.files, spot?.dataset.spot)
  })
  narrow.addEventListener('change', () => { if (byId('deck-head')) drawHead() })

  const tossAll = () => { for (const u of unsaved()) u.toss() }
  const closeAside = () => PANELS.closeAside(true)
  SCREENS.decks = {
    open, turn, reload,
    draw() { if (D?.info) D.rest === 'versions' ? VERSIONS.draw() : (draw(), D.rest === 'show' && SHOW.open()) },
    async leave() {
      if (!D) return
      if (D.info && !(await mayLeave())) return false
      closeAside()
      SHOW.close()
      tossAll()
      WRITE.clear()
      stopWatching()
      sight?.disconnect()
      sized?.disconnect()
    },
    files: (items) => PANELS.dropped(items),
    key: onKey,
  }

  return { view, leaf, paper, palette, partName, press, setCur, go, change, send, take, trouble, settle, fail, needsAnswer, putInto, undo, ask, preview, ready, setSlides, position, nameOf, refill, watch, want,
    get D() { return D }, get info() { return D.info }, get cur() { return D.cur }, get picked() { return D.info.order.filter((x) => D.picked.has(x)) } }
})()
