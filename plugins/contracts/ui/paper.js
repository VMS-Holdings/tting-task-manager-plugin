// A contract's words on a sheet of paper, to read. The editor in editor.js makes the same shape to write on.
/** One Span. Marks are classes for a part of it. */
function spanView(s, onGap) {
  if (s.gap) return h('button', { type: 'button', class: 'blank', 'data-f': s.f, onclick: () => onGap?.(s.f) }, s.x)
  let node = s.f ? h('span', { class: 'ans', 'data-f': s.f }, s.x) : document.createTextNode(s.x)
  for (const [k, tag] of [['b', 'b'], ['i', 'i'], ['u', 'u']]) if (s[k]) node = h(tag, {}, node)
  return node
}
/** Cuts spans where marks begin and end. `marks`: [{ from, to, cls, id }] in the letters of this block. */
function cutSpans(spans, marks, onGap) {
  if (!marks.length) return spans.map((s) => spanView(s, onGap))
  const cuts = [...new Set(marks.flatMap((m) => [m.from, m.to]))].sort((a, b) => a - b)
  const out = []
  let at = 0
  for (const s of spans) {
    let from = 0
    for (const c of [...cuts.filter((c) => c > at && c < at + s.x.length).map((c) => c - at), s.x.length]) {
      const part = { ...s, x: s.x.slice(from, c) }
      const mine = marks.filter((m) => m.from < at + c && m.to > at + from)
      const node = spanView(part, onGap)
      out.push(mine.length ? h('span', { class: mine.map((m) => m.cls).join(' '), 'data-mark': mine.map((m) => m.id ?? '').join(' ').trim() || null }, node) : node)
      from = c
    }
    at += s.x.length
  }
  return out
}
/** paper(doc, { marks: [{ at: At, cls: 'src'|'spot'|'done', id }], touched: Set of blocks, onGap, onMark }) */
function paper(doc, { marks = [], touched = new Set(), onGap, onMark, cls = '' } = {}) {
  const sheet = h('article', { class: 'sheet ' + cls, onclick: (e) => { const m = e.target.closest('[data-mark]'); if (m && onMark) onMark(m.dataset.mark.split(' ')[0]) } })
  const counts = []
  doc.b.forEach((b, n) => {
    const mine = marks.flatMap((m) => m.at.filter((r) => r.block === n).map((r) => ({ ...r, cls: m.cls, id: m.id })))
    const props = { 'data-block': n, style: b.indent ? `margin-left:${b.indent * 20}px` : null }
    const align = { c: 'center', r: 'right', j: 'justify' }[b.align]
    if (align) props.style = (props.style ?? '') + `;text-align:${align}`
    if (b.t !== 'li' || b.list !== 'num') counts.length = 0
    let node
    if (b.t === 'hr') node = h('hr', props)
    else if (b.t === 'table') node = h('table', props, b.rows.map((r) => h('tr', {}, r.map((c) => h('td', {}, c.map((s) => spanView(s, onGap)))))))
    else if (b.t === 'li') {
      const level = b.indent ?? 0
      counts.length = Math.max(counts.length, level + 1)
      counts[level] = (counts[level] ?? 0) + 1
      counts.length = level + 1
      node = h('div', { ...props, class: 'li' }, h('span', { class: 'lm', 'aria-hidden': 'true' }, b.list === 'num' ? counts[level] + '.' : '•'), cutSpans(b.s ?? [], mine, onGap))
    } else node = h({ h1: 'h1', h2: 'h2' }[b.t] ?? 'p', props, cutSpans(b.s ?? [], mine, onGap))
    if (touched.has(n)) node.classList.add('touched')
    sheet.append(node)
  })
  return sheet
}
const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches
/** Brings a part of the paper into view, a little above the middle of `desk`. */
function showIn(desk, node) {
  if (!node) return
  const d = desk.getBoundingClientRect(), r = node.getBoundingClientRect()
  desk.scrollTo({ top: desk.scrollTop + r.top - d.top - d.height * 0.3, behavior: calm() ? 'auto' : 'smooth' })
}
/** The two sides of a page and the line between them. `key` remembers the width. */
function split(left, right, { key, start = 36, min = 25, max = 60 } = {}) {
  const page = h('div', { class: 'split' })
  const kept = Number(localStorage.getItem('contracts.' + key))
  const set = (n, save = true) => { n = Math.max(min, Math.min(max, n)); page.style.setProperty('--right', n + '%'); grip.setAttribute('aria-valuenow', Math.round(n)); if (save) try { localStorage.setItem('contracts.' + key, n) } catch { /* the width is only for now */ } return n }
  let now
  const grip = h('div', { class: 'grip', tabindex: 0, role: 'separator', 'aria-orientation': 'vertical', 'aria-label': t('common.width'), 'aria-valuemin': min, 'aria-valuemax': max,
    onpointerdown: (e) => { grip.setPointerCapture(e.pointerId); grip.onpointermove = (m) => { const r = page.getBoundingClientRect(); now = set((r.right - m.clientX) / r.width * 100) } },
    onpointerup: () => { grip.onpointermove = null }, ondblclick: () => { now = set(start) },
    onkeydown: (e) => { const by = { ArrowLeft: 2, ArrowRight: -2 }[e.key]; if (by) { e.preventDefault(); now = set(now + by) } } })
  now = set(kept || start, false)
  page.append(left, grip, right)
  return page
}
