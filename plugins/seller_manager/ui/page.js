// 상세페이지: made from pictures and words, drawn on canvas exactly as they are saved.
const PG = { list: null, begin: null, p: null, sel: 0, shot: 0 }
const PAGE_W = 780, PAGE_PHOTOS = 12, SHOTS_MAX = 20
const FACE = '-apple-system, "Apple SD Gothic Neo", "Pretendard", "Malgun Gothic", "Noto Sans KR", sans-serif'
const INK = '#26221f', SOFT = '#5d554e', SAND = '#f3eee6'

async function loadPages() { PG.list = (await call('page.list')).pages }
const PAGE_STATE = { product: ['ok', 'page.in_product'], file: ['ok', 'page.as_file'] }
function pageList() {
  if (!PG.list) return [head(t('page.made')), h('div', { class: 'body' }, spin())]
  const make = () => { startPage({}); go('page', 'new') }
  if (!PG.list.length) return [head(t('page.made')), h('div', { class: 'body' }, emptyBox(t('page.none'), t('page.none_note'), btn(t('page.new'), make, 'primary', { icon: 'plus' })))]
  return [head(t('page.made'), { side: btn(t('page.new'), make, 'primary', { icon: 'plus' }) }), h('div', { class: 'body' }, h('ul', { class: 'rows' }, PG.list.map((x) => h('li', {}, h('button', { type: 'button', 'data-k': 'pg-' + x.id, onclick: () => openPage(x.id) }, thumbSrc(x.thumb), h('span', { class: 'who' }, h('strong', {}, x.name || t('page.unnamed')), h('span', { class: 'sub' }, shortDay(x.changed_at))), mark(...((s) => [s[0], t(s[1])])(PAGE_STATE[x.saved] ?? ['none', 'page.going'])), svg('chevron-right'))))))]
}

