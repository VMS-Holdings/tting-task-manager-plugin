// The outline of a draft and what the slides will look like. An item is one text for the plugin and a few lines on the screen:
// the first is its title, `- ` with two spaces for each step is a point, everything else stays as it is.
const LINES = {
  /** The lines of a text. The title is always there, also when it is empty. */
  of(text) {
    const all = String(text).split('\n').map((s, n) => {
      const point = /^([ \t]*)[-*•·](?:[ \t]+(.*))?$/.exec(s)
      if (point && s.trim() !== '---') return { k: 'p', lv: Math.min(3, Math.floor(point[1].replace(/\t/g, '  ').length / 2)), s: point[2] ?? '' }
      const head = n === 0 && /^(#+ )(.*)$/.exec(s)
      return head ? { k: 'n', mark: head[1], s: head[2] } : { k: 'n', s }
    })
    const [first] = all
    if (first.k === 'n' && [...first.s].length <= 60 && !/^\s*(\d{1,3}[.)] |\|)/.test(first.s)) return [{ ...first, k: 't' }, ...all.slice(1)]
    return [{ k: 't', s: '' }, ...all]
  },
  text(lines) {
    const out = lines.map((l) => l.k === 'p' ? `${'  '.repeat(l.lv)}- ${l.s}` : (l.mark ?? '') + l.s)
    return (lines.length > 1 && !out[0] ? out.slice(1) : out).join('\n')
  },
  /** Where the letter `n` of a text is, as [line, letter]. */
  spot(text, n) {
    const before = text.slice(0, n).split('\n')
    const line = before.length - 1
    const skipped = LINES.of(text).length - text.split('\n').length
    const own = LINES.of(text)[line + skipped]
    const mark = text.split('\n')[line].length - own.s.length
    return [line + skipped, Math.max(0, before[line].length - mark)]
  },
}

