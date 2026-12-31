// The last step: the paper on the desk, the two bars above it, and what is saved about its look.
const PT = 96 / 72
const PAGE_GAP = 16
const FIT_MOST = 1.2
const FONT_KEYS = ['serif', 'sans', 'classic', 'round', 'hand', 'typewriter', 'mono']
const ACCENTS = [['#3a2ef5', 'indigo'], ['#3c78d8', 'blue'], ['#5cc880', 'green'], ['#77f3ab', 'mint'], ['#eb4e4a', 'red'], ['#ed6f76', 'rose'], ['#e94bac', 'pink'], ['#a533f6', 'purple'], ['#ee792f', 'orange'], ['#f19b42', 'amber'], ['#2e3d50', 'navy'], ['#000000', 'black']]
const INKS = [['#2e3d50', 'navy'], ['#000000', 'black']]
const RANGE = { size: [6, 16, 0.5], line: [1.5, 1.85, 0.05], gap: [1, 2, 0.05], zoom: [50, 200, 1] }
const ZOOMS = [50, 75, 100, 125, 150, 200]
const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches

const Fin = { on: false, id: null, paper: null, photo: null, k: 1, sync: [], agent: false }

/** The nearest value that can be chosen, or null when it is no number. */
function nearest(text, [low, high, step]) {
  const n = parseFloat(String(text).normalize('NFKC').replace(',', '.').replace('%', ''))
  if (!Number.isFinite(n)) return null
  return Number((low + Math.round((Math.min(high, Math.max(low, n)) - low) / step) * step).toFixed(2))
}
const decimal = (n) => new Intl.NumberFormat(lang, { maximumFractionDigits: 2 }).format(n)

// ---------- look ----------
const looks = []
let lookRun = null
let strokes = 0
/** Chosen here and not saved yet. What is read meanwhile must not set the bar back. */
let unsent = {}
/** Shows the choice at once and saves it. Saves with the same `group` are taken back together. */
function setLook(look, group, fade = 0) {
  Object.assign(unsent, look)
  Object.assign(O.doc.look, look)
  syncBar()
  if (fade) Fin.fade = fade
  const last = looks.at(-1)
  if (last && group && last.group === group) Object.assign(last.look, look)
  else looks.push({ look: { ...look }, group })
  lookRun ??= sendLooks(O.id).finally(() => { lookRun = null })
  return lookRun
}
async function sendLooks(id) {
  while (looks.length) {
    const next = looks.shift()
    try {
      const r = await call('look.save', { id, ...next })
      if (O?.id !== id) { looks.length = 0; unsent = {}; return }
      // A newer choice is on its way: this answer would set the bar back to the older one.
      if (looks.length) { loadPaper(); continue }
      unsent = {}
      await apply(r)
    } catch (e) {
      looks.length = 0
      unsent = {}
      sayError(e)
      if (O?.id === id) await apply({ ok: true, open: await call('open', { id }) })
    }
  }
}
const zoomOf = () => S.view.zoom ?? 'fit'

// ---------- bar ----------
const syncBar = () => { for (const f of Fin.sync) f() }
const follow = (f) => { Fin.sync.push(f); f() }

function tool(id, label, face, onclick, { on = null, extra = {} } = {}) {
  const b = h('button', { class: 'f-tool', type: 'button', id, title: label, 'aria-label': label, onclick, ...extra }, face)
  if (on) follow(() => { const v = !!on(); b.classList.toggle('on', v); b.setAttribute('aria-pressed', v) })
  return b
}
/** A tool that opens a small box under it. */
function opener(id, label, face, content) {
  const b = tool(id, label, face, () => popover(b, content()), { extra: { 'aria-haspopup': 'dialog' } })
  return b
}
const down = () => h('span', { class: 'f-dn' }, svg('down', 12))
const live = (read) => { const el = h('span'); follow(() => { el.textContent = read() }); return el }
const sep = (cls = '') => h('span', { class: 'f-sep ' + cls })
const toggle = (key, fade = 200) => () => setLook({ [key]: !O.doc.look[key] }, undefined, fade)

