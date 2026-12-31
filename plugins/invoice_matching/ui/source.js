// The papers of an invoice beside it: tabs, pages, size, and giving the file to the person. 100% is the width of the pane.
const PAPERS = ['invoice', 'extra', 'order', 'note']
const ZOOMS = [50, 75, 100, 125, 150, 200, 250, 300]
const WIDEST = 760, SHARPEST = 3000, PAGES_KEPT = 8
const SRC = { folded: false, of: null, sign: '', what: '', file: null, page: 1, zoom: 100, docs: new Map(), errors: new Map(), pages: new Map(), asked: new Map(), timer: 0, watch: null }
const isFolded = () => SRC.folded && !!INV?.side.id
function foldSource(folded) {
  SRC.folded = folded
  drawInvoice()
  byId(folded ? 'source-unfold' : 'source-fold')?.focus({ preventScroll: true })
}

function drawSource() {
  const { side } = INV
  if (SRC.of !== side.id) Object.assign(SRC, { of: side.id, sign: '', what: '', file: null, page: 1, zoom: 100, docs: new Map(), errors: new Map(), pages: new Map(), asked: new Map() })
  const sign = JSON.stringify([lang, side.files, side.rev, isLocked()])
  if (SRC.sign === sign && byId('source').firstChild) return
  if (SRC.sign !== sign) { SRC.docs = new Map(); SRC.errors = new Map() }
  SRC.sign = sign
  if (side.id) drawPapers()
}
const papersOf = (what) => INV.side.files.filter((f) => f.what === what)
function openPaper(file) {
  Object.assign(SRC, { what: file.what, file, page: 1 })
  drawAround(drawPapers)
  byId('desk')?.scrollTo(0, 0)
}
function drawPapers() {
  const { files } = INV.side
  SRC.file = files.find((f) => f.id === SRC.file?.id) ?? papersOf(SRC.what)[0] ?? PAPERS.flatMap(papersOf)[0] ?? null
  if (SRC.file) SRC.what = SRC.file.what
  const { file } = SRC, same = file ? papersOf(file.what) : []
  const move = (e) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key], all = [...e.currentTarget.children]
    if (step) all[(all.indexOf(document.activeElement) + step + all.length) % all.length].focus()
  }
  put('source',
    h('div', { class: 'tabs' },
      h('div', { class: 'tabs-in', role: 'tablist', 'aria-label': t('inv.source'), onkeydown: move }, PAPERS.filter((w) => papersOf(w).length).map((w) => h('button', { type: 'button', role: 'tab', class: 'tab', 'data-what': w, 'aria-selected': w === SRC.what, onclick: () => openPaper(papersOf(w)[0]) }, t(`source.${w}`)))),
      h('span', { class: 'gap' }),
      !isLocked() && icoBtn('plus', t('source.attach'), attachFile, { id: 'attach' }),
      icoBtn('fold', t('source.fold'), () => foldSource(true), { id: 'source-fold' })),
    h('div', { class: 'tools', id: 'paper-tools' }),
    h('div', { class: 'desk', id: 'desk', tabindex: file ? '0' : null, 'aria-label': file?.name }))
  SRC.watch?.disconnect()
  let was = 0
  SRC.watch = new ResizeObserver(([e]) => { const w = Math.round(e.contentRect.width); if (w && w !== was) { was = w; requestAnimationFrame(() => byId('desk') && drawPaper()) } })
  SRC.watch.observe(byId('desk'))
  if (same.length > 1) byId('source').firstChild.after(h('div', { class: 'which' }, h('select', { class: 'field', id: 'which-paper', 'aria-label': t(`source.${file.what}`), onchange: (e) => openPaper(same.find((f) => String(f.id) === e.target.value)) }, same.map((f) => h('option', { value: f.id, selected: f.id === file.id }, f.name)))))
  drawPaper()
  if (file) loadPaper(file)
}
async function loadPaper(file) {
  if (SRC.docs.has(file.id) || SRC.errors.has(file.id)) return
  const { docs, errors } = SRC
  try { docs.set(file.id, await call('file.get', { id: file.id })) } catch (e) { errors.set(file.id, errorText(e)) }
  if (docs === SRC.docs && SRC.file?.id === file.id && byId('desk')) drawPaper()
}
const pagesOf = (file) => (['pages'].includes(SRC.docs.get(file.id)?.kind) ? SRC.docs.get(file.id).pages : 1) || 1
function drawTools() {
  const { file, page, zoom } = SRC
  if (!file) return put('paper-tools')
  const of = pagesOf(file)
  const turn = (n) => { SRC.page = n; drawAround(drawPaper); byId('desk').scrollTo(0, 0) }
  const size = (z) => { SRC.zoom = z; drawAround(drawPaper) }
  put('paper-tools',
    icoBtn('left', t('source.prev'), () => turn(page - 1), { id: 'page-prev', disabled: page <= 1 }), h('span', { class: 'num', id: 'page-at' }, t('source.page', { n: page, of })), icoBtn('right', t('source.next'), () => turn(page + 1), { id: 'page-next', disabled: page >= of }),
    h('span', { class: 'gap' }),
    icoBtn('minus', t('source.out'), () => size(ZOOMS.findLast((z) => z < zoom)), { id: 'zoom-out', disabled: zoom <= ZOOMS[0] }), h('span', { class: 'num', id: 'zoom-at' }, `${zoom}%`), icoBtn('plus', t('source.in'), () => size(ZOOMS.find((z) => z > zoom)), { id: 'zoom-in', disabled: zoom >= ZOOMS.at(-1) }),
    icoBtn('fit', t('source.fit'), () => size(100), { id: 'zoom-fit' }), icoBtn('down', t('source.get'), getPaper, { id: 'paper-get' }),
    file.what === 'extra' && !isLocked() && icoBtn('bin', t('act.delete'), deletePaper, { id: 'paper-delete' }))
}
async function getPaper() {
  try { await handOver(await call('file.place', { id: SRC.file.id })) } catch (e) { sayError(e) }
}
async function deletePaper() {
  const { file } = SRC
  if (!(await confirmAsk(t('source.delete_title', { name: file.name }), t('source.delete_body'), t('act.delete'), true))) return
  try { await call('file.delete', { id: file.id }); say(t('act.deleted')); refresh() } catch (e) { sayError(e) }
}
function drawPaper() {
  const { file, zoom, page } = SRC, desk = byId('desk')
  if (!desk) return
  drawTools()
  if (!file) return put('desk', h('div', { class: 'no-paper' }, h('p', {}, t('source.none')), !isLocked() && btn([svg('up'), t('source.add')], () => pickFiles({ what: 'invoice', invoice: INV.base.id, done: refresh }), '', { id: 'source-add' })))
  const paper = SRC.docs.get(file.id), error = SRC.errors.get(file.id)
  const fit = Math.max(200, Math.min(WIDEST, desk.clientWidth - 28)), width = Math.round((fit * zoom) / 100)
  const words = (text, note) => [note && h('p', { class: 'paper-note' }, note), text ? h('pre', { class: 'sheet words-only', style: `width:${fit}px; zoom:${zoom / 100}`, 'data-tting-private': true }, text) : h('div', { class: 'no-paper' }, btn([svg('down'), t('source.get')], getPaper))]
  if (error) return put('desk', words('', error))
  if (!paper) return put('desk', h('div', { class: 'no-paper' }, spin()))
  if (paper.kind === 'doc') return put('desk', sheet(paper.doc, fit, zoom, file))
  if (paper.kind === 'image' && paper.image) return put('desk', h('img', { class: 'paper', src: paper.image, alt: file.name, style: `width:${width}px` }))
  if (paper.kind !== 'pages') return put('desk', words(paper.text, file.type === 'txt' || /\.txt$/i.test(file.name) ? '' : t('source.text_only')))
  const key = `${file.id}:${page}`, had = SRC.pages.get(key)
  if (had?.failed) return put('desk', words(paper.text, t(paper.text ? 'source.text_only' : 'error.page')))
  put('desk', had ? h('img', { class: 'paper', src: had.png, alt: `${file.name} ${t('source.page', { n: page, of: pagesOf(file) })}`, style: `width:${width}px` }) : h('div', { class: 'no-paper' }, spin()))
  const need = Math.min(SHARPEST, Math.ceil((width * devicePixelRatio) / 200) * 200)
  if (had?.width >= need) return
  clearTimeout(SRC.timer)
  SRC.timer = setTimeout(() => askPage(file, page, need, key), had ? 200 : 0)
}
async function askPage(file, n, width, key) {
  const { pages, asked } = SRC
  if (asked.get(key) >= width) return
  asked.set(key, width)
  try {
    const { png } = await call('file.page', { id: file.id, n, width })
    if (!png) throw new Error('error.page')
    pages.delete(key)
    pages.set(key, { png, width })
    for (const old of [...pages.keys()].slice(0, -PAGES_KEPT)) { pages.delete(old); asked.delete(old) }
  } catch { if (!pages.has(key)) pages.set(key, { failed: true, width: Infinity }) }
  if (pages === SRC.pages && SRC.file?.id === file.id && SRC.page === n && byId('desk')) drawAround(drawPaper)
}
/** A copy of an order, or a made-up invoice, has no picture: it is drawn as a paper. */
function sheet(d, fit, zoom, file) {
  const cell = (v) => h('td', { class: 'num' }, v == null || v === '' ? '' : num(v))
  return [file.what === 'order' && String(file.id).startsWith('order:') && h('p', { class: 'paper-note' }, t('source.copy_of')),
    h('article', { class: 'sheet', style: `width:${fit}px; zoom:${zoom / 100}` },
      h('h4', {}, d.title), h('p', {}, d.number),
      h('p', { class: 'sheet-from' }, h('b', {}, d.from), d.address && [h('br'), d.address]),
      d.facts?.length > 0 && h('dl', {}, d.facts.map(([k, v]) => h('div', {}, h('dt', {}, k), h('dd', {}, v)))),
      h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, 'Description'), ['Qty', 'Price', 'Amount'].map((x) => h('th', { class: 'num' }, x)))),
        h('tbody', {}, d.lines.map((l) => h('tr', {}, h('td', {}, l.text), h('td', { class: 'num' }, l.qty == null || l.qty === '' ? '' : `${num(l.qty)} ${l.unit ?? ''}`.trim()), cell(l.price), cell(l.amount))))),
      d.tax != null && h('p', { class: 'num sheet-tax' }, `Subtotal ${num(d.subtotal)}`, h('br'), `Tax ${num(d.tax)}`),
      h('p', { class: 'num sheet-total' }, h('b', {}, `Total ${d.currency} ${num(d.total)}`)),
      d.account && h('p', { class: 'sheet-end', 'data-tting-private': true }, `Account ${d.account}`),
      d.note && h('p', { class: 'sheet-end' }, d.note))]
}
