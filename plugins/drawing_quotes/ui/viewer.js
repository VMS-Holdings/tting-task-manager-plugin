// The drawing: its page, the bands on what was found, moving around, and the window that explains a finding.
const V = {
  file: null, n: 1, zoom: null, tool: 'hand', marks: true, only: new Set(), // zoom: null fits the window, 1 is half the saved picture
  find: null, pop: null, page: null, wait: null, whole: false,
}
const ZOOM_MIN = 0.25, ZOOM_MAX = 8
const PAGE_CACHE = new Map()
const EL = {}

function leaveDrawing() { Object.assign(V, { file: null, n: 1, zoom: null, tool: 'hand', only: new Set(), find: null, pop: null, page: null, wait: null }); FORM = null; closeOriginal() }
const fileOf = (part) => part.files.find((f) => f.id === V.file) ?? part.files.find((f) => f.is_main) ?? part.files[0] ?? null
const symbolic = (part) => new Map(part.findings.map((f) => [f.id, f]))

// ---------- the page ----------
/** { src, w, h, texts } of a page: the saved picture, or drawn from the original from page 11 on. */
function pageOf(file, n) {
  const key = `${file.id}/${n}`
  if (!PAGE_CACHE.has(key)) {
    const work = file.page.some((p) => p.n === n)
      ? call('page.image', { file: file.id, n }).then(({ data, w, h: tall, texts }) => ({ src: data, w, h: tall, texts: texts ?? [] }))
      : original(file).then(async (d) => { const c = await d.draw(n); return { src: URL.createObjectURL(await new Promise((r) => c.toBlob(r))), w: c.width, h: c.height, texts: await d.texts(n) } })
    work.catch(() => PAGE_CACHE.delete(key))
    PAGE_CACHE.set(key, work)
    if (PAGE_CACHE.size > 12) { const [old, was] = PAGE_CACHE.entries().next().value; PAGE_CACHE.delete(old); was.then((p) => p.src.startsWith('blob:') && URL.revokeObjectURL(p.src)).catch(() => {}) }
  }
  return PAGE_CACHE.get(key)
}
async function showPage(part, file, n) {
  const key = `${file.id}/${n}`
  if (V.wait === key) return
  V.wait = key
  try {
    const page = await pageOf(file, n)
    if (V.wait !== key) return
    const picture = h('img', { src: page.src, alt: t('draw.page_of', { name: file.name, n }), draggable: 'false' })
    await picture.decode().catch(() => {})
    if (V.wait !== key) return
    V.page = { ...page, key, picture }
  } catch (e) {
    if (V.wait !== key) return
    console.error(e)
    V.page = { key, failed: true, w: 1100, h: 780, texts: [] }
  }
  EL.sheet.replaceChildren(...[V.page.picture ?? h('p', { class: 'broken' }, t('draw.no_picture'))])
  EL.sharp = null
  size()
  draw()
}
function turnTo(n) { const file = fileOf(U.part); if (n < 1 || n > file.pages || n === V.n) return; V.n = n; V.pop = null; EL.stage.scrollTo(0, 0); draw() }