// ---------- beginning one ----------
function startPage({ how, product, back }) {
  const own = featureOn('register')
  PG.begin = { how: how ?? 'photos', product: product ?? null, photos: [], say: '', back, own, naver: null }
  if (own && !REG.list) loadProducts().then(draw, () => {})
}
async function addPagePhotos(read) {
  const b = PG.begin, max = b.how === 'words' ? SHOTS_MAX : PAGE_PHOTOS
  b.adding = true; draw()
  const ids = await read().catch((e) => (toast(errorText(e), 'error'), []))
  b.adding = false
  if (b.photos.length + ids.length > max) toast(t('reg.photo_max', { n: max }), 'info')
  b.photos = [...b.photos, ...ids].slice(0, max)
  draw()
}
function pageNew() {
  const b = PG.begin, ways = [b.own && 'product', b.own && working('naver').length && 'naver', 'photos', 'words'].filter(Boolean)
  const setHow = (how) => { b.how = how; b.photos = []; if (how === 'naver' && !b.naver) { b.naver = { store: working('naver')[0].id, rows: [], page: 0 }; moreNaver(b.naver) } draw() }
  const products = (REG.list ?? []).filter((p) => p.thumb), names = b.naver?.rows ?? []
  const source = b.how === 'product' ? field(t('reg.product'), products.length ? pickBox(b.product ?? '', [['', t('common.choose')], ...products.map((p) => [p.id, p.name || t('reg.unnamed')])], (v) => { b.product = Number(v); draw() }, { id: 'n-product' }) : h('p', { class: 'sub' }, t('page.no_product')), { id: products.length ? 'n-product' : null })
    : b.how === 'naver' ? field(t('page.which'), b.naver.busy ? h('p', { class: 'sub going' }, spin(), t('move.reading')) : [b.naver.bad && h('p', { class: 'bad' }, b.naver.bad), names.length > 0 && pickBox(b.no ?? '', [['', t('common.choose')], ...names.map((r) => [r.no, r.name])], (v) => { b.no = v; draw() }, { id: 'n-naver' }), b.naver.more && btn(t('common.more'), () => moreNaver(b.naver))], { id: names.length ? 'n-naver' : null })
    : h('div', { class: 'field' }, h('span', { class: 'lab' }, t(b.how === 'words' ? 'page.foreign' : 'reg.photos')), b.photos.length > 0 && h('div', { class: 'pics' }, b.photos.map((id, n) => h('figure', {}, thumbOf(id, 'pic', t('reg.photo_n', { n: n + 1 })), icoBtn('x', t('reg.photo_drop', { n: n + 1 }), () => { b.photos.splice(n, 1); draw() })))),
      h('button', { class: 'drop', type: 'button', 'data-k': 'n-add', disabled: b.adding, onclick: async () => { const f = await chooseFiles(PICTURES, true); if (f.length) addPagePhotos(() => b.how === 'words' ? keepSlices(f, dataOf) : keepFiles(f)) } }, b.adding ? spin() : svg('upload'), t('reg.photo_add'), h('span', { class: 'sub' }, t('page.drop'))))
  const ready = { product: !!b.product, naver: !!b.no, photos: b.photos.length > 0, words: b.photos.length > 0 }[b.how]
  return [head(t('page.how'), { back: b.back ?? (() => go('page', 'list')) }), h('div', { class: 'body' }, h('div', { class: 'edit' },
    h('fieldset', { class: 'choose', disabled: !!b.busy }, h('legend', { class: 'lab' }, t('page.way')), ways.map((w) => h('label', {}, h('input', { type: 'radio', name: 'how', value: w, checked: b.how === w, onchange: () => setHow(w), 'data-k': 'how-' + w }), h('span', { class: 'who' }, h('strong', {}, t('page.by_' + w)), h('span', { class: 'sub' }, t(`page.by_${w}_note`)))))),
    source, b.how !== 'words' && field(t('page.say'), h('textarea', { class: 't', id: 'n-say', value: b.say, disabled: !!b.busy, oninput: (e) => { b.say = e.target.value } }), { id: 'n-say', note: t('common.optional') }), b.bad && h('p', { class: 'bad', role: 'alert' }, b.bad))),
  foot(b.busy ? t('page.slow') : t('page.ai_note'), bigBtn(b.busy || t(b.how === 'words' ? 'page.make_words' : 'page.make'), makeOne, { busy: !!b.busy, disabled: !ready || b.adding }))]
}
async function makeOne() {
  const b = PG.begin
  if (b.busy) return
  const say = (text) => { b.busy = text; draw() }
  b.bad = null
  try {
    let id
    if (b.how === 'words') id = await makeWords(b, say)
    else {
      let product = null, photos = b.photos
      if (b.how === 'naver') { say(t('move.reading')); const p = await bringNaver(b.naver.store, b.naver.rows.find((r) => r.no === b.no)); b.product = p.id }
      if (b.how !== 'photos') { product = await call('reg.get', { id: b.product }); photos = product.body.photos.slice(0, PAGE_PHOTOS) }
      say(t('page.making'))
      const about = product && { name: product.name, options: product.body.options.map(optionName), description: product.body.desc, origin: product.body.origin }
      const r = await job('page.write', { product: about, say: b.say, photos })
      id = (await call('page.save', { name: product?.name || r.name, kind: 'page', product: product?.id ?? null, body: { photos, sections: r.sections } })).id
    }
    b.busy = null
    if (PG.begin === b && UI.tab === 'page' && UI.view === 'new') await openPage(id, b.back)
    else toast(t('page.ready'))
  } catch (e) { b.busy = null; b.bad = errorText(e); draw() }
}

// ---------- one page ----------
async function openPage(id, back) {
  try {
    await leave(PG.p)
    const p = PG.p = keeps(await call('page.get', { id }), sendPage)
    Object.assign(PG, { sel: 0, shot: 0, back: back ?? null })
    p.sale = p.product && featureOn('register') ? await call('reg.get', { id: p.product }).then(onSale, () => []) : []
    await knowPhotos([...(p.body.photos ?? []), ...(p.body.shots ?? []).map((s) => s.photo)])
  } catch (e) { tell(e); if (!PG.p?.dirty) return }
  go('page', PG.p.kind === 'words' ? 'words' : 'edit')
  return true
}
async function sendPage(p) {
  p.product = (await call('page.save', { id: p.id, name: p.name, kind: p.kind, product: p.product, body: p.body })).product
  if (!p.product) p.sale = []
}
function touchPage(p) {
  delete p.body.saved
  p.touch()
}