function numberBox(label, range, read, write) {
  const el = h('input', { class: 'f-num', type: 'text', inputmode: 'decimal', 'aria-label': label, autocomplete: 'off' })
  let typed = false
  const show = () => { if (!typed) el.value = read() }
  const take = () => {
    const v = typed ? nearest(el.value, range) : null
    typed = false
    if (TYPED.field === el) TYPED.field = null
    if (v != null && el.value !== read()) write(v)
    el.value = read()
  }
  el.addEventListener('input', (e) => { typed ||= e.isTrusted })
  el.addEventListener('focus', () => el.select())
  el.addEventListener('blur', take)
  el.addEventListener('keydown', (e) => {
    if (e.isComposing) return
    if (e.key === 'Enter') { take(); el.select() }
    if (e.key === 'Escape') { e.stopPropagation(); typed = false; el.value = read(); el.blur() }
  })
  show()
  return { el, show }
}

function slider(key, label) {
  const range = RANGE[key]
  let group = `${key}:${++strokes}`
  const read = () => O.doc.look[key]
  const bar = h('input', { type: 'range', min: range[0], max: range[1], step: range[2], 'aria-label': label })
  const box = numberBox(label, range, () => decimal(read()), (v) => { setLook({ [key]: v }); show() })
  const show = () => { bar.value = read(); bar.style.setProperty('--at', `${((read() - range[0]) / (range[1] - range[0])) * 100}%`); box.show() }
  bar.addEventListener('input', () => { setLook({ [key]: nearest(bar.value, range) }, group); show() })
  bar.addEventListener('change', () => { group = `${key}:${++strokes}` })
  show()
  return h('div', { class: 'f-slide' }, bar, box.el)
}

/** Choices one under another, the current one marked. */
function choices(label, list, now, choose) {
  const box = h('div', { class: 'f-choices', role: 'radiogroup', 'aria-label': label })
  const draw = () => box.replaceChildren(...list().map(([value, text]) => {
    const on = value === now()
    return h('button', { type: 'button', role: 'radio', 'aria-checked': on ? 'true' : 'false', class: on ? 'on' : '', 'data-value': value, onclick: () => { choose(value); draw(); box.querySelector(`[data-value="${CSS.escape(String(value))}"]`)?.focus() } }, h('span', {}, text), on && svg('ok', 15))
  }))
  draw()
  return box
}
function swatches(label, colors, key) {
  const box = h('div', { class: 'f-swatches' + (colors.length > 4 ? '' : ' f-few'), role: 'radiogroup', 'aria-label': label })
  const draw = () => box.replaceChildren(...colors.map(([value, name]) => {
    const on = value === O.doc.look[key].toLowerCase()
    return h('button', { type: 'button', role: 'radio', 'aria-checked': on ? 'true' : 'false', title: t(`fin.color.${name}`), 'aria-label': t(`fin.color.${name}`), class: on ? 'on' : '', style: `--c:${value}`, onclick: () => { setLook({ [key]: value }); draw(); box.querySelector('.on')?.focus() } })
  }))
  draw()
  return box
}
const fontList = () => choices(t('fin.font'), () => FONT_KEYS.map((f) => [f, [t(`font.${f}`), h('span', { class: 'f-aa', style: `font-family:${familyOf(f)}` }, 'Aa')]]), () => O.doc.look.font, (font) => setLook({ font }))
const paperList = () => choices(t('fin.paper'), () => [['a4', 'A4'], ['letter', 'Letter']], () => O.doc.look.paper, (paper) => setLook({ paper }))
const zoomText = () => (zoomOf() === 'fit' ? t('fin.zoom_fit') : t('fin.zoom_percent', { n: zoomOf() }))
function setZoom(zoom) {
  if (zoom === zoomOf()) return
  setView('zoom', zoom)
  resizePaper()
  syncBar()
}
function zoomBox() {
  const box = numberBox(t('fin.zoom'), RANGE.zoom, () => decimal(Math.round((Fin.k / PT) * 100)), (v) => { setZoom(v); list.replaceWith((list = make())) })
  const make = () => choices(t('fin.zoom'), () => [['fit', t('fin.zoom_fit')], ...ZOOMS.map((n) => [n, t('fin.zoom_percent', { n })])], zoomOf, (v) => { setZoom(v); box.show() })
  let list = make()
  return h('div', { class: 'f-zoombox' }, list, h('label', { class: 'f-line' }, h('span', {}, t('fin.zoom_type')), box.el))
}
const switchLine = (label, read, flip) => switchBox(label, read, flip, { wrap: { class: 'sw f-line' } })
const flipPages = () => { setView('pages', !S.view.pages); drawPaper(); syncBar() }
const titled = (label, ...body) => h('div', { class: 'f-pop-part' }, h('b', {}, label), ...body)
const lookBox = () => h('div', { class: 'f-lookbox' },
  titled(t('fin.line'), slider('line', t('fin.line'))),
  titled(t('fin.gap'), slider('gap', t('fin.gap'))),
  switchLine(t('fin.indent'), () => O.doc.look.indent, toggle('indent', 300)),
  switchLine(t('fin.rule'), () => O.doc.look.rule, toggle('rule')),
  switchLine(t('fin.pages'), () => S.view.pages, flipPages),
  titled(t('fin.paper'), paperList()),
  titled(t('fin.zoom'), zoomBox()))