// ---------- zoom ----------
const roomOf = () => ({ w: EL.stage.clientWidth - 32, h: EL.stage.clientHeight - 32 })
const fits = () => { const r = roomOf(); return Math.max(0.05, Math.min(ZOOM_MAX, r.w / (V.page.w / 2), r.h / (V.page.h / 2))) }
const scaleNow = () => V.zoom ?? fits()
function size() {
  if (!V.page || !EL.stage?.isConnected || roomOf().w <= 0) return
  const w = (V.page.w / 2) * scaleNow()
  Object.assign(EL.sheet.style, { width: `${w}px`, height: `${(w * V.page.h) / V.page.w}px` })
  const pct = byId('zoom'); if (pct) pct.textContent = percent(Math.round(scaleNow() * 100) * 100, 0)
  placePop()
  sharpen()
}
/** `x`, `y`: the point of the window that stays where it is. The middle without one. */
function zoomTo(zoom, x, y) {
  if (!V.page) return
  const box = EL.stage.getBoundingClientRect()
  x ??= box.left + box.width / 2; y ??= box.top + box.height / 2
  const before = EL.sheet.getBoundingClientRect()
  const fx = (x - before.left) / before.width, fy = (y - before.top) / before.height
  V.zoom = zoom == null ? null : Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, zoom))
  size()
  const now = EL.sheet.getBoundingClientRect()
  EL.stage.scrollBy({ left: now.left + fx * now.width - x, top: now.top + fy * now.height - y, behavior: 'instant' })
}
const STEPS = [0.25, 0.33, 0.5, 0.67, 0.8, 1, 1.25, 1.5, 2, 3, 4, 6, 8]
const zoomStep = (way) => { const s = scaleNow(); zoomTo(way > 0 ? STEPS.find((z) => z > s * 1.02) ?? ZOOM_MAX : STEPS.findLast((z) => z < s * 0.98) ?? ZOOM_MIN) }
function zoomBox([x, y, w, tall]) {
  const r = roomOf()
  V.zoom = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Math.min(r.w / ((V.page.w / 2) * w), r.h / ((V.page.h / 2) * tall))))
  size()
  center([x, y, w, tall])
}
function center([x, y, w, tall]) {
  const s = EL.sheet.getBoundingClientRect(), box = EL.stage.getBoundingClientRect()
  EL.stage.scrollBy({ left: s.left + (x + w / 2) * s.width - box.left - box.width / 2, top: s.top + (y + tall / 2) * s.height - box.top - box.height / 2, behavior: 'instant' })
}
/** Beyond the saved picture the part of a PDF that is seen is drawn from the original, over it. */
let sharpTimer, sharpTask = null, sharpTurn = 0
function sharpen() {
  clearTimeout(sharpTimer)
  const mine = ++sharpTurn
  sharpTask?.cancel()
  sharpTask = null
  sharpTimer = setTimeout(async () => {
    const file = U.part && fileOf(U.part), page = V.page
    if (!file || file.kind !== 'pdf' || !page?.picture || !EL.stage.isConnected) return
    const dots = devicePixelRatio || 1, s = EL.sheet.getBoundingClientRect(), box = EL.stage.getBoundingClientRect()
    if (s.width * dots < page.w * 1.15) { EL.sharp?.remove(); EL.sharp = null; return }
    const left = Math.max(s.left, box.left), top = Math.max(s.top, box.top), w = Math.min(s.right, box.right) - left, tall = Math.min(s.bottom, box.bottom) - top
    if (w < 2 || tall < 2) return
    try {
      const { pdf } = await original(file)
      const p = await pdf.getPage(V.n)
      if (mine !== sharpTurn) return
      const one = p.getViewport({ scale: 1 })
      const c = canvasOf(w * dots, tall * dots)
      await paintPdf(p, c, p.getViewport({ scale: (s.width * dots) / one.width, offsetX: (s.left - left) * dots, offsetY: (s.top - top) * dots }), (task) => { sharpTask = task })
      if (mine !== sharpTurn) return
      c.className = 'sharp'
      Object.assign(c.style, { left: `${((left - s.left) / s.width) * 100}%`, top: `${((top - s.top) / s.height) * 100}%`, width: `${(w / s.width) * 100}%`, height: `${(tall / s.height) * 100}%` })
      EL.sharp?.remove()
      EL.sharp = c
      EL.sheet.querySelector('img').after(c)
    } catch (e) { if (e?.name !== 'RenderingCancelledException') console.error(e) }
  }, 180)
}