/** Breaks words into lines no wider than `max`. A word longer than a line is cut. */
function wrap(g, text, max) {
  const lines = []
  for (const para of String(text ?? '').split('\n')) {
    let line = ''
    for (const word of para.split(/(?<=\s)/)) {
      if (g.measureText(line + word.trimEnd()).width <= max) { line += word; continue }
      if (line) lines.push(line.trimEnd())
      line = word
      while (g.measureText(line.trimEnd()).width > max && line.length > 1) {
        let n = line.length - 1
        while (n > 1 && g.measureText(line.slice(0, n)).width > max) n--
        lines.push(line.slice(0, n))
        line = line.slice(n)
      }
    }
    lines.push(line.trimEnd())
  }
  return text ? lines : []
}
const LOOKS = { cover: [54, 28, 660], point: [42, 27, 640], split: [34, 24, 310], plain: [36, 27, 640] }
/** The words of a section as measured lines: `{text, font, color, y}` and their whole height. */
function wordsOf(g, s) {
  const [big, small, max] = LOOKS[s.kind], out = []
  let y = 0
  const put = (text, font, size, leading, color) => { g.font = font; for (const line of wrap(g, text, max)) { y += leading; out.push({ text: line, font, color, y: y - (leading - size) / 2 - size * 0.16 }) } }
  put(s.title, `700 ${big}px ${FACE}`, big, Math.round(big * 1.32), INK)
  if (s.title && s.text) y += 16
  put(s.text, `400 ${small}px ${FACE}`, small, Math.round(small * 1.55), SOFT)
  return { out, height: y }
}
/** Draws one section `PAGE_W` wide. `img` is its picture. */
function drawSection(s, img) {
  const [, probe] = paper(1, 1), kind = img ? s.kind : 'plain', words = wordsOf(probe, { ...s, kind })
  const shape = img ? Math.min(4 / 3, Math.max(3 / 4, img.naturalHeight / img.naturalWidth)) : 0
  const half = PAGE_W / 2, tall = Math.round(PAGE_W * shape)
  const height = kind === 'plain' ? words.height + 144 : kind === 'split' ? Math.max(Math.round(half * shape), words.height + 96) : tall + (words.height ? words.height + 136 : 0)
  const [c, g] = paper(PAGE_W, height)
  const text = (x, top, align) => { g.textAlign = align; for (const l of words.out) { g.font = l.font; g.fillStyle = l.color; g.fillText(l.text, x, top + l.y) } }
  if (kind === 'plain') text(half, 72, 'center')
  else if (kind === 'split') {
    g.fillStyle = SAND; g.fillRect(0, 0, PAGE_W, height)
    coverDraw(g, img, 0, 0, half, height)
    text(half + 40, (height - words.height) / 2, 'left')
  } else {
    const first = kind === 'cover' && words.height > 0
    coverDraw(g, img, 0, first ? words.height + 136 : 0, PAGE_W, tall)
    text(half, first ? 76 : tall + 56, 'center')
  }
  return c
}
const partsOf = (p) => p.body.sections.filter((s) => !s.off)
const sectionCanvas = async (s) => drawSection(s, s.photo ? await fullPhoto(s.photo) : null)
const partName = (s) => s.title?.split('\n')[0].slice(0, 24) || t('page.part_' + s.kind)
/** Counts the drawings of one thing, so an older one that ends late is dropped. */
const TURNS = new WeakMap()
const nextTurn = (x) => { TURNS.set(x, (TURNS.get(x) ?? 0) + 1); return TURNS.get(x) }
async function paint(s) {
  const turn = nextTurn(s)
  const c = await sectionCanvas(s).catch(() => null), box = document.querySelector(`[data-part="${PG.p.body.sections.indexOf(s)}"] .cv`)
  if (c && TURNS.get(s) === turn && box) box.replaceChildren(c)
}
function pageEdit() {
  const p = PG.p, all = p.body.sections, shown = partsOf(p)
  if (!shown.includes(all[PG.sel])) PG.sel = Math.max(0, all.indexOf(shown[0]))
  const s = all[PG.sel], at = shown.indexOf(s)
  const type = (k) => (e) => { s[k] = e.target.value; paint(s); touchPage(p) }
  const change = (f) => () => { f(); touchPage(p); draw() }
  const swapWith = (o) => change(() => { const i = all.indexOf(s), j = all.indexOf(o); [all[i], all[j]] = [all[j], all[i]]; PG.sel = j })
  queueMicrotask(() => shown.forEach(paint))
  return [pageHead(), h('div', { class: 'maker' },
    h('div', { class: 'paper', tabindex: '0', 'aria-label': t('page.preview') }, h('div', { class: 'sheet' }, shown.map((x) => h('button', { type: 'button', class: 'ds', 'data-part': all.indexOf(x), 'data-k': 'part-' + all.indexOf(x), 'aria-pressed': String(x === s), 'aria-label': partName(x), onclick: () => { PG.sel = all.indexOf(x); draw() } }, h('span', { class: 'cv' }))))),
    h('aside', { class: 'insp' }, h('h3', { class: 'sec' }, t('page.part_' + s.kind)),
      field(t('page.title'), h('textarea', { class: 't short', id: 'd-title', value: s.title, oninput: type('title') }), { id: 'd-title' }), field(t('page.text'), h('textarea', { class: 't', id: 'd-text', value: s.text, oninput: type('text') }), { id: 'd-text' }),
      s.kind !== 'plain' && field(t('page.photo'), h('div', { class: 'pics sm' }, p.body.photos.map((id, n) => h('button', { type: 'button', 'aria-pressed': String(s.photo === id), 'aria-label': t('reg.photo_n', { n: n + 1 }), 'data-k': 'ph-' + id, onclick: change(() => { s.photo = id }) }, thumbOf(id))),
        icoBtn('plus', t('reg.photo_add'), async () => { const f = await chooseFiles(PICTURES, true), ids = f.length ? await keepFiles(f) : []; if (ids.length) change(() => { p.body.photos.push(...ids); s.photo = ids[0] })() }))),
      h('div', { class: 'acts' }, btn(t('page.up'), at > 0 ? swapWith(shown[at - 1]) : null, '', { icon: 'arrow-up', disabled: at === 0, 'data-k': 'd-up' }), btn(t('page.down'), at < shown.length - 1 ? swapWith(shown[at + 1]) : null, '', { icon: 'arrow-down', disabled: at === shown.length - 1, 'data-k': 'd-down' }), btn(t('common.take_out'), change(() => { s.off = true; PG.sel = all.indexOf(shown[at + 1] ?? shown[at - 1]) }), 'ghost', { disabled: shown.length < 2 })),
      all.some((x) => x.off) && field(t('page.out'), h('div', { class: 'acts' }, all.filter((x) => x.off).map((x) => btn(partName(x), change(() => { delete x.off; PG.sel = all.indexOf(x) }), '', { icon: 'rotate-ccw' }))))))]
}
function pageHead() {
  const p = PG.p, busy = !!p.busy
  const put = p.sale.length ? 'page.swap' : 'page.put'
  return head(p.name || t('page.unnamed'), { back: PG.back ?? (() => go('page', 'list')), side: h('span', { class: 'acts' }, btn(t('common.delete'), dropPage, 'ghost', { disabled: busy }), btn(t('page.save_image'), savePicture, featureOn('register') ? '' : 'primary', { icon: 'download', disabled: busy }), featureOn('register') && btn(t(busy ? 'page.putting' : put), putInProduct, 'primary', { disabled: busy })) })
}
async function dropPage() {
  const p = PG.p
  if (!await confirmAsk(t('page.drop_title'), t('page.drop_body'), t('common.delete'), true)) return
  await p.discard()
  try { await call('page.remove', { id: p.id }) } catch (e) { p.gone = false; return tell(e) }
  go('page', 'list')
}
const pictures = (p) => Promise.all(p.kind === 'words' ? p.body.shots.map(shotCanvas) : partsOf(p).map(sectionCanvas))
/** Runs one thing with the finished pictures while the buttons wait. */
async function withPictures(run) {
  const p = PG.p
  if (p.busy) return
  p.busy = true; draw()
  try { await run(p, await pictures(p)) } catch (e) { if (e.message !== 'canceled') tell(e) }
  p.busy = false; draw()
}
const LONGEST = 16000
const savePicture = () => withPictures(async (p, all) => {
  const w = Math.max(...all.map((c) => c.width)), high = all.reduce((sum, c) => sum + c.height * w / c.width, 0), k = Math.min(1, LONGEST / high)
  const [out, g] = paper(w * k, high * k)
  let y = 0
  for (const c of all) { const tall = c.height * w / c.width * k; g.drawImage(c, 0, y, out.width, tall); y += tall }
  const { file } = await call('page.export', { name: p.name || t('page.unnamed'), data: out.toDataURL('image/jpeg', 0.9) })
  await saveFile(file)
  p.body.saved ??= 'file'
  p.dirty = true
  await p.saving()
})
const putInProduct = () => withPictures(async (p, all) => {
  const ids = []
  for (const c of all) ids.push(await keepImage(c))
  const page = { id: p.id, photos: ids }
  p.dirty = true
  await p.saving()
  const to = await readProduct(p.product, { name: p.name, body: { photos: (p.body.photos ?? []).slice(0, PHOTO_MAX) } })
  to.body.page = page
  to.dirty = true
  await to.saving()
  p.body.saved = 'product'
  Object.assign(p, { product: to.id, dirty: true })
  await p.saving()
  await knowPhotos(ids)
  if (PG.p !== p || UI.tab !== 'page' || !OF_ONE.page.includes(UI.view)) return toast(t('page.put_done'))
  if (REG.p !== to) await leave(REG.p)
  REG.p = to
  if (p.sale.length) return openSwap()
  toast(t('page.put_done'))
  go('register', 'edit')
})

