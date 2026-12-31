// Writing on a slide: a field that stands exactly on the words of the picture, the ribbon over it and the menu behind `/`.
Object.assign(ICONS, { left: '<path d="m12 19-7-7 7-7M19 12H5"/>', right: '<path d="M5 12h14M12 5l7 7-7 7"/>' })

/** Words with their looks, as the server keeps them: `[{ t, b, i, u, s, a, c, h }]`. */
const RUNS = (() => {
  const KEYS = ['b', 'i', 'u', 's', 'a', 'c', 'h']
  const same = (x, y) => KEYS.every((k) => (x[k] || 0) === (y[k] || 0))
  const look = (r) => Object.fromEntries(KEYS.filter((k) => r[k]).map((k) => [k, r[k]]))
  const plain = (runs) => runs.map((r) => r.t).join('')
  function tidy(runs) {
    const out = []
    for (const r of runs) {
      if (!r.t) continue
      const last = out.at(-1)
      if (last && same(last, r)) last.t += r.t
      else out.push({ t: r.t, ...look(r) })
    }
    return out
  }
  function slice(runs, from, to = Infinity) {
    const out = []
    let at = 0
    for (const r of runs) {
      const t = r.t.slice(Math.max(0, from - at), Math.max(0, to - at))
      if (t) out.push({ ...r, t })
      at += r.t.length
    }
    return out
  }
  const splice = (runs, from, to, put) => tidy([...slice(runs, 0, from), ...put, ...slice(runs, to)])
  /** The look of what is written at this place: that of the letter before it. */
  const lookAt = (runs, at) => look(slice(runs, Math.max(0, at - 1), Math.max(1, at))[0] ?? {})
  const lines = (runs) => {
    const text = plain(runs), out = []
    let from = 0
    for (let i = 0; i <= text.length; i++) if (i === text.length || text[i] === '\n') { out.push(slice(runs, from, i)); from = i + 1 }
    return out
  }
  const join = (rows) => tidy(rows.flatMap((r, n) => (n ? [{ t: '\n' }, ...r] : r)))
  const TAGS = { B: 'b', STRONG: 'b', I: 'i', EM: 'i', U: 'u', S: 's', DEL: 's', STRIKE: 's' }
  /** Reads what stands in an element, whatever the browser made of it. A <br> at the very end only holds the last line open. */
  function read(root) {
    const out = []
    const walk = (node, style) => {
      for (const c of node.childNodes) {
        if (c.nodeType === 3) out.push({ t: c.data.replace(/\u200b/g, '').replace(/\u00a0/g, ' '), ...style })
        else if (c.nodeName === 'BR') out.push({ t: '\n', br: true, ...style })
        else if (c.nodeType === 1 && !/^(STYLE|SCRIPT|META|TITLE)$/.test(c.nodeName)) {
          let mine = { ...style }
          if (c.dataset.r) mine = JSON.parse(c.dataset.r)
          else if (TAGS[c.nodeName]) mine[TAGS[c.nodeName]] = true
          else if (c.nodeName === 'A' && /^(https?:|mailto:)/i.test(c.href)) mine.a = c.href
          if (/^(DIV|P|LI|TR|H[1-6])$/.test(c.nodeName) && out.length && !out.at(-1).t.endsWith('\n')) out.push({ t: '\n' })
          walk(c, mine)
        }
      }
    }
    walk(root, {})
    while (out.length && !out.at(-1).t) out.pop()
    if (out.at(-1)?.br) out.pop()
    return tidy(out)
  }
  function draw(runs, into, palette) {
    into.replaceChildren(...runs.map((r) => {
      const l = look(r)
      if (!Object.keys(l).length) return document.createTextNode(r.t)
      const span = document.createElement('span')
      span.dataset.r = JSON.stringify(l)
      Object.assign(span.style, {
        fontWeight: r.b ? '700' : '', fontStyle: r.i ? 'italic' : '', textDecoration: [(r.u || r.a) && 'underline', r.s && 'line-through'].filter(Boolean).join(' '),
        color: r.c ? palette[r.c] : r.a ? palette[3] : '', background: r.h ? `color-mix(in srgb, ${palette[r.h]} 25%, transparent)` : '',
      })
      span.append(r.t)
      return span
    }))
    const text = plain(runs)
    if (!text || text.endsWith('\n')) into.append(document.createElement('br'))
  }
  return { KEYS, plain, tidy, slice, splice, lookAt, lines, join, read, draw, look }
})()