// ---------- the pieces that are kept while the rest is drawn anew ----------
function stageEl() {
  if (EL.stage) return EL.stage
  EL.sheet = h('div', { class: 'sheet', id: 'sheet' })
  EL.stage = h('div', { class: 'stage', id: 'stage', tabindex: '0', role: 'region' }, h('div', { class: 'room' }, EL.sheet))
  new ResizeObserver(() => size()).observe(EL.stage)
  EL.stage.addEventListener('scroll', () => { placePop(); sharpen() }, { passive: true })
  EL.stage.addEventListener('wheel', (e) => { if (!(e.ctrlKey || e.metaKey)) return; e.preventDefault(); zoomTo(scaleNow() * Math.exp(-Math.max(-60, Math.min(60, e.deltaY)) * 0.008), e.clientX, e.clientY) }, { passive: false })
  EL.stage.addEventListener('pointerdown', drag)
  return EL.stage
}
/** The hand moves the page. The other two draw a box, in parts of the page. */
function drag(e) {
  if (e.button !== 0 || !V.page || e.pointerType === 'touch' && V.tool === 'hand') return
  const { clientX: x, clientY: y } = e
  // A press on the scroll bar is not on the page.
  const box = EL.stage.getBoundingClientRect()
  if (x > box.left + EL.stage.clientWidth || y > box.top + EL.stage.clientHeight) return
  const [sx, sy] = [EL.stage.scrollLeft, EL.stage.scrollTop]
  const over = new AbortController(), on = (kind, work) => addEventListener(kind, work, { signal: over.signal })
  if (V.tool === 'hand') {
    let moved = false
    on('pointermove', (m) => { moved ||= Math.hypot(m.clientX - x, m.clientY - y) > 4; if (moved) { EL.stage.classList.add('held'); EL.stage.scrollTo({ left: sx - m.clientX + x, top: sy - m.clientY + y, behavior: 'instant' }) } })
    on('pointerup', () => { over.abort(); EL.stage.classList.remove('held'); if (moved) addEventListener('click', (c) => c.stopPropagation(), { capture: true, once: true, signal: AbortSignal.timeout(50) }) })
    on('pointercancel', () => { over.abort(); EL.stage.classList.remove('held') })
    return
  }
  e.preventDefault()
  EL.stage.focus({ preventScroll: true })
  const s = EL.sheet.getBoundingClientRect(), rubber = h('div', { class: 'rubber' })
  const at = (m) => [Math.min(1, Math.max(0, (m.clientX - s.left) / s.width)), Math.min(1, Math.max(0, (m.clientY - s.top) / s.height))]
  const [ax, ay] = at(e)
  let drawn = null
  EL.sheet.append(rubber)
  on('pointermove', (m) => { const [bx, by] = at(m); drawn = [Math.min(ax, bx), Math.min(ay, by), Math.abs(bx - ax), Math.abs(by - ay)]; Object.assign(rubber.style, placeAt(drawn)) })
  on('pointercancel', () => { over.abort(); rubber.remove() })
  on('pointerup', () => {
    over.abort()
    rubber.remove()
    if (!drawn || drawn[2] * s.width < 5 || drawn[3] * s.height < 5) return
    const tool = V.tool
    V.tool = 'hand'
    if (tool === 'zoom') { zoomBox(drawn); draw() } else openForm({ box: drawn, page: V.n, file: V.file })
  })
}
const placeAt = ([x, y, w, tall]) => ({ left: `${x * 100}%`, top: `${y * 100}%`, width: `${w * 100}%`, height: `${tall * 100}%` })
const boxStyle = (box) => Object.entries(placeAt(box)).map(([k, v]) => `${k}:${v}`).join(';')

