// Lines over time, one scale each. Where nothing was measured the line breaks.
const NS = 'http://www.w3.org/2000/svg'
const shape = (tag, props) => { const n = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(props)) n.setAttribute(k, v); return n }

/** A round number above `v`, so the scale does not jump with every value. */
function roof(v) {
  const p = 10 ** Math.floor(Math.log10(Math.max(v, 1)))
  return [1, 2, 5, 10].map((x) => x * p).find((x) => x >= v)
}
/** The same for bytes, which people count in 1,024s. */
function byteRoof(v) {
  let unit = 1024
  while (v > unit * 1000) unit *= 1024
  return roof(v / unit) * unit
}

/**
 * `read()` gives { from, to, gap, points: [{ at, … }], max } anew at every paint; `lines` is [[key, color, label]].
 * `pick(point)` makes the points choosable; `picked()` tells the chosen time.
 */
function chart(label, { read, lines, text, height = 120, pick, picked, when = clock }) {
  const tip = h('div', { class: 'tip', hidden: true })
  const box = h('div', { class: 'chart' + (pick ? ' choose' : ''), role: 'img', tabindex: 0, 'aria-label': label, style: `height:${height}px` })
  const live = h('div', { class: 'sr', 'aria-live': 'polite' })
  let hover = null, now = null
  const nearest = (at) => now?.points.reduce((a, b) => Math.abs(b.at - at) < Math.abs(a.at - at) ? b : a, now.points[0])
  const paint = () => {
    const w = box.clientWidth
    if (!w) return
    now = read()
    const { from, to, points, max, gap } = now, top = 6, foot = 18, left = 0
    const x = (at) => left + (at - from) / (to - from) * (w - left), y = (v) => top + (1 - Math.min(v / max, 1)) * (height - top - foot)
    const svgBox = shape('svg', { width: w, height, 'aria-hidden': 'true' })
    for (const part of [0, 0.5, 1]) svgBox.append(shape('line', { class: 'grid', x1: 0, x2: w, y1: y(max * part), y2: y(max * part) }))
    const runs = []
    for (const p of points) { const run = runs.at(-1); if (run && p.at - run.at(-1).at <= gap) run.push(p); else runs.push([p]) }
    for (const [key, color] of lines) {
      for (const run of runs) {
        const d = run.map((p, i) => `${i ? 'L' : 'M'}${x(p.at).toFixed(1)} ${y(p[key]).toFixed(1)}`).join('')
        if (lines.length === 1 && run.length > 1) svgBox.append(shape('path', { d: `${d}L${x(run.at(-1).at)} ${y(0)}L${x(run[0].at)} ${y(0)}Z`, fill: color, opacity: 0.14 }))
        svgBox.append(run.length > 1 ? shape('path', { d, class: 'path', stroke: color }) : shape('circle', { cx: x(run[0].at), cy: y(run[0][key]), r: 2, fill: color }))
      }
    }
    const chosen = picked?.()
    if (chosen != null && chosen >= from) svgBox.append(shape('line', { class: 'chosen', x1: x(chosen), x2: x(chosen), y1: top, y2: y(0) }))
    const at = hover != null && points.length ? nearest(hover) : null
    if (at) {
      svgBox.append(shape('line', { class: 'cross', x1: x(at.at), x2: x(at.at), y1: top, y2: y(0) }))
      for (const [key, color] of lines) svgBox.append(shape('circle', { class: 'dot', cx: x(at.at), cy: y(at[key]), r: 4, fill: color }))
      tip.replaceChildren(h('small', {}, when(at.at)), ...lines.map(([key, color, name]) => h('div', {}, lines.length > 1 ? h('i', { style: `background:${color}` }) : null, h('b', {}, text(at[key])), lines.length > 1 ? h('span', {}, name) : null)))
      tip.hidden = false
      const side = x(at.at) > w / 2
      tip.style.cssText = side ? `right:${w - x(at.at) + 10}px` : `left:${x(at.at) + 10}px`
    } else tip.hidden = true
    box.replaceChildren(svgBox, h('span', { class: 'scale' }, text(max)), h('time', {}, when(from)), h('time', { class: 'end' }, when(to)), tip)
  }
  const atPointer = (e) => { const r = box.getBoundingClientRect(); return now ? now.from + (e.clientX - r.left) / r.width * (now.to - now.from) : null }
  box.addEventListener('pointermove', (e) => { hover = atPointer(e); paint() })
  box.addEventListener('pointerleave', () => { hover = null; paint() })
  box.addEventListener('blur', () => { hover = null; paint() })
  if (pick) box.addEventListener('click', (e) => { const p = now?.points.length && nearest(atPointer(e)); if (p) pick(p) })
  box.addEventListener('keydown', (e) => {
    const all = now?.points ?? [], i = all.length ? all.indexOf(nearest(hover ?? now.to)) : -1
    if (i < 0) return
    if (e.key === 'Enter' && pick) return pick(all[i])
    const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key]
    if (!step) return
    e.preventDefault()
    const p = all[hover == null ? i : Math.max(0, Math.min(all.length - 1, i + step))]
    hover = p.at
    live.textContent = `${when(p.at)} ${lines.map(([key, , name]) => `${name} ${text(p[key])}`).join(', ')}`
    paint()
  })
  PAINT.add(paint)
  return h('div', { class: 'chartbox' }, lines.length > 1 ? h('div', { class: 'legend' }, lines.map(([, color, name]) => h('span', {}, h('i', { style: `background:${color}` }), name))) : null, box, live)
}

/** The last minutes in a tile. */
function spark(values, max, w = 96, hgt = 28) {
  const s = shape('svg', { width: w, height: hgt, 'aria-hidden': 'true', class: 'spark' })
  const x = (i) => w - (values.length - 1 - i) * (w / (KEPT - 1)), y = (v) => hgt - 1 - Math.min(v / max, 1) * (hgt - 2)
  if (values.length > 1) s.append(shape('path', { class: 'path', d: values.map((v, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)} ${y(v).toFixed(1)}`).join('') }))
  return s
}
