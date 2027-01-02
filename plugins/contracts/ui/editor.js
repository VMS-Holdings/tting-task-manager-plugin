// The sheet a person writes on. It keeps a Doc of its own and the page only shows it: typing inside one line is left
// to the browser and read back, everything that changes the build of the text is done on the Doc and drawn again.
// A Span carries `m` here: which marks lie on it. So marks move along with the words.

const edLen = (spans) => spans.reduce((n, s) => n + s.x.length, 0)
const edLook = (s) => JSON.stringify([!!s.b, !!s.i, !!s.u, s.f ?? '', !!s.gap, s.m ?? []])
function edTidy(spans) {
  const out = []
  for (const s of spans) {
    if (!s.x) continue
    const last = out.at(-1)
    if (last && edLook(last) === edLook(s) && !s.gap) last.x += s.x
    else out.push({ ...s })
  }
  return out
}
function edCut(spans, from, to = Infinity) {
  const out = []
  let at = 0
  for (const s of spans) {
    const a = Math.max(from - at, 0), b = Math.min(to - at, s.x.length)
    if (b > a) out.push({ ...s, x: s.x.slice(a, b) })
    at += s.x.length
  }
  return out
}
const edMap = (spans, from, to, fn) => edTidy([...edCut(spans, 0, from), ...edCut(spans, from, to).map(fn), ...edCut(spans, to)])
/** Every line of words in order: the words of a block, or of one cell of a table. */
const edLines = (d) => d.b.flatMap((b, n) => b.t === 'hr' ? [] : b.t === 'table'
  ? b.rows.flatMap((row, r) => row.map((_, c) => ({ b: n, r, c, get s() { return row[c] }, set s(v) { row[c] = v } })))
  : [{ b: n, r: -1, c: -1, get s() { return b.s ?? [] }, set s(v) { b.s = v } }])
/** Where each line begins in the plain words of its block: cells are parted by one tab, rows by one line end. */
function edStarts(lines) {
  let block = -1, at = 0
  return lines.map((l) => { if (l.b !== block) { block = l.b; at = 0 } const start = at; at += edLen(l.s) + 1; return start })
}
function edClean(d, marks = false) {
  const span = (s) => { const o = { x: s.x }; for (const k of ['b', 'i', 'u', 'gap']) if (s[k]) o[k] = true; if (s.f) o.f = s.f; if (marks && s.m?.length) o.m = s.m; return o }
  return { b: d.b.map((b) => {
    if (b.t === 'hr') return { t: 'hr' }
    if (b.t === 'table') return { t: 'table', rows: b.rows.map((r) => r.map((c) => edTidy(c.map(span)))) }
    const o = { t: b.t }
    if (b.align) o.align = b.align
    if (b.indent) o.indent = b.indent
    if (b.t === 'li') o.list = b.list || 'dot'
    o.s = edTidy((b.s ?? []).map(span))
    return o
  }) }
}

