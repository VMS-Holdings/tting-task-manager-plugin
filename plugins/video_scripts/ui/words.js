// The editor. A text is Markdown of six shapes: `## `, `**`, `*`, `> `, `- `, `1. `. What the person did not touch goes back
// letter by letter as it came, so that a part of it can be found again on the server.

// ---------- Markdown, without the page ----------
const LINE = [['h', /^(#{1,6}[ \t]+)(.*)$/], ['q', /^(>[ \t]?)(.*)$/], ['ul', /^([ \t]*[-*•][ \t]+)(.*)$/], ['ol', /^([ \t]*\d{1,3}[.)][ \t]+)(.*)$/]]
function lineOf(line) {
  for (const [type, re] of LINE) { const m = re.exec(line); if (m) return { type, head: m[1].length, text: m[2] } }
  return { type: 'p', head: 0, text: line }
}
/** → { blocks: [{ type, gap: the empty lines before it, raw }], tail }. `joinWords` gives the same text back. */
function splitWords(md) {
  const blocks = []
  let gap = []
  for (const line of md.split('\n')) {
    if (!line.trim()) { gap.push(line); continue }
    const { type } = lineOf(line), last = blocks.at(-1)
    if (last && !gap.length && last.type === type && type !== 'h') last.raw += `\n${line}`
    else blocks.push({ type, gap, raw: line })
    gap = []
  }
  return { blocks, tail: gap }
}
const joinWords = ({ blocks, tail = [] }) => [...blocks.flatMap((b) => [...b.gap, b.raw]), ...tail].join('\n')

const MARK = /\*\*\*([^\s*](?:.*?[^\s*])??)\*\*\*(?!\*)|\*\*([^\s](?:.*?[^\s])??)\*\*(?!\*)|\*([^\s*](?:.*?[^\s*])??(?:\*\*[^\s*]+\*\*)?)\*(?!\*)/g
/** Puts the runs { text, b, i, at } and the marked spans of one line into `out`. `at` is where the letters stand in the source. */
function readMarks(s, at, out, b = false, i = false) {
  const plain = (from, to) => { if (to > from) out.runs.push({ text: s.slice(from, to).replace(/\u00a0/g, ' '), b, i, at: at + from }) }
  const re = new RegExp(MARK.source, 'g')
  let done = 0, m
  while ((m = re.exec(s))) {
    // 5*3*2 is a sum.
    if (m[3] != null && /\d/.test(s[m.index - 1] ?? '')) { re.lastIndex = m.index + 1; continue }
    const size = m[1] != null ? 3 : m[2] != null ? 2 : 1, inner = m[1] ?? m[2] ?? m[3], from = at + m.index
    plain(done, m.index)
    done = m.index + m[0].length
    out.spans.push({ from, to: at + done, in: from + size, out: at + done - size })
    readMarks(inner, from + size, out, b || size > 1, i || size !== 2)
  }
  plain(done, s.length)
  return out
}
/** One block of the source → { type, start, lines: [{ runs, spans }] }. */
function readBlock(raw) {
  let at = 0
  const lines = raw.split('\n').map((line) => {
    const { head, text } = lineOf(line), got = readMarks(text, at + head, { runs: [], spans: [] })
    at += line.length + 1
    return { ...got, from: at - line.length - 1 + head }
  })
  const { type } = lineOf(raw.split('\n')[0])
  return { type, start: type === 'ol' ? parseInt(raw.trim(), 10) : 1, lines }
}
const inked = (runs) => runs.map((r) => [...r.text].filter((c) => c.trim()).map((c) => c + (r.b ? 'b' : '') + (r.i ? 'i' : '')).join('\n')).filter(Boolean).join('\n')
function wrapMark(mark, s) {
  const [, before, core, after] = /^(\s*)([\s\S]*?)(\s*)$/.exec(s)
  return core ? before + mark + core + mark + after : s
}
function writeMarks(runs) {
  const text = runs.map((r) => r.text).join('')
  if (!runs.some((r) => r.b || r.i)) return text
  const groups = (list, key) => list.reduce((all, r) => { all.length && !all.at(-1)[0][key] === !r[key] ? all.at(-1).push(r) : all.push([r]); return all }, [])
  const nest = (outer, inner, marks) => groups(runs, outer).map((g) => {
    const s = groups(g, inner).map((x) => { const w = x.map((r) => r.text).join(''); return x[0][inner] ? wrapMark(marks[inner], w) : w }).join('')
    return g[0][outer] ? wrapMark(marks[outer], s) : s
  }).join('')
  const marks = { b: '**', i: '*' }, want = inked(runs)
  const ways = [nest('b', 'i', marks), nest('i', 'b', marks), groups(runs, 'b').map((g) => { const w = g.map((r) => r.text).join(''); return g[0].b ? wrapMark('**', w) : w }).join('')]
  return ways.find((s) => inked(readMarks(s, 0, { runs: [], spans: [] }).runs) === want) ?? ways[2]
}
function writeBlock({ type, start = 1, lines }) {
  const texts = lines.map((l) => writeMarks(l.runs))
  if (type === 'h') return `## ${texts.join(' ').trim()}`
  return texts.map((s, n) => ({ p: '', q: '> ', ul: '- ', ol: `${start + n}. ` })[type] + s).join('\n')
}
const plainOf = (block) => block.lines.map((l) => l.runs.map((r) => r.text).join('')).join('\n')
/** Where the letter `n` of what is shown stands in the source of the block. */
function sourceAt(block, n) {
  let from = 0
  for (const line of block.lines) {
    for (const r of line.runs) { if (n < from + r.text.length) return r.at + n - from; from += r.text.length }
    if (n === from) return line.runs.length ? line.runs.at(-1).at + line.runs.at(-1).text.length : line.from
    from += 1
  }
  const end = block.lines.at(-1), run = end.runs.at(-1)
  return run ? run.at + run.text.length : end.from
}
/** The other way round. */
function shownAt(block, at) {
  let from = 0
  for (const line of block.lines) {
    for (const r of line.runs) { if (at <= r.at + r.text.length) return from + Math.max(0, at - r.at); from += r.text.length }
    from += 1
  }
  return Math.max(0, from - 1)
}
/** From letter `a` to `b` of the source, without half a mark, with the head of the first line when more lines follow. */
function wholePart(md, a, b, spans) {
  for (let moved = true; moved;) {
    moved = false
    for (const s of spans) if (a < s.to && b > s.from && !(a >= s.in && b <= s.out) && (a > s.from || b < s.to)) { a = Math.min(a, s.from); b = Math.max(b, s.to); moved = true }
  }
  const line = md.lastIndexOf('\n', a - 1) + 1
  if (md.slice(a, b).includes('\n') && a === line + lineOf(md.slice(line).split('\n', 1)[0]).head) a = line
  while (a < b && /\s/.test(md[a])) a++
  while (b > a && /\s/.test(md[b - 1])) b--
  return [a, b]
}
/** The server replaces a text that is there exactly once. A word that is there twice takes its sentence along, then its line, then more. */
function onlyPart(md, a, b) {
  const once = () => md.indexOf(md.slice(a, b)) === md.lastIndexOf(md.slice(a, b))
  if (a === b || once()) return [a, b]
  const from = md.lastIndexOf('\n', a - 1) + 1, to = md.indexOf('\n', b) < 0 ? md.length : md.indexOf('\n', b), head = from + (a >= from + lineOf(md.slice(from, to)).head ? lineOf(md.slice(from, to)).head : 0)
  const before = [...md.slice(head, a).matchAll(/[.!?。！？…]["'”’」]?\s+/g)].at(-1), after = /[.!?。！？…]["'”’」]?(?=\s|$)/.exec(md.slice(b, to))
  a = before ? head + before.index + before[0].length : head
  b = after ? b + after.index + after[0].length : to
  if (!once()) [a, b] = [from, to]
  while (!once() && (a > 0 || b < md.length)) {
    const up = md.slice(0, a).trimEnd(), down = md.length - md.slice(b).trimStart().length
    if (up) a = up.lastIndexOf('\n') + 1
    else b = md.indexOf('\n', down) < 0 ? md.length : md.indexOf('\n', down)
  }
  return [a, b]
}
/** Where a cursor at `at` of `old` belongs in `now`. */
function carrySpot(old, now, at) {
  let same = 0
  while (same < old.length && same < now.length && old[same] === now[same]) same++
  if (at <= same) return at
  let end = 0
  while (end < old.length - same && end < now.length - same && old.at(-1 - end) === now.at(-1 - end)) end++
  return at >= old.length - end ? now.length - (old.length - at) : now.length - end
}

// ---------- between the page and Markdown ----------
/** Block element → what it was made from: { raw, gap, first, made }. An element the browser made has none. */
const FROM = new WeakMap()
function inlineNodes(runs) {
  const nodes = runs.map((r) => { let n = document.createTextNode(r.text); if (r.i) n = h('em', {}, n); return r.b ? h('strong', {}, n) : n })
  return nodes.length ? nodes : [h('br')]
}
function blockNode({ raw, gap }, first = false) {
  const b = readBlock(raw)
  const lines = b.lines.map((l) => inlineNodes(l.runs))
  const el = b.type === 'ul' || b.type === 'ol'
    ? h(b.type, { start: b.type === 'ol' && b.start !== 1 ? b.start : null }, lines.map((l) => h('li', {}, l)))
    : h({ h: 'h2', q: 'blockquote', p: 'p' }[b.type], {}, lines.map((l, n) => [n > 0 && h('br'), l.length === 1 && l[0].nodeName === 'BR' && n < lines.length - 1 ? null : l]))
  FROM.set(el, { raw, gap, first, made: writeBlock(b) })
  return el
}
const BLOCKS = /^(P|DIV|H[1-6]|BLOCKQUOTE|UL|OL|LI|SECTION|ARTICLE|MAIN|HEADER|FOOTER|TABLE|TBODY|THEAD|TR|TD|TH|PRE|FIGURE)$/
const isBlock = (n) => BLOCKS.test(n.nodeName)
const holdsBlock = (n) => [...n.childNodes].some((c) => isBlock(c) || (c.nodeType === 1 && holdsBlock(c)))
/** Collects lines of runs, and in `segs` which text node shows which letters. `styled`: bold may be in a style (what is pasted). */
function lineReader(styled = false) {
  const lines = [[]], segs = []
  let at = 0
  const newLine = () => { lines.push([]); at += 1 }
  function read(node, b = false, i = false) {
    if (node.nodeType === 3) {
      segs.push({ node, at, len: node.data.length })
      node.data.split('\n').forEach((text, n) => { if (n) newLine(); if (text) lines.at(-1).push({ text: text.replace(/\u00a0/g, ' '), b, i }); at += text.length })
    } else if (node.nodeName === 'BR') newLine()
    else if (node.nodeType === 1) {
      const w = styled && node.style?.fontWeight
      const bold = w ? w === 'bold' || Number(w) >= 600 : b || /^(STRONG|B)$/.test(node.nodeName)
      const slant = i || /^(EM|I)$/.test(node.nodeName) || (styled && node.style?.fontStyle === 'italic')
      for (const c of node.childNodes) read(c, bold, slant)
    }
  }
  return {
    read, newLine, segs,
    /** A line break at the very end only keeps the last line open. */
    done() { if (lines.length > 1 && !lines.at(-1).length) lines.pop(); return lines.map((runs) => ({ runs })) },
  }
}
/** Every block in the element, in order: { type, start, lines, el, segs }. */
function readPage(root, styled = false) {
  const out = []
  function add(type, el, nodes, extra = {}) {
    const r = lineReader(styled)
    nodes.forEach((n, k) => { if (k && isBlock(n)) r.newLine(); isBlock(n) ? [...n.childNodes].forEach((c) => r.read(c)) : r.read(n) })
    const lines = r.done()
    if (lines.some((l) => l.runs.some((x) => x.text.trim()))) out.push({ type, el, lines, segs: r.segs, ...extra })
  }
  function list(el, type) {
    const r = lineReader(styled)
    const items = []
    const take = (box) => { for (const li of box.children) {
      if (/^(UL|OL)$/.test(li.nodeName)) { take(li); continue }
      items.push([...li.childNodes].filter((c) => !/^(UL|OL)$/.test(c.nodeName)))
      for (const inner of li.children) if (/^(UL|OL)$/.test(inner.nodeName)) take(inner)
    } }
    take(el)
    items.forEach((nodes, n) => { if (n) r.newLine(); nodes.forEach((c) => r.read(c)) })
    const lines = r.done().filter((l) => l.runs.length)
    if (lines.length) out.push({ type, el, lines, segs: r.segs, start: type === 'ol' ? Number(el.getAttribute('start')) || 1 : 1 })
  }
  function walk(box) {
    let loose = []
    const flush = () => { if (loose.length) add('p', loose[0], loose); loose = [] }
    for (const n of [...box.childNodes]) {
      if (n.nodeType === 1 && !isBlock(n) && holdsBlock(n)) { flush(); walk(n); continue }
      if (!isBlock(n)) { loose.push(n); continue }
      flush()
      if (/^H[1-6]$/.test(n.nodeName)) add('h', n, [...n.childNodes])
      else if (n.nodeName === 'BLOCKQUOTE') add('q', n, [...n.childNodes].filter((c) => c.nodeType !== 3 || c.data.trim() || !holdsBlock(n)))
      else if (n.nodeName === 'UL' || n.nodeName === 'OL') list(n, n.nodeName.toLowerCase())
      else if (holdsBlock(n)) walk(n)
      else add('p', n, [...n.childNodes])
    }
    flush()
  }
  walk(root)
  return out
}
/** → { md, parts: [{ el, segs, from, raw }] } */
function pageToWords(root, tail = []) {
  const blocks = []
  for (const b of readPage(root)) {
    const src = FROM.get(b.el), made = writeBlock(b), prev = blocks.at(-1)
    let gap = src && src.first === !prev ? src.gap : !prev || prev.type === 'h' ? [] : ['']
    if (prev && !gap.length && prev.type === b.type && b.type !== 'h') gap = ['']
    blocks.push({ type: b.type, gap, raw: src?.made === made ? src.raw : made, el: b.el, segs: b.segs })
  }
  let at = 0
  const parts = blocks.map((b) => { for (const g of b.gap) at += g.length + 1; const from = at; at += b.raw.length + 1; return { el: b.el, segs: b.segs, from, raw: b.raw } })
  return { md: joinWords({ blocks, tail: blocks.length ? tail : [] }), parts }
}
/** Which letter of the block the point is before. */
function letterAt(segs, node, off) {
  const hit = segs.find((s) => s.node === node)
  if (hit) return hit.at + Math.min(off, hit.len)
  const child = node.childNodes[off]
  let best = 0
  for (const s of segs) if (child ? child.compareDocumentPosition(s.node) === Node.DOCUMENT_POSITION_PRECEDING : node.contains(s.node) || node.compareDocumentPosition(s.node) & Node.DOCUMENT_POSITION_PRECEDING) best = s.at + s.len
  return best
}
function pointAt(part, n) {
  const seg = part.segs.find((s) => n <= s.at + s.len) ?? part.segs.at(-1)
  return seg ? [seg.node, Math.max(0, Math.min(n - seg.at, seg.len))] : [part.el, 0]
}
function rangeIn(part, a, b) {
  const r = document.createRange()
  const last = part.segs.findLast?.((s) => s.at < b) ?? part.segs.at(-1)
  const first = part.segs.find((s) => a < s.at + s.len) ?? part.segs.at(-1)
  r.setStart(first.node, Math.max(0, a - first.at))
  r.setEnd(last.node, Math.min(b - last.at, last.len))
  return r
}

// ---------- colors that do not touch the text ----------
/** WebKit has these since 17.2. Before that the text is only plain there, and the list of numbers still leads to each. */
const paintRanges = (name, ranges) => { if (window.Highlight && CSS.highlights) ranges.length ? CSS.highlights.set(name, new Highlight(...ranges)) : CSS.highlights.delete(name) }
const CUE = /\[[^[\]\n]+\](?!\()/g
const shownText = (part) => part.segs.map((s, n) => (n && s.at > part.segs[n - 1].at + part.segs[n - 1].len ? '\n' : '') + s.node.data.replace(/\u00a0/g, ' ')).join('')
function dressBlock(part) {
  const text = shownText(part), alone = part.el.nodeName === 'P' && /^\s*\[[^[\]\n]+\]\s*$/.test(text)
  if (part.el.classList) part.el.classList.toggle('cue-line', alone)
  return alone ? [] : [...text.matchAll(CUE)].map((m) => rangeIn(part, m.index, m.index + m[0].length))
}
const bare = (s) => s.replace(/\*+/g, '').replace(/\s+/g, ' ').trim()
/** The place of a number in its sentence. */
function findNumber(parts, { number, sentence }) {
  const want = bare(sentence)
  for (const part of parts) {
    const text = shownText(part).replace(/\s/g, ' '), at = text.indexOf(want)
    if (at < 0) continue
    const n = text.indexOf(number, at)
    return n < 0 ? rangeIn(part, at, at + want.length) : rangeIn(part, n, n + number.length)
  }
  for (const part of parts) { const n = shownText(part).indexOf(number); if (n >= 0) return rangeIn(part, n, n + number.length) }
  return null
}

// ---------- the editor ----------
const MAC = /Mac|iP/.test(navigator.platform)
const exec = (name, value = null) => document.execCommand(name, false, value)
/** A text that is only read. */
function readWords(md, extra = {}) {
  const el = h('article', { class: 'words', ...extra }, splitWords(md).blocks.map((b, n) => blockNode(b, !n)))
  pageToWords(el).parts.forEach(dressBlock)
  return el
}
/** The times beside the headings. `sections`: of the server, by title in order. */
function dressHeadings(el, sections, show) {
  let n = 0
  for (const head of el.querySelectorAll('h2')) {
    const k = sections.findIndex((s, i) => i >= n && s.title.trim() === bare(head.textContent))
    if (k < 0) { delete head.dataset.at; delete head.dataset.long; continue }
    n = k + 1
    for (const [name, value] of Object.entries(show(sections[k]))) if (head.dataset[name] !== value) head.dataset[name] = value
  }
}
function wordsEditor({ id, label, hint, cls = '', changed }) {
  let tail = [], cache = null, inside = false
  const ed = { el: null, last: null }
  const el = ed.el = h('article', { class: `words ${cls}`, id, contenteditable: 'true', role: 'textbox', 'aria-multiline': 'true', 'aria-label': label, 'data-hint': hint, spellcheck: 'false' })
  const all = () => (cache ??= pageToWords(el, tail))
  const blockHere = () => {
    let n = getSelection().anchorNode
    if (!el.contains(n) || n === el) return null
    while (n.parentNode !== el && !isBlock(n)) n = n.parentNode
    return n
  }
  const beforeCursor = (block) => { const s = getSelection(), r = document.createRange(); r.setStart(block, 0); r.setEnd(s.anchorNode, s.anchorOffset); return r.toString() }
  const markEmpty = () => el.classList.toggle('empty', !el.textContent.trim() && !el.querySelector('li, h2, blockquote'))
  /** The browser can leave letters outside any block, and styles of its own. */
  function tidy() {
    const here = blockHere()
    if (here && (!isBlock(here) || here.nodeName === 'DIV')) exec('formatBlock', 'p')
    for (const x of el.querySelectorAll('[style]')) x.removeAttribute('style')
    const block = blockHere()
    if (block?.nodeName === 'P') block.classList.toggle('cue-line', /^\s*\[[^[\]\n]+\]\s*$/.test(block.textContent))
  }
  function shape(kind) {
    const now = ed.kind()
    if (kind === 'ul' || kind === 'ol') { if (now === 'h' || now === 'q') exec('formatBlock', 'p'); exec(kind === 'ul' ? 'insertUnorderedList' : 'insertOrderedList') }
    else {
      if (now === 'ul' || now === 'ol') exec(now === 'ul' ? 'insertUnorderedList' : 'insertOrderedList')
      if (now === 'q') exec('formatBlock', 'p')
      exec('formatBlock', now === kind ? 'p' : { h: 'h2', q: 'blockquote' }[kind])
    }
    tidy()
  }
  Object.assign(ed, {
    md: () => all().md,
    blank: () => el.classList.contains('empty'),
    parts: () => all().parts,
    kind() { const n = getSelection().anchorNode, e = (n?.nodeType === 1 ? n : n?.parentElement)?.closest?.('h2, blockquote, ul, ol'); return e && el.contains(e) ? { H2: 'h', BLOCKQUOTE: 'q', UL: 'ul', OL: 'ol' }[e.nodeName] : 'p' },
    /** Shows another text. The cursor stays at the words it was at. */
    set(md) {
      md = md.replace(/\r\n?/g, '\n')
      const s = getSelection(), focused = document.activeElement === el && el.contains(s.anchorNode)
      const old = focused ? ed.md() : '', spot = focused ? ed.spot(s.anchorNode, s.anchorOffset) : 0
      const got = splitWords(md)
      tail = got.blocks.length ? got.tail : []
      el.replaceChildren(...(got.blocks.length ? got.blocks.map((b, n) => blockNode(b, !n)) : [h('p', {}, h('br'))]))
      cache = null
      ed.last = null
      markEmpty()
      if (focused) ed.point(carrySpot(old, ed.md(), spot))
    },
    /** Where a point of the page is in the Markdown. */
    spot(node, off, end = false) {
      const { md, parts } = all()
      let k = parts.findIndex((p) => p.el === node || p.el.contains(node) || p.segs.some((s) => s.node === node))
      if (k < 0) {
        const kids = [...el.childNodes], at = node === el ? off : kids.findIndex((c) => c.contains(node))
        k = end ? parts.findLastIndex((p) => kids.indexOf(p.el) < at) : parts.findIndex((p) => kids.indexOf(p.el) >= at)
        if (k < 0) return end ? 0 : md.length
        return end ? parts[k].from + parts[k].raw.length : parts[k].from + sourceAt(readBlock(parts[k].raw), 0)
      }
      const block = readBlock(parts[k].raw), n = letterAt(parts[k].segs, node, off)
      return parts[k].from + (end && n > 0 ? sourceAt(block, n - 1) + 1 : sourceAt(block, n))
    },
    point(at, reveal = false) {
      const { parts } = all()
      const part = parts.findLast((p) => p.from <= at) ?? parts[0]
      if (!part) return
      const [node, off] = pointAt(part, shownAt(readBlock(part.raw), at - part.from))
      getSelection().collapse(node, off)
      if (reveal) (node.nodeType === 1 ? node : node.parentElement).scrollIntoView({ block: 'center' })
    },
    /** What the range covers, as it is written in the text of the server, and only once there. '' when nothing is. */
    pick(range) {
      const { md, parts } = all()
      let a = ed.spot(range.startContainer, range.startOffset), b = ed.spot(range.endContainer, range.endOffset, true)
      if (b <= a) return ''
      const spans = parts.filter((p) => p.from < b && p.from + p.raw.length > a).flatMap((p) => readBlock(p.raw).lines.flatMap((l) => l.spans.map((s) => ({ from: s.from + p.from, to: s.to + p.from, in: s.in + p.from, out: s.out + p.from }))))
      ;[a, b] = wholePart(md, a, b, spans)
      ;[a, b] = onlyPart(md, a, b)
      return md.slice(a, b)
    },
    rangeOf(text) {
      const { md, parts } = all(), at = md.indexOf(text)
      if (at < 0 || !text) return null
      const first = parts.findLast((p) => p.from <= at), last = parts.findLast((p) => p.from < at + text.length)
      const r = document.createRange()
      r.setStart(...pointAt(first, shownAt(readBlock(first.raw), at - first.from)))
      r.setEnd(...pointAt(last, shownAt(readBlock(last.raw), at + text.length - last.from)))
      return r
    },
    dress(numbers) {
      const { parts } = all()
      paintRanges('cue', parts.flatMap(dressBlock))
      paintRanges('doubt', numbers.map((n) => findNumber(parts, n)).filter(Boolean))
    },
    /** Puts the last selection back and does `work`. */
    act(work) { if (ed.last) { const s = getSelection(); s.removeAllRanges(); s.addRange(ed.last) } el.focus({ preventScroll: true }); work() },
    shape,
    insert(blocks) {
      if (blocks.length === 1 && blocks[0].type === 'p' && !blocks[0].raw.includes('\n')) {
        const line = h('p', {}, inlineNodes(readBlock(blocks[0].raw).lines[0].runs))
        line.querySelector('strong, em') ? exec('insertHTML', line.innerHTML) : exec('insertText', line.textContent)
      } else if (blocks.length) exec('insertHTML', blocks.map((b) => blockNode(b).outerHTML).join(''))
      tidy()
    },
  })
  el.addEventListener('focus', () => exec('defaultParagraphSeparator', 'p'))
  el.addEventListener('input', (e) => {
    cache = null
    markEmpty()
    if (!e.isComposing) {
      tidy()
      const block = blockHere()
      if (e.inputType === 'insertParagraph' && block) {
        if (block.nodeName === 'H2') { if (!block.textContent) exec('formatBlock', 'p'); else { delete block.dataset.at; delete block.dataset.long } }
      }
      if (e.inputType?.startsWith('delete') && !el.textContent && ed.kind() !== 'p') shape(ed.kind())
      const head = e.inputType === 'insertText' && e.data === ' ' && block?.nodeName === 'P' ? beforeCursor(block).replace(/\u00a0/g, ' ') : ''
      const kind = { '## ': 'h', '# ': 'h', '> ': 'q', '- ': 'ul', '* ': 'ul', '1. ': 'ol' }[head]
      if (kind) { for (let n = head.length; n--;) exec('delete'); shape(kind) }
      cache = null
    }
    changed()
  })
  el.addEventListener('compositionend', () => setTimeout(() => { if (el.isConnected && !TYPED.composing) { tidy(); cache = null; markEmpty(); changed() } }))
  el.addEventListener('beforeinput', (e) => { if (/^format(?!Bold|Italic)|^insertLink/.test(e.inputType)) e.preventDefault() })
  el.addEventListener('keydown', (e) => {
    if (inLetter(e)) return
    const key = e.key.toLowerCase(), mod = MAC ? e.metaKey : e.ctrlKey
    if (mod && !e.altKey && ['b', 'i', 'z'].includes(key)) {
      e.preventDefault()
      return void exec(key === 'z' ? (e.shiftKey ? 'redo' : 'undo') : key === 'b' ? 'bold' : 'italic')
    }
    const s = getSelection(), block = s.isCollapsed && ['Enter', 'Backspace'].includes(e.key) && !e.shiftKey && !mod ? blockHere() : null
    if (!block || !/^(H2|BLOCKQUOTE)$/.test(block.nodeName)) return
    if (e.key === 'Backspace' ? !beforeCursor(block) : !block.textContent.trim()) { e.preventDefault(); exec('formatBlock', 'p'); tidy() }
  })
  el.addEventListener('paste', (e) => { e.preventDefault(); ed.insert(pasted(e.clipboardData)) })
  el.addEventListener('dragstart', () => { inside = true })
  el.addEventListener('dragend', () => { inside = false })
  el.addEventListener('drop', (e) => {
    if (inside || e.dataTransfer.files.length) return
    e.preventDefault()
    const at = document.caretRangeFromPoint?.(e.clientX, e.clientY)
    if (at) { const s = getSelection(); s.removeAllRanges(); s.addRange(at) }
    el.focus({ preventScroll: true })
    ed.insert(pasted(e.dataTransfer))
  })
  return ed
}
/** Only the words and the six shapes of what comes from elsewhere. */
function pasted(data) {
  const html = data.getData('text/html')
  if (html) {
    const body = new DOMParser().parseFromString(html, 'text/html').body
    for (const x of body.querySelectorAll('script, style, template, noscript, title')) x.remove()
    const texts = document.createTreeWalker(body, NodeFilter.SHOW_TEXT)
    const gone = []
    while (texts.nextNode()) { const n = texts.currentNode; if (n.parentElement.closest('pre')) continue; n.data = n.data.replace(/[ \t\r\n]+/g, ' '); if (n.data === ' ' && holdsBlock(n.parentNode)) gone.push(n) }
    for (const n of gone) n.remove()
    const blocks = readPage(body, true).map((b, n) => ({ type: b.type, gap: n ? [''] : [], raw: writeBlock(b).trim() }))
    if (blocks.length) return blocks
  }
  return splitWords(data.getData('text/plain').replace(/\r\n?/g, '\n')).blocks
}

// ---------- the strip over a selection ----------
const BAR = { node: null, timer: null, down: false, ed: null }
const SHAPES = [['bold', 'bold'], ['italic', 'italic'], ['heading', 'heading-2', 'h'], ['quote', 'quote', 'q'], ['bullets', 'list', 'ul'], ['numbers', 'list-ordered', 'ol']]
function hideBar() { BAR.node?.remove(); BAR.node = null }
function placeBar() {
  const ed = editorNow(), s = getSelection(), range = s.rangeCount ? s.getRangeAt(0) : null
  if (!ed || !range || !ed.el.contains(range.commonAncestorContainer)) { if (!BAR.node?.contains(document.activeElement)) hideBar(); return }
  ed.last = range.cloneRange()
  if (range.collapsed || BAR.down || TYPED.composing || LAYERS.length || !range.toString().trim()) return hideBar()
  const paper = ed.el.closest('.paper').getBoundingClientRect()
  const rects = [...range.getClientRects()].filter((r) => r.width > 0)
  const top = rects[0], bottom = rects.at(-1)
  if (!top || bottom.bottom < paper.top || top.top > paper.bottom) return hideBar()
  const kind = ed.kind()
  const press = (name, shape) => () => { ed.act(() => { shape ? ed.shape(shape) : exec(name) }); placeBar() }
  const buttons = SHAPES.map(([name, icon, shape]) => icoBtn(icon, t(`bar.${name}`), press(name, shape), { 'aria-pressed': shape ? kind === shape : document.queryCommandState(name) }))
  const inner = [...buttons, btn(t('bar.mend'), () => openMend(ed, ed.last), '', { icon: 'sparkles', id: 'mend-open' })]
  const at = BAR.node?.contains(document.activeElement) ? [...BAR.node.children].indexOf(document.activeElement) : -1
  if (!BAR.node) {
    // Pressing here must not take the selection away.
    BAR.node = h('div', { class: 'floating', role: 'toolbar', 'aria-label': t('bar.tools'), onmousedown: (e) => e.preventDefault(), onkeydown: (e) => { if (e.key === 'Escape') { e.preventDefault(); ed.act(() => getSelection().collapseToEnd()); hideBar() } } })
    byId('desk').append(BAR.node)
  }
  BAR.node.replaceChildren(...inner)
  if (at >= 0) BAR.node.children[at].focus()
  const { offsetWidth: w, offsetHeight: tall } = BAR.node
  const floor = paper.top + (ed.el.closest('.paper').querySelector('.line2')?.offsetHeight ?? 0)
  const y = top.top - tall - 8 >= floor ? top.top - tall - 8 : bottom.bottom + 8
  BAR.node.style.left = `${Math.max(8, Math.min(top.left - 20, innerWidth - w - 8))}px`
  BAR.node.style.top = `${Math.max(floor + 4, Math.min(y, innerHeight - tall - 8))}px`
}
const barSoon = (ms = 100) => { clearTimeout(BAR.timer); BAR.timer = setTimeout(placeBar, ms) }
document.addEventListener('selectionchange', () => { if (R.page === 'desk') barSoon() })
addEventListener('focusin', () => { if (BAR.node) barSoon(0) })
addEventListener('pointerdown', (e) => { BAR.down = !!e.target.closest?.('.words') }, true)
for (const over of ['pointerup', 'pointercancel']) addEventListener(over, () => { if (BAR.down) { BAR.down = false; barSoon() } }, true)
addEventListener('scroll', (e) => { if (BAR.node && e.target.classList?.contains('paper')) placeBar() }, true)
addEventListener('resize', () => { if (BAR.node) placeBar() })

// ---------- asking to have a part mended ----------
const MOST = 10000
const longer = (n, unit) => (n ? t(n > 0 ? 'mend.longer' : 'mend.less', { amount: t(`count.more_${unit}`, { n: Math.abs(n) }) }) : t('mend.same'))
/** For reading: headings and marks of the saved text are not shown. */
const unmarked = (text) => text.replace(/^#{1,6} /gm, '').replaceAll('**', '')
const beforeAfter = (old, now) => h('div', { class: 'ba' }, h('div', {}, h('b', {}, t('mend.now')), h('p', {}, unmarked(old))), h('div', {}, h('b', {}, t('mend.then')), h('p', {}, unmarked(now))))
function openMend(ed, range) {
  if (!range || LAYERS.length) return
  const d = D, side = textSide()
  const M = { wish: '', state: 'ask', got: null, wrong: null, picked: ed.pick(range), turn: 0 }
  if (!M.picked) return
  hideBar()
  paintRanges('picked', [range.cloneRange()])
  const tooLong = [...M.picked].length > MOST
  const wish = h('input', { id: 'mend-wish', autofocus: true, 'aria-label': t('mend.placeholder'), placeholder: t('mend.placeholder'), maxlength: 2000, oninput: () => { M.wish = wish.value }, onkeydown: (e) => { if (e.key === 'Enter' && !inLetter(e)) { e.preventDefault(); send() } } })
  async function send(text) {
    if (text) wish.value = M.wish = text
    if (!M.wish.trim()) return layer.close()
    if (M.state === 'busy' || tooLong) return
    const turn = ++M.turn
    Object.assign(M, { state: 'busy', wrong: null })
    layer.draw()
    try {
      if (!(await saveText(d, side))) throw new Error('error.moved')
      const got = await call('mend', { script: d.id, side, picked: M.picked, wish: M.wish.trim() })
      if (turn !== M.turn) return
      Object.assign(M, { state: 'got', got })
    } catch (e) { if (turn !== M.turn) return; Object.assign(M, { state: 'ask', wrong: errorText(e) }) }
    if (!LAYERS.includes(layer)) return
    layer.draw()
    layer.box.querySelector(M.state === 'got' ? '#mend-swap' : '#mend-wish')?.focus()
  }
  async function swap() {
    if (M.state === 'busy') return
    M.state = 'busy'
    layer.draw()
    try {
      await swapWords(d, side, M.got.old, M.got.new)
      layer.close(true)
    } catch (e) {
      Object.assign(M, { state: /error\.moved/.test(e.message) ? 'moved' : 'got', wrong: errorText(e) })
      layer.draw()
    }
  }
  /** After the text has changed under it: what was picked is looked for again. */
  async function askAgain() {
    const spot = ed.rangeOf(M.picked) ?? ed.last
    M.picked = (spot && ed.pick(spot)) || M.picked
    Object.assign(M, { state: 'ask', got: null, wrong: null })
    send()
  }
  function drag(e) {
    if (e.target.closest('button')) return
    e.preventDefault()
    const r = layer.box.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top
    const move = (ev) => {
      layer.box.style.left = `${Math.max(8, Math.min(ev.clientX - x, innerWidth - r.width - 8))}px`
      layer.box.style.top = `${Math.max(8, Math.min(ev.clientY - y, innerHeight - r.height - 8))}px`
    }
    const stop = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', stop); removeEventListener('pointercancel', stop) }
    addEventListener('pointermove', move)
    addEventListener('pointerup', stop)
    addEventListener('pointercancel', stop)
  }
  const layer = open((l) => {
    const busy = M.state === 'busy'
    const head = h('header', { onpointerdown: drag }, h('h3', { class: 'gap' }, t('mend.title')), icoBtn('x', t('common.close'), () => l.close()))
    const told = M.wrong && h('div', { class: 'note err', role: 'alert' }, svg('triangle-alert'), h('span', {}, M.wrong))
    if (M.got) {
      return [head, h('div', { class: 'in' }, beforeAfter(M.got.old, M.got.new), h('p', { class: 'hint' }, longer(M.got.delta, M.got.unit)), told,
        M.state === 'moved'
          ? h('div', { class: 'go' }, h('span', { class: 'gap' }), btn(t('common.copy'), () => copyText(M.got.new), '', { icon: 'copy' }), btn(t('mend.ask_again'), askAgain, 'main', { icon: 'refresh-cw' }))
          : h('div', { class: 'go' }, h('span', { class: 'gap' }), btn(t('mend.drop'), () => l.close(), 'quiet', { id: 'mend-drop' }), btn(t('mend.again'), () => { M.got = null; M.state = 'ask'; send() }, '', { icon: 'refresh-cw', disabled: busy }), btn(t('mend.swap'), swap, 'main', { icon: 'check', id: 'mend-swap', busy })))]
    }
    return [head, h('div', { class: 'in' },
      h('div', { class: 'part' }, h('p', { class: 'cut2 soft' }, M.picked)),
      tooLong ? h('div', { class: 'note', role: 'alert' }, h('span', {}, t('mend.too_long'))) : [
        h('div', { class: 'quick' }, ['simpler', 'shorter', 'livelier'].map((x) => h('button', { class: 'chip', type: 'button', id: `mend-${x}`, disabled: busy, onclick: () => send(t(`mend.${x}`)) }, t(`mend.${x}`)))),
        h('div', { class: 'go' }, wish, btn(t('mend.send'), () => send(), 'main', { id: 'mend-send', busy })),
        busy ? h('p', { class: 'hint', role: 'status' }, t('talk.thinking')) : told])]
  }, { cls: 'mend', label: t('mend.title'), shade: false, closed: () => { M.turn++; paintRanges('picked', []); if (ed.el.isConnected && ed.last?.startContainer.isConnected) ed.act(() => {}) } })
}