// ---------- drawing it ----------
function viewerPane(part) {
  const file = fileOf(part)
  if (!file) return noDrawing(part)
  if (V.file !== file.id) Object.assign(V, { file: file.id, n: 1, page: null, wait: null })
  const stage = stageEl()
  stage.setAttribute('aria-label', t('draw.page_of', { name: file.name, n: V.n }))
  stage.dataset.tool = V.tool
  return h('div', { class: 'viewer' }, tools(part, file), V.tool === 'pen' && h('div', { class: 'strip pen' }, svg('pen', 14), h('span', {}, t('add.draw')), h('span', { class: 'gap' }), btn(t('add.no_place'), () => { V.tool = 'hand'; openForm({ box: null, page: null, file: file.id }) }, 'quiet', { id: 'list-only' }), icoBtn('x', t('app.close'), () => setTool('hand'), {}, 's')),
    V.find && findBar(file), stage)
}
const setTool = (tool) => { V.tool = V.tool === tool ? 'hand' : tool; draw() }
function tools(part, file) {
  const shut = locked(part)
  return h('div', { class: 'tools', role: 'toolbar', 'aria-label': t('draw.tools') },
    icoBtn('minus', t('draw.out'), () => zoomStep(-1), { id: 'zoom-out' }), h('span', { class: 'pct mono', id: 'zoom', role: 'status', 'aria-label': t('draw.zoom') }, V.page ? percent(Math.round((EL.stage?.isConnected ? scaleNow() : V.zoom ?? 0.4) * 100) * 100, 0) : ''), icoBtn('plus', t('draw.in'), () => zoomStep(1), { id: 'zoom-in' }),
    icoBtn('fit', t('draw.fit'), () => { zoomTo(null); EL.stage.scrollTo(0, 0) }, { id: 'zoom-fit' }), h('i', { class: 'bar' }),
    icoBtn('hand', t('draw.hand'), () => { V.tool = 'hand'; draw() }, { 'aria-pressed': V.tool === 'hand', id: 'hand' }), icoBtn('zoombox', t('draw.zoom_box'), () => setTool('zoom'), { 'aria-pressed': V.tool === 'zoom', id: 'zoom-box' }), icoBtn('search', t('draw.find'), openFind, { 'aria-pressed': !!V.find, id: 'find-text' }),
    h('span', { class: 'gap' }),
    file.pages > 1 && h('span', { class: 'pair' }, icoBtn('prev', t('draw.page_prev'), () => turnTo(V.n - 1), { disabled: V.n <= 1, id: 'page-prev' }), h('span', { class: 'hint pages', role: 'status' }, `${num(V.n)} / ${num(file.pages)}`), icoBtn('next', t('draw.page_next'), () => turnTo(V.n + 1), { disabled: V.n >= file.pages, id: 'page-next' })),
    h('label', {}, h('input', { type: 'checkbox', id: 'marks', checked: V.marks, onchange: (e) => { V.marks = e.target.checked; V.pop = null; draw() } }), t('draw.marks')),
    icoBtn('pen', t(shut ? 'app.locked' : 'draw.pen'), () => setTool('pen'), { 'aria-pressed': V.tool === 'pen', id: 'pen', disabled: shut }),
    h('select', { class: 'field unit', id: 'drawing-unit', 'aria-label': t('draw.unit'), title: t('draw.unit'), disabled: shut, onchange: (e) => change({ drawing_unit: e.target.value }) }, ['mm', 'in'].map((u) => h('option', { value: u, selected: part.drawing_unit === u }, u))))
}
function noDrawing(part) {
  return h('div', { class: 'viewer empty' }, h('div', { class: 'blank' }, svg('file', 28), h('h2', {}, t('draw.none')), h('p', { class: 'hint' }, t('draw.none_body')),
    h('div', { class: 'go' }, btn([svg('up'), t('draw.none_upload')], () => pickFiles(part.id), '', { id: 'add-file', disabled: locked(part) }), btn(t('draw.none_cost'), () => openPart(part.id, 'cost'), '', { id: 'skip-to-cost' }))))
}
/** Puts the bands on the page that is kept. Only those of this page. */
function drawingPainted(part) {
  const file = fileOf(part)
  if (!file) return
  if (V.page?.key !== `${file.id}/${V.n}`) { EL.sheet.classList.add('waiting'); showPage(part, file, V.n) } else EL.sheet.classList.remove('waiting')
  for (const old of [...EL.sheet.children]) if (!old.matches('img, .sharp, .broken')) old.remove()
  if (V.page?.key === `${file.id}/${V.n}`) EL.sheet.append(...marksOn(part, file))
  size()
}
function marksOn(part, file) {
  const here = part.findings.filter((f) => f.file === file.id && f.page === V.n && f.box)
  const out = []
  if (V.only.size) {
    const kept = here.filter((f) => V.only.has(f.group)), holds = (a, b) => b[0] >= a[0] - 0.002 && b[1] >= a[1] - 0.002 && b[0] + b[2] <= a[0] + a[2] + 0.002 && b[1] + b[3] <= a[1] + a[3] + 0.002
    // A box that holds something which stays, such as the title block, would cover it.
    for (const f of here) if (!V.only.has(f.group) && !kept.some((k) => holds(f.box, k.box))) out.push(h('div', { class: 'white', style: boxStyle(f.box) }))
  }
  if (V.marks) {
    const chosen = new Set(V.pop?.ids ?? [])
    const area = (f) => f.box[2] * f.box[3]
    for (const f of here.filter((x) => !V.only.size || V.only.has(x.group)).sort((a, b) => area(b) - area(a))) {
      const { id } = f
      out.push(h('button', { class: `band g-${f.group}${f.proof === 'match' || f.by === 'person' ? '' : ' look'}`, type: 'button', 'data-id': id, 'data-by': f.by, style: boxStyle(f.box), 'aria-pressed': chosen.has(id), 'aria-label': t('draw.band', { kind: kindName(f), text: f.text, n: f.page }), title: f.text, onclick: () => openBand(id) }))
    }
  }
  const hit = V.find?.hits[V.find.at]
  for (const x of V.find?.hits ?? []) if (x.n === V.n) out.push(h('div', { class: 'hit' + (x === hit ? ' now' : ''), style: boxStyle(x.box) }))
  if (FORM?.box && FORM.page === V.n && FORM.file === file.id) out.push(h('div', { class: 'pending', style: boxStyle(FORM.box) }))
  return out
}