// ---------- foreign words in pictures ----------
/** A very tall picture is cut where a row is plain, so words are not cut and the AI can read them. */
async function keepSlices(list, read) {
  const ids = await keepAll(list, async (one) => read(one))
  const out = []
  for (const id of ids) {
    const img = await fullPhoto(id), w = img.naturalWidth, high = img.naturalHeight, step = Math.round(w * 1.5)
    if (high <= w * 2) { out.push(id); continue }
    const [c, g] = paper(w, high)
    g.drawImage(img, 0, 0)
    let y = 0
    while (y < high) {
      const end = high - y <= step * 1.3 ? high : plainRow(g, w, y + Math.round(step * 0.75), y + Math.round(step * 1.2))
      const [part, pg] = paper(w, end - y)
      pg.drawImage(c, 0, -y)
      out.push(await keepImage(part))
      y = end
    }
  }
  return out
}
function plainRow(g, w, from, to) {
  const d = g.getImageData(0, from, w, to - from).data
  let best = from, least = Infinity
  for (let row = 0; row < to - from; row += 2) {
    let sum = 0
    for (let x = 4; x < w; x += 4) { const i = (row * w + x) * 4, j = i - 16; sum += Math.abs(d[i] - d[j]) + Math.abs(d[i + 1] - d[j + 1]) + Math.abs(d[i + 2] - d[j + 2]) }
    if (sum < least) { least = sum; best = from + row }
  }
  return best
}
const SEE_AT_ONCE = 3
async function readWords(shot) {
  shot.failed = true
  const read = { photo: shot.photo, lines: (await job('page.words', { photo: shot.photo })).lines }
  await tint(read)
  shot.lines = read.lines
  delete shot.failed
}
async function readAgain(p, shot) {
  if (p.reading) return
  p.reading = shot; draw()
  try { await readWords(shot); touchPage(p) } catch (e) { tell(e) }
  p.reading = null; draw()
}
async function makeWords(b, say) {
  const shots = b.photos.map((photo) => ({ photo, lines: [] })), todo = shots.slice()
  let done = 0, failed = null
  const tell = () => say(t('page.reading_words', { done, all: shots.length }))
  tell()
  const worker = async () => {
    for (let s = todo.shift(); s; s = todo.shift()) {
      try { await readWords(s) } catch (e) { failed = e }
      done++
      tell()
    }
  }
  await Promise.all(Array.from({ length: SEE_AT_ONCE }, worker))
  if (failed && shots.every((s) => !s.lines.length)) throw failed
  if (failed) toast(errorText(failed), 'error')
  return (await call('page.save', { name: t('page.words_name', { day: shortDay(Date.now() / 1000) }), kind: 'words', product: null, body: { shots } })).id
}
const hex = (rgb) => '#' + rgb.map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')
const light = (rgb) => rgb.map((v) => (v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4).reduce((s, v, i) => s + v * [0.2126, 0.7152, 0.0722][i], 0)
const contrast = (a, b) => { const [x, y] = [light(a), light(b)]; return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05) }
const apart = (a, b) => Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2])
/** The color around each line's words and the color of the words, read from the picture. */
async function tint(shot) {
  const img = await fullPhoto(shot.photo), [c, g] = paper(img.naturalWidth, img.naturalHeight)
  g.drawImage(img, 0, 0)
  for (const l of shot.lines) {
    const [x, y, w, high] = boxOf(l, c), d = g.getImageData(x, y, w, high).data, edge = [], all = []
    const stepX = Math.max(1, Math.floor(w / 60)), stepY = Math.max(1, Math.floor(high / 30))
    for (let j = 0; j < high; j += stepY) for (let i = 0; i < w; i += stepX) {
      const k = (j * w + i) * 4, rgb = [d[k], d[k + 1], d[k + 2]]
      all.push(rgb)
      if (j < stepY || i < stepX || j >= high - stepY || i >= w - stepX) edge.push(rgb)
    }
    const middle = (list, n) => list.map((p) => p[n]).sort((a, b) => a - b)[list.length >> 1]
    const back = [0, 1, 2].map((n) => middle(edge, n)), far = all.sort((a, b) => apart(b, back) - apart(a, back)).slice(0, Math.max(1, all.length >> 4))
    const ink = [0, 1, 2].map((n) => middle(far, n))
    l.back = hex(back)
    l.ink = contrast(ink, back) >= 4.5 ? hex(ink) : light(back) > 0.18 ? INK : '#ffffff'
  }
}
const boxOf = (l, c) => [Math.floor(l.x / 100 * c.width), Math.floor(l.y / 100 * c.height), Math.max(2, Math.ceil(l.w / 100 * c.width)), Math.max(2, Math.ceil(l.h / 100 * c.height))]
async function shotCanvas(shot) {
  const img = await fullPhoto(shot.photo), [c, g] = paper(img.naturalWidth, img.naturalHeight)
  g.drawImage(img, 0, 0)
  g.textAlign = 'center'; g.textBaseline = 'middle'
  for (const l of shot.lines) {
    const [x, y, w, high] = boxOf(l, c)
    g.fillStyle = l.back ?? '#ffffff'; g.fillRect(x, y, w, high)
    if (!l.now.trim()) continue
    let size = Math.min(high * 0.8, 160), lines
    for (;;) {
      g.font = `700 ${size}px ${FACE}`
      lines = wrap(g, l.now, w * 0.96)
      if (size <= 10 || (lines.length * size * 1.25 <= high && lines.every((x) => g.measureText(x).width <= w * 0.98))) break
      size *= 0.94
    }
    g.fillStyle = l.ink ?? INK
    lines.forEach((line, n) => g.fillText(line, x + w / 2, y + high / 2 + (n - (lines.length - 1) / 2) * size * 1.25))
  }
  return c
}
async function paintShot() {
  const shot = PG.p.body.shots[PG.shot], turn = nextTurn(shot)
  const c = await shotCanvas(shot).catch(() => null)
  if (c && TURNS.get(shot) === turn && PG.p.body.shots[PG.shot] === shot) swap('shot', c)
}
/** A box over a line of words: dragged or pushed with the arrow keys, from its corner to resize. */
function lineBox(p, l, n) {
  const place = (el) => Object.assign(el.style, { left: l.x + '%', top: l.y + '%', width: l.w + '%', height: l.h + '%' })
  const set = (el, x, y, w, high) => { Object.assign(l, { w: Math.min(100, Math.max(2, w)), h: Math.min(100, Math.max(1, high)) }); l.x = Math.min(100 - l.w, Math.max(0, x)); l.y = Math.min(100 - l.h, Math.max(0, y)); place(el); paintShot(); touchPage(p) }
  const el = h('button', { type: 'button', class: 'lb', 'aria-label': t('page.box', { text: l.now || l.was }), 'data-k': 'lb-' + n,
    onkeydown: (e) => {
      const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key]
      if (!d) return
      e.preventDefault()
      e.shiftKey ? set(el, l.x, l.y, l.w + d[0], l.h + d[1]) : set(el, l.x + d[0], l.y + d[1], l.w, l.h)
    },
    onpointerdown: (e) => {
      const area = el.parentElement.getBoundingClientRect(), was = { ...l }, size = e.target !== el
      el.setPointerCapture(e.pointerId)
      const move = (m) => { const dx = (m.clientX - e.clientX) / area.width * 100, dy = (m.clientY - e.clientY) / area.height * 100; size ? set(el, was.x, was.y, was.w + dx, was.h + dy) : set(el, was.x + dx, was.y + dy, was.w, was.h) }
      el.addEventListener('pointermove', move)
      el.addEventListener('lostpointercapture', () => el.removeEventListener('pointermove', move), { once: true })
    } }, h('span', { class: 'grip', 'aria-hidden': 'true' }))
  place(el)
  return el
}
function pageWords() {
  const p = PG.p, shots = p.body.shots, s = shots[PG.shot], to = (n) => () => { PG.shot = n; draw() }
  const img = h('img', { alt: t('page.before') })
  fullPhoto(s.photo).then((x) => { img.src = x.src }, () => {})
  queueMicrotask(paintShot)
  return [pageHead(), h('div', { class: 'body' }, h('div', { class: 'trs' }, h('figure', { class: 'tr' }, h('figcaption', { class: 'lab' }, t('page.before')), h('div', { class: 'trp' }, img)),
    h('figure', { class: 'tr' }, h('figcaption', { class: 'lab' }, t('page.after')), h('div', { class: 'trp' }, h('div', { id: 'shot' }), s.lines.map((l, n) => lineBox(p, l, n)))),
    h('div', { class: 'insp in' }, h('h3', { class: 'sec' }, t('page.words')), p.reading === s ? h('p', { class: 'sub going' }, spin(), t('reg.reading')) : s.failed ? [h('p', { class: 'bad' }, t('page.unread')), btn(t('common.retry'), () => readAgain(p, s), '', { disabled: !!p.reading })] : h('p', { class: 'sub' }, t(s.lines.length ? 'page.words_note' : 'page.no_words')),
      s.lines.map((l, n) => h('div', { class: 'field' }, h('div', { class: 'row' }, h('label', { for: 'ln-' + n }, l.was), icoBtn('x', t('page.leave', { text: l.was }), () => { s.lines.splice(n, 1); touchPage(p); draw() })), textBox(l.now, (v) => { l.now = v; paintShot(); touchPage(p) }, { id: 'ln-' + n })))))),
  foot(t('page.shot', { n: PG.shot + 1, all: shots.length }), btn(t('common.prev'), to(PG.shot - 1), '', { disabled: PG.shot === 0, 'data-k': 'sh-prev' }), btn(t('common.next'), to(PG.shot + 1), '', { disabled: PG.shot === shots.length - 1, 'data-k': 'sh-next' }))]
}
const PAGE_VIEWS = { list: pageList, new: pageNew, edit: pageEdit, words: pageWords }
const pageTab = () => (PAGE_VIEWS[UI.view] ?? pageList)()