/** What was copied elsewhere, with only the looks this paper knows. */
function edFromHtml(html) {
  const out = []
  let line = null
  const close = () => { if (line && line.s.some((s) => s.x.trim())) { line.s = edTidy(line.s); out.push(line) } line = null }
  const open = (kind) => { close(); line = { ...kind, s: [] } }
  const looks = (e, was) => {
    const css = e.style, out = { ...was }
    const weight = css?.fontWeight
    if (/^(B|STRONG)$/.test(e.tagName)) out.b = true
    if (weight) out.b = weight === 'bold' || Number(weight) >= 600
    if (/^(I|EM)$/.test(e.tagName) || css?.fontStyle === 'italic') out.i = true
    if (/^(U|INS)$/.test(e.tagName) || css?.textDecoration?.includes('underline')) out.u = true
    return out
  }
  const words = (e, look, into) => { for (const c of e.childNodes) { if (c.nodeType === 3) into.push({ ...look, x: c.data.replace(/\s+/g, ' ') }); else if (c.nodeType === 1 && !/^(STYLE|SCRIPT)$/.test(c.tagName)) words(c, looks(c, look), into) } return into }
  const walk = (e, look, kind, depth) => {
    for (const c of e.childNodes) {
      if (c.nodeType === 3) { const x = c.data.replace(/\s+/g, ' '); if (!line && !x.trim()) continue; line ??= { ...kind, s: [] }; line.s.push({ ...look, x: line.s.length ? x : x.trimStart() }); continue }
      if (c.nodeType !== 1 || /^(STYLE|SCRIPT|HEAD|TITLE|META|LINK|IMG|SVG)$/i.test(c.tagName)) continue
      const tag = c.tagName, l = looks(c, look)
      if (tag === 'BR') { close(); continue }
      if (tag === 'HR') { close(); out.push({ t: 'hr' }); continue }
      if (tag === 'TABLE') {
        close()
        const rows = [...c.rows].map((r) => [...r.cells].map((x) => edTidy(words(x, {}, []))))
        const wide = Math.max(0, ...rows.map((r) => r.length))
        if (wide) out.push({ t: 'table', rows: rows.map((r) => [...r, ...Array(wide - r.length).fill(0).map(() => [])]) })
        continue
      }
      if (/^(UL|OL)$/.test(tag)) { close(); walk(c, l, { t: 'li', list: tag === 'OL' ? 'num' : 'dot', indent: Math.min(4, depth) }, depth + 1); close(); continue }
      const own = c.dataset?.list ? { t: 'li', list: c.dataset.list, indent: Number(c.dataset.indent) || 0 } : /^H1$/.test(tag) ? { t: 'h1' } : /^H[2-6]$/.test(tag) ? { t: 'h2' } : tag === 'LI' ? kind : /^(P|DIV|SECTION|ARTICLE|BLOCKQUOTE|PRE|TR)$/.test(tag) ? (kind.t === 'li' ? kind : { t: 'p' }) : null
      if (own) { open(own); walk(c, /^H/.test(tag) ? {} : l, own, depth); close() } else walk(c, l, kind, depth)
    }
  }
  walk(new DOMParser().parseFromString(html, 'text/html').body, {}, { t: 'p' }, 0)
  close()
  return out
}
const edFromText = (text) => text.replace(/\r/g, '').split('\n').filter((l, i, all) => l.trim() || all.length === 1).map((l) => ({ t: 'p', s: [{ x: l.replace(/\t/g, ' ') }] }))

/**
 * editor(doc, { onChange(doc), onPick(pick | null), onMark(id), onGap(f), marks, here, label, extra, hint })
 * gives { bar, sheet, doc(), set(doc, marks, here), mark(marks, here), node(id), pick(), caret(), focus(), select(at) }.
 * marks: [{ id, cls: 'spot'|'done', at: At }]. here: the block after which something new would come.
 */
