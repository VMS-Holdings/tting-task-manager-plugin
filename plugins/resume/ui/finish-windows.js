// The windows of the last step: templates, photo, order, earlier versions, asking the AI, spelling, and the check before a file.
const TEMPLATES = { simple: ['basic', 'neat', 'formal', 'academic', 'center'], clear: ['blue', 'black', 'book', 'green', 'navy'], compact: ['compact', 'compact_sans', 'compact_band'], creative: ['stripe', 'band', 'columns', 'columns_orange', 'typewriter'] }
const ALL_TEMPLATES = Object.values(TEMPLATES).flat()

// ---------- templates ----------
function openTemplates() {
  const { id } = O
  const papers = new Map()
  const wanted = []
  let shown = 'all'
  let running = false
  let closed = false
  const lists = { all: () => ALL_TEMPLATES, starred: () => ALL_TEMPLATES.filter((k) => S.starred.includes(k)), recent: () => S.recent.filter((k) => ALL_TEMPLATES.includes(k)), ...Object.fromEntries(Object.entries(TEMPLATES).map(([k, v]) => [k, () => v])) }
  const nav = h('nav', { 'aria-label': t('fin.tpl.groups') })
  const grid = h('div', { class: 'f-tpls' })
  const note = h('p', { class: 'f-tpl-note', hidden: O.has_words }, t('fin.tpl.sample'))

  const fill = (key) => {
    const box = grid.querySelector(`[data-template="${key}"] .f-v`)
    if (box && papers.has(key)) box.replaceChildren(paperSvg(papers.get(key), 0, { photo: Fin.photo }))
  }
  async function next() {
    if (running) return
    running = true
    while (wanted.length && !closed) {
      const only = wanted.splice(0, 2).filter((k) => !papers.has(k))
      if (!only.length) continue
      try {
        const r = await call('templates', { id, only })
        for (const k of only) if (r.papers[k]) { papers.set(k, r.papers[k]); fill(k) }
      } catch (e) { sayError(e); wanted.length = 0 }
    }
    running = false
  }
  const seen = new IntersectionObserver((all) => {
    for (const e of all) {
      const key = e.target.dataset.template
      const at = wanted.indexOf(key)
      if (e.isIntersecting && at < 0 && !papers.has(key)) wanted.push(key)
      if (!e.isIntersecting && at >= 0) wanted.splice(at, 1)
    }
    next()
  }, { root: grid, rootMargin: '120px' })

  function star(key) {
    const starred = S.starred.includes(key) ? S.starred.filter((k) => k !== key) : [...S.starred, key]
    S.starred = starred
    setView('starred', starred)
    drawNav()
    if (shown === 'starred') drawGrid()
    else mark()
  }
  function choose(key) {
    if (O.doc.look.template === key) return
    S.recent = [key, ...S.recent.filter((k) => k !== key)].slice(0, 10)
    setLook({ template: key }, undefined, 250)
    drawNav()
    mark()
  }
  function mark() {
    for (const el of grid.querySelectorAll('[data-template]')) {
      const key = el.dataset.template
      const on = O.doc.look.template === key
      const kept = S.starred.includes(key)
      el.classList.toggle('on', on)
      el.querySelector('.f-now').hidden = !on
      el.querySelector('.f-pick').setAttribute('aria-pressed', on ? 'true' : 'false')
      const s = el.querySelector('.f-star')
      s.classList.toggle('on', kept)
      s.setAttribute('aria-pressed', kept ? 'true' : 'false')
    }
  }
  function drawNav() {
    nav.replaceChildren(...Object.keys(lists).map((k) => h('button', { type: 'button', class: k === shown ? 'on' : '', 'aria-current': k === shown ? 'true' : null, onclick: () => { shown = k; drawNav(); drawGrid(); nav.querySelector('.on').focus() } },
      h('span', {}, ['all', 'starred', 'recent'].includes(k) ? t(`fin.tpl.${k}`) : t(`group.${k}`)), h('small', {}, comma(lists[k]().length)))))
  }
  function drawGrid() {
    seen.disconnect()
    wanted.length = 0
    const keys = lists[shown]()
    grid.scrollTop = 0
    grid.replaceChildren(...(keys.length ? keys.map((key) => h('div', { class: 'f-t1', 'data-template': key },
      h('span', { class: 'f-now' }, t('fin.tpl.now')),
      h('div', { class: 'f-v', 'aria-hidden': 'true' }),
      h('div', { class: 'f-c' }, h('div', {}, h('button', { type: 'button', class: 'f-pick', onclick: () => choose(key) }, t(`template.${key}.name`)), h('small', {}, t(`template.${key}.about`))),
        h('button', { type: 'button', class: 'icon f-star', 'aria-label': t('fin.tpl.star', { name: t(`template.${key}.name`) }), title: t('fin.tpl.star', { name: t(`template.${key}.name`) }), onclick: () => star(key) }, svg('mark', 17))))) : [h('p', { class: 'f-nothing' }, t(shown === 'starred' ? 'fin.tpl.no_starred' : 'fin.tpl.no_recent'))]))
    keys.forEach(fill)
    mark()
    for (const el of grid.querySelectorAll('[data-template]')) seen.observe(el)
  }
  drawNav()
  drawGrid()
  dialog({ title: t('fin.templates'), width: 'min(80vw, 960px)', cls: 'tpl-dlg', body: h('div', { class: 'f-tpl' }, nav, h('div', { class: 'f-tpl-main' }, note, grid)), onclose: () => { closed = true; seen.disconnect() } })
}