function photoTool() {
  const b = tool('photo', t('fin.photo'), svg('face'), () => {
    if (!O.has_photo) return openPhoto()
    menu(b, [
      { label: O.doc.look.photo ? t('fin.photo_hide') : t('fin.photo_show'), icon: O.doc.look.photo ? 'eyeoff' : 'face', on: toggle('photo') },
      { label: t('fin.photo_change'), icon: 'pen', on: () => openPhoto() },
    ])
  }, { on: () => O.has_photo && O.doc.look.photo })
  return b
}

function buildBar() {
  Fin.sync = []
  const main = (id, icon, label, onclick, cls = '') => h('button', { class: 'btn ' + cls, type: 'button', id, onclick }, svg(icon, 15), h('span', {}, label))
  const fit = main('fit', 'fit', t('fin.fit'), fitPaper)
  const order = main('order', 'order', t('fin.order'), () => openOrder(order))
  const agent = main('agent', 'spark', t('fin.agent'), () => openAgent(!Fin.agent), 'ai')
  const pdf = main('pdf', 'dl', t('fin.pdf'), () => takeFile('pdf'), 'main')
  const more = h('button', { class: 'btn main', type: 'button', id: 'export-menu', 'aria-label': t('fin.export_more'), title: t('fin.export_more'), 'aria-haspopup': 'dialog', onclick: () => {
    const close = popover(more, h('div', { class: 'f-export' }, h('button', { type: 'button', id: 'docx', class: 'f-line', onclick: () => { close(); takeFile('docx') } }, svg('word', 17), h('span', {}, t('fin.docx'))), h('p', {}, t('fin.docx_note'))))
  } }, svg('down', 15))
  follow(() => {
    agent.setAttribute('aria-pressed', Fin.agent ? 'true' : 'false')
    fit.disabled = !O.has_words || Fin.fitting
    for (const b of [pdf, more]) b.disabled = !O.has_words || Fin.taking
  })

  const box = numberBox(t('fin.size'), RANGE.size, () => decimal(O.doc.look.size), (size) => setLook({ size }))
  const step = (by) => () => setLook({ size: nearest(O.doc.look.size + by, RANGE.size) })
  const less = tool('size-less', t('fin.size_less'), '−', step(-0.5))
  const plus = tool('size-more', t('fin.size_more'), '+', step(0.5))
  follow(() => { box.show(); less.disabled = O.doc.look.size <= RANGE.size[0]; plus.disabled = O.doc.look.size >= RANGE.size[1] })
  const color = (id, letter, key, label, colors) => {
    const mark = h('span', { class: 'f-ab' }, letter)
    follow(() => { mark.style.borderColor = O.doc.look[key] })
    return opener(id, label, mark, () => swatches(label, colors, key))
  }

  const tools = h('div', { class: 'f-r f-r2', role: 'toolbar', 'aria-label': t('fin.look') },
    tool('icons', t('fin.icons'), svg('icons'), toggle('icons'), { on: () => O.doc.look.icons }),
    photoTool(),
    sep(),
    opener('font', t('fin.font'), [live(() => t(`font.${O.doc.look.font}`)), down()], fontList),
    sep(), less, box.el, plus, sep(),
    h('span', { class: 'f-wide' },
      opener('line', t('fin.line'), [svg('line'), live(() => decimal(O.doc.look.line))], () => titled(t('fin.line'), slider('line', t('fin.line')))),
      opener('gap', t('fin.gap'), [svg('secgap'), live(() => decimal(O.doc.look.gap))], () => titled(t('fin.gap'), slider('gap', t('fin.gap')))),
      tool('indent', t('fin.indent'), svg('indent'), toggle('indent', 300), { on: () => O.doc.look.indent }),
      tool('rule', t('fin.rule'), svg('rule'), toggle('rule'), { on: () => O.doc.look.rule }),
      sep(),
      opener('paper', t('fin.paper'), [live(() => (O.doc.look.paper === 'a4' ? 'A4' : 'Letter')), down()], paperList),
      opener('zoom', t('fin.zoom'), [live(zoomText), down()], zoomBox),
      sep()),
    h('span', { class: 'f-tight' }, opener('look', t('fin.look'), [svg('set'), h('span', {}, t('fin.look')), down()], lookBox), sep()),
    color('ink', 'T', 'ink', t('fin.ink'), INKS),
    color('accent', 'A', 'accent', t('fin.accent'), ACCENTS),
    sep(),
    h('span', { class: 'f-wide' }, tool('pages', t('fin.pages'), svg('pages'), flipPages, { on: () => S.view.pages })),
    tool('promo', t('fin.promo'), svg('promo'), toggle('promo'), { on: () => O.doc.look.promo }),
    tool('spell', t('fin.spell'), svg('abc'), () => openSpell()))
  Fin.tools = tools
  return h('div', { class: 'box f-bar' }, h('div', { class: 'f-r' }, fit, main('templates', 'tpl', t('fin.templates'), () => openTemplates()), order, h('span', { class: 'gap' }), agent, h('span', { class: 'split' }, pdf, more)), tools)
}
/** Below 1040px, or where longer words leave no room, the middle tools go into one box. */
function foldBar() {
  const r = Fin.tools
  r.classList.remove('f-fold')
  if (innerWidth < 1040 || r.scrollWidth > r.clientWidth) r.classList.add('f-fold')
}

