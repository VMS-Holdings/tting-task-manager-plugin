// The paper, drawn from the places the process worked out, so that the screen and the PDF are the same.
const SVG_NS = 'http://www.w3.org/2000/svg'
function mark(tag, attrs, text) {
  const node = document.createElementNS(SVG_NS, tag)
  for (const [k, v] of Object.entries(attrs)) if (v != null) node.setAttribute(k, v)
  if (text != null) node.textContent = text
  return node
}
const DRAW = {
  // The width is the one of the PDF's font: this screen's font is stretched or tightened to it.
  text: (o) => mark('text', { x: o.x, y: o.y, 'font-size': o.size, 'font-weight': o.weight, fill: o.color, 'text-anchor': o.anchor, 'xml:space': 'preserve', textLength: o.w > 0 && o.s.length > 1 ? o.w : null, lengthAdjust: 'spacingAndGlyphs', transform: o.rot ? `rotate(${o.rot} ${o.x} ${o.y})` : null }, o.s),
  rect: (o) => mark('rect', { x: o.x, y: o.y, width: o.w, height: o.h, fill: o.fill }),
  line: (o) => mark('line', { x1: o.x1, y1: o.y1, x2: o.x2, y2: o.y2, stroke: o.color, 'stroke-width': o.width }),
  image: (o, logo) => (logo ? mark('image', { x: o.x, y: o.y, width: o.w, height: o.h, href: logo, preserveAspectRatio: 'xMinYMin meet' }) : null),
}
/** The pages of a document. `state` puts the ribbon on the first one; without it there is none. */
function paperView(pages, logo, { state = null, days = 0, kind } = {}) {
  return h('div', { class: 'papers' }, pages.map((page, i) => {
    const drawing = mark('svg', { viewBox: `0 0 ${page.w} ${page.h}`, role: 'group', 'font-family': 'inherit' })
    for (const op of page.ops) { const node = DRAW[op.t]?.(op, logo); if (node) drawing.append(node) }
    const box = page.me_box, part = (n, all) => `${(n / all) * 100}%`
    const text = state && stateOf({ state, days, kind })
    return h('div', { class: 'sheet-of-paper num' }, drawing,
      i === 0 && state && h('div', { class: 'ribbon' }, h('span', { class: TONE[state] + (text.length > 11 ? ' thin' : '') }, text)),
      box && h('button', { class: 'me-box', type: 'button', id: i === 0 ? 'me-box' : null, style: `left:${part(box.x, page.w)};top:${part(box.y, page.h)};width:${part(box.w, page.w)};height:${part(box.h, page.h)}`, onclick: () => go({ at: 'setup', tab: 'me' }) }, t('detail.me_box')))
  }))
}