// ---------- order ----------
function openOrder(anchor) {
  const box = h('div', { class: 'f-order' })
  let inside = null
  const shownOnes = () => O.doc.sections.filter((s) => s.shown)
  const line = (part, name, rows, i, { into, off, small } = {}) => h('div', { class: 'f-ol', 'data-part': part, 'data-id': part },
    into ? h('button', { type: 'button', class: 'f-into', onclick: into }, h('span', {}, name), small && h('small', {}, small), svg('right', 14)) : h('span', { class: 'f-into' }, h('span', {}, name), small && h('small', {}, small)),
    ...[['up', -1], ['down', 1]].map(([icon, by]) => h('button', { type: 'button', class: 'icon', 'data-way': icon, title: t(`fin.order_${icon}`), 'aria-label': t(`fin.order_${icon}_of`, { name }), disabled: off || i + by < 0 || i + by >= rows.length, onclick: () => go1(part, rows, i, by, icon) }, svg(icon, 15))))
  async function go1(part, rows, i, by, icon) {
    await moveTo(part, rows, i + by)
    draw()
    const row = box.querySelector(`[data-part="${CSS.escape(part)}"]`)
    const b = row?.querySelector(`[data-way="${icon}"]`)
    ;(b?.disabled ? row.querySelector('[data-way]:not(:disabled)') : b)?.focus()
  }
  function draw() {
    if (inside && section(inside)?.shown) {
      const s = section(inside)
      const entries = s.entries.filter((e) => !e.hidden)
      const rows = entries.map((e) => `${inside}/${e.id}`)
      box.replaceChildren(...[
        h('button', { type: 'button', class: 'f-back', onclick: () => { const was = inside; inside = null; draw(); box.querySelector(`[data-part="${was}"] .f-into`)?.focus() } }, svg('left', 15), h('b', {}, tabName(inside))),
        s.by_date && entries.length > 1 && h('div', { class: 'f-why' }, h('p', {}, t('fin.sorted')), btn(t('fin.sort_off'), async () => { await sortOff(inside); draw() })),
        ...entries.map((e, i) => line(rows[i], partName(rows[i]), rows, i, { off: s.by_date, small: e.f.company ?? e.f.org ?? e.f.school ?? e.f.issuer ?? '' })),
      ].filter(Boolean))
      return
    }
    inside = null
    const rows = shownOnes().map((s) => s.kind)
    box.replaceChildren(h('b', { class: 'f-cap1' }, t('fin.order_title')), ...rows.map((k, i) => line(k, tabName(k), rows, i, { into: k !== 'summary' && section(k).entries.some((e) => !e.hidden) ? () => { inside = k; draw(); box.querySelector('.f-back').focus() } : null })),
      h('button', { type: 'button', class: 'link f-reset', onclick: async () => { try { await apply(await call('order.save', { id: O.id, reset: true })) } catch (e) { sayError(e) } draw() } }, svg('undo', 14), t('fin.order_reset')))
  }
  draw()
  Fin.onchange = draw
  popover(anchor, box, { onclose: () => { Fin.onchange = null } })
}

