// Draws the paper the process laid out. Nothing is measured here: every word stands where it stands in the PDF.
const LEAN = 0.21255656
const SVG = 'http://www.w3.org/2000/svg'
const FACES = {}
for (const [family, styles] of [['SourceSerif4', 4], ['SourceSans3', 4], ['Tinos', 4], ['Carlito', 4], ['ComicNeue', 4], ['CourierPrime', 4], ['RobotoMono', 4], ['NotoSansKR', 2], ['NotoSansJP', 2], ['NotoSansSC', 2], ['NotoSerifKR', 2], ['NotoSerifJP', 2], ['NotoSerifSC', 2]]) {
  for (const name of ['Regular', 'Bold', 'Italic', 'BoldItalic'].slice(0, styles)) {
    const all = styles === 2
    FACES[`${family}-${name}`] = {
      family: all ? `paper-${family}` : `paper-${family}-${name}`,
      file: all ? `fonts/${family}.ttf` : `fonts/${family}-${name}.ttf`,
      weight: name.startsWith('Bold') ? 700 : 400, style: 'normal', all,
    }
  }
}
const faceAsked = new Set()
/** Loads a face the first time something is written with it. */
function loadFace(name) {
  const f = FACES[name]
  if (!f || faceAsked.has(f.family)) return
  faceAsked.add(f.family)
  const face = new FontFace(f.family, `url(${f.file})`, { weight: f.all ? '100 900' : String(f.weight), display: 'swap' })
  document.fonts.add(face)
  face.load().catch((e) => { faceAsked.delete(f.family); console.error(`${f.file}: ${e.message}`) })
}

const el = (tag, props) => {
  const n = document.createElementNS(SVG, tag)
  for (const [k, v] of Object.entries(props)) n.setAttribute(k, v)
  return n
}
let clips = 0
function drawItem(i, photo) {
  const [kind, x, y, a, b, c, d, lean] = i
  if (kind === 't') {
    const f = FACES[b]
    loadFace(b)
    const n = el('text', { x, y, 'font-size': a, 'font-family': f.family, 'font-weight': f.weight, fill: c })
    if (lean) n.setAttribute('transform', `matrix(1 0 ${-LEAN} 1 ${LEAN * y} 0)`)
    // WebKit drops a space at the start of an SVG text without this, whatever CSS says.
    n.setAttributeNS('http://www.w3.org/XML/1998/namespace', 'xml:space', 'preserve')
    n.textContent = d
    return n
  }
  if (kind === 'r') return el('rect', { x, y, width: a, height: b, fill: c })
  if (kind === 'd') return el('path', { transform: `translate(${x} ${y}) scale(${a / 24})`, fill: b, 'fill-rule': 'evenodd', d: c })
  if (kind === 'p' && photo) {
    const id = `photo-clip-${++clips}`
    const g = el('g', {})
    const clip = el('clipPath', { id })
    clip.append(el('rect', { x, y, width: a, height: b, rx: 4.5 }))
    g.append(clip, el('image', { x, y, width: a, height: b, href: photo, preserveAspectRatio: 'xMidYMid slice', 'clip-path': `url(#${id})` }))
    return g
  }
  if (kind === 'p') return el('rect', { x, y, width: a, height: b, rx: 4.5, fill: '#e2e8f0' })
  return null
}
const PAPER_STYLE = 'display:block;width:100%;height:auto;white-space:pre;font-kerning:none;font-variant-ligatures:none;font-synthesis:none;text-rendering:geometricPrecision;user-select:none;-webkit-user-select:none'
const sheetSvg = (w, h) => {
  const s = el('svg', { viewBox: `0 0 ${w} ${h}`, role: 'img', 'aria-hidden': 'true' })
  s.style.cssText = PAPER_STYLE
  return s
}
/** One page. `photo` is a data URL. */
function paperSvg(paper, page = 0, { photo = null } = {}) {
  const s = sheetSvg(paper.w, paper.h)
  for (const i of paper.pages[page]?.items ?? []) { const n = drawItem(i, photo); if (n) s.append(n) }
  return s
}
/** All pages as one sheet. `tops[p]` is where y 0 of page p lands on it, in pt. */
function paperBand(paper, { photo = null } = {}) {
  const GAP = 20
  const tops = []
  let y = 0
  paper.pages.forEach((p, n) => { tops.push(n ? y + GAP - paper.top : 0); y = tops[n] + p.used })
  const h = Math.max(paper.h, y + paper.top)
  const s = sheetSvg(paper.w, h)
  paper.pages.forEach((p, n) => {
    const g = el('g', { transform: `translate(0 ${tops[n]})` })
    for (const i of p.items) {
      if (n && i[0] === 'r' && i[2] === 0) continue
      const node = drawItem(i, photo)
      if (node) g.append(node)
    }
    s.append(g)
    if (!n) return
    const at = tops[n] + paper.top - GAP / 2
    const mark = el('text', { x: paper.w - 10, y: at + 2.6, 'font-size': 7.5, 'text-anchor': 'end', fill: '#5b6470', 'font-family': 'system-ui, sans-serif' })
    mark.textContent = t('page_mark', { n: n + 1 })
    s.append(el('line', { x1: 0, x2: paper.w - 34, y1: at, y2: at, stroke: '#9aa5b5', 'stroke-width': 0.75, 'stroke-dasharray': '3 3' }), mark)
  })
  return { el: s, tops, h }
}