/** One item as a field to write in. `on`: { changed(), split(texts), up(), down(), beyond(way), undo(back) } */
function wordsField(label, on) {
  const el = h('div', { class: 'words', contenteditable: 'true', role: 'textbox', 'aria-multiline': 'true', 'aria-label': label, spellcheck: 'false' })
  let free = false
  const cls = (l) => (l.k === 'p' ? `p l${l.lv}` : l.k) + (l.s ? '' : ' none')
  const hint = (l, n, all) => l.k === 't' ? t('outline.title_hint') : l.k === 'p' && all.length === 2 ? t('outline.point_hint') : ''
  const read = () => [...el.childNodes].map((x, n) => {
    const s = x.textContent.replace(/\n/g, '').replace(/\u00a0/g, ' ')
    const c = x.classList
    if (n === 0) return { k: 't', mark: x.dataset?.mark, s }
    return c?.contains('p') ? { k: 'p', lv: Number(/\bl([0-3])\b/.exec(x.className)?.[1] ?? 0), s } : { k: 'n', mark: x.dataset?.mark, s }
  })
  function paint(lines, at = null) {
    el.replaceChildren(...lines.map((l, n) => h('div', { class: cls(l), 'data-mark': l.mark || null, 'data-hint': hint(l, n, lines) || null }, l.s || h('br'))))
    if (at) put(at)
  }
  /** Classes and hints follow what is typed, without touching the text under the cursor. */
  function dress() {
    const lines = read()
    const whole = el.children.length === el.childNodes.length && lines.length && [...el.children].every((x, n) => x.matches(n ? '.p, .n' : '.t') && x.children.length === (x.textContent ? 0 : x.children.length))
    if (!whole) { const at = caret(); return paint(lines.length ? lines : [{ k: 't', s: '' }], at?.a ?? [0, 0]) }
    lines.forEach((l, n) => { const x = el.children[n]; if (x.className !== cls(l)) x.className = cls(l); const words = hint(l, n, lines); if (words) x.dataset.hint = words; else delete x.dataset.hint })
  }
  function where(node, offset) {
    if (node === el) return offset >= el.childNodes.length ? [Math.max(0, el.childNodes.length - 1), el.lastChild?.textContent.length ?? 0] : [offset, 0]
    let line = node
    while (line.parentNode !== el) line = line.parentNode
    const r = document.createRange()
    r.setStart(line, 0)
    r.setEnd(node, offset)
    return [[...el.childNodes].indexOf(line), r.toString().length]
  }
  function caret() {
    const s = getSelection()
    if (!s.rangeCount) return null
    const r = s.getRangeAt(0)
    if (!el.contains(r.startContainer) || !el.contains(r.endContainer)) return null
    return { a: where(r.startContainer, r.startOffset), b: where(r.endContainer, r.endOffset), wide: !r.collapsed }
  }
  function put([line, letter]) {
    const x = el.children[Math.min(line, el.children.length - 1)]
    if (!x) return
    if (document.activeElement !== el) el.focus({ preventScroll: true })
    const text = x.firstChild?.nodeType === 3 ? x.firstChild : null
    getSelection().collapse(text ?? x, text ? Math.min(letter, text.length) : 0)
    const box = x.getBoundingClientRect(), room = el.closest('.scroll')?.getBoundingClientRect()
    if (room && (box.top < room.top || box.bottom > room.bottom)) x.scrollIntoView({ block: 'nearest' })
  }
  const same = ([a, b], [c, d]) => a === c && b === d
  /** The lines without what is selected, and the cursor there. */
  function cut(lines, c) {
    const [[l1, c1], [l2, c2]] = [c.a, c.b]
    const joined = { ...lines[l1], s: lines[l1].s.slice(0, c1) + lines[l2].s.slice(c2) }
    return [...lines.slice(0, l1), joined, ...lines.slice(l2 + 1)]
  }
  function change(lines, at) {
    paint(lines, at)
    on.changed()
    marks()
  }
  /** A line that is only `---` ends the item there. The title is not cut from itself. */
  function pieces() {
    const lines = read()
    if (!lines.some((l, n) => n && l.s.trim() === '---')) return null
    const texts = [[]]
    lines.forEach((l, n) => { if (n && l.s.trim() === '---') texts.push([]); else texts.at(-1).push(l) })
    return texts.map((part) => part.length ? LINES.text(part) : '')
  }
  function marks() {
    const texts = pieces()
    if (texts) on.split(texts)
  }
  function paste(words) {
    const c = caret()
    if (!c) return
    const lines = cut(read(), c)
    const [l, n] = c.a
    const here = lines[l]
    const [first, ...rest] = words.replace(/\r\n?/g, '\n').replace(/\n+$/, '').split('\n')
    const tail = here.s.slice(n)
    const lead = here.s ? { s: first } : LINES.of(`\n${first}`)[1]
    const start = { ...here, ...(!here.s && here.k !== 't' ? { k: lead.k, lv: lead.lv } : {}), s: here.s.slice(0, n) + (here.k === 't' || !here.s ? lead.s.replace(/^#+ /, '') : first) }
    const more = rest.map((s) => LINES.of(`\n${s}`)[1])
    const all = [start, ...more]
    const end = [l + more.length, all.at(-1).s.length]
    all[all.length - 1] = { ...all.at(-1), s: all.at(-1).s + tail }
    change([...lines.slice(0, l), ...all, ...lines.slice(l + 1)], end)
  }
  function enter() {
    const c = caret()
    if (!c) return
    const lines = cut(read(), c)
    const [l, n] = c.a
    const here = lines[l]
    if (here.k === 'p' && !here.s) {
      lines[l] = here.lv ? { ...here, lv: here.lv - 1 } : { k: 'n', s: '' }
      return change(lines, [l, 0])
    }
    const next = { k: here.k === 'n' ? 'n' : 'p', lv: here.lv ?? 0, s: here.s.slice(n) }
    lines.splice(l, 1, { ...here, s: here.s.slice(0, n) }, next)
    change(lines, [l + 1, 0])
  }
  function erase(e, back) {
    const c = caret()
    if (!c) return
    const lines = read()
    if (c.wide) {
      if (c.a[0] === c.b[0]) return
      e.preventDefault()
      return change(cut(lines, c), c.a)
    }
    const [l, n] = c.a
    if (back && n === 0) {
      e.preventDefault()
      if (l === 0) return on.up()
      const at = [l - 1, lines[l - 1].s.length]
      lines.splice(l - 1, 2, { ...lines[l - 1], s: lines[l - 1].s + lines[l].s })
      change(lines, at)
    } else if (!back && n === lines[l].s.length) {
      e.preventDefault()
      if (l === lines.length - 1) return on.down()
      lines.splice(l, 2, { ...lines[l], s: lines[l].s + lines[l + 1].s })
      change(lines, [l, n])
    }
  }
  el.addEventListener('beforeinput', (e) => {
    const type = e.inputType
    if (type === 'historyUndo' || type === 'historyRedo') { e.preventDefault(); return on.undo(type === 'historyRedo') }
    if (e.isComposing) return
    if (type === 'insertParagraph' || type === 'insertLineBreak') { e.preventDefault(); enter() }
    else if (type.startsWith('delete')) erase(e, !type.includes('Forward') && type !== 'deleteByCut')
    else if (type.startsWith('format') || type === 'insertFromDrop') e.preventDefault()
    else if (type === 'insertText' || type === 'insertReplacementText') {
      const c = caret()
      if (type !== 'insertText' || !c?.wide || c.a[0] === c.b[0]) return
      e.preventDefault()
      const lines = cut(read(), c)
      const [l, n] = c.a
      lines[l] = { ...lines[l], s: lines[l].s.slice(0, n) + (e.data ?? '') + lines[l].s.slice(n) }
      change(lines, [l, n + (e.data ?? '').length])
    }
  })
  el.addEventListener('compositionstart', () => { const c = caret(); if (c?.wide && c.a[0] !== c.b[0]) paint(cut(read(), c), c.a) })
  const typed = () => {
    dress()
    const c = caret()
    const lines = read()
    const here = c && lines[c.a[0]]
    if (here?.k === 'n' && /^[-*•·] /.test(here.s)) { lines[c.a[0]] = { k: 'p', lv: 0, s: here.s.slice(2) }; return change(lines, [c.a[0], Math.max(0, c.a[1] - 2)]) }
    on.changed()
    marks()
  }
  el.addEventListener('input', (e) => { if (e.isComposing) on.changed(); else typed() })
  el.addEventListener('compositionend', () => setTimeout(() => { if (el.isConnected) typed() }))
  el.addEventListener('paste', (e) => { e.preventDefault(); paste(e.clipboardData.getData('text/plain')) })
  el.addEventListener('copy', copy)
  el.addEventListener('cut', (e) => { if (!copy(e)) return; const c = caret(); change(cut(read(), c), c.a) })
  function copy(e) {
    const c = caret()
    if (!c?.wide || c.a[0] === c.b[0]) return false
    const part = read().slice(c.a[0], c.b[0] + 1)
    part[part.length - 1] = { ...part.at(-1), s: part.at(-1).s.slice(0, c.b[1]) }
    part[0] = { ...part[0], k: 'n', s: part[0].s.slice(c.a[1]) }
    e.preventDefault()
    e.clipboardData.setData('text/plain', part.map((l) => l.k === 'p' ? `${'  '.repeat(l.lv)}- ${l.s}` : l.s).join('\n'))
    return true
  }
  el.addEventListener('blur', () => { free = false })
  el.addEventListener('keydown', (e) => {
    if (e.isComposing || e.keyCode === 229) return
    if (e.key === 'Escape') { free = true; return }
    const c = caret()
    if (e.key === 'Tab' && !free && c) {
      const lines = read()
      const on2 = lines.slice(c.a[0], c.b[0] + 1).filter((l) => l.k === 'p')
      if (!on2.length) return
      e.preventDefault()
      for (let n = c.a[0]; n <= c.b[0]; n++) if (lines[n].k === 'p') lines[n].lv = e.shiftKey ? Math.max(0, lines[n].lv - 1) : Math.min(3, lines[n].lv + 1, (lines[n - 1].k === 'p' ? lines[n - 1].lv : -1) + 1)
      return change(lines, c.a)
    }
    if (e.key !== 'Tab') free = false
    if (!c || c.wide || e.shiftKey || e.metaKey || e.ctrlKey || e.altKey) return
    const lines = read()
    if ((e.key === 'ArrowUp' || e.key === 'ArrowLeft') && same(c.a, [0, 0])) { if (on.beyond(-1)) e.preventDefault() }
    if ((e.key === 'ArrowDown' || e.key === 'ArrowRight') && same(c.a, [lines.length - 1, lines.at(-1).s.length])) { if (on.beyond(1)) e.preventDefault() }
  })
  return { el, read, paint, put, caret, pieces, text: () => LINES.text(read()), end: () => { const l = read(); return [l.length - 1, l.at(-1).s.length] } }
}

SCREENS.drafts = (() => {
/** `d` is what the plugin has, `views` the items on the screen by id, `m` the form (see MAKE). */
let O = null
/** An outline that came with the answer that led here. */
let arrival = null
const running = (job, kind) => job?.state === 'running' && (!kind || (job.kind ?? job.key?.split(':')[0]) === kind)

/** Changes go to the plugin in their order. What fails is told, and what was written stays. */
function queue(work) {
  const on = O
  return (on.wait = on.wait.then(async () => { if (on === O) return work() }).catch(async (e) => {
    if (on !== O) return
    sayError(e)
    await again()
  }))
}
async function again() {
  const on = O
  try { const d = await call('draft.get', { id: on.id }); if (on === O) take(d) } catch (e) { console.error(e) }
}
function changed(v) {
  v.dirty = true
  O.saved = 'waiting'
  drawSaved()
  clearTimeout(v.timer)
  v.timer = setTimeout(() => keep(v), 800)
}
/** Keeps an item again also when it failed before. What was changed elsewhere waits for the person. */
function keep(v) {
  if (!v.dirty || v.gone || v.trouble === 'elsewhere') return O.wait
  v.trouble = ''
  drawTrouble(v)
  const texts = v.words.pieces()
  return texts ? split(v, texts) : saveItem(v)
}
function saveItem(v, force = false) {
  clearTimeout(v.timer)
  if (!v.dirty || v.gone || v.splitting || (v.trouble && !force)) return O.wait
  const on = O
  return queue(async () => {
    if (!v.dirty || (v.trouble && !force)) return
    const text = v.words.text()
    v.dirty = false
    try {
      const d = await call('item.set', { draft: on.id, id: v.id, text, seen: v.rev, force })
      const mine = d.items.find((x) => x.id === v.id)
      if (mine) Object.assign(v, { rev: mine.rev, sent: mine.text })
      v.trouble = ''
      O.saved = [...O.views.values()].some((x) => x.dirty) ? 'waiting' : 'ok'
      take(d)
    } catch (e) {
      v.dirty = true
      O.saved = 'bad'
      const said = String(e?.message ?? e)
      v.trouble = said.includes('changed_elsewhere') ? 'elsewhere' : errorText(e)
      await again()
      drawTrouble(v)
      drawSaved()
    }
  })
}
function flush() {
  for (const v of O.views.values()) if (v.dirty && !v.splitting) keep(v)
  for (const [name, el] of Object.entries(O.fields)) if (el.dataset.dirty) keepField(name)
  return O.wait
}
/** Everything written is kept, or false: then the person is taken to what is not. */
async function allKept() {
  const on = O
  await flush()
  // Something may have been typed while it waited.
  if (on === O && [...on.views.values()].some((v) => v.dirty && !v.trouble && !v.gone)) await flush()
  if (on !== O) return false
  const v = [...on.views.values()].find((x) => x.dirty || x.gone)
  const el = v ? v.el : Object.values(on.fields).find((x) => x.dataset.dirty)
  if (!el) return true
  if (!v && !on.detail) { on.detail = true; drawDetail() }
  ;(v?.note.firstChild ? v.note : el).scrollIntoView({ block: 'center' })
  ;(v ? v.note.querySelector('button') ?? v.words.el : el).focus({ preventScroll: true })
  return false
}
/** Something done to the outline as a whole, after what is still being written has been kept. */
function run(work) {
  flush()
  O.held = true
  const on = O
  return queue(async () => { const d = await work(); if (d && on === O) take(d); return d }).finally(() => { on.held = false })
}

const add = (after, text = '') => run(async () => {
  const known = new Set(O.d.items.map((x) => x.id))
  const d = await call('item.add', { draft: O.id, after, text })
  take(d)
  const made = d.items.find((x) => !known.has(x.id))
  if (made) O.views.get(made.id)?.words.put([0, 0])
})
const at = (id) => O.d.items.findIndex((x) => x.id === id)
function merge(id, told) {
  const upper = O.d.items[at(id) - 1]
  if (!upper) return
  return run(async () => {
    if ([id, upper.id].some((x) => O.views.get(x)?.dirty)) return say(t('outline.save_first'), { error: true })
    const d = await call('item.merge', { draft: O.id, id })
    take(d)
    const one = d.items.find((x) => x.id === upper.id) ?? d.items[at(id)]
    if (one) O.views.get(one.id)?.words.put(LINES.spot(one.text, d.caret ?? one.text.length))
    if (told) say(t('outline.merged'), { act: [t('common.undo'), () => undo()], ms: 5000 })
  })
}
function remove(id) {
  const n = at(id)
  return run(async () => {
    take(await call('item.delete', { draft: O.id, id }))
    const next = O.d.items[Math.min(n, O.d.items.length - 1)]
    if (next) O.views.get(next.id)?.words.put([0, 0])
    say(t('outline.deleted'), { act: [t('common.undo'), () => undo()], ms: 5000 })
  })
}
function move(id, after, focus) {
  return run(async () => {
    take(await call('item.move', { draft: O.id, id, after }))
    const v = O.views.get(id)
    v?.el.scrollIntoView({ block: 'nearest' })
    if (focus) v?.el.querySelector('.menu-of').focus({ preventScroll: true })
  })
}
function split(v, texts) {
  clearTimeout(v.timer)
  if (v.splitting || v.trouble) return O.wait
  v.dirty = v.splitting = true
  const forced = v.forced
  v.forced = false
  return run(async () => {
    const n = at(v.id)
    try {
      const now = forced ? null : (await call('draft.get', { id: O.id })).items.find((x) => x.id === v.id)
      if (now && now.rev !== v.rev) throw new Error('error.changed_elsewhere')
      const d = await call('item.split', { draft: O.id, id: v.id, texts })
      Object.assign(v, { dirty: false, splitting: false, sent: null })
      O.saved = 'ok'
      take(d)
    } catch (e) {
      // The field keeps what was pasted, with the lines that part it.
      v.splitting = false
      v.trouble = String(e?.message ?? e).includes('changed_elsewhere') ? 'elsewhere' : errorText(e)
      O.saved = 'bad'
      drawTrouble(v)
      drawSaved()
      v.note.scrollIntoView({ block: 'nearest' })
      return
    }
    const last = O.d.items[Math.min(n + texts.length - 1, O.d.items.length - 1)]
    if (last) O.views.get(last.id)?.words.put([0, 0])
  })
}
const undo = (redo = false) => run(async () => {
  if (!(redo ? O.d.redo : O.d.undo)) return
  const d = await call(redo ? 'redo' : 'undo', { owner: `draft:${O.id}` })
  for (const [name, el] of Object.entries(O.fields)) if (d && !el.dataset.dirty) el.value = d[name]
  return d
})

function view(x) {
  const v = { id: x.id, rev: x.rev, sent: null, dirty: false, trouble: '', gone: false, timer: 0 }
  v.words = wordsField('', {
    changed: () => changed(v),
    split: (texts) => split(v, texts),
    up: () => { if (at(v.id) > 0) merge(v.id) },
    down: () => { const next = O.d.items[at(v.id) + 1]; if (next) merge(next.id) },
    beyond(way) { const to = O.views.get(O.d.items[at(v.id) + way]?.id); if (!to) return false; to.words.put(way < 0 ? to.words.end() : [0, 0]); return true },
    undo,
  })
  v.words.el.addEventListener('beforeinput', (e) => { if (O.held && e.cancelable) { e.preventDefault(); e.stopImmediatePropagation() } }, true)
  v.words.el.addEventListener('blur', () => { if (!v.trouble) saveItem(v) })
  v.no = h('span', { class: 'no num' })
  v.note = h('div', { class: 'told-item' })
  v.grip = icoBtn('grip', t('outline.drag'), (e) => { if (e.detail === 0) menu(e.currentTarget, moves(v)) }, { class: 'small grip', onpointerdown: (e) => drag(e, v) })
  v.plus = icoBtn('plus', t('outline.add_below'), () => add(v.id), { class: 'round' })
  v.el = h('div', { class: 'item', 'data-id': v.id }, v.no, h('div', { class: 'room' }, v.words.el, v.note),
    h('div', { class: 'acts' }, v.grip, icoBtn('more', t('common.menu'), (e) => menu(e.currentTarget, [
      { icon: 'plus', text: t('outline.add_below'), run: () => add(v.id) }, ...moves(v),
      at(v.id) > 0 && { icon: 'merge', text: t('outline.merge_up'), run: () => merge(v.id, true) },
      null, { icon: 'trash', text: t('common.delete'), danger: true, run: () => remove(v.id) }]), { class: 'small menu-of' })),
    h('div', { class: 'between' }, v.plus))
  return v
}
const moves = (v) => {
  const n = at(v.id)
  return [{ icon: 'arrowup', text: t('outline.up'), off: n === 0, run: () => move(v.id, O.d.items[n - 2]?.id ?? 0, true) },
    { icon: 'arrowdown', text: t('outline.down'), off: n === O.d.items.length - 1, run: () => move(v.id, O.d.items[n + 1].id, true) }]
}
function letGo(v) {
  v.el.remove()
  O.views.delete(v.id)
  O.saved = ''
  drawSaved()
}
function drawTrouble(v) {
  const said = v.trouble === 'elsewhere' || v.gone
  v.note.replaceChildren(...!v.trouble && !v.gone ? [] : [svg('warn'), h('span', {}, v.gone ? t('outline.gone') : said ? t('outline.elsewhere') : v.trouble),
    v.gone ? btn(t('outline.put_back'), () => { const text = v.words.text(); letGo(v); add(O.d.items.at(-1)?.id ?? 0, text) }, 'slim')
      : btn(t(said ? 'outline.keep_mine' : 'common.retry'), () => {
        v.trouble = ''
        drawTrouble(v)
        v.words.put(v.words.end())
        const texts = v.words.pieces()
        if (texts) { v.forced = said; split(v, texts) } else saveItem(v, said)
      }, 'slim'),
    said && btn(t(v.gone ? 'outline.let_go' : 'outline.show_other'), () => {
      if (v.gone) return letGo(v)
      Object.assign(v, { dirty: false, trouble: '', sent: null })
      drawTrouble(v)
      O.saved = ''
      again().then(() => v.words.put(v.words.end()))
    }, 'slim quiet')].filter(Boolean))
}
/** Puts the items on the screen in order. What the person is writing, and the cursor, stay. */
function drawItems() {
  const list = O.list
  const { items } = O.d
  const active = [...O.views.values()].find((v) => v.words.el === document.activeElement)
  const spot = active?.words.caret()
  for (const v of O.views.values()) {
    if (items.some((x) => x.id === v.id) || v.gone) continue
    if (v.dirty) { v.gone = true; drawTrouble(v) } else { v.el.remove(); O.views.delete(v.id) }
  }
  let place = list.firstChild
  let moved = false
  let line = null
  const lost = new Set([...O.views.values()].filter((v) => v.gone).map((v) => v.el))
  items.forEach((x, n) => {
    while (lost.has(place)) place = place.nextSibling
    if (!O.views.has(x.id)) O.views.set(x.id, view(x))
    const v = O.views.get(x.id)
    if (!v.dirty) {
      v.rev = x.rev
      if (v.sent !== x.text) {
        v.sent = x.text
        const had = v === active && v.words.caret()
        v.words.paint(LINES.of(x.text), had ? had.a : null)
      }
    }
    v.no.textContent = n + 1
    v.words.el.setAttribute('aria-label', t('outline.item', { n: n + 1 }))
    v.el.classList.toggle('over', !!x.over)
    if (x.over && !line) { line = O.cutline; if (place !== line) list.insertBefore(line, place); else place = place.nextSibling }
    if (v.el !== place) { list.insertBefore(v.el, place); moved ||= v === active } else place = place.nextSibling
  })
  if (!line) O.cutline.remove()
  while (place) { const next = place.nextSibling; if (!lost.has(place)) place.remove(); place = next }
  if (moved && spot) active.words.put(spot.a)
}
/** Dragging by the handle: a line shows where the item goes. */
function drag(e, v) {
  if (e.button !== 0) return
  const grip = e.currentTarget, from = e.clientY, scroll = byId('scroll')
  let target = null, moving = false, y = from, timer
  const clear = () => { for (const x of O.list.querySelectorAll('.drop-before, .drop-after')) x.classList.remove('drop-before', 'drop-after') }
  const aim = () => {
    clear()
    const items = O.d.items.map((x) => O.views.get(x.id)).filter(Boolean)
    const n = items.findIndex((x) => { const r = x.el.getBoundingClientRect(); return y < r.top + r.height / 2 })
    target = n < 0 ? items.length : n
    if (target < items.length) items[target].el.classList.add('drop-before')
    else items.at(-1).el.classList.add('drop-after')
  }
  const step = () => {
    const r = scroll.getBoundingClientRect()
    const by = y < r.top + 40 ? -10 : y > r.bottom - 40 ? 10 : 0
    if (by) { scroll.scrollBy({ top: by, behavior: 'instant' }); aim() }
  }
  const on = (ev) => {
    y = ev.clientY
    if (!moving && Math.abs(y - from) < 4) return
    if (!moving) { moving = true; v.el.classList.add('moving'); timer = setInterval(step, 16) }
    aim()
  }
  const over = (ev) => {
    clearInterval(timer)
    clear()
    v.el.classList.remove('moving')
    grip.removeEventListener('pointermove', on)
    grip.removeEventListener('pointerup', over)
    grip.removeEventListener('pointercancel', over)
    removeEventListener('keydown', esc, true)
    if (ev?.type !== 'pointerup') return
    if (!moving) return menu(grip, moves(v))
    const n = at(v.id)
    if (target === n || target === n + 1) return
    move(v.id, O.d.items[target - 1]?.id ?? 0)
  }
  const esc = (ev) => { if (ev.key === 'Escape') { ev.preventDefault(); over() } }
  try { grip.setPointerCapture(e.pointerId) } catch { /* the pointer is gone already */ }
  grip.addEventListener('pointermove', on)
  grip.addEventListener('pointerup', over)
  grip.addEventListener('pointercancel', over)
  addEventListener('keydown', esc, true)
}

const still = matchMedia('(prefers-reduced-motion: reduce)')
/** The letters come 1/6 of what is left at a time, at least 3, every 32 ms. A press or a key shows the rest at once. */
function pour() {
  const on = O
  const views = O.d.items.map((x) => ({ v: O.views.get(x.id), text: x.text, seen: -1 }))
  const total = views.reduce((n, x) => n + x.text.length, 0)
  let shown = 0
  const show = () => {
    let left = shown
    for (const x of views) {
      const n = Math.max(0, Math.min(x.text.length, left))
      left -= x.text.length
      if (n === x.seen) continue
      x.seen = n
      x.v.words.paint(LINES.of(x.text.slice(0, n)))
      x.v.el.classList.toggle('waiting', n === 0 && x.text.length > 0)
    }
  }
  const finish = () => {
    clearInterval(timer)
    removeEventListener('pointerdown', finish, true)
    removeEventListener('keydown', finish, true)
    if (on !== O) return
    shown = total
    show()
    for (const x of views) x.v.words.el.contentEditable = 'true'
    on.pouring = null
  }
  for (const x of views) x.v.words.el.contentEditable = 'false'
  const timer = setInterval(() => {
    if (on !== O) return finish()
    shown = Math.min(total, shown + Math.max(3, Math.ceil((total - shown) / 6)))
    if (shown >= total) finish()
    else show()
  }, 32)
  on.pouring = finish
  addEventListener('pointerdown', finish, true)
  addEventListener('keydown', finish, true)
  show()
}

const modeOf = (d) => running(d.job, 'outline') ? 'wait' : d.items.length ? 'items' : 'input'
/** Takes the draft as it is now. The screen is built anew only when it turns into another one. */
function take(d) {
  if (!d) return goTo('', true)
  O.d = d
  const mode = modeOf(d)
  if (O.pouring && mode === 'items') O.pouring()
  if (mode !== O.mode) return build(mode)
  if (mode === 'items') { drawItems(); drawAround(drawRest) }
}
function build(mode) {
  const had = O.mode
  O.mode = mode
  O.views = new Map()
  O.fields = {}
  O.asked = false
  if (mode === 'input') {
    if (!O.m || O.m.gone || had !== 'input') { O.m = MAKE.from(O.d, inputHost()); O.m.error = O.trouble }
    MAKE.page(O.m)
    return MAKE.focus(O.m)
  }
  if (mode === 'wait') { watch(O.d.job.key); Object.assign(O, { trouble: '', pour: true }) }
  drawAll()
  if (mode === 'items' && O.pour) {
    O.pour = false
    if (!still.matches) pour()
  }
}
const inputHost = () => ({
  draw: () => drawAround(() => MAKE.page(O.m)),
  way(w) { O.m.way = w; MAKE.page(O.m); MAKE.focus(O.m) },
  done: arrivedHere,
})
const arrivedHere = async (id, answer) => {
  O.trouble = ''
  O.pour = true
  O.mode = ''
  take(answer.draft ?? await call('draft.get', { id }))
}
function watch(key) {
  const on = O
  O.unwatch?.()
  O.unwatch = watchJob(key, async (job) => {
    if (on !== O) return
    if (job?.state === 'running') { on.d.job = job; return }
    on.unwatch = null
    on.stopping = false
    if (job?.state === 'failed') on.trouble = errorText(job.error || 'error.failed')
    await again()
    if (on === O && on.mode === 'input' && on.trouble) { on.m.error = on.trouble; MAKE.page(on.m) }
  })
}
async function stop() {
  if (O.stopping) return
  O.stopping = true
  drawAll()
  try { await call('job.stop', { key: O.d.job.key }); await again() } catch (e) { sayError(e) }
  if (O) O.stopping = false
}

function drawAll() {
  const wait = O.mode === 'wait'
  O.list = h('div', { class: 'items', id: 'items' })
  O.cutline = h('p', { class: 'cutline' }, t('outline.cutline'))
  O.fields = {}
  put('app', h('div', { class: 'screen outline' },
    h('div', { class: 'make-top', id: 'top' }),
    h('div', { class: 'scroll', id: 'scroll' }, h('div', { class: 'make', id: 'make' },
      h('div', { id: 'asked' }),
      h('section', { class: 'part first' }, h('header', { id: 'outline-head' }), O.list, h('div', { id: 'outline-foot' })),
      !wait && h('section', { class: 'part', id: 'themes' }),
      !wait && h('section', { class: 'part', id: 'amount' }),
      !wait && h('section', { class: 'part', id: 'pictures' }),
      !wait && h('section', { class: 'part', id: 'detail' }))),
    !wait && h('div', { class: 'dock', id: 'dock' })))
  if (wait) {
    const n = Math.min(100, Math.max(1, O.d.count || 8))
    O.list.append(...Array.from({ length: n }, (_, i) => h('div', { class: 'item waiting', 'aria-hidden': 'true' }, h('span', { class: 'no num' }, i + 1))))
  } else drawItems()
  drawRest()
}
function drawSaved() {
  const el = byId('saved')
  if (!el) return
  const bad = O.saved === 'bad'
  el.className = bad ? 'bad' : 'hint'
  el.textContent = O.saved === 'ok' ? t('outline.saved') : bad ? t('outline.not_saved') : ''
}
function drawRest() {
  const { d } = O
  put('top', btn([svg('back'), t('common.back')], () => goTo(''), 'quiet', { id: 'back' }), h('span', { class: 'gap' }), h('span', { id: 'saved', role: 'status' }),
    O.mode === 'items' && [icoBtn('undo', t('common.undo'), () => undo(), { id: 'undo', disabled: !d.undo }), icoBtn('redo', t('common.redo'), () => undo(true), { id: 'redo', disabled: !d.redo })])
  drawSaved()
  drawAsked()
  if (O.mode === 'wait') {
    put('outline-head', h('h2', {}, t('outline.title')), h('span', { class: 'gap' }), h('span', { class: 'hint waitline', role: 'status' }, spin(), t('outline.making')), btn([svg('stop'), t('common.stop')], stop, '', { id: 'stop', disabled: O.stopping }))
    return put('outline-foot')
  }
  put('outline-head', h('h2', {}, t('outline.title')), h('span', { class: 'gap' }), h('span', { class: 'hint' }, t('outline.cut_hint')))
  put('outline-foot', h('div', { class: 'foot-line' }, btn([svg('plus'), t('outline.add')], () => add(d.items.at(-1).id), 'quiet', { id: 'add-item' }), h('span', { class: 'gap' }), h('span', { class: 'hint num' }, t('outline.size', { slides: total(d), letters: d.letters }))))
  drawLook()
  drawDetail()
  drawDock()
}
const total = (d) => t('common.slides', { n: d.count })
function drawAsked() {
  const { d } = O
  if (O.asked) return byId('asked').firstElementChild?.matches('.again') ? null : openAsked()
  const [line] = (d.source || d.input.trim() || t('home.no_name')).split('\n')
  put('asked',
    O.trouble && h('p', { class: 'trouble', role: 'alert' }, svg('warn'), h('span', {}, O.trouble)),
    h('div', { class: 'asked' },
      h('button', { type: 'button', class: 'what line1', id: 'asked-text', title: line, disabled: O.mode === 'wait', onclick: openAsked }, line),
      h('span', { class: 'hint num' }, [d.split === 'mine' && d.way !== 'topic' ? t('make.split_mine') : total(d), t(`ratio.${MAKE.RATIO[d.ratio]}`), t(`lang.${d.lang}`)].join(' · ')),
      O.mode !== 'wait' && btn(t('make.again'), openAsked, 'quiet', { id: 'ask-again' })))
}
/** The topic opens again above its outline. */
function openAsked() {
  if (!O.asked) O.m = MAKE.from(O.d, {
    draw: () => drawAround(panel), loses: true, way(w) { O.m.way = w; panel(); MAKE.focus(O.m) },
    saved: (d) => { O.d = { ...O.d, ...d }; drawDock() },
    // The items go with a new outline, and what is written about the slides stays.
    before: async () => { await flush(); return !Object.values(O.fields).some((x) => x.dataset.dirty) || (allKept(), false) }, done: async (id, answer) => { O.asked = false; await arrivedHere(id, answer) },
  })
  O.asked = true
  panel()
  MAKE.focus(O.m)
}
function panel() {
  put('asked', h('div', { class: 'again' }, h('header', {}, h('h2', {}, t('make.again')), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), async () => {
    const on = O
    const shut = () => {
      if (on !== O) return
      O.asked = false
      drawAsked()
      byId('ask-again')?.focus()
    }
    if (await MAKE.leave(on.m, shut) !== false) shut()
  })), MAKE.form(O.m)))
}
/** A choice that is kept at once. It shows before the plugin has answered. */
function set(values) {
  O.d = { ...O.d, ...values }
  drawAround(drawLook)
  return queue(async () => {
    const save = async (rev) => call('draft.save', { id: O.id, rev, set: values })
    let d
    try { d = await save(O.d.rev) } catch (e) {
      if (!String(e?.message ?? e).includes('changed_elsewhere')) throw e
      d = await save((await call('draft.get', { id: O.id })).rev)
    }
    O.saved = 'ok'
    take(d)
  })
}
function drawLook() {
  const { d } = O
  const all = O.allThemes || START.themes.findIndex((x) => x.id === d.theme) >= 6
  put('themes', h('header', {}, h('h2', {}, t('outline.theme')), h('span', { class: 'gap' }),
    btn([svg('shuffle'), t('outline.any')], () => { const rest = START.themes.filter((x) => x.id !== d.theme); set({ theme: rest[Math.floor(Math.random() * rest.length)].id }) }, 'quiet', { id: 'any-theme' }),
    !all && btn(t('common.more'), () => { O.allThemes = true; drawAround(drawLook) }, 'quiet', { id: 'more-themes' })),
  h('div', { class: 'themes', role: 'group', 'aria-label': t('outline.theme') }, START.themes.slice(0, all ? 99 : 6).map((x) => themeCard(x, x.id === d.theme, () => set({ theme: x.id })))))
  put('amount', h('header', {}, h('h2', {}, t('outline.amount'))), segment(t('outline.amount'), START.amounts.map((x) => [x, t(`amount.${x}`)]), d.amount, (amount) => set({ amount }), { wide: true }), h('p', { class: 'hint below-seg' }, t(`outline.amount_${d.amount}`)))
  put('pictures', h('header', {}, h('h2', {}, t('outline.pictures'))), h('div', { class: 'picks', role: 'group', 'aria-label': t('outline.pictures') },
    [['ai', 'spark'], ['photo', 'search'], ['empty', 'image'], ['none', 'text']].map(([x, icon]) => h('button', { type: 'button', class: 'pick', id: `pictures-${x}`, 'aria-pressed': d.pictures === x, onclick: () => set({ pictures: x }) },
      svg(icon), h('span', {}, h('b', {}, t(`picture.${x}`)), h('span', { class: 'hint' }, t(`picture.${x}_desc`))), d.pictures === x && h('span', { class: 'on' }, svg('check', 14))))))
}
function keepField(name) {
  const el = O.fields[name], on = O
  clearTimeout(el.timer)
  return queue(async () => {
    const { value } = el
    if (!el.dataset.dirty) return
    try {
      const d = await call('draft.save', { id: on.id, rev: on.d.rev, set: { [name]: value } })
      if (el.value === value) delete el.dataset.dirty
      el.note.replaceChildren()
      if (![...on.views.values()].some((v) => v.dirty)) O.saved = 'ok'
      take(d)
    } catch (e) {
      O.saved = 'bad'
      el.note.replaceChildren(svg('warn'), h('span', {}, errorText(e)), btn(t('common.retry'), () => keepField(name), 'slim'))
      drawSaved()
    }
  })
}
function drawDetail() {
  const { d } = O
  const open = O.detail ??= !!(d.tone || d.audience || d.extra)
  const field = (name) => {
    const el = O.fields[name] ??= h('textarea', { class: 'field', id: `d-${name}`, rows: name === 'extra' ? 3 : 1, maxlength: name === 'extra' ? START.limits.extra : START.limits.tone, value: d[name], placeholder: t(`outline.${name}_hint`),
      oninput: (e) => { const x = e.target; x.dataset.dirty = '1'; clearTimeout(x.timer); x.timer = setTimeout(() => keepField(name), 800) }, onblur: (e) => { if (e.target.dataset.dirty) keepField(name) } })
    el.note ??= h('div', { class: 'told-item', role: 'alert' })
    if (!el.dataset.dirty && el !== document.activeElement && el.value !== d[name]) el.value = d[name]
    return h('div', { class: 'group' }, h('label', { class: 'label', for: `d-${name}` }, t(`outline.${name}`)), el, el.note)
  }
  put('detail', h('button', { type: 'button', class: 'btn quiet unfold', id: 'more-detail', 'aria-expanded': open, onclick: () => { O.detail = !open; drawAround(drawDetail) } }, svg(open ? 'down' : 'next'), t('outline.detail')),
    open && h('div', { class: 'detail' }, ['tone', 'audience', 'extra'].map(field)))
}
function drawDock() {
  if (!byId('dock')) return
  const { d } = O
  const making = d.step === 'making' && d.deck > 0
  const count = h('span', { class: 'num count' }, d.shown_count > d.count && h('s', { 'aria-label': t('outline.of_all', { n: d.shown_count }) }, comma(d.shown_count)), h('b', {}, total(d)))
  if (d.making) return put('dock', count, btn(t('outline.see_making'), () => goTo(`decks/${d.making}`), 'accent big', { id: 'see-deck' }))
  const empty = !d.items.some((x) => (O.views.get(x.id)?.dirty ? O.views.get(x.id).words.text() : x.text).replace(/[-\s]/g, ''))
  const mark = (which, icon) => O.busy === which ? spin() : icon && svg(icon)
  put('dock', count,
    START.model && btn([mark('ai', 'spark'), t(making ? 'outline.go_on' : 'outline.make')], () => make(true), 'accent big', { id: 'make-ai', disabled: empty || !!O.busy }),
    btn([mark('plain'), t('outline.make_plain')], () => make(false), START.model ? 'quiet big' : 'accent big', { id: 'make-plain', disabled: empty || !!O.busy }),
    d.step === 'done' && d.deck > 0 && btn(t('outline.see_deck'), () => goTo(`decks/${d.deck}`), 'quiet big', { id: 'see-deck' }),
    h('span', { class: 'hint why' }, empty ? t('outline.all_empty') : START.model ? t('make.sent') : t('make.no_model')))
}
async function make(ai) {
  if (O.busy) return
  const on = O
  O.busy = ai ? 'ai' : 'plain'
  drawAround(drawDock)
  try {
    if (await allKept()) {
      const old = O.d.step === 'making' ? O.d.deck : 0
      const { deck } = await call('make', { draft: O.id, ai, ...(old ? { again: old } : {}) })
      on.busy = null
      return goTo(`decks/${deck}`)
    }
    if (on === O) say(t('outline.save_first'), { error: true, ms: 7000 })
  } catch (e) {
    sayError(e)
    if (on === O) await again()
  }
  if (on !== O) return
  O.busy = null
  drawAround(drawDock)
}

return {
  /** The outline begun on another screen: its answer is taken here, and it comes in letter by letter. */
  arrived(id, answer) { arrival = { id, draft: answer.draft } },
  async open(id) {
    const mine = O = { id, d: null, mode: '', views: new Map(), fields: {}, wait: Promise.resolve(), saved: '', trouble: '', pour: arrival?.id === id }
    const given = arrival?.id === id ? arrival.draft : null
    arrival = null
    put('app', h('div', { class: 'screen' }, h('div', { class: 'make-top' }, btn([svg('back'), t('common.back')], () => goTo(''), 'quiet', { id: 'back' }))))
    try {
      const d = given ?? await call('draft.get', { id })
      if (mine === O) take(d)
    } catch (e) {
      if (mine !== O) return
      sayError(e)
      goTo('', true)
    }
  },
  /** In another language everything is drawn anew, once what is written has been kept. */
  async draw() {
    const on = O
    if (on.mode === 'items' && !await allKept()) return
    if (on !== O || !on.d) return
    const { mode } = O
    O.mode = ''
    build(mode)
  },
  async reload() {
    const on = O
    if (!on?.d) return
    const d = await call('draft.get', { id: on.id })
    await on.wait
    return () => {
      if (on !== O || O.held) return
      if (d.rev < O.d.rev) return
      if (O.mode === 'input' && modeOf(d) === 'input') { if (d.rev !== O.m.rev && !O.m.busy && document.activeElement !== O.m.area) { O.d = d; O.m = null; O.mode = ''; build('input') } return }
      take(d)
    }
  },
  async leave() {
    const on = O
    if (!on) return
    on.pouring?.()
    if ((on.asked || on.mode === 'input') && await MAKE.leave(on.m) === false) return false
    // What could not be kept is not thrown away with the screen.
    if (on.mode === 'items' && !on.dropped && !await allKept()) {
      say(t('outline.not_left'), { error: true, act: [t('outline.leave_anyway'), () => { on.dropped = true; goTo('') }], ms: 8000 })
      return false
    }
    on.unwatch?.()
    O = null
  },
  files(items) {
    if (O?.mode !== 'input' && !O?.asked) return say(t('home.no_files'))
    O.m.way = 'file'
    O.m.host.draw()
    MAKE.takeFiles(O.m, items)
  },
  key(e) {
    if (O?.mode !== 'items' || !(e.metaKey || e.ctrlKey) || e.key.toLowerCase() !== 'z' || e.target.matches?.('input, textarea')) return
    e.preventDefault()
    undo(e.shiftKey)
  },
}
})()