// ---------- photo ----------
const FRAME = { w: 250, h: 300 }
const PHOTO_MOST = 800 * 1024
async function openPhoto() {
  const { id } = O
  let image = null
  let zoom = 1
  let at = { x: 0, y: 0 }
  let fresh = false
  const picker = h('input', { type: 'file', accept: 'image/png,image/jpeg,.png,.jpg,.jpeg', hidden: true, onchange: () => { const f = picker.files[0]; picker.value = ''; if (f) take(f) } })
  const stage = h('div', { class: 'f-stage', tabindex: '0', role: 'group', 'aria-label': t('fin.pic.stage') })
  const bar = h('input', { type: 'range', min: 1, max: 4, step: 0.01, 'aria-label': t('fin.pic.zoom'), oninput: () => setZoom1(Number(bar.value)) })
  const bad = h('p', { class: 'f-bad', role: 'alert', hidden: true })
  const body = h('div', { class: 'f-photo' })
  const use = btn(t('fin.pic.use'), save, 'main')
  const other = btn(t('fin.pic.other'), () => picker.click())
  const drop = btn(t('fin.pic.delete'), async () => {
    if (!(await confirmAsk(t('fin.pic.delete_ask'), t('fin.pic.delete_body'), t('fin.pic.delete'), true))) return
    try { const r = await call('photo.delete', { id }); win.close(); Fin.photoOf = null; await apply(r) } catch (e) { sayError(e) }
  }, 'danger')
  const win = dialog({ title: t('fin.photo'), width: 460, cls: 'photo-dlg', body, foot: [other, O.has_photo && drop, h('span', { class: 'gap' }), btn(t('fin.cancel'), () => win.close()), use], onclose: () => { V.files = null } })
  V.files = (items) => { const f = items[0]; f instanceof File ? take(f) : fail('fin.pic.bad_drop') }

  const base = () => Math.max(FRAME.w / image.width, FRAME.h / image.height)
  function keepIn() {
    const k = base() * zoom
    at.x = Math.min(0, Math.max(FRAME.w - image.width * k, at.x))
    at.y = Math.min(0, Math.max(FRAME.h - image.height * k, at.y))
  }
  function paint() {
    keepIn()
    const k = base() * zoom
    image.style.cssText = `width:${image.width * k}px;height:${image.height * k}px;left:calc(50% - ${FRAME.w / 2 - at.x}px);top:calc(50% - ${FRAME.h / 2 - at.y}px)`
    bar.value = zoom
    bar.style.setProperty('--at', `${((zoom - 1) / 3) * 100}%`)
  }
  /** Zooms and keeps the point (`px`, `py`) of the frame where it is. */
  function setZoom1(to, px = FRAME.w / 2, py = FRAME.h / 2) {
    const next = Math.min(4, Math.max(1, to))
    const by = next / zoom
    at = { x: px - (px - at.x) * by, y: py - (py - at.y) * by }
    zoom = next
    fresh = true
    draw()
    paint()
  }
  function fail(key) { bad.textContent = t(key); bad.hidden = false }
  async function take(file) {
    bad.hidden = true
    if (file.size > 10 * 1024 * 1024) return fail('fin.pic.bad_size')
    const head = new Uint8Array(await file.slice(0, 4).arrayBuffer())
    if (!(head[0] === 0xff && head[1] === 0xd8) && !(head[0] === 0x89 && head[1] === 0x50)) return fail('fin.pic.bad_type')
    const url = URL.createObjectURL(file)
    try { await show(url, true) } catch (e) { fail(e.message.startsWith('fin.') ? e.message : 'fin.pic.bad_file') } finally { URL.revokeObjectURL(url) }
  }
  /** Draws the picture upright on a canvas: what the camera said about its turn is used up here. */
  async function show(url, isNew) {
    const img = new Image()
    img.src = url
    await img.decode()
    const [w, tall] = [img.naturalWidth, img.naturalHeight]
    if (Math.min(w, tall) < 100) throw new Error('fin.pic.bad_small')
    const k = Math.min(1, 2400 / Math.min(w, tall), 6000 / Math.max(w, tall))
    const c = h('canvas', { width: Math.round(w * k), height: Math.round(tall * k) })
    const pen = c.getContext('2d')
    pen.fillStyle = '#fff'
    pen.fillRect(0, 0, c.width, c.height)
    pen.drawImage(img, 0, 0, c.width, c.height)
    image = c
    zoom = 1
    fresh = isNew
    at = { x: (FRAME.w - c.width * base()) / 2, y: (FRAME.h - c.height * base()) / 2 }
    draw()
    paint()
  }
  function draw() {
    use.disabled = !image || !fresh
    other.hidden = !image
    if (!image) return body.replaceChildren(h('button', { type: 'button', class: 'f-pick-photo', onclick: () => picker.click() }, svg('face', 34), h('b', {}, t('fin.pic.choose')), h('small', {}, t('fin.pic.rules'))), bad, picker)
    if (stage.firstChild !== image) {
      stage.replaceChildren(image, h('div', { class: 'f-frame' }))
      body.replaceChildren(stage, h('div', { class: 'f-zoomline' }, svg('face', 14), bar, svg('face', 20)), h('p', { class: 'hint' }, t('fin.pic.hint')), bad, picker)
    }
  }
  stage.addEventListener('pointerdown', (e) => {
    if (e.button) return
    stage.setPointerCapture(e.pointerId)
    let last = e
    const move = (ev) => { at.x += ev.clientX - last.clientX; at.y += ev.clientY - last.clientY; last = ev; fresh = true; draw(); paint() }
    stage.addEventListener('pointermove', move)
    stage.addEventListener('lostpointercapture', () => stage.removeEventListener('pointermove', move), { once: true })
  })
  stage.addEventListener('wheel', (e) => {
    e.preventDefault()
    const r = stage.getBoundingClientRect()
    setZoom1(zoom * Math.exp(-e.deltaY / 300), e.clientX - r.left - (r.width - FRAME.w) / 2, e.clientY - r.top - (r.height - FRAME.h) / 2)
  }, { passive: false })
  stage.addEventListener('keydown', (e) => {
    const by = { ArrowLeft: [10, 0], ArrowRight: [-10, 0], ArrowUp: [0, 10], ArrowDown: [0, -10] }[e.key]
    if (by) { e.preventDefault(); at.x += by[0]; at.y += by[1]; fresh = true; draw(); paint() }
    if (e.key === '+' || e.key === '=') setZoom1(zoom + 0.1)
    if (e.key === '-') setZoom1(zoom - 0.1)
  })
  async function save() {
    const k = base() * zoom
    const c = h('canvas', { width: 500, height: 600 })
    const pen = c.getContext('2d')
    pen.imageSmoothingQuality = 'high'
    pen.drawImage(image, -at.x / k, -at.y / k, FRAME.w / k, FRAME.h / k, 0, 0, 500, 600)
    let url
    for (let q = 0.92; q > 0.3; q -= 0.12) { url = c.toDataURL('image/jpeg', q); if (url.length * 0.75 < PHOTO_MOST) break }
    use.disabled = true
    try {
      const r = await call('photo.put', { id, jpg: url.slice(url.indexOf(',') + 1) })
      win.close()
      Fin.photo = url
      Fin.photoOf = null
      await apply(r)
    } catch (e) { sayError(e); use.disabled = false }
  }
  draw()
  if (O.has_photo) {
    const { jpg } = await call('photo.get', { id }).catch(() => ({}))
    if (jpg && !image) await show(`data:image/jpeg;base64,${jpg}`, false).catch(() => {})
  }
}