// ---------- paper ----------
let asked = 0
let asking = false
/** Asks for the paper again. One at a time: what is drawn last is always what was asked last. */
async function loadPaper() {
  asked++
  if (asking) return
  asking = true
  try {
    for (let seen = 0; seen !== asked && Fin.on;) {
      seen = asked
      const { id } = O
      const step = Edit.step
      const paper = await call('paper', { id, ...Edit.draft() })
      await Edit.calm()
      if (!Fin.on || O?.id !== id) return
      // The sentences were split or joined meanwhile, so these places are not theirs any more.
      if (step !== Edit.step) { if (seen === asked) asked++; continue }
      Fin.paper = paper
      drawPaper()
    }
  } catch (e) { sayError(e) } finally { asking = false }
}
async function loadPhoto() {
  const { id } = O
  const jpg = O.has_photo ? (await call('photo.get', { id }).catch(() => ({}))).jpg : null
  if (O?.id !== id || !Fin.on) return
  Fin.photo = jpg ? `data:image/jpeg;base64,${jpg}` : null
  Fin.photoOf = photoMark()
  if (Fin.paper && O.doc.look.photo) drawPaper()
}
const photoMark = () => `${O.id}:${O.has_photo}`

/** Where a place on the paper is on the desk. `--k` is how many px one pt is. */
function spotStyle({ p, x, y, w, h: tall }) {
  const top = Fin.tops ? `calc(var(--k) * ${Fin.tops[p] + y}px)` : `calc(var(--k) * ${p * Fin.paper.h + y}px + ${p * PAGE_GAP}px)`
  return `left:calc(var(--k) * ${x}px);top:${top};width:calc(var(--k) * ${w}px);height:calc(var(--k) * ${tall}px)`
}
/** The place under the pointer, in pt. */
function paperAt(clientX, clientY) {
  const r = Fin.stack.getBoundingClientRect()
  const x = (clientX - r.left) / Fin.k
  const y = clientY - r.top
  if (Fin.tops) { const v = y / Fin.k; let p = 0; while (p + 1 < Fin.tops.length && v >= Fin.tops[p + 1] + Fin.paper.top - 10) p++; return { p, x, y: v - Fin.tops[p] } }
  const tall = Fin.paper.h * Fin.k + PAGE_GAP
  const p = Math.max(0, Math.min(Fin.paper.pages.length - 1, Math.floor(y / tall)))
  return { p, x, y: (y - p * tall) / Fin.k }
}