// ---------- looking for a text ----------
function openFind() { if (V.find) return closeFind(); V.find = { q: '', hits: [], at: 0 }; U.focus = '#find-q'; draw() }
function closeFind() { V.find = null; draw() }
function findBar(file) {
  const f = V.find
  return h('div', { class: 'strip find-bar', role: 'search' }, h('div', { class: 'search' }, svg('search', 14), h('input', { class: 'field', type: 'search', id: 'find-q', value: f.q, 'aria-label': t('draw.find'), placeholder: t('draw.find'), oninput: (e) => lookFor(file, e.target.value), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); nextHit(e.shiftKey ? -1 : 1) } } })),
    h('span', { class: 'hint', role: 'status', id: 'find-n' }, f.q && (f.hits.length ? `${num(f.at + 1)} / ${num(f.hits.length)}` : t(f.looking ? 'draw.finding' : 'draw.not_found'))),
    icoBtn('prev', t('draw.find_prev'), () => nextHit(-1), { disabled: f.hits.length < 2 }, 's'), icoBtn('next', t('draw.find_next'), () => nextHit(1), { disabled: f.hits.length < 2 }, 's'), icoBtn('x', t('app.close'), closeFind, {}, 's'))
}
let findTurn = 0
async function lookFor(file, q) {
  const f = V.find
  if (!f || f.q === q) return
  const mine = ++findTurn, words = q.trim().toLocaleLowerCase()
  Object.assign(f, { q, hits: [], at: 0, looking: !!words })
  const order = [...Array(file.pages).keys()].map((i) => ((i + V.n - 1) % file.pages) + 1)
  if (words) for (const n of order) {
    const { texts } = await pageOf(file, n).catch(() => ({ texts: [] }))
    if (mine !== findTurn || V.find !== f) return
    const had = f.hits.length
    f.hits.push(...texts.filter((x) => x.s.toLocaleLowerCase().includes(words)).map((x) => ({ n, box: x.box })))
    if (!had && f.hits.length) { showHit(); draw() }
  }
  f.looking = false
  draw()
}
function nextHit(way) { const f = V.find; if (!f?.hits.length) return; f.at = (f.at + way + f.hits.length) % f.hits.length; showHit(); draw() }
function showHit() { const x = V.find.hits[V.find.at]; if (x.n !== V.n) { V.n = x.n; V.pop = null } if (V.page) center(x.box) }