// ---------- earlier versions ----------
async function openVersions() {
  if (V.tab === 'finish' && !(await Edit.close())) return
  const { id } = O
  const list = h('nav', { 'aria-label': t('fin.versions') })
  const view = h('div', { class: 'f-v-paper' }, spin())
  const back = btn(t('fin.version.restore'), restore, 'main', { disabled: true })
  let on = null
  let photo = null
  const win = dialog({ title: t('fin.versions'), width: 'min(80vw, 860px)', cls: 'ver-dlg', body: h('div', { class: 'f-vers' }, list, view), foot: [h('span', { class: 'gap' }), btn(t('fin.close'), () => win.close()), back] })
  const when = (at) => new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' }).format(at)
  async function pick(v) {
    on = v.id
    for (const b of list.children) { const mine = b.dataset.version === String(v.id); b.classList.toggle('on', mine); b.setAttribute('aria-current', mine ? 'true' : 'false') }
    back.disabled = true
    try {
      const paper = await call('paper', { id, version: v.id })
      if (on !== v.id) return
      view.replaceChildren(...paper.pages.map((_, i) => h('div', { class: 'f-sheet' }, paperSvg(paper, i, { photo }))))
      view.scrollTop = 0
      back.disabled = false
    } catch (e) { sayError(e) }
  }
  async function restore() {
    back.disabled = true
    try {
      const r = await call('version.restore', { id, version: on })
      win.close()
      await apply(r)
      say(t('fin.version.done'), { act: [t('fin.undo'), () => takeBack(id)], ms: 8000 })
    } catch (e) { sayError(e); back.disabled = false }
  }
  try {
    photo = await photoOf(id, O.has_photo)
    const all = await call('versions', { id })
    if (!all.length) { win.el.classList.add('f-none'); back.hidden = true; return view.replaceChildren(h('p', { class: 'f-nothing' }, t('fin.version.none'))) }
    list.replaceChildren(...all.map((v) => h('button', { type: 'button', 'data-version': v.id, onclick: () => pick(v) }, h('b', {}, when(v.at)), h('small', {}, t(`why.${v.why}`)))))
    await pick(all[0])
    list.firstChild.focus()
  } catch (e) { sayError(e) }
}