function sheets() {
  const { paper, photo } = Fin
  if (S.view.pages) {
    Fin.tops = null
    return paper.pages.map((_, i) => h('div', { class: 'f-sheet' }, paperSvg(paper, i, { photo })))
  }
  const band = paperBand(paper, { photo })
  Fin.tops = band.tops
  return [h('div', { class: 'f-sheet f-band' }, band.el)]
}
function drawPaper() {
  if (!Fin.on || !Fin.paper) return
  const { desk, stack, under, layer } = Fin
  const had = layer.contains(document.activeElement) ? document.activeElement.dataset.key : null
  const top = desk.scrollTop
  const fade = calm() ? 0 : Fin.fade
  Fin.fade = 0
  const old = fade ? under.cloneNode(true) : null
  under.replaceChildren(...sheets())
  Fin.ghost?.remove()
  if (old) {
    old.classList.add('f-ghost')
    old.style.animationDuration = `${fade}ms`
    old.addEventListener('animationend', () => old.remove())
    under.after(old)
    Fin.ghost = old
  }
  layer.replaceChildren(...spotButtons(), ...handles())
  Edit.place()
  resizePaper(top)
  const back = had && layer.querySelector(`[data-key="${CSS.escape(had)}"]`)
  back?.focus({ preventScroll: true })
  if (back?.matches('.f-hand') && !Fin.dragging) back.scrollIntoView({ block: 'nearest' })
  Fin.empty.hidden = O.has_words || !!Edit.now
  stack.hidden = !Fin.empty.hidden
  Fin.over.hidden = !Fin.paper.over
}
/** Fits the paper to the desk, keeping what was in the middle of the view there. */
function resizePaper(top = null) {
  if (!Fin.on || !Fin.paper) return
  const { desk, stack } = Fin
  const room = desk.clientWidth - (desk.clientWidth < 700 ? 24 : 64)
  const k = zoomOf() === 'fit' ? Math.min(PT * FIT_MOST, Math.max(0.3, room / Fin.paper.w)) : (zoomOf() / 100) * PT
  const middle = (desk.scrollTop + desk.clientHeight / 2) / Fin.k
  const same = Math.abs(k - Fin.k) < 0.0001
  Fin.k = k
  stack.style.setProperty('--k', k)
  stack.style.width = `${Fin.paper.w * k}px`
  if (top != null && same) desk.scrollTop = top
  else if (!same && desk.scrollTop > 0) desk.scrollTop = middle * k - desk.clientHeight / 2
}