// ---------- the window that explains ----------
/** `ids`: findings in it. `stack`: all below each other, for one place on the page. Else one at a time. `from`: what opened it. */
function openBand(id) {
  const all = U.part.findings, me = all.find((f) => f.id === id)
  const share = ([ax, ay, aw, ah], [bx, by, bw, bh]) => (Math.max(0, Math.min(ax + aw, bx + bw) - Math.max(ax, bx)) * Math.max(0, Math.min(ay + ah, by + bh) - Math.max(ay, by))) / Math.min(aw * ah, bw * bh)
  const near = all.filter((f) => f !== me && f.file === me.file && f.page === me.page && f.box && f.group !== 'areas' && me.group !== 'areas' && share(f.box, me.box) > 0.3)
  if (V.pop?.from === `#sheet [data-id="${id}"]`) return closePop()
  V.pop = { ids: [me, ...near].slice(0, 6).map((f) => f.id), stack: true, at: 0, from: `#sheet [data-id="${id}"]`, anchor: id }
  // The pill of the same thing is shown in the list, when the list is what is open.
  document.querySelector(`#found [data-ids~="${id}"]`)?.scrollIntoView({ block: 'nearest' })
  U.focus = '#pop'
  draw()
}
/** From the list: goes to the place on the drawing. */
function openPill(ids, from, at = 0) {
  if (V.pop?.from === from && V.pop.at === at) return closePop()
  V.pop = { ids, stack: false, at, from, anchor: ids[at] }
  const f = U.part.findings.find((x) => x.id === ids[at])
  if (f?.box && f.file) {
    if (f.file !== V.file) Object.assign(V, { file: f.file, n: f.page, page: null, wait: null })
    else if (f.page !== V.n) V.n = f.page
    if (V.only.size && !V.only.has(f.group)) V.only.clear()
  }
  U.focus = '#pop'
  draw()
  if (f?.box && V.zoom != null && V.page) center(f.box)
  placePop()
}
function closePop() { if (!V.pop) return; const { from } = V.pop; V.pop = null; U.focus = from; draw() }
function popBox(part) {
  const p = V.pop
  if (!p) return null
  const known = symbolic(part)
  const ids = p.ids.filter((id) => known.has(id))
  if (!ids.length) { V.pop = null; return null }
  p.ids = ids
  p.at = Math.min(p.at, ids.length - 1)
  const shown = p.stack ? ids : [ids[p.at]]
  return h('div', { class: 'pop', id: 'pop', role: 'dialog', tabindex: '-1', 'aria-label': t('found.explain') },
    !p.stack && ids.length > 1 && h('div', { class: 'turn' }, icoBtn('prev', t('found.same_prev'), () => openPill(ids, p.from, (p.at - 1 + ids.length) % ids.length), {}, 's'), h('span', { class: 'hint', role: 'status' }, `${num(p.at + 1)} / ${num(ids.length)}`), icoBtn('next', t('found.same_next'), () => openPill(ids, p.from, (p.at + 1) % ids.length), {}, 's')),
    icoBtn('x', t('app.close'), closePop, {}, 's shut'),
    shown.map((id) => explain(part, known.get(id))))
}
function explain(part, f) {
  const shut = locked(part)
  const words = meaning(f), who = [t(`found.by.${f.by}`), f.page && t('found.page', { n: f.page })].filter(Boolean).join(' · ')
  const plain = f.kind === 'dimension' && !f.value.tol && !f.value.role && part.findings.some((x) => x.kind === 'general_tolerance')
  return h('section', { class: `p-${f.group}`, 'data-id': f.id },
    h('div', { class: 'val' }, h('span', { class: 'mono' }, calloutOf(f)), h('span', { class: 'tag kind' }, kindName(f))),
    words && h('p', {}, words), plain && h('p', { class: 'hint' }, t('found.general')),
    h('span', { class: 'hint' }, who), f.by !== 'person' && (f.proof === 'check' || f.proof === 'image') && h('span', { class: 'hint look' }, t(`found.proof.${f.proof}`)),
    h('footer', {},
      !shut && btn(t('found.wrong'), () => wrong(f), 'quiet danger', { 'data-do': 'wrong' }), !shut && btn(t('found.change'), () => openForm({ finding: f }), 'quiet', { 'data-do': 'change' }), btn(t('app.copy'), () => copyText(f.text), 'quiet'),
      typeof ruleDialog === 'function' && ruleFrom(f) && btn(t('found.rule'), () => ruleDialog(ruleFrom(f), part), 'quiet')))
}
async function wrong(f) {
  const { from } = V.pop ?? {}
  if (V.pop) { V.pop.ids = V.pop.ids.filter((id) => id !== f.id); if (!V.pop.ids.length) V.pop = null }
  if (await send('finding.delete', { ids: [f.id] })) say(t('found.deleted', { text: f.text }), { act: [t('app.undo'), () => send('finding.restore', { ids: [f.id] })] })
  if (!V.pop) (document.querySelector(from ?? '#stage') ?? EL.stage)?.focus({ preventScroll: true })
}
/** Beside the band, inside the window. The list's pill when the band is not on the screen. */
function placePop() {
  const pop = byId('pop')
  if (!pop || !V.pop) return
  const band = V.pop.stack || V.marks ? EL.sheet?.querySelector(`.band[data-id="${V.pop.stack ? V.pop.anchor : V.pop.ids[V.pop.at]}"]`) : null
  const stage = EL.stage?.isConnected ? EL.stage.getBoundingClientRect() : null
  let at = band?.getBoundingClientRect()
  if (at && stage && (at.bottom < stage.top || at.top > stage.bottom || at.right < stage.left || at.left > stage.right)) at = null
  at ??= document.querySelector(V.pop.from)?.getBoundingClientRect() ?? stage
  if (!at) return
  pop.style.maxHeight = `${Math.max(180, innerHeight - 60)}px`
  const { offsetWidth: w, offsetHeight: tall } = pop
  const roomy = stage && stage.width > w + 16 && band
  const low = roomy ? stage.left + 8 : 8, high = (roomy ? stage.right : innerWidth) - w - 8
  const below = at.bottom + 8 + tall <= innerHeight - 8, above = at.top - 8 - tall >= 52
  pop.style.left = `${Math.max(low, Math.min(at.left, high))}px`
  pop.style.top = `${below ? at.bottom + 8 : above ? at.top - 8 - tall : Math.max(52, innerHeight - tall - 8)}px`
}