// ---------- what the AI suggests ----------
/** Plain words with `[__]` marked. */
function marked(text) {
  return text.split(/(\[__\])/).map((s) => (s === '[__]' ? h('mark', { class: 'blank' }, s) : s))
}
function whereOf(card) {
  const kind = kindOf(card.part)
  const name = card.part.includes('/') && !card.part.endsWith('/new') ? partName(card.part) : ''
  const field = card.op === 'set' && card.field && !['did', 'text'].includes(card.field) ? fieldName(card) : ''
  return [tabName(kind), name !== tabName(kind) && name, field].filter(Boolean).join(' · ')
}
function entryWords({ f = {}, did = [] }) {
  const { start, end, year, ...rest } = f
  const words = Object.values(rest).filter((v) => v?.trim())
  const time = [...new Set([start, end].map((v) => showDate(v ?? '')).filter(Boolean))].join(' - ') || showDate(year ?? '')
  return [h('b', {}, words[0] ?? ''), h('div', {}, [...words.slice(1), time].filter(Boolean).join(', ')), did.length > 0 && h('ul', {}, did.map((d) => h('li', {}, marked(d))))]
}
/** Only what differs is coloured, so that one letter in a long sentence is found. */
function change(before, after) {
  const [a, b] = [before, after].map((s) => s.split(/(\s+)/))
  let i = 0
  while (i < a.length && i < b.length && a[i] === b[i]) i++
  let j = 0
  while (j < a.length - i && j < b.length - i && a[a.length - 1 - j] === b[b.length - 1 - j]) j++
  const mid = (l) => l.slice(i, l.length - j).join('')
  const head = a.slice(0, i).join('')
  const tail = a.slice(a.length - j).join('')
  return [head, mid(a) && h('del', {}, mid(a)), mid(a) && mid(b) && ' ', mid(b) && h('ins', {}, marked(mid(b))), tail]
}
function cardBody(card) {
  if (card.op === 'add_entry') return h('ins', { class: 'f-whole' }, entryWords(card.entry ?? {}))
  if (card.op === 'drop_entry') return h('del', { class: 'f-whole' }, card.before || partName(card.part))
  return [card.before && h('del', { class: 'f-whole' }, card.before), card.after && h('ins', { class: 'f-whole' }, marked(card.after))]
}
/** Puts cards in. Each card's `state` says what became of it. */
async function putCards(id, cards) {
  if (V.tab === 'finish' && !(await Edit.close())) return
  const r = await call('ai.apply', { id, cards: cards.map(({ state, ...c }) => c) })
  for (const c of cards) c.state = r.done?.includes(c.n) ? 'done' : r.stale?.includes(c.n) ? 'stale' : 'open'
  if (O?.id === id) await apply(r)
}