const WRITE = (() => {
  const LISTS = ['dot', 'num', 'todo'], KINDS = ['body', 'small', 'large', 'h1', 'h2', 'h3', 'h4']
  const ALIGN = { left: 'alignl', center: 'alignc', right: 'alignr' }
  const icons = { dot: 'list', num: 'numbered', todo: 'todo' }
  /** The field the person writes in: { slide, part, kind, el, seen, dirty, timer, saving }. Fields that could not be saved stay in `held`. */
  let W = null
  const held = new Set()
  let ribbon = null, slash = null, linking = null

  const viewOf = (w) => DECK.view(w.slide)
  const partOf = (w) => viewOf(w)?.scene.parts.find((p) => p.part === w.part)
  /** 'b3.i1.title' → { id: 3, item: 1, name: 'title' }, 'b3.c0.2' → { id: 3, row: 0, col: 2 } */
  function where(part) {
    const m = /^b(\d+)(?:\.(?:i(\d+)\.(\w+)|c(\d+)\.(\d+)|l(\d+)\.done|(\w+)))?$/.exec(part)
    if (!m) return { id: 0, name: part }
    return { id: +m[1], item: m[2] == null ? null : +m[2], name: m[3] ?? m[7] ?? '', row: m[4] == null ? null : +m[4], col: m[5] == null ? null : +m[5], line: m[6] == null ? null : +m[6] }
  }
  const blockOf = (slide, part) => DECK.view(slide)?.slide.blocks.find((b) => b.id === where(part).id)
  /** What is kept for a part, as one or more lines `{ runs, lv, done }`. */
  function kept(slide, part) {
    const s = DECK.view(slide).slide, b = blockOf(slide, part), at = where(part)
    const text = (x) => [{ runs: typeof x === 'string' ? (x ? [{ t: x }] : []) : x ?? [] }]
    if (part === 'title') return text(s.title)
    if (!b) return text('')
    if (b.t === 'list') return b.items.length ? b.items.map((x) => ({ ...x })) : [{ runs: [], lv: 0, done: false }]
    if (at.item != null) return text(b.items[at.item]?.[at.name])
    if (at.row != null) return text(b.rows[at.row]?.[at.col])
    return text(b[at.name || 'runs'])
  }
  const rich = (w) => w.kind === 'runs' || w.kind === 'list'

  const rowsOf = (w) => w.kind === 'list' ? [...w.el.querySelectorAll('.ln')] : [w.el]
  const lvOf = (row) => +row.dataset.lv || 0
  function read(w) {
    if (w.kind !== 'list') return [{ runs: RUNS.read(w.el) }]
    const rows = rowsOf(w)
    if (!rows.length) return [{ runs: RUNS.read(w.el), lv: 0, done: false }]
    return rows.map((r) => ({ runs: RUNS.read(r), lv: lvOf(r), done: r.dataset.done === 'true' }))
  }
  const valueOf = (w, items = read(w)) => w.kind === 'list' ? items : w.kind === 'runs' ? items[0].runs : RUNS.plain(items[0].runs)
  function draw(w, items) {
    const palette = DECK.palette()
    if (w.kind !== 'list') RUNS.draw(items[0].runs, w.el, palette)
    else {
      w.el.replaceChildren(...items.map((it) => {
        const row = h('div', { class: 'ln', 'data-lv': it.lv || 0, 'data-done': String(!!it.done) })
        RUNS.draw(it.runs, row, palette)
        return row
      }))
      mark(w)
    }
    hollow(w)
  }
  /** The points, numbers and boxes before the lines of a list. */
  function mark(w) {
    const style = blockOf(w.slide, w.part)?.style ?? 'dot', step = partOf(w)?.level || 30, n = [0, 0, 0, 0]
    w.el.dataset.style = style
    w.el.style.setProperty('--mark', DECK.palette()[3])
    for (const r of rowsOf(w)) {
      const lv = lvOf(r)
      n[lv]++
      n.fill(0, lv + 1)
      r.style.marginLeft = `${lv * step}px`
      r.dataset.mark = `${n[lv]}.`
    }
  }
  const hollow = (w) => w.el.classList.toggle('empty', !w.el.textContent.replace(/\u200b/g, ''))
  /** Puts the field on its words, which move and shrink when the slide is laid out anew. */
  function place(w) {
    const p = partOf(w) ?? w.last, box = DECK.paper(w.slide)
    if (!p || !box) return
    w.last = p
    const { w: W0, h: H0 } = viewOf(w).scene
    if (w.el.parentNode !== box) box.append(w.el)
    Object.assign(w.el.style, {
      left: `${p.x / W0 * 100}%`, top: `${p.y / H0 * 100}%`, width: `${Math.ceil(p.w) + 1}px`, minHeight: `${p.h}px`, font: `${p.weight} ${p.size}px/${p.lh} ${p.family || 'sans-serif'}`, textAlign: p.align || 'left', color: p.color || 'inherit',
    })
    for (const g of box.querySelectorAll('.gone')) if (!fields().some((f) => !f.el.hidden && f.slide === w.slide && f.part === g.dataset.part)) g.classList.remove('gone')
    if (!w.el.hidden) for (const g of box.querySelectorAll(`svg [data-part="${w.part}"]`)) g.classList.add('gone')
    const spills = w.el.getBoundingClientRect().bottom > box.getBoundingClientRect().bottom + 2
    w.el.style.background = spills ? box.querySelector('svg rect')?.getAttribute('fill') ?? '' : ''
    if (w === W) placeRibbon()
  }
  const fields = () => [...held, ...(W ? [W] : [])]

  function offset(row, node, at) {
    const r = document.createRange()
    r.setStart(row, 0)
    r.setEnd(node, at)
    const box = document.createElement('div')
    box.append(r.cloneContents())
    return RUNS.plain(RUNS.read(box)).length
  }
  function getSel(w = W) {
    const s = getSelection()
    if (!w || !s.rangeCount || !w.el.contains(s.anchorNode)) return w?.sel ?? null
    const r = s.getRangeAt(0), rows = rowsOf(w)
    const spot = (node, at) => {
      let i = rows.findIndex((x) => x.contains(node))
      if (i < 0) { i = Math.min(at, rows.length - 1); return { i: Math.max(0, i), o: at > i ? RUNS.plain(RUNS.read(rows[i] ?? w.el)).length : 0 } }
      return { i, o: offset(rows[i], node, at) }
    }
    return (w.sel = { a: spot(r.startContainer, r.startOffset), b: spot(r.endContainer, r.endOffset) })
  }
  function point(row, o) {
    const text = RUNS.plain(RUNS.read(row))
    if (o >= text.length && row.lastChild?.nodeName === 'BR') return [row, row.childNodes.length - 1]
    const walk = document.createTreeWalker(row, NodeFilter.SHOW_TEXT)
    let left = o, last = null
    for (let n; (n = walk.nextNode());) { last = n; if (left <= n.data.length) return [n, left]; left -= n.data.length }
    return last ? [last, last.data.length] : [row, 0]
  }
  function setSel(sel, w = W) {
    const rows = rowsOf(w), row = (i) => rows[Math.min(i, rows.length - 1)]
    const r = document.createRange()
    r.setStart(...point(row(sel.a.i), sel.a.o))
    r.setEnd(...point(row(sel.b.i), sel.b.o))
    if (document.activeElement !== w.el) w.el.focus({ preventScroll: true })
    const s = getSelection()
    s.removeAllRanges()
    s.addRange(r)
    w.sel = sel
  }
  const caret = (i, o) => ({ a: { i, o }, b: { i, o } })
  const single = (s) => s.a.i === s.b.i && s.a.o === s.b.o
  /** Changes the words as data and draws them again. `work` gets the lines and the selection and returns the new selection. */
  function edit(work) {
    const sel = getSel() ?? caret(0, 0), items = read(W)
    const next = work(items, sel) ?? sel
    draw(W, items)
    setSel(next)
    touched()
  }
  /** Takes the chosen letters out of `items`. */
  function cut(items, { a, b }) {
    items[a.i].runs = RUNS.tidy([...RUNS.slice(items[a.i].runs, 0, a.o), ...RUNS.slice(items[b.i].runs, b.o)])
    items.splice(a.i + 1, b.i - a.i)
  }
  function insert(put) {
    edit((items, sel) => {
      const look = RUNS.lookAt(items[sel.a.i].runs, sel.a.o)
      cut(items, sel)
      const row = items[sel.a.i], runs = typeof put === 'string' ? [{ ...look, t: put }] : put
      row.runs = RUNS.splice(row.runs, sel.a.o, sel.a.o, runs)
      return caret(sel.a.i, sel.a.o + RUNS.plain(runs).length)
    })
  }

  /** What the editor needs of anything written and not saved yet. */
  const unit = (w) => Object.assign(w, { store: (force) => save(w, force), toss: () => { w.dirty = false; drop(w) }, words: () => w.el.innerText, value: () => valueOf(w) })
  /** Opens the field of a part. `at` is the point that was pressed, 'end' the end of the words. */
  async function open(slide, part, at = 'end') {
    const v = DECK.view(slide), p = v?.scene.parts.find((x) => x.part === part)
    if (!p) return
    if (W?.slide === slide && W.part === part) return W.el.focus()
    close()
    const again = [...held].find((w) => w.slide === slide && w.part === part)
    const el = again?.el ?? h('div', { class: `writing k-${p.kind}`, role: 'textbox', 'aria-multiline': 'true', 'aria-label': DECK.partName(v, p), spellcheck: 'false', lang: DECK.info.lang })
    W = again ?? unit({ what: 'words', slide, part, kind: p.kind, el, seen: v.slide.rev, dirty: false, last: p, stuck: null, whole: structuredClone(blockOf(slide, part) ?? null) })
    held.delete(W)
    el.contentEditable = 'true'
    el.onclick = null
    if (!again) {
      draw(W, kept(slide, part))
      Object.assign(el, { onkeydown: keydown, onbeforeinput: beforeinput, oninput: input, onpaste: paste })
      el.addEventListener('compositionend', () => setTimeout(() => { if (W?.el === el && blockOf(slide, part)?.t === 'text') lookForSlash() }))
      if (part.startsWith('b') && blockOf(slide, part)?.t === 'text') el.dataset.hint = t('write.hint')
      else if (part === 'title') el.dataset.hint = t('deck.part.title')
    }
    DECK.setCur(slide)
    DECK.ready(slide)
    place(W)
    DECK.leaf(slide)?.classList.add('has-field')
    el.focus({ preventScroll: true })
    let r = null
    if (at.x != null) r = document.caretRangeFromPoint?.(at.x, at.y)
    if (r && el.contains(r.startContainer)) { const s = getSelection(); s.removeAllRanges(); s.addRange(r); getSel() } else { const rows = read(W); setSel(at === 'start' ? caret(0, 0) : at === 'all' ? { a: { i: 0, o: 0 }, b: { i: rows.length - 1, o: RUNS.plain(rows.at(-1).runs).length } } : caret(rows.length - 1, RUNS.plain(rows.at(-1).runs).length)) }
    drawRibbon()
    const box = el.getBoundingClientRect(), stage = byId('stage').getBoundingClientRect()
    if (box.bottom > stage.bottom - 8 || box.top < stage.top + 48) el.scrollIntoView({ block: 'center' })
  }
  /** Ends the writing. The words stay on the slide until they are saved. */
  function close() {
    if (!W) return
    const w = W
    W = null
    ribbon?.remove()
    ribbon = null
    linking = null
    closeSlash()
    DECK.leaf(w.slide)?.classList.remove('has-field')
    w.el.contentEditable = 'false'
    if (w.el.contains(document.activeElement) || document.activeElement === w.el) w.el.blur()
    w.el.onclick = () => open(w.slide, w.part)
    held.add(w)
    finish(w)
  }
  async function finish(w) {
    await save(w)
    if (w.dirty || W === w) return
    const b = blockOf(w.slide, w.part)
    if (b && where(w.part).name === '' && (b.t === 'text' ? !RUNS.plain(b.runs) : b.t === 'list' && b.items.every((x) => !RUNS.plain(x.runs))) && w.wrote) try { await DECK.send('slide.block', { slide: w.slide, op: 'delete', block: b.id, seen: DECK.view(w.slide).slide.rev }) } catch (e) { DECK.trouble(e) }
    drop(w)
  }
  function drop(w) {
    clearTimeout(w.timer)
    held.delete(w)
    w.el.remove()
    if (W === w) { W = null; ribbon?.remove(); ribbon = null; closeSlash(); DECK.leaf(w.slide)?.classList.remove('has-field') }
    if (!fields().some((f) => f.slide === w.slide && f.part === w.part)) for (const g of DECK.paper(w.slide)?.querySelectorAll(`svg [data-part="${w.part}"]`) ?? []) g.classList.remove('gone')
  }

  const needsAnswer = (w) => DECK.needsAnswer(w)
  function touched() {
    if (!W) return
    W.dirty = W.wrote = true
    DECK.setCur(W.slide)
    hollow(W)
    if (W.kind === 'list') mark(W)
    place(W)
    drawRibbon()
    if (needsAnswer(W)) return
    clearTimeout(W.timer)
    const w = W
    w.timer = setTimeout(() => save(w), 800)
  }
  async function save(w = W, force = false) {
    if (!w) return true
    clearTimeout(w.timer)
    if (w.saving) await w.saving
    if (!w.dirty || (needsAnswer(w) && !force)) return !w.dirty
    w.dirty = false
    const value = valueOf(w)
    w.saving = (async () => {
      try {
        const c = force && !partOf(w) ? await remake(w) : await DECK.send('slide.part', { slide: w.slide, part: w.part, value, seen: w.seen, force })
        w.stuck = null
        w.seen = c.slides.find((v) => v.slide.id === w.slide)?.slide.rev ?? w.seen
        w.whole = structuredClone(blockOf(w.slide, w.part) ?? w.whole)
      } catch (e) {
        w.dirty = true
        DECK.fail(e, w)
      } finally { w.saving = null }
    })()
    await w.saving
    return !w.dirty
  }
  /** The place of the words is gone from the slide: they go back as a block of their own, or with the block they were in. */
  function remake(w) {
    const v = viewOf(w), whole = blockOf(w.slide, w.part) ? null : structuredClone(w.whole), runs = valueOf(w)
    if (whole) DECK.putInto({ blocks: [whole] }, w)
    const block = whole ?? (w.kind === 'list' ? { t: 'list', style: w.whole?.style ?? 'dot', items: runs } : { t: 'text', kind: 'body', runs: typeof runs === 'string' ? [{ t: runs }] : runs })
    return DECK.send('slide.block', { slide: w.slide, op: 'add', block: { ...block, id: 0 }, after: v.slide.blocks.at(-1)?.id ?? 0, seen: v.slide.rev })
  }
  async function flush() { for (const w of fields()) await save(w) ; return !fields().some((w) => w.dirty) }
  /** The slide was drawn anew: the fields go to their words, and words changed elsewhere are taken over unless the person has written. */
  function follow(slide) {
    for (const w of fields().filter((f) => f.slide === slide)) {
      const v = viewOf(w)
      if (!v) continue
      if (v.slide.rev !== w.seen && !w.dirty && !w.saving && !TYPED.composing) {
        const now = kept(slide, w.part)
        if (JSON.stringify(valueOf(w, now)) !== JSON.stringify(valueOf(w))) { const sel = w === W ? getSel() : null; draw(w, now); if (sel) setSel(sel) }
        w.seen = v.slide.rev
      }
      if (!partOf(w) && !w.dirty) drop(w)
      else place(w)
    }
  }

  function lookNow() {
    const sel = getSel()
    if (!sel) return {}
    const runs = read(W)[sel.a.i]?.runs ?? []
    return single(sel) ? RUNS.lookAt(runs, sel.a.o) : RUNS.look(RUNS.slice(runs, sel.a.o, sel.a.o + 1)[0] ?? {})
  }
  function setLook(key, value) {
    if (!W || !rich(W)) return
    const sel = getSel()
    if (!sel) return
    const now = lookNow()[key]
    const next = value === undefined ? !now : value
    if (single(sel)) {
      const span = document.createElement('span')
      span.dataset.r = JSON.stringify(RUNS.look({ ...lookNow(), [key]: next }))
      const row = document.createElement('div')
      RUNS.draw([{ t: '\u200b', ...JSON.parse(span.dataset.r) }], row, DECK.palette())
      const fresh = row.firstChild.nodeType === 1 ? row.firstChild : Object.assign(span, { textContent: '\u200b' })
      const r = getSelection().getRangeAt(0)
      r.insertNode(fresh)
      const s = getSelection()
      s.removeAllRanges()
      const c = document.createRange()
      c.setStart(fresh.firstChild, 1)
      s.addRange(c)
      return drawRibbon()
    }
    edit((items) => {
      for (let i = sel.a.i; i <= sel.b.i; i++) {
        const from = i === sel.a.i ? sel.a.o : 0, to = i === sel.b.i ? sel.b.o : Infinity
        items[i].runs = RUNS.splice(items[i].runs, from, to, RUNS.slice(items[i].runs, from, to).map((r) => ({ ...r, [key]: next })))
      }
    })
  }

  /** Puts other blocks in the place of the one that is written in. Letters typed until the answer comes go into the new field. */
  async function swap(blocks, focus, at = 'end') {
    const w = W, id = where(w.part).id, before = getSel(w)?.a.o ?? 0
    clearTimeout(w.timer)
    if (w.saving) await w.saving
    // What the person saw when they began: a change from elsewhere since then is not written over.
    const seen = w.seen
    const c = blocks.length === 1 && blocks[0].id === id
      ? await DECK.change('slide.block', { slide: w.slide, op: 'set', block: blocks[0], seen }, { inField: true })
      : await DECK.change('slide.block', { slide: w.slide, op: 'replace', block: id, blocks, seen }, { inField: true })
    if (!c) { w.dirty = true; save(w); return }
    await TYPED.composing
    const now = getSel(w)?.a, late = now && W === w ? RUNS.plain(read(w)[now.i]?.runs ?? []).slice(before, Math.max(before, now.o)) : ''
    w.dirty = false
    drop(w)
    const ids = c.blocks ?? blocks.map((b) => b.id || c.block)
    if (focus == null) return ids
    const v = DECK.view(w.slide), first = v?.scene.parts.find((p) => ['runs', 'list', 'cell', 'value'].includes(p.kind) && where(p.part).id === ids[focus])
    if (first) { await open(w.slide, first.part, at); if (late && W) insert(late) }
    return ids
  }
  const lineAt = (runs, o) => RUNS.plain(runs).slice(0, o).split('\n').length - 1
  /** Lines `a` to `b` of the text become a block of their own, what stands before and after stays text. */
  function carve(a, b, make, at) {
    const block = blockOf(W.slide, W.part), lines = RUNS.lines(read(W)[0].runs), out = []
    if (a > 0) out.push({ ...block, runs: RUNS.join(lines.slice(0, a)) })
    out.push({ align: block.align, ...make(lines.slice(a, b)), id: a > 0 ? 0 : block.id })
    if (b < lines.length) out.push({ ...block, id: 0, runs: RUNS.join(lines.slice(b)) })
    return swap(out, a > 0 ? 1 : 0, at)
  }
  const listOf = (style) => (lines) => ({ t: 'list', style, items: lines.map((runs) => ({ runs, lv: 0, done: false })) })
  const textOf = (kind) => (lines) => ({ t: 'text', kind, runs: RUNS.join(lines) })
  /** What the whole words are: a kind of text or of list. */
  function setKind(kind) {
    const b = W && blockOf(W.slide, W.part), isList = LISTS.includes(kind)
    if (!b || (b.t !== 'text' && b.t !== 'list')) return
    if (b.t === 'text') {
      const runs = read(W)[0].runs, sel = getSel()
      return carve(lineAt(runs, sel.a.o), lineAt(runs, sel.b.o) + 1, isList ? listOf(kind) : textOf(kind))
    }
    const items = read(W)
    swap([isList ? { ...b, style: kind, items } : { id: b.id, align: b.align, ...textOf(kind)(items.map((x) => x.runs)) }], 0)
  }
  async function setAlign(align) {
    if (!W) return
    const w = W
    if (w.part === 'title') await DECK.change('slide.set', { slides: [w.slide], set: { title_align: align } }, { slides: true })
    else { await save(w); await DECK.change('slide.block', { slide: w.slide, op: 'set', block: { ...blockOf(w.slide, w.part), align }, seen: viewOf(w).slide.rev }) }
    follow(w.slide)
  }

  /** What can be put on a slide. */
  function things() {
    const text = (kind) => ({ icon: kind.startsWith('h') ? 'title' : 'text', name: t(`write.kind.${kind}`), make: () => ({ t: 'text', kind, runs: [] }) })
    const list = (style) => ({ icon: icons[style], name: t(`write.kind.${style}`), first: style === 'dot', make: () => ({ t: 'list', style, items: [{ runs: [], lv: 0, done: false }] }) })
    const forms = START.layouts.filter((l) => FORMS.includes(l))
    const words = (n) => [{ t: t('write.item', { n }) }]
    const group = (form) => ({ first: form === 'cols2', icon: form.startsWith('pics') || form === 'gallery' ? 'image' : 'group', name: t(`layout.${form}`), make: () => {
      const n = +/\d/.exec(form)?.[0] || 3, value = ['numbers', 'bars', 'rings'].includes(form)
      return { t: 'group', form, items: Array.from({ length: n }, (_, i) => ({ title: words(i + 1), text: [], value: value ? `${50 - i * 10}%` : '', icon: START.icons[i], pic: 0 })) }
    } })
    const chart = (kind) => ({ icon: 'chart', name: t(`panels.chart.${kind}`), make: () => ({ t: 'chart', kind, rows: [['', t('panels.chart.value')], ...[40, 25, 10].map((x, i) => [t('write.item', { n: i + 1 }), String(x)])] }) })
    return [
      ...KINDS.map(text), ...LISTS.map(list),
      { icon: 'quote', first: true, name: t('layout.quote'), make: () => ({ t: 'quote', runs: [], by: [] }) },
      { icon: 'image', name: t('write.picture'), make: () => ({ t: 'picture', pic: 0, fit: 'cover', cx: 50, cy: 50, alt: '', width: 100 }) },
      ...forms.map(group),
      { icon: 'table', first: true, name: t('layout.table'), make: () => ({ t: 'table', head: true, rows: Array.from({ length: 3 }, () => ['', '', '']) }) },
      ...['column', 'bar', 'line', 'pie', 'donut'].map(chart),
      { icon: 'fold', name: t('layout.fold'), make: () => ({ t: 'fold', title: words(1), runs: [], open: true }) },
    ]
  }
  const FORMS = ['cols2', 'cols3', 'cols4', 'pics2', 'pics3', 'pics4', 'gallery', 'boxes', 'icons', 'points', 'timeline', 'steps', 'arrows', 'numbers', 'bars', 'rings', 'funnel', 'pyramid']
  /** After a new block is there: the first thing a person does with it. */
  function enter(slide, id) {
    const p = DECK.view(slide)?.scene.parts.find((x) => where(x.part).id === id && x.kind !== 'fold' && x.kind !== 'todo')
    if (!p) return
    if (['runs', 'list', 'cell', 'value'].includes(p.kind)) return open(slide, p.part, 'all')
    DECK.press(slide, p)
  }
  async function add(slide, thing, after) {
    const v = DECK.view(slide)
    const c = await DECK.change('slide.block', { slide, op: 'add', block: { id: 0, ...thing.make() }, after: after ?? v.slide.blocks.at(-1)?.id ?? 0, seen: v.slide.rev })
    if (c) enter(slide, c.block)
  }

  const TAILS = 'ᄀ ᄁ ᄀᄉ ᄂ ᄂᄌ ᄂᄒ ᄃ ᄅ ᄅᄀ ᄅᄆ ᄅᄇ ᄅᄉ ᄅᄐ ᄅᄑ ᄅᄒ ᄆ ᄇ ᄇᄉ ᄉ ᄊ ᄋ ᄌ ᄎ ᄏ ᄐ ᄑ ᄒ'.split(' ')
  /** A name by its single Korean letters, so that a half-written syllable already finds it. */
  const sounds = (text) => text.toLowerCase().normalize('NFKD').replace(/[\u11a8-\u11c2]/g, (c) => TAILS[c.charCodeAt(0) - 0x11a8])
  function lookForSlash() {
    const b = blockOf(W.slide, W.part), sel = getSel()
    if (b?.t !== 'text' || !sel || !single(sel)) return closeSlash()
    const runs = read(W)[0].runs, line = lineAt(runs, sel.a.o), m = /^\/(\S*)$/.exec(RUNS.plain(RUNS.lines(runs)[line]))
    if (!m) return closeSlash()
    const word = m[1].toLowerCase()
    const near = (x) => sounds(x.name).indexOf(sounds(word))
    const found = things().filter((x) => near(x) >= 0).sort((x, y) => near(x) - near(y) || (word ? x.name.length - y.name.length : 0))
    if (!found.length) return closeSlash()
    const at = slash && slash.word === word ? slash.at : 0
    slash?.el.remove()
    slash = { word, at, found, line, el: h('div', { class: 'menu slash', role: 'listbox', 'aria-label': t('write.insert') }) }
    slash.el.append(...found.map((x, n) => h('button', { type: 'button', role: 'option', 'aria-selected': n === at, tabindex: -1, onpointerdown: (e) => e.preventDefault(), onclick: () => pick(n) }, svg(x.icon), x.name)))
    document.body.append(slash.el)
    const r = getSelection().getRangeAt(0).getBoundingClientRect(), box = r.height ? r : W.el.getBoundingClientRect()
    placeBy(slash.el, box)
  }
  function moveSlash(by) {
    slash.at = (slash.at + by + slash.found.length) % slash.found.length
    ;[...slash.el.children].forEach((b, n) => b.setAttribute('aria-selected', n === slash.at))
    slash.el.children[slash.at].scrollIntoView({ block: 'nearest' })
  }
  const closeSlash = () => { slash?.el.remove(); slash = null }
  async function pick(n) {
    const { found, line } = slash, w = W
    closeSlash()
    const block = found[n].make()
    const lines = RUNS.lines(read(w)[0].runs), ids = await carve(line, line + 1, () => block)
    if (ids && !(block.t === 'text' || block.t === 'list')) enter(w.slide, ids[line > 0 ? 1 : 0] ?? lines.length)
  }

  const busy = (e) => e.isComposing || e.keyCode === 229
  function keydown(e) {
    const meta = e.metaKey || e.ctrlKey, k = e.key.toLowerCase()
    if (slash && !busy(e)) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); return moveSlash(e.key === 'ArrowDown' ? 1 : -1) }
      if (e.key === 'Enter' || e.key === 'Tab') { e.preventDefault(); return pick(slash.at) }
      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); return closeSlash() }
    }
    if (meta && !e.altKey) {
      const look = { b: 'b', i: 'i', u: 'u' }[k]
      if (look && !e.shiftKey) { e.preventDefault(); e.stopPropagation(); return setLook(look) }
      if (k === 'k' && !e.shiftKey && rich(W)) { e.preventDefault(); e.stopPropagation(); return askLink() }
      const list = e.shiftKey && { Digit7: 'num', Digit8: 'dot', Digit9: 'todo' }[e.code]
      if (list) { e.preventDefault(); return setKind(list) }
      if (k === 'a') { e.preventDefault(); const rows = read(W); return setSel({ a: { i: 0, o: 0 }, b: { i: rows.length - 1, o: RUNS.plain(rows.at(-1).runs).length } }) }
      return
    }
    if (meta && e.altKey && /^Digit[1-4]$/.test(e.code)) { e.preventDefault(); return setKind(`h${e.code.at(-1)}`) }
    if (busy(e)) { const s = getSel(); if (s && s.a.i !== s.b.i) edit(cutAt); return }
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); return leaveTo() }
    if (e.key === 'Tab') { e.preventDefault(); return W.kind === 'list' ? indent(e.shiftKey ? -1 : 1) : step(e.shiftKey ? -1 : 1) }
    if (e.key === 'Enter') { e.preventDefault(); return enterKey(e) }
    const s = getSel()
    if (W.kind === 'list' && s) {
      if (e.key.length === 1 && s.a.i !== s.b.i) return edit(cutAt)
      if (e.key === 'Backspace' && (s.a.i !== s.b.i || (single(s) && s.a.o === 0))) {
        e.preventDefault()
        if (!single(s)) return edit(cutAt)
        if (lvOf(rowsOf(W)[s.a.i]) > 0) return indent(-1)
        if (s.a.i === 0) return
        return edit((items) => {
          const up = items[s.a.i - 1], o = RUNS.plain(up.runs).length
          up.runs = RUNS.tidy([...up.runs, ...items[s.a.i].runs])
          items.splice(s.a.i, 1)
          return caret(s.a.i - 1, o)
        })
      }
      if (e.key === 'Delete' && (s.a.i !== s.b.i || (single(s) && s.a.i < rowsOf(W).length - 1 && s.a.o === RUNS.plain(read(W)[s.a.i].runs).length))) {
        e.preventDefault()
        return edit((items) => { cut(items, single(s) ? { a: s.a, b: { i: s.a.i + 1, o: 0 } } : s); return caret(s.a.i, s.a.o) })
      }
    }
  }
  const cutAt = (items, sel) => { cut(items, sel); return caret(sel.a.i, sel.a.o) }
  /** The keyboard goes back to the button the field was opened from. */
  function leaveTo() {
    const { slide, part } = W
    close()
    DECK.leaf(slide)?.querySelector(`[data-spot="${part}"]`)?.focus({ preventScroll: true })
  }
  function indent(by) {
    edit((items, s) => { for (let i = s.a.i; i <= s.b.i; i++) items[i].lv = Math.max(0, Math.min(3, i ? Math.min(items[i].lv + by, (items[i - 1].lv ?? 0) + 1) : 0)) })
  }
  /** The field after or before this one, on the same slide. At the end of a table another row is made. */
  async function step(by) {
    const { slide, part } = W, parts = viewOf(W).scene.parts.filter((p) => ['runs', 'list', 'cell', 'value'].includes(p.kind))
    const next = parts[parts.findIndex((p) => p.part === part) + by]
    if (where(part).row != null && by > 0 && where(next?.part ?? '').id !== where(part).id) {
      const b = blockOf(slide, part)
      if (b.rows.length < 12) { await table(b.rows.length - 1, 0, 'row'); return open(slide, `b${b.id}.c${b.rows.length}.0`) }
    }
    if (next) return open(slide, next.part, 'all')
    leaveTo()
  }
  function enterKey(e) {
    if (W.kind === 'value') return leaveTo()
    if (W.kind === 'cell' && !e.shiftKey) {
      const { slide, part } = W, at = where(part)
      return blockOf(slide, part).rows[at.row + 1] ? open(slide, `b${at.id}.c${at.row + 1}.${at.col}`, 'all') : leaveTo()
    }
    if (W.kind !== 'list' || e.shiftKey) return insert('\n')
    const s = getSel(), items = read(W), row = items[s.a.i]
    if (single(s) && !RUNS.plain(row.runs)) {
      if (row.lv > 0) return indent(-1)
      const b = blockOf(W.slide, W.part), out = []
      if (s.a.i > 0) out.push({ ...b, items: items.slice(0, s.a.i) })
      out.push({ id: s.a.i > 0 ? 0 : b.id, align: b.align, t: 'text', kind: 'body', runs: [] })
      if (s.a.i < items.length - 1) out.push({ ...b, id: 0, items: items.slice(s.a.i + 1) })
      return swap(out, s.a.i > 0 ? 1 : 0)
    }
    edit((list, sel) => {
      cut(list, sel)
      const it = list[sel.a.i]
      list.splice(sel.a.i + 1, 0, { runs: RUNS.slice(it.runs, sel.a.o), lv: it.lv, done: false })
      it.runs = RUNS.slice(it.runs, 0, sel.a.o)
      return caret(sel.a.i + 1, 0)
    })
  }
  /** The browser only types and deletes. Everything it would do to the structure is done above. */
  function beforeinput(e) {
    if (/^(format|insertParagraph|insertLineBreak|insertFrom|history|insertOrdered|insertUnordered)/.test(e.inputType) && !/insertFromComposition/.test(e.inputType)) {
      e.preventDefault()
      const look = { formatBold: 'b', formatItalic: 'i', formatUnderline: 'u', formatStrikeThrough: 's' }[e.inputType]
      if (look) setLook(look)
      if (e.inputType === 'insertFromDrop') insert(e.dataTransfer?.getData('text/plain') ?? '')
      if (e.inputType.startsWith('history')) DECK.undo(e.inputType === 'historyUndo' ? 'undo' : 'redo')
    }
  }
  const STARTS = [[/^(#{1,4}) $/, (m) => textOf(`h${m[1].length}`)], [/^[-*] $/, () => listOf('dot')], [/^1\. $/, () => listOf('num')], [/^\[ ?\] $/, () => listOf('todo')]]
  function input(e) {
    touched()
    const b = blockOf(W.slide, W.part), s = getSel()
    if (b?.t !== 'text' || !s) return closeSlash()
    if (e.isComposing) return lookForSlash()
    const runs = read(W)[0].runs, line = lineAt(runs, s.a.o), lines = RUNS.lines(runs)
    const start = lines.slice(0, line).reduce((n, l) => n + RUNS.plain(l).length + 1, 0), head = RUNS.plain(lines[line]).slice(0, s.a.o - start)
    if (e.data === ' ') for (const [re, kind] of STARTS) {
      const m = re.exec(head)
      if (m) return carve(line, line + 1, (rows) => kind(m)(rows.map((r) => RUNS.slice(r, head.length))), 'start')
    }
    if (RUNS.plain(lines[line]) === '***') return newSlide(line, lines)
    lookForSlash()
  }
  /** `***` on a line: what comes after it goes to a slide of its own. */
  async function newSlide(line, lines) {
    const { slide } = W, b = blockOf(slide, W.part), more = lines.slice(line + 1)
    const out = []
    if (line > 0) out.push({ ...b, runs: RUNS.join(lines.slice(0, line)) })
    out.push({ ...b, id: line > 0 ? 0 : b.id, runs: RUNS.join(more) })
    const ids = await swap(out, null)
    if (ids) splitAt(slide, ids.at(-1))
  }
  async function splitAt(slide, block) {
    const c = await DECK.change('slide.split', { slide, block })
    if (c?.added?.[0]) DECK.go(c.added[0])
  }
  const cells = (text) => text.replace(/\r/g, '').replace(/\n$/, '').split('\n').map((r) => r.split('\t'))
  function paste(e) {
    const d = e.clipboardData, text = d.getData('text/plain')
    e.preventDefault()
    e.stopPropagation()
    if (!text && d.files.length) return PANELS.dropped(d.files)
    const b = blockOf(W.slide, W.part), at = where(W.part)
    if (text.includes('\t') && at.row != null) return fillTable(b, at, cells(text))
    if (text.includes('\t') && b?.t === 'text') {
      const rows = cells(text).slice(0, 12).map((r) => r.slice(0, 8)), n = Math.max(...rows.map((r) => r.length)), line = lineAt(read(W)[0].runs, getSel().a.o)
      return carve(RUNS.plain(RUNS.lines(read(W)[0].runs)[line]) ? line + 1 : line, line + 1, () => ({ t: 'table', head: true, rows: rows.map((r) => Array.from({ length: n }, (_, i) => r[i] ?? '')) }))
    }
    if (!rich(W)) return insert(W.kind === 'value' ? text.replace(/\s+/g, ' ') : text)
    const box = document.createElement('div')
    const page = d.getData('text/html') && new DOMParser().parseFromString(d.getData('text/html'), 'text/html')
    if (page) box.append(...page.body.childNodes)
    let runs = page ? RUNS.read(box).map((r) => RUNS.tidy([r])[0]).filter(Boolean) : []
    if (RUNS.plain(runs).replace(/\s/g, '') !== text.replace(/\s/g, '')) runs = [{ ...lookNow(), t: text }]
    if (W.kind !== 'list') return insert(runs)
    const lines = RUNS.lines(runs).filter((l) => RUNS.plain(l).trim())
    edit((items, sel) => {
      cut(items, sel)
      const it = items[sel.a.i], rest = RUNS.slice(it.runs, sel.a.o)
      it.runs = RUNS.tidy([...RUNS.slice(it.runs, 0, sel.a.o), ...(lines[0] ?? [])])
      items.splice(sel.a.i + 1, 0, ...lines.slice(1).map((l) => ({ runs: l, lv: it.lv, done: false })))
      const last = items[sel.a.i + Math.max(0, lines.length - 1)], o = RUNS.plain(last.runs).length
      last.runs = RUNS.tidy([...last.runs, ...rest])
      return caret(items.indexOf(last), o)
    })
  }

  /** Saves another shape of the block and goes on writing in `part`. */
  async function setBlock(slide, block, part) {
    if (W) { const w = W; close(); await save(w) }
    const c = await DECK.change('slide.block', { slide, op: 'set', block, seen: DECK.view(slide).slide.rev })
    if (c && part) open(slide, part)
    return c
  }
  const fresh = async (slide, part) => await DECK.settle() ? structuredClone(blockOf(slide, part)) : null
  async function table(row, col, what) {
    const { slide, part } = W, at = where(part), b = await fresh(slide, part)
    if (!b) return
    if (what === 'row') b.rows.splice(row + 1, 0, b.rows[0].map(() => ''))
    if (what === 'col') for (const r of b.rows) r.splice(col + 1, 0, '')
    if (what === 'no_row') b.rows.splice(row, 1)
    if (what === 'no_col') for (const r of b.rows) r.splice(col, 1)
    if (what === 'head') b.head = !b.head
    const r = what === 'row' ? row + 1 : Math.min(at.row, b.rows.length - 1), c = what === 'col' ? col + 1 : Math.min(at.col, b.rows[0].length - 1)
    await setBlock(slide, b, `b${b.id}.c${r}.${c}`)
  }
  async function fillTable(block, at, data) {
    const { slide, part } = W, b = await fresh(slide, part)
    if (!b) return
    const rows = Math.min(12, Math.max(b.rows.length, at.row + data.length)), cols = Math.min(8, Math.max(b.rows[0].length, at.col + Math.max(...data.map((r) => r.length))))
    b.rows = Array.from({ length: rows }, (_, r) => Array.from({ length: cols }, (_, c) => data[r - at.row]?.[c - at.col] ?? b.rows[r]?.[c] ?? ''))
    setBlock(slide, b, part)
  }
  async function item(what, value) {
    const { slide, part } = W, at = where(part), b = await fresh(slide, part), it = b?.items[at.item]
    if (!it) return
    let to = at.item
    if (what === 'add') { b.items.splice(++to, 0, { title: [{ t: t('write.item', { n: b.items.length + 1 }) }], text: [], value: it.value ? '0' : '', icon: it.icon, pic: 0 }) }
    if (what === 'delete') { b.items.splice(at.item, 1); to = Math.min(to, b.items.length - 1) }
    if (what === 'move') { to += value; b.items.splice(at.item, 1); b.items.splice(to, 0, it) }
    if (what === 'icon') it.icon = value
    await setBlock(slide, b, `b${b.id}.i${to}.${at.name}`)
  }
  async function moveBlock(slide, id, by) {
    const all = DECK.view(slide).slide.blocks, n = all.findIndex((b) => b.id === id)
    await DECK.change('slide.block', { slide, op: 'move', block: id, after: by < 0 ? all[n - 2]?.id ?? 0 : all[n + 1].id, seen: DECK.view(slide).slide.rev })
  }
  async function removeBlock(slide, id) {
    if (W) { const w = W; close(); await save(w) }
    if (await DECK.change('slide.block', { slide, op: 'delete', block: id, seen: DECK.view(slide).slide.rev })) say(t('write.block_deleted'), { act: [t('common.undo'), () => DECK.undo('undo')] })
  }

  const keep = (e) => { if (!e.target.closest('input')) e.preventDefault() }
  const tool = (icon, label, run, extra = {}) => icoBtn(icon, label, run, extra)
  /** Opens a menu from the ribbon. What was chosen in the words is chosen again before the choice runs. */
  function pickFrom(anchor, rows) {
    const w = W, sel = getSel()
    menu(anchor, rows.map((r) => r && { ...r, run: () => { if (W === w && sel) setSel(sel); r.run() } }))
  }
  function drawRibbon() {
    if (!W || linking) return
    const now = rich(W) ? lookNow() : {}, b = blockOf(W.slide, W.part), at = where(W.part), sig = JSON.stringify([W.slide, W.part, now, b?.kind, b?.style, b?.align, b?.items?.length, b?.rows?.length, viewOf(W)?.slide.title_align])
    if (ribbon?.dataset.sig === sig) return placeRibbon()
    const focus = ribbon?.contains(document.activeElement)
    ribbon?.remove()
    const kind = b?.t === 'list' ? b.style : b?.t === 'text' ? b.kind : null, align = (W.part === 'title' ? viewOf(W).slide.title_align : b?.align) || partOf(W)?.align || 'left'
    const slide = W.slide
    ribbon = h('div', { class: 'ribbon', role: 'toolbar', 'aria-label': t('write.ribbon'), 'data-sig': sig, onpointerdown: keep, onmousedown: keep },
      rich(W) && [
        kind && btn([t(`write.kind.${kind}`), h('span', { class: 'fold-mark', 'aria-hidden': 'true' })], (e) => pickFrom(e.currentTarget, [...KINDS.map((k) => ({ text: t(`write.kind.${k}`), on: k === kind, run: () => setKind(k) })), null, ...LISTS.map((k) => ({ icon: icons[k], text: t(`write.kind.${k}`), on: k === kind, run: () => setKind(k) }))]), 'quiet kind', { 'aria-haspopup': 'menu', title: t('write.kind_label') }),
        [['b', 'bold'], ['i', 'italic'], ['u', 'under'], ['s', 'strike']].map(([k, icon]) => tool(icon, t(`write.${icon}`), () => setLook(k), { 'aria-pressed': !!now[k] })),
        tool('link', t('write.link'), askLink, { 'aria-pressed': !!now.a }),
        tool('color', t('write.colors'), (e) => colors(e.currentTarget, now), { 'aria-haspopup': 'dialog', 'aria-pressed': !!(now.c || now.h) }),
        tool(ALIGN[align], t('write.align'), (e) => pickFrom(e.currentTarget, ['left', 'center', 'right'].map((a) => ({ icon: ALIGN[a], text: t(`write.align_${a}`), on: a === align, run: () => setAlign(a) }))), { 'aria-haspopup': 'menu' }),
      ],
      at.item != null && [rich(W) && h('hr'),
        tool('left', t('write.item_before'), () => item('move', -1), { disabled: at.item === 0 }), tool('right', t('write.item_after'), () => item('move', 1), { disabled: at.item >= b.items.length - 1 }),
        tool('plus', t('write.item_add'), () => item('add')), tool('trash', t('write.item_delete'), () => item('delete'), { disabled: b.items.length < 2 }),
        b.form === 'icons' && tool('star', t('write.item_icon'), (e) => iconPick(e.currentTarget, b.items[at.item].icon))],
      at.row != null && btn([svg('table'), t('write.table')], (e) => pickFrom(e.currentTarget, [
        { icon: 'plus', text: t('write.row_add'), off: b.rows.length >= 12, run: () => table(at.row, at.col, 'row') }, { icon: 'plus', text: t('write.col_add'), off: b.rows[0].length >= 8, run: () => table(at.row, at.col, 'col') }, null,
        { icon: 'trash', text: t('write.row_delete'), off: b.rows.length < 2, run: () => table(at.row, at.col, 'no_row') }, { icon: 'trash', text: t('write.col_delete'), off: b.rows[0].length < 2, run: () => table(at.row, at.col, 'no_col') }, null,
        { text: t('write.table_head'), on: b.head, run: () => table(at.row, at.col, 'head') }]), 'quiet', { 'aria-haspopup': 'menu' }),
      b && [h('hr'), tool('more', t('write.block'), (e) => pickFrom(e.currentTarget, blockMenu(slide, b.id)), { 'aria-haspopup': 'menu' })])
    DECK.leaf(slide)?.append(ribbon)
    placeRibbon()
    if (focus) ribbon.querySelector('button')?.focus()
  }
  /** What can be done with a whole block. */
  function blockMenu(slide, id) {
    const all = DECK.view(slide).slide.blocks, n = all.findIndex((b) => b.id === id)
    return [
      { icon: 'arrowup', text: t('write.block_up'), off: n < 1, run: () => moveBlock(slide, id, -1) }, { icon: 'arrowdown', text: t('write.block_down'), off: n > all.length - 2, run: () => moveBlock(slide, id, 1) },
      { icon: 'split', text: t('write.split'), run: () => { close(); splitAt(slide, id) } }, null,
      { icon: 'trash', text: t('write.block_delete'), danger: true, run: () => removeBlock(slide, id) },
    ]
  }
  function placeRibbon() {
    if (!ribbon || !W) return
    const leaf = DECK.leaf(W.slide).getBoundingClientRect(), f = W.el.getBoundingClientRect(), stage = byId('stage').getBoundingClientRect(), { offsetWidth: rw, offsetHeight: rh } = ribbon
    const above = f.top - rh - 8, top = above > stage.top + 2 ? above : f.bottom + 8
    ribbon.style.top = `${top - leaf.top}px`
    ribbon.style.left = `${Math.max(0, Math.min(f.left - leaf.left - 4, leaf.width - rw))}px`
  }
  /** Words and marks in the colors of the theme. */
  function colors(anchor, now) {
    const w = W, sel = getSel(), palette = DECK.palette()
    const row = (key) => h('div', { class: 'swatches', role: 'group', 'aria-label': t(`write.color_${key}`) },
      [0, 1, 2, 3, 4, 5].map((n) => h('button', { type: 'button', class: 'swatch', 'aria-pressed': (now[key] || 0) === n, 'aria-label': n ? t(`write.color_${n}`) : t('write.color_none'), title: n ? t(`write.color_${n}`) : t('write.color_none'), onclick: () => { shut(); if (W !== w) return; setSel(sel); setLook(key, n) } },
        h('span', { class: 'dot' + (n ? '' : ' plain'), style: n ? `background:${key === 'h' ? `color-mix(in srgb, ${palette[n]} 30%, white)` : palette[n]}` : null }))))
    const shut = PANELS.pop(anchor, t('write.colors'), () => [h('p', { class: 'hint' }, t('write.color_c')), row('c'), h('p', { class: 'hint' }, t('write.color_h')), row('h')], { back: () => { if (W === w && sel) setSel(sel) } })
  }
  function iconPick(anchor, now) {
    const w = W, sel = getSel()
    const shut = PANELS.pop(anchor, t('write.item_icon'), () => h('div', { class: 'icons-grid' }, START.icons.map((name) => h('button', { type: 'button', class: 'icon', 'aria-pressed': name === now, 'aria-label': t(`panels.icon.${name}`), title: t(`panels.icon.${name}`), onclick: () => { shut(); if (W === w) item('icon', name) } }, svg(`i_${name}`, 18)))), { back: () => { if (W === w && sel) setSel(sel) } })
  }
  function askLink() {
    if (!W) return
    const w = W, sel = getSel(), now = lookNow().a ?? ''
    if (!sel || (single(sel) && !now)) return say(t('write.link_choose'))
    if (single(sel)) {
      // The caret stands in a link: the whole link is meant.
      let at = 0
      for (const r of read(w)[sel.a.i].runs) { if (sel.a.o <= at + r.t.length && r.a === now) { sel.a = { i: sel.a.i, o: at }; sel.b = { i: sel.a.i, o: at + r.t.length }; break } at += r.t.length }
    }
    const done = (value) => { linking = null; ribbon?.remove(); ribbon = null; if (W !== w) return; setSel(sel); if (value !== null) setLook('a', value); drawRibbon() }
    const apply = () => {
      let a = field.value.trim()
      if (a && !/^[a-z]+:/i.test(a)) a = /^[^\s@/]+@[^\s@]+\.[^\s@]+$/.test(a) ? `mailto:${a}` : `https://${a}`
      if (a && !/^(https?:\/\/[^\s]+\.?[^\s]*|mailto:\S+@\S+)$/i.test(a)) { field.setAttribute('aria-invalid', 'true'); why.hidden = false; return placeRibbon() }
      done(a)
    }
    const field = h('input', { class: 'field', value: now, placeholder: 'https://', 'aria-label': t('write.link'), onkeydown: (e) => { e.stopPropagation(); if (e.key === 'Enter' && !e.isComposing) apply(); if (e.key === 'Escape') done(null) } })
    const why = h('span', { class: 'bad', hidden: true }, t('write.link_bad'))
    linking = true
    ribbon?.remove()
    ribbon = h('div', { class: 'ribbon linking' }, field, btn(t('write.link_put'), apply, 'accent'), now && btn(t('write.link_drop'), () => done(''), 'quiet'), why)
    DECK.leaf(w.slide).append(ribbon)
    placeRibbon()
    field.focus()
  }

  document.addEventListener('selectionchange', () => { if (W && !linking && document.activeElement === W.el && !TYPED.composing) drawRibbon() })
  // A press anywhere else ends the writing. The ribbon and what opens from it belong to the field.
  document.addEventListener('pointerdown', (e) => {
    if (!W || W.el.contains(e.target) || e.target.closest?.('.ribbon, .menu, .pop, .veil, #say')) return
    close()
  }, true)

  return {
    open, close, flush, save, drop, follow, add, things, where, kept, blockMenu, splitAt, setBlock, removeBlock, placeBy, fields, enter,
    get at() { return W && { slide: W.slide, part: W.part } },
    placeAll() { for (const w of fields()) place(w) },
    /** All fields go: another deck or screen comes. With `saved` only those that hold nothing unsaved. */
    clear(saved = false) { for (const w of fields()) if (!saved || (!w.dirty && !w.saving)) drop(w) },
    isOpen: (w) => w === W,
  }

  /** Puts something fixed under a rectangle, or over it when there is more room. */
  function placeBy(el, box) {
    const { offsetWidth: w, offsetHeight: n } = el
    el.style.left = `${Math.max(8, Math.min(box.left, innerWidth - w - 8))}px`
    el.style.top = `${box.bottom + 6 + n <= innerHeight - 8 ? box.bottom + 6 : Math.max(8, Math.min(box.top - n - 6, innerHeight - n - 8))}px`
  }
})()