// ---------- keys ----------
addEventListener('keydown', (e) => {
  if (e.isComposing || e.defaultPrevented || OVER.length || MENU || !S || U.tab !== 'parts' || U.view !== 'drawing' || !U.part) return
  const mod = e.metaKey || e.ctrlKey
  if (e.key === 'Escape') {
    if (FORM) { e.preventDefault(); return closeForm() }
    if (V.pop) { e.preventDefault(); return closePop() }
    if (V.tool !== 'hand') { e.preventDefault(); V.tool = 'hand'; return draw() }
    if (V.find) { e.preventDefault(); return closeFind() }
    return
  }
  if (!V.page) return
  if (mod && e.key.toLowerCase() === 'f') { e.preventDefault(); if (!V.find) openFind(); else byId('find-q').select(); return }
  if (mod && (e.key === '=' || e.key === '+')) { e.preventDefault(); return zoomStep(1) }
  if (mod && e.key === '-') { e.preventDefault(); return zoomStep(-1) }
  if (mod && e.key === '0') { e.preventDefault(); return zoomTo(null) }
  if (mod || e.altKey || isTypedIn(e.target)) return
  if (e.code === 'KeyP') { V.tool = 'hand'; draw() }
  if (e.code === 'KeyZ') setTool('zoom')
  if (e.key === 'PageDown' || e.key === 'PageUp') { e.preventDefault(); turnTo(V.n + (e.key === 'PageDown' ? 1 : -1)) }
})