// ---------- asking the AI ----------
const Talk = { id: null, said: [], run: 0, busy: false, typed: '' }
function openAgent(on, focus = true) {
  Fin.agent = on
  Fin.side.hidden = !on
  if (!on) { Fin.side.replaceChildren(); syncBar(); foldBar(); resizePaper(); byId('agent')?.focus({ preventScroll: true }); return }
  if (Talk.id !== O.id) Object.assign(Talk, { id: O.id, said: [], run: Talk.run + 1, busy: false, typed: '' })
  const log = h('div', { class: 'f-log', 'aria-live': 'polite' })
  const field = h('textarea', { id: 'agent-say', rows: 3, 'aria-label': t('fin.ask.field'), placeholder: t('fin.ask.example') })
  const send = h('button', { class: 'btn main', type: 'button', onclick: ask }, svg('send', 15), t('fin.ask.send'))
  field.value = Talk.typed
  field.addEventListener('input', () => { Talk.typed = field.value; send.disabled = Talk.busy || !field.value.trim() })
  field.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing && e.keyCode !== 229) { e.preventDefault(); ask() } })
  Fin.side.replaceChildren(h('header', {}, svg('spark', 16), h('b', {}, t('fin.agent')), icoBtn('x', t('fin.close'), () => openAgent(false))), log, h('div', { class: 'f-ask' }, field, h('div', {}, h('small', {}, t('fin.ask.keys')), send)))
  Fin.side.onkeydown = (e) => { if (e.key === 'Escape' && !e.isComposing) { e.stopPropagation(); openAgent(false) } }

  function draw() {
    if (!log.isConnected) return
    send.disabled = Talk.busy || !field.value.trim()
    log.replaceChildren(...(Talk.said.length || Talk.busy ? [] : [h('p', { class: 'f-intro' }, t('fin.ask.intro')), ...['one', 'two', 'three'].map((k) => h('button', { type: 'button', class: 'f-idea', onclick: () => { field.value = t(`fin.ask.idea_${k}`); field.dispatchEvent(new Event('input')); field.focus() } }, t(`fin.ask.idea_${k}`)))]),
      ...Talk.said.map((m) => (m.me ? h('p', { class: 'f-me' }, m.me) : answer(m))),
      Talk.busy && h('div', { class: 'f-busy' }, spin(), h('span', {}, t('fin.ask.busy')), link(t('fin.stop'), stop)) || '')
    // A new answer is read from its beginning, as far as the buttons of its first card are seen too.
    log.scrollTop = Talk.keep ?? (Talk.busy ? log.scrollHeight : ([...log.querySelectorAll('.f-me')].at(-1)?.offsetTop ?? 0) - log.offsetTop - 14)
    if (Talk.fresh) {
      const first = log.querySelector('.f-them:last-child .f-sug.is-open .bs')
      if (first) log.scrollTop += Math.max(0, first.getBoundingClientRect().bottom - log.getBoundingClientRect().bottom + 14)
    }
    Talk.keep = null
    Talk.fresh = false
  }
  const stay = () => { Talk.keep = log.scrollTop; draw() }
  function answer(m) {
    if (m.error) return h('p', { class: 'f-fail', role: 'alert' }, svg('warn', 14), m.error)
    const open = m.cards.filter((c) => c.state === 'open')
    return h('div', { class: 'f-them' }, m.reply && h('p', {}, m.reply),
      open.length > 1 && h('div', { class: 'f-all' }, h('small', {}, t('fin.card.count', { n: open.length })), btn(t('fin.card.all'), () => put(m, open), 'small', { disabled: m.busy })),
      m.cards.map((c) => h('section', { class: `f-sug is-${c.state}` }, h('small', { class: 'f-at' }, whereOf(c)), cardBody(c), c.why && h('small', { class: 'f-reason' }, c.why),
        c.state === 'open' ? h('div', { class: 'bs' }, btn(t('fin.card.no'), () => { c.state = 'dropped'; stay() }, 'small'), btn(t('fin.card.yes'), () => put(m, [c]), 'small main', { disabled: m.busy }))
          : c.state === 'stale' ? h('div', { class: 'f-state is-stale' }, svg('warn', 14), h('span', {}, t('fin.card.stale')), link(t('fin.card.again'), () => ask(m.of)))
            : h('div', { class: `f-state is-${c.state}` }, c.state === 'done' && svg('ok', 14), h('span', {}, t(`fin.card.${c.state}`))))))
  }
  async function put(m, cards) {
    m.busy = true
    stay()
    try { await putCards(Talk.id, cards) } catch (e) { sayError(e) }
    m.busy = false
    stay()
  }
  function stop() { Talk.run++; Talk.busy = false; const last = Talk.said.pop(); if (last?.me && !field.value) { field.value = last.me; Talk.typed = last.me } draw(); field.focus() }
  async function ask(again) {
    const words = typeof again === 'string' ? again : field.value.trim()
    if (!words || Talk.busy) return
    const run1 = ++Talk.run
    const { id } = Talk
    const before = Talk.said.filter((m) => m.me || m.reply).map((m) => (m.me ? { who: 'me', text: m.me } : { who: 'ai', text: m.reply })).slice(-6)
    if (!(await Edit.close())) return
    Talk.said = Talk.said.filter((m) => !m.error)
    Talk.said.push({ me: words })
    Talk.busy = true
    if (typeof again !== 'string') { field.value = ''; Talk.typed = '' }
    draw()
    const r = await call('ai.chat', { id, say: words, before }).catch(() => ({ ok: false }))
    if (run1 !== Talk.run) return
    Talk.busy = false
    Talk.fresh = true
    if (r.ok) Talk.said.push({ reply: r.reply || (r.cards.length ? '' : t('fin.ask.nothing')), cards: r.cards.map((c) => ({ ...c, state: 'open' })), of: words })
    else {
      Talk.said.pop()
      Talk.said.push({ error: t('fin.ask.failed') })
      const now = document.getElementById('agent-say')
      if (now && !now.value) { now.value = words; Talk.typed = words }
    }
    Talk.draw?.()
  }
  Talk.draw = draw
  syncBar()
  foldBar()
  resizePaper()
  draw()
  if (focus) field.focus({ preventScroll: true })
}