async function fitPaper() {
  if (!(await Edit.close())) return
  await lookRun
  Fin.fitting = true
  syncBar()
  const { id } = O
  try {
    const r = await call('fit', { id })
    if (O?.id !== id) return
    if (!r.ok) return say(t('fin.fit_over'), { ms: 7000 })
    Fin.fade = 400
    await apply(r)
    say(t(r.pages === 2 ? 'fin.fit_two' : 'fin.fit_one'), { act: [t('fin.undo'), () => takeBack(id)], ms: 8000 })
  } catch (e) { sayError(e) } finally { Fin.fitting = false; if (Fin.on) syncBar() }
}
async function takeBack(id = O.id) {
  try {
    const r = await call('undo', { id })
    if (O?.id === id) { Fin.fade = 300; await apply(r) }
  } catch (e) { sayError(e) }
}
async function takeFile(kind) {
  if (Fin.taking || !(await Edit.close())) return
  await lookRun
  Fin.taking = true
  syncBar()
  try { await exportFile(kind) } finally { Fin.taking = false; if (Fin.on) syncBar() }
}

// ---------- the screen ----------
const Finish = {
  draw(root) {
    if (Edit.now) Edit.close()
    if (Fin.id !== O.id) { Fin.paper = null; Fin.photo = null; Fin.photoOf = null; Fin.id = O.id; Fin.agent = false }
    Fin.on = true
    Fin.under = h('div', { class: 'f-under' })
    Fin.layer = h('div', { class: 'f-layer' })
    Fin.pens = h('div', { class: 'f-layer f-pens' })
    Fin.stack = h('div', { class: 'f-stack' }, Fin.under, Fin.layer, Fin.pens)
    Fin.stack.addEventListener('pointermove', nearHandles)
    Fin.stack.addEventListener('pointerleave', () => nearHandles(null))
    Fin.empty = h('div', { class: 'f-nopaper', hidden: true }, h('p', {}, t('fin.empty')), btn(t('fin.empty_go'), () => go('experience'), 'main'))
    Fin.over = h('p', { class: 'f-toolong', hidden: true, role: 'status' }, svg('warn', 15), t('fin.over'))
    const when = h('span', { class: 'f-when' })
    Fin.desk = h('div', { class: 'f-desk', id: 'desk' }, when, Fin.over, Fin.stack, Fin.empty)
    Fin.side = h('aside', { class: 'f-agent', hidden: true, 'aria-label': t('fin.agent') })
    root.replaceChildren(buildBar(), h('div', { class: 'f-on-desk' }, Fin.desk, Fin.side))
    follow(() => { when.textContent = t('fin.saved', { when: agoOf(O.edited) }) })
    clearInterval(Fin.clock)
    Fin.clock = setInterval(() => { if (Fin.on && Fin.desk.isConnected) when.textContent = t('fin.saved', { when: agoOf(O.edited) }) }, 20000)
    Fin.watch?.disconnect()
    Fin.watch = new ResizeObserver(() => { if (Fin.on && Fin.desk.isConnected) { foldBar(); resizePaper() } })
    Fin.watch.observe(Fin.desk)
    foldBar()
    if (Fin.agent) openAgent(true, false)
    if (Fin.paper) drawPaper()
    loadPaper()
    loadPhoto()
  },
  /** The resume changed: by this screen, by a tool, or by taking back. */
  update() {
    if (!Fin.on || !Fin.desk?.isConnected) return
    Object.assign(O.doc.look, unsent)
    syncBar()
    foldBar()
    Edit.follow()
    if (photoMark() !== Fin.photoOf) loadPhoto()
    loadPaper()
    Fin.onchange?.()
  },
  async leave() {
    if (!Fin.on) return true
    if (!(await Edit.close())) return false
    await lookRun
    Fin.on = false
    Fin.onchange = null
    Fin.watch?.disconnect()
    clearInterval(Fin.clock)
    return true
  },
}