function editor(doc, { onChange, onPick, onMark, onGap, marks = [], here = null, label, extra, hint } = {}) {
  let d = null, sel = null, last = '', undos = [], redos = [], typed = 0, composing = false, met = false
  const sheet = h('article', { class: 'sheet write', contenteditable: 'true', role: 'textbox', 'aria-multiline': 'true', 'aria-label': label ?? t('edit.paper'), spellcheck: 'false', 'data-placeholder': hint ?? t('edit.empty') })

  // ---------- showing ----------
  const spanNode = (s) => {
    let node = document.createTextNode(s.x)
    for (const k of ['b', 'i', 'u']) if (s[k]) node = h(k, {}, node)
    if (s.f || s.gap) node = h('span', { class: s.gap ? 'blank' : 'ans', 'data-f': s.f ?? '', 'data-gap': s.gap ? '1' : null }, node)
    if (s.m?.length) node = h('span', { class: s.m.map((i) => marks[i]?.cls ?? '').join(' '), 'data-mark': s.m.join(' ') }, node)
    return node
  }
  const fillLine = (el, spans) => el.replaceChildren(...(spans.length ? spans.map(spanNode) : [h('br')]))
  function draw(caret = null) {
    let k = 0
    const counts = []
    const nodes = d.b.map((b, n) => {
      const props = { 'data-t': b.t, 'data-block': n, 'data-align': b.align, 'data-indent': b.indent || null, 'data-list': b.t === 'li' ? b.list : null, class: [b.t === 'li' && 'li', here === n && 'here'].filter(Boolean).join(' ') || null }
      if (b.t !== 'li' || b.list !== 'num') counts.length = 0
      if (b.t === 'hr') return h('hr', { ...props, contenteditable: 'false' })
      if (b.t === 'table') return h('table', props, h('tbody', {}, b.rows.map((r) => h('tr', {}, r.map((c) => { const td = h('td', { 'data-c': k++ }); fillLine(td, c); return td })))))
      if (b.t === 'li' && b.list === 'num') { const at = b.indent ?? 0; counts.length = Math.max(counts.length, at + 1); counts[at] = (counts[at] ?? 0) + 1; counts.length = at + 1; props['data-n'] = counts[at] + '.' }
      const el = h({ h1: 'h1', h2: 'h2', li: 'div' }[b.t] ?? 'p', { ...props, 'data-c': k++ })
      fillLine(el, b.s)
      if (b.s.some((s) => s.m?.some((i) => marks[i]?.cls.includes('done')))) el.classList.add('touched')
      return el
    })
    sheet.replaceChildren(...nodes)
    sheet.classList.toggle('blankpage', d.b.length === 1 && d.b[0].t !== 'table' && !edLen(d.b[0].s ?? []))
    if (caret) setSel(caret)
  }

  // ---------- reading ----------
  function readLine(el) {
    const out = [], walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
    for (let n; (n = walk.nextNode());) {
      const s = { x: n.data.replace(/\u200b/g, '').replace(/[\n\t]/g, ' ') }
      for (let p = n.parentElement; p && p !== el; p = p.parentElement) {
        if (/^(B|STRONG)$/.test(p.tagName)) s.b = true
        if (/^(I|EM)$/.test(p.tagName)) s.i = true
        if (p.tagName === 'U') s.u = true
        if (p.dataset.f) s.f ??= p.dataset.f
        if (p.dataset.gap) s.gap = true
        if (p.dataset.mark) s.m ??= p.dataset.mark.split(' ').map(Number)
      }
      out.push(s)
    }
    const spans = edTidy(out)
    // A blank somebody has written in is an answer now.
    for (const s of spans) if (s.gap && !/^\[.*\]$/.test(s.x.trim())) { delete s.gap; delete s.f }
    return spans
  }
  function read() {
    let messy = false
    for (const n of [...sheet.childNodes]) {
      if (n.nodeType === 3) { if (!n.data.trim()) { n.remove(); continue } const p = h('p', { 'data-t': 'p' }); n.replaceWith(p); p.append(n); messy = true } else if (!n.dataset?.t) { if (n.tagName === 'BR') { n.remove(); messy = true; continue } n.dataset.t = 'p'; messy = true }
    }
    if (!sheet.children.length) { sheet.append(h('p', { 'data-t': 'p' })); messy = true }
    if (messy) { let k = 0; for (const e of sheet.children) { if (e.dataset.t === 'table') e.querySelectorAll('td').forEach((c) => { c.dataset.c = k++ }); else if (e.dataset.t !== 'hr') e.dataset.c = k++ } }
    d = { b: [...sheet.children].map((e) => {
      const t = e.dataset.t
      if (t === 'hr') return { t }
      if (t === 'table') return { t, rows: [...e.rows].map((r) => [...r.cells].map(readLine)) }
      const b = { t, s: readLine(e) }
      if (e.dataset.align) b.align = e.dataset.align
      if (Number(e.dataset.indent)) b.indent = Number(e.dataset.indent)
      if (t === 'li') b.list = e.dataset.list
      return b
    }) }
    return messy
  }

  // ---------- where the caret is ----------
  const boxes = () => [...sheet.querySelectorAll('[data-c]')]
  function pos(node, off) {
    const el = (node.nodeType === 1 ? node : node.parentElement)?.closest('[data-c]')
    const r = document.createRange()
    if (el && sheet.contains(el)) { r.setStart(el, 0); r.setEnd(node, off); return { k: Number(el.dataset.c), o: r.toString().replace(/\u200b/g, '').length } }
    r.setStart(node, off)
    const all = boxes(), k = all.findIndex((c) => r.comparePoint(c, 0) >= 0)
    return k < 0 ? { k: all.length - 1, o: edLen(edLines(d).at(-1)?.s ?? []) } : { k, o: 0 }
  }
  function getSel() {
    const s = getSelection()
    if (!s.rangeCount || !sheet.contains(s.anchorNode) || !sheet.contains(s.focusNode)) return null
    const r = s.getRangeAt(0)
    return { from: pos(r.startContainer, r.startOffset), to: r.collapsed ? pos(r.startContainer, r.startOffset) : pos(r.endContainer, r.endOffset) }
  }
  function spot({ k, o }) {
    const el = boxes()[k]
    if (!el) return [sheet, 0]
    const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
    let left = o, n, end = null
    while ((n = walk.nextNode())) { end = n; if (left <= n.data.length) return [n, left]; left -= n.data.length }
    return end ? [end, end.data.length] : [el, 0]
  }
  function setSel(s) {
    sel = s
    sheet.focus({ preventScroll: true })
    const r = document.createRange()
    r.setStart(...spot(s.from)); r.setEnd(...spot(s.to))
    const now = getSelection()
    now.removeAllRanges(); now.addRange(r)
    const box = r.getBoundingClientRect(), desk = sheet.parentElement?.getBoundingClientRect()
    if (desk && box.height && (box.bottom > desk.bottom - 20 || box.top < desk.top + 10)) sheet.parentElement.scrollBy({ top: box.top - desk.top - desk.height / 2, behavior: 'auto' })
  }
  const at0 = (p) => ({ from: p, to: p })
  const flat = (s) => s.from.k === s.to.k && s.from.o === s.to.o

  // ---------- changing ----------
  const shot = () => JSON.stringify(edClean(d, true))
  function commit(kind, before) {
    const now = shot()
    if (now === last) return
    const join = kind === 'type' && Date.now() - typed < 800 && undos.length
    if (!join) { undos.push({ d: last, sel: before }); undos.splice(0, undos.length - 100) }
    typed = kind === 'type' ? Date.now() : 0
    redos = []
    last = now
    paintBar()
    onChange?.(edClean(d))
  }
  /** Changes the Doc and draws it. `work` gets the lines and gives the new selection. */
  function change(work) {
    sel ??= at0({ k: 0, o: 0 })
    const before = sel, next = work(edLines(d), sel) ?? sel
    if (!d.b.length) d.b.push({ t: 'p', s: [] })
    d = edClean(d, true)
    draw(next)
    commit('build', before)
  }
  function travel(from, to) {
    const it = from.pop()
    if (!it) return
    to.push({ d: last, sel })
    d = JSON.parse(it.d)
    last = it.d
    typed = 0
    draw(it.sel ?? at0({ k: 0, o: 0 }))
    paintBar()
    onChange?.(edClean(d))
  }
  function remove(lines, { from, to }) {
    const a = lines[from.k], z = lines[to.k]
    if (from.k === to.k) { a.s = edTidy([...edCut(a.s, 0, from.o), ...edCut(a.s, to.o)]); return at0(from) }
    const tail = edCut(z.s, to.o)
    a.s = edCut(a.s, 0, from.o)
    if (a.r < 0 && z.r < 0) { a.s = edTidy([...a.s, ...tail]); d.b.splice(a.b + 1, z.b - a.b) } else {
      z.s = tail
      for (let k = from.k + 1; k < to.k; k++) if (lines[k].b === a.b || lines[k].b === z.b) lines[k].s = []
      d.b.splice(a.b + 1, Math.max(0, z.b - a.b - 1))
    }
    return at0(from)
  }
  function split() {
    change((lines, s) => {
      const at = flat(s) ? s.from : remove(lines, s).from
      const l = edLines(d)[at.k]
      if (l.r >= 0) return at0({ k: Math.min(at.k + 1, edLines(d).length - 1), o: 0 })
      const b = d.b[l.b]
      if (b.t === 'li' && !edLen(b.s)) { if (b.indent) b.indent--; else { b.t = 'p'; delete b.list } return at0(at) }
      const rest = edCut(b.s, at.o)
      const next = { ...b, s: rest }
      if (!edLen(rest) && /^h/.test(b.t)) { next.t = 'p'; delete next.align }
      b.s = edCut(b.s, 0, at.o)
      d.b.splice(l.b + 1, 0, next)
      return at0({ k: at.k + 1, o: 0 })
    })
  }
  function joinBack() {
    change((lines, { from }) => {
      const l = lines[from.k], b = d.b[l.b]
      if (l.r >= 0) return
      if (b.t === 'li') { if (b.indent) b.indent--; else { b.t = 'p'; delete b.list } return }
      if (b.indent) { b.indent--; return }
      const over = d.b[l.b - 1]
      if (!over) { if (b.t !== 'p') b.t = 'p'; return }
      if (over.t === 'hr') { d.b.splice(l.b - 1, 1); return }
      if (over.t === 'table') { if (!edLen(b.s) && d.b.length > 1) d.b.splice(l.b, 1); return at0({ k: from.k - 1, o: edLen(lines[from.k - 1].s) }) }
      const o = edLen(over.s)
      if (!o) { d.b.splice(l.b - 1, 1); return at0({ k: from.k - 1, o: 0 }) }
      over.s = [...over.s, ...b.s]
      d.b.splice(l.b, 1)
      return at0({ k: from.k - 1, o })
    })
  }
  function joinNext() {
    change((lines, { from }) => {
      const l = lines[from.k], b = d.b[l.b], next = d.b[l.b + 1]
      if (l.r >= 0 || !next || next.t === 'table') return
      if (next.t !== 'hr') b.s = [...b.s, ...next.s]
      d.b.splice(l.b + 1, 1)
    })
  }
  function insert(blocks) {
    if (!blocks.length) return
    change((lines, s) => {
      const at = flat(s) ? s.from : remove(lines, s).from
      const l = edLines(d)[at.k], b = d.b[l.b]
      const plain = blocks.length === 1 && blocks[0].s
      if (l.r >= 0 || (plain && (blocks[0].t === 'p' || edLen(l.s)))) {
        const more = l.r >= 0 ? blocks.flatMap((x, i) => [...(i ? [{ x: ' ' }] : []), ...(x.s ?? (x.rows ?? []).flat().flat())]) : blocks[0].s
        l.s = edTidy([...edCut(l.s, 0, at.o), ...more, ...edCut(l.s, at.o)])
        return at0({ k: at.k, o: at.o + edLen(more) })
      }
      const head = edCut(b.s, 0, at.o), tail = edCut(b.s, at.o), put = structuredClone(blocks)
      if (edLen(head) && put[0].t === 'p') { put[0] = { ...b, s: [...head, ...put[0].s] } } else if (edLen(head)) put.unshift({ ...b, s: head })
      const end = put.at(-1), o = end.s ? edLen(end.s) : 0
      if (!end.s) put.push({ t: 'p', s: tail }); else end.s = [...end.s, ...tail]
      d.b.splice(l.b, 1, ...put)
      if (blocks.length === 1 && blocks[0].rows) return at0({ k: edLines(d).findIndex((x) => x.b === l.b + put.findIndex((x) => x.rows)), o: 0 })
      const all = edLines(d), k = all.findLastIndex((x) => x.b === l.b + put.length - 1)
      return at0({ k, o })
    })
  }
  const touchedBlocks = (lines, s) => [...new Set(lines.slice(s.from.k, s.to.k + 1).map((l) => l.b))].map((n) => d.b[n])
  const setType = (t) => change((lines, s) => { for (const b of touchedBlocks(lines, s)) if (b.t !== 'table') { b.t = t; delete b.list; if (t !== 'p') delete b.indent; if (t === 'h1') b.align = 'c'; else if (b.align === 'c') delete b.align } })
  const setAlign = (a) => change((lines, s) => { for (const b of touchedBlocks(lines, s)) if (b.t !== 'table') { if (a) b.align = a; else delete b.align } })
  const setList = (list) => change((lines, s) => { const all = touchedBlocks(lines, s).filter((b) => b.t !== 'table'), off = all.every((b) => b.t === 'li' && b.list === list); for (const b of all) { if (off) { b.t = 'p'; delete b.list } else { b.t = 'li'; b.list = list; delete b.align } } })
  const shift = (by) => change((lines, s) => { for (const b of touchedBlocks(lines, s)) if (b.t === 'p' || b.t === 'li') b.indent = Math.max(0, Math.min(4, (b.indent ?? 0) + by)) })
  function look(key) {
    const s = getSel() ?? sel
    if (!s) return
    if (flat(s)) return lookHere(key)
    change((lines) => {
      const parts = lines.slice(s.from.k, s.to.k + 1).map((l, i, all) => [l, i ? 0 : s.from.o, i === all.length - 1 ? s.to.o : edLen(l.s)])
      const on = parts.every(([l, a, z]) => edCut(l.s, a, z).every((x) => x[key]))
      for (const [l, a, z] of parts) l.s = edMap(l.s, a, z, (x) => ({ ...x, [key]: !on }))
      return s
    })
  }
  // The next letters get the look. They may come from an input method, which must find its place in the page itself.
  function lookHere(key) {
    if (!getSel()) setSel(sel)
    const s = getSelection(), el = s.anchorNode && (s.anchorNode.nodeType === 1 ? s.anchorNode : s.anchorNode.parentElement).closest('[data-c]')
    if (!el) return
    const now = state()
    now[key] = !now[key]
    const r = document.createRange()
    r.setStart(s.anchorNode, s.anchorOffset); r.setEnd(el, el.childNodes.length)
    const tail = r.extractContents(), node = spanNode({ x: '\u200b', b: now.b, i: now.i, u: now.u })
    el.append(node, tail)
    let text = node
    while (text.firstChild) text = text.firstChild
    s.collapse(text.nodeType === 3 ? text : node, 1)
    paintBar(now)
  }
  function tableAct(what) {
    change((lines, s) => {
      const l = lines[s.from.k], b = d.b[l.b], first = lines.findIndex((x) => x.b === l.b)
      let { r, c } = l
      if (what === 'row') b.rows.splice(++r, 0, b.rows[0].map(() => []))
      if (what === 'col') { c++; for (const row of b.rows) row.splice(c, 0, []) }
      if (what === 'norow') { b.rows.splice(r, 1); r = Math.min(r, b.rows.length - 1) }
      if (what === 'nocol') { for (const row of b.rows) row.splice(c, 1); c = Math.min(c, (b.rows[0]?.length ?? 0) - 1) }
      if (what === 'none' || !b.rows.length || !b.rows[0].length) { d.b.splice(l.b, 1); return at0({ k: Math.max(0, first - 1), o: 0 }) }
      return at0({ k: first + r * b.rows[0].length + c, o: 0 })
    })
  }

  // ---------- what the person does ----------
  sheet.addEventListener('beforeinput', (e) => {
    const type = e.inputType
    if (e.isComposing || type === 'insertCompositionText') return
    sel = getSel() ?? sel
    if (!sel) return
    const own = (work) => { e.preventDefault(); work() }
    if (type === 'historyUndo') return own(() => travel(undos, redos))
    if (type === 'historyRedo') return own(() => travel(redos, undos))
    if (type === 'insertParagraph' || type === 'insertLineBreak') return own(split)
    if (type === 'formatBold') return own(() => look('b'))
    if (type === 'formatItalic') return own(() => look('i'))
    if (type === 'formatUnderline') return own(() => look('u'))
    if (/^(format|insertFromDrop|insertOrderedList|insertUnorderedList|insertHorizontalRule|insertLink)/.test(type)) return e.preventDefault()
    if (type.startsWith('delete')) {
      if (sel.from.k !== sel.to.k) return own(() => change(remove))
      if (flat(sel)) {
        if (/Backward$/.test(type) && sel.from.o === 0) return own(joinBack)
        if (/Forward$/.test(type) && sel.from.o === edLen(edLines(d)[sel.from.k]?.s ?? [])) return own(joinNext)
      }
      return
    }
    if (type.startsWith('insert') && sel.from.k !== sel.to.k) { const x = e.data ?? e.dataTransfer?.getData('text/plain') ?? ''; own(() => insert([{ t: 'p', s: [{ x }] }])) }
  })
  sheet.addEventListener('compositionstart', () => { composing = true })
  const took = () => { const before = sel, messy = read(); sel = getSel() ?? sel; if (messy) draw(sel); sheet.classList.toggle('blankpage', d.b.length === 1 && d.b[0].t !== 'table' && !edLen(d.b[0].s ?? [])); commit('type', before) }
  sheet.addEventListener('compositionend', () => { composing = false; took() })
  sheet.addEventListener('input', () => { if (!composing) took() })
  sheet.addEventListener('paste', (e) => {
    e.preventDefault()
    sel = getSel() ?? sel
    const html = e.clipboardData.getData('text/html')
    const blocks = html ? edFromHtml(html) : []
    insert(blocks.length ? blocks : edFromText(e.clipboardData.getData('text/plain')))
  })
  sheet.addEventListener('cut', (e) => {
    const s = getSel()
    if (!s || flat(s)) return
    e.preventDefault()
    const box = h('div', {}, getSelection().getRangeAt(0).cloneContents())
    e.clipboardData.setData('text/plain', getSelection().toString())
    e.clipboardData.setData('text/html', box.innerHTML)
    sel = s
    change(remove)
  })
  sheet.addEventListener('drop', (e) => { if (!e.dataTransfer?.files.length) e.preventDefault() })
  sheet.addEventListener('keydown', (e) => {
    if (e.isComposing || e.keyCode === 229) return
    const mod = e.metaKey || e.ctrlKey, key = e.key.toLowerCase()
    if (mod && key === 'z') { e.preventDefault(); return e.shiftKey ? travel(redos, undos) : travel(undos, redos) }
    if (mod && key === 'y') { e.preventDefault(); return travel(redos, undos) }
    if (mod && !e.altKey && ['b', 'i', 'u'].includes(key)) { e.preventDefault(); return look(key) }
    if (e.key === 'Escape') { e.preventDefault(); return bar.querySelector('button:not(:disabled)')?.focus() }
    if (e.key !== 'Tab') return
    sel = getSel() ?? sel
    const lines = edLines(d), l = lines[sel?.from.k ?? 0]
    if (l?.r >= 0) {
      const k = sel.from.k + (e.shiftKey ? -1 : 1)
      if (lines[k]?.b === l.b) { e.preventDefault(); setSel({ from: { k, o: 0 }, to: { k, o: edLen(lines[k].s) } }) }
    } else if (l && d.b[l.b].t === 'li') { e.preventDefault(); shift(e.shiftKey ? -1 : 1) }
  })
  sheet.addEventListener('click', (e) => {
    const gap = e.target.closest('[data-gap]')
    if (gap && onGap) return onGap(gap.dataset.f)
    const m = e.target.closest('[data-mark]')
    if (m && onMark && getSelection().isCollapsed) { const id = marks[Number(m.dataset.mark.split(' ').at(-1))]?.id; if (id != null) onMark(id) }
  })
  function pick() {
    const s = sel
    if (!s || flat(s)) return null
    const lines = edLines(d), starts = edStarts(lines), at = []
    for (let k = s.from.k; k <= s.to.k; k++) {
      const l = lines[k]
      if (!l) break
      const from = starts[k] + (k === s.from.k ? s.from.o : 0), to = starts[k] + (k === s.to.k ? s.to.o : edLen(l.s)), was = at.at(-1)
      if (was?.block === l.b) was.to = to; else if (to > from) at.push({ block: l.b, from, to })
    }
    const text = at.map((a) => plainBlock(a.block).slice(a.from, a.to)).join('\n')
    return text.trim() ? { at, text } : null
  }
  const plainBlock = (n) => { const b = d.b[n]; return b.rows ? b.rows.map((r) => r.map((c) => c.map((s) => s.x).join('')).join('\t')).join('\n') : (b.s ?? []).map((s) => s.x).join('') }
  function moved() {
    if (!sheet.isConnected) { if (met) document.removeEventListener('selectionchange', moved); return }
    met = true
    const s = !composing && getSel()
    if (!s) { if (document.activeElement !== sheet && !sheet.parentElement?.contains(document.activeElement)) onPick?.(null); return }
    sel = s
    paintBar()
    onPick?.(flat(s) ? null : pick())
  }
  document.addEventListener('selectionchange', moved)

  // ---------- the row of tools ----------
  function state() {
    const l = sel && edLines(d)[sel.from.k]
    if (!l) return {}
    const o = flat(sel) ? Math.max(0, sel.from.o - 1) : sel.from.o, s = edCut(l.s, o, o + 1)[0] ?? {}, b = d.b[l.b]
    return { b: !!s.b, i: !!s.i, u: !!s.u, t: b.t, align: b.align ?? '', list: b.t === 'li' ? b.list : '', table: b.t === 'table' }
  }
  const tools = {}
  const small = (id, icon, name, run, extraProps = {}) => (tools[id] = icoBtn(icon, name, run, 's', { onmousedown: (e) => e.preventDefault(), ...extraProps }))
  const kinds = [['p', 'edit.p'], ['h2', 'edit.h2'], ['h1', 'edit.h1']]
  const kindName = h('span', {}, t('edit.p'))
  const kindBtn = h('button', { class: 'tool', type: 'button', 'aria-label': t('edit.kind'), 'aria-haspopup': 'menu', onclick: () => menu(kindBtn, kinds.map(([k, name]) => ({ text: t(name), on: state().t === k, run: () => setType(k) }))) }, kindName, svg('down', 13))
  const tableBtn = () => { if (!state().table) return insert([{ t: 'table', rows: [0, 1, 2].map(() => [[], [], []]) }]); menu(tools.table, [['row', 'plus'], ['col', 'plus'], null, ['norow', 'minus'], ['nocol', 'minus'], ['none', 'trash']].map((x) => x && ({ icon: x[1], text: t('edit.table_' + x[0]), danger: x[0] === 'none', run: () => tableAct(x[0]) }))) }
  const bar = h('div', { class: 'tools edbar', role: 'toolbar', 'aria-label': t('edit.tools') }, kindBtn, h('i', { class: 'sep' }),
    small('b', 'bold', t('edit.bold'), () => look('b')), small('i', 'italic', t('edit.italic'), () => look('i')), small('u', 'under', t('edit.under'), () => look('u')), h('i', { class: 'sep' }),
    small('al', 'alignl', t('edit.left'), () => setAlign('')), small('ac', 'alignc', t('edit.center'), () => setAlign('c')), small('ar', 'alignr', t('edit.right'), () => setAlign('r')), small('aj', 'alignj', t('edit.justify'), () => setAlign('j')), h('i', { class: 'sep' }),
    small('num', 'numbers', t('edit.numbers'), () => setList('num')), small('dot', 'list', t('edit.dots'), () => setList('dot')), small('out', 'outdent', t('edit.outdent'), () => shift(-1)), small('ind', 'indent', t('edit.indent'), () => shift(1)), h('i', { class: 'sep' }),
    small('table', 'table', t('edit.table'), tableBtn), small('hr', 'minus', t('edit.line'), () => insert([{ t: 'hr' }])), h('i', { class: 'sep' }),
    small('undo', 'undo', t('common.undo'), () => travel(undos, redos)), small('redo', 'redo', t('edit.redo'), () => travel(redos, undos)),
    small('see', 'doc', t('edit.preview'), () => dialog(t('edit.preview'), () => h('div', { class: 'preview' }, paper(edClean(d))), { width: 820 })), extra)
  function paintBar(now = state()) {
    kindName.textContent = t(kinds.find(([k]) => k === now.t)?.[1] ?? 'edit.p')
    const on = { b: now.b, i: now.i, u: now.u, al: now.t && !now.align, ac: now.align === 'c', ar: now.align === 'r', aj: now.align === 'j', num: now.list === 'num', dot: now.list === 'dot' }
    for (const [k, v] of Object.entries(on)) tools[k].setAttribute('aria-pressed', String(!!v))
    tools.undo.disabled = !undos.length
    tools.redo.disabled = !redos.length
  }

  // ---------- from outside ----------
  function lay(list, at) {
    marks = list
    here = at
    const lines = edLines(d), starts = edStarts(lines)
    for (const l of lines) l.s = edTidy(l.s.map(({ m, ...s }) => s))
    marks.forEach((m, i) => { for (const a of m.at) lines.forEach((l, k) => {
      if (l.b !== a.block) return
      const from = Math.max(0, a.from - starts[k]), to = Math.min(edLen(l.s), a.to - starts[k])
      if (to > from) l.s = edMap(l.s, from, to, (s) => ({ ...s, m: [...(s.m ?? []), i] }))
    }) })
  }
  function mark(list, at = null) {
    const caret = document.activeElement === sheet ? getSel() : null
    lay(list, at)
    last = shot()
    draw(caret)
  }
  function set(next, list = marks, at = null) {
    const caret = document.activeElement === sheet ? getSel() : null
    d = edClean(next)
    if (!d.b.length) d.b.push({ t: 'p', s: [] })
    lay(list, at)
    last = shot()
    undos = []; redos = []
    const count = edLines(d).length
    draw(caret && caret.from.k < count && caret.to.k < count ? caret : null)
    paintBar()
  }
  const node = (id) => sheet.querySelector(marks.map((m, i) => (m.id === id ? `[data-mark~="${i}"]` : '')).filter(Boolean).join(',') || '.nothing')
  function select(at) {
    const lines = edLines(d), starts = edStarts(lines), find = (block, o, last) => { let k = -1; lines.forEach((l, i) => { if (l.b === block && (starts[i] <= o) && (k < 0 || !last || starts[i] < o)) k = i }); return k < 0 ? null : { k, o: Math.min(edLen(lines[k].s), o - starts[k]) } }
    const from = find(at[0]?.block, at[0]?.from), to = find(at.at(-1)?.block, at.at(-1)?.to, true)
    if (from && to) setSel({ from, to })
  }
  set(doc, marks, here)
  return { bar, sheet, set, mark, node, pick, select, doc: () => edClean(d), focus: () => (sel ? setSel(sel) : sheet.focus()), caret: () => { const l = sel && edLines(d)[sel.from.k]; return l ? { block: l.b } : null } }
}