// ---------- spelling ----------
async function openSpell() {
  if (V.tab === 'finish' && !(await Edit.close())) return
  const { id } = O
  let round = 0
  let fixes = []
  const body = h('div', { class: 'f-spell', 'aria-live': 'polite' })
  const win = dialog({ title: t('fin.spell'), width: 560, body, foot: [h('span', { class: 'gap' }), btn(t('fin.close'), () => win.close())], onclose: () => { round++ } })
  const tell = (icon, words, ...more) => body.replaceChildren(h('div', { class: 'f-tell' }, icon, h('p', {}, words), more))
  function draw() {
    const left = fixes.filter((f) => f.state === 'open').length
    body.replaceChildren(h('p', { class: 'f-count' }, left ? t('fin.spelling.count', { n: left }) : t('fin.spelling.done')), ...fixes.map((f) => h('section', { class: `f-sug is-${f.state}` }, h('small', { class: 'f-at' }, whereOf(f)), h('p', {}, change(f.before, f.after)), f.why && h('small', { class: 'f-reason' }, f.why),
      f.state === 'open' ? h('div', { class: 'bs' }, btn(t('fin.spelling.keep'), () => { f.state = 'kept'; draw() }, 'small'), btn(t('fin.spelling.fix'), () => fix(f), 'small main'))
        : h('div', { class: `f-state is-${f.state}` }, f.state === 'done' && svg('ok', 14), h('span', {}, t(f.state === 'done' ? 'fin.spelling.fixed' : f.state === 'kept' ? 'fin.spelling.kept' : 'fin.card.stale'))))))
  }
  async function fix(f) {
    try { await putCards(id, [f]) } catch (e) { sayError(e) }
    draw()
    ;(body.querySelector('.f-sug.is-open .main') ?? win.el.querySelector('footer .btn')).focus()
  }
  async function look() {
    const mine = ++round
    tell(spin(), t('fin.spelling.busy'), btn(t('fin.stop'), () => win.close()))
    const r = await call('ai.spell', { id }).catch(() => ({ ok: false }))
    if (mine !== round) return
    if (!r.ok) return tell(svg('warn', 26), t('fin.spelling.failed'), btn(t('error.retry'), look))
    fixes = r.fixes.map((f) => ({ ...f, state: 'open' }))
    if (!fixes.length) return tell(svg('ok', 26), t('fin.spelling.none'))
    draw()
  }
  look()
}

// ---------- before a file is made ----------
/** Shows what is still empty or unsaved. True when the file may be made. */
async function checkBeforeExport() {
  if (V.tab !== 'finish') await flushDraft()
  const c = await call('export.check', { id: O.id })
  const n = c.blanks.length + c.drafts.length + c.missing.length
  if (!n && !c.name_empty && !c.over) return true
  return new Promise((done) => {
    let go1 = false
    const visit = async (part, field, k) => { win.close(); await showPlace(part, field, k) }
    const row = (icon, words, small, on) => h('button', { type: 'button', class: 'f-ck', onclick: on }, svg(icon, 16), h('span', {}, h('b', {}, words), small && h('small', {}, small)), svg('right', 14))
    const places = [
      c.name_empty && [() => visit('contact', 'name'), row('warn', t('fin.check.name'), t('section.contact'), () => visit('contact', 'name'))],
      ...c.blanks.map((b) => [() => visit(b.part, b.field, b.n), row('pen', t('fin.check.blank'), b.text, () => visit(b.part, b.field, b.n))]),
      ...c.drafts.map((p) => [() => visit(p), row('undo', t('fin.check.draft'), whereOf({ part: p }), () => visit(p))]),
    ].filter(Boolean)
    const body = h('div', { class: 'f-check' },
      c.over && h('p', { class: 'f-stop1' }, svg('warn', 16), t('fin.check.over')),
      places.length > 0 && h('p', {}, t('fin.check.intro')), places.map(([, el]) => el),
      c.missing.length > 0 && h('div', { class: 'f-ck f-still' }, svg('warn', 16), h('span', {}, h('b', {}, t('fin.check.missing')), h('small', { class: 'f-glyphs' }, c.missing.join('  ')))))
    const win = dialog({ title: t('fin.check.title'), width: 480, body, onclose: () => done(go1), foot: [
      btn(t('fin.spell'), () => { win.close(); openSpell() }, 'plain'), h('span', { class: 'gap' }),
      !c.over && btn(t('fin.check.anyway'), () => { go1 = true; win.close() }, '', { id: 'export-anyway' }),
      btn(t(places.length ? 'fin.check.back' : 'fin.close'), () => (places.length ? places[0][0]() : win.close()), 'main')] })
  })
}
/** Goes to where a word is missing: on the paper when it is there, or else in its form. */
async function showPlace(part, field, n) {
  if (V.tab === 'finish' && field) {
    const find = () => Fin.paper?.spots.find((s) => s.part === part && s.field === field && (n == null || s.n === n))
    const s = find()
    if (s) return Edit.open(s, { select: '[__]' })
  }
  const [kind, entry] = part.split('/')
  await go(kind, { entry: Number(entry) || undefined })
}
