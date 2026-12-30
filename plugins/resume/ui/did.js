// didBox({ list: [rich text], label, id?, one: a single text without bullets, plain: only the words and no frame, placeholder, tip, onchange(list), ai? })
// → { el, edit, get(), set(list), focus(), pick(n, word?), close() }. `ai`: { need(): why it cannot help yet or '', next({ mode, did, not }), rewrite({ text, ask }), many() }.

// ---------- rich text: <b> <i> <u> <a href=""> ----------
const safeLink = (url) => (/^(https?:\/\/|mailto:)\S+$/i.test(url.trim()) ? url.trim() : null)
const escapeText = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
const sameLook = (a, b) => a.b === b.b && a.i === b.i && a.u === b.u && a.href === b.href
/** Reads the words and their look out of a node. `onbreak` hears about every line that ends inside it. */
function spansOf(node, onbreak = () => {}, look = { b: false, i: false, u: false, href: null }, out = []) {
  for (const n of node.childNodes) {
    if (n.nodeType === 3) {
      const text = n.data.replace(/[\s\u200b]+/g, ' ')
      const last = out.at(-1)
      if (!text) continue
      if (last && sameLook(last, look)) last.text += text
      else out.push({ ...look, text })
    } else if (n.nodeType === 1 && !n.matches('style, script, title, meta')) {
      const tag = n.tagName
      const normal = /^(normal|[1-4]00)$/.test(n.style?.fontWeight)
      const next = {
        b: look.b || (/^(B|STRONG)$/.test(tag) && !normal), i: look.i || /^(I|EM)$/.test(tag), u: look.u || (tag === 'U'),
        href: (tag === 'A' && safeLink(n.getAttribute('href') ?? '')) || look.href,
      }
      const block = /^(P|DIV|LI|UL|OL|H[1-6]|TR|TABLE|BLOCKQUOTE|SECTION|ARTICLE)$/.test(tag)
      if (tag === 'BR' || block) onbreak(out)
      if (tag !== 'BR') spansOf(n, onbreak, next, out)
      if (block) onbreak(out)
    }
  }
  return out
}
function writeSpans(spans) {
  let open = true
  const kept = []
  for (const s of spans) {
    const text = open ? s.text.replace(/^ +/, '') : s.text
    if (!text) continue
    open = text.endsWith(' ')
    kept.push({ ...s, text })
  }
  while (kept.length) {
    const last = kept.at(-1)
    last.text = last.text.replace(/ +$/, '')
    if (last.text) break
    kept.pop()
  }
  return kept.map((s) => {
    let x = escapeText(s.text)
    if (s.u) x = `<u>${x}</u>`
    if (s.i) x = `<i>${x}</i>`
    if (s.b) x = `<b>${x}</b>`
    return s.href ? `<a href="${escapeText(s.href).replace(/"/g, '&quot;')}">${x}</a>` : x
  }).join('')
}
const parseRich = (html) => new DOMParser().parseFromString(`<body>${html}</body>`, 'text/html').body
const cleanRich = (html) => writeSpans(spansOf(parseRich(html)))
const plainOf = (html) => spansOf(parseRich(html ?? '')).map((s) => s.text).join('')
const richOf = (text) => cleanRich(escapeText(text))
/** Nodes for words that came from elsewhere. Only the known tags are made. `marks` paints the blanks. */
function richNodes(html, marks = false) {
  return spansOf(parseRich(html)).map((s) => {
    let nodes = marks ? s.text.split(/(\[__\])/).filter(Boolean).map((x) => (x === '[__]' ? h('span', { class: 'blank' }, x) : document.createTextNode(x))) : [document.createTextNode(s.text)]
    for (const [k, tag] of [['u', 'u'], ['i', 'i'], ['b', 'b']]) if (s[k]) nodes = [h(tag, {}, nodes)]
    return s.href ? h('a', { href: s.href }, nodes) : nodes
  }).flat()
}
const BULLET = /^\s*(?:[•·]\s*|[-*]\s+)/
/** What was pasted, a line for each sentence. Only the known tags stay. */
function pastedLines(data) {
  const html = data.getData('text/html')
  const lines = []
  if (html) {
    const cut = (out) => { if (out.length) lines.push(out.splice(0)) }
    const rest = spansOf(parseRich(html), cut)
    cut(rest)
  }
  const rich = lines.map((spans) => { if (spans[0]) spans[0].text = spans[0].text.replace(BULLET, ''); return writeSpans(spans) }).filter(Boolean)
  return rich.length ? rich : data.getData('text/plain').split(/\r?\n/).map((l) => richOf(l.replace(BULLET, ''))).filter(Boolean)
}

// ---------- words painted without touching the page ----------
const painted = { blank: new Map(), held: new Map() }
function paint(name, owner, ranges) {
  if (!globalThis.CSS?.highlights) return
  painted[name].set(owner, ranges)
  if (!owner.isConnected && !ranges.length) painted[name].delete(owner)
  CSS.highlights.set(name, new Highlight(...[...painted[name].values()].flat()))
}
function rangesOf(root, find) {
  const out = []
  const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
  for (let n; (n = walk.nextNode());) for (let at = n.data.indexOf(find); at >= 0; at = n.data.indexOf(find, at + 1)) {
    const r = document.createRange()
    r.setStart(n, at)
    r.setEnd(n, at + find.length)
    out.push(r)
  }
  return out
}

// ---------- the box ----------
function didBox({ list = [], label = '', id = null, one = false, plain = false, placeholder = '', tip = '', onchange = () => {}, ai = null } = {}) {
  const edit = h('ul', { class: 'did-e', contenteditable: 'true', role: 'textbox', 'aria-multiline': String(!one), 'aria-label': label, spellcheck: 'false', id })
  const under = h('div')
  const foot = h('div', { class: 'did-foot' })
  const el = h('div', { class: 'did' + (one ? ' one' : '') + (plain ? ' plain' : '') }, edit, placeholder && h('div', { class: 'did-ph', 'aria-hidden': 'true' }, placeholder), !plain && under, !plain && foot)
  let composing = false

  const line = (html = '') => { const li = h('li', {}, richNodes(html)); if (!li.firstChild) li.append(h('br')); return li }
  const items = () => [...edit.children]
  const htmlOf = (li) => writeSpans(spansOf(li))
  const all = () => items().map(htmlOf)
  const get = () => all().filter(Boolean)
  const isEmpty = (li) => !li.textContent.replace(/\u200b/g, '')
  function fill(lines) { edit.replaceChildren(...(lines.length ? lines : ['']).map((x) => line(x))); look() }
  function look() {
    // The placeholder stands outside the editable part: WebKit loses the caret after the first letter next to generated words.
    el.classList.toggle('none', items().length === 1 && isEmpty(edit.firstChild) && !composing)
    paint('blank', edit, rangesOf(edit, '[__]'))
  }

  // ---------- where the caret is: [sentence, letters before it] ----------
  const liOf = (node) => { let n = node; while (n && n.parentNode !== edit) n = n.parentNode; return n }
  function spot(node, off) {
    if (node === edit) { const li = items()[Math.min(off, items().length - 1)]; return [items().indexOf(li), off >= items().length ? li.textContent.length : 0] }
    const li = liOf(node)
    if (!li) return null
    const r = document.createRange()
    r.setStart(li, 0)
    r.setEnd(node, off)
    return [items().indexOf(li), r.toString().length]
  }
  function picked() {
    const s = getSelection()
    if (!s.rangeCount || !edit.contains(s.anchorNode)) return null
    const r = s.getRangeAt(0)
    const [a, b] = [spot(r.startContainer, r.startOffset), spot(r.endContainer, r.endOffset)]
    return a && b && { a, b, same: r.collapsed }
  }
  function point([n, off]) {
    const li = items()[Math.min(Math.max(n, 0), items().length - 1)]
    const walk = document.createTreeWalker(li, NodeFilter.SHOW_TEXT)
    let left = off, node, last = null
    while ((node = walk.nextNode())) { if (left <= node.length) return [node, left]; left -= node.length; last = node }
    return last ? [last, last.length] : [li, 0]
  }
  function select(a, b = a) {
    const r = document.createRange()
    r.setStart(...point(a))
    r.setEnd(...point(b))
    edit.focus({ preventScroll: true })
    const s = getSelection()
    s.removeAllRanges()
    s.addRange(r)
    liOf(r.startContainer)?.scrollIntoView({ block: 'nearest' })
  }

  // ---------- taking back, kept here because the lines are split and joined by hand ----------
  const past = []
  let ahead = []
  let lastAt = 0
  const now = () => ({ lines: all(), at: picked()?.b ?? [0, 0] })
  let current = null
  function remember(typing) {
    const next = now()
    if (current && JSON.stringify(current.lines) === JSON.stringify(next.lines)) { current.at = next.at; return }
    if (current && !(typing && Date.now() - lastAt < 700 && past.length)) { past.push(current); if (past.length > 100) past.shift() }
    lastAt = typing ? Date.now() : 0
    ahead = []
    current = next
  }
  function travel(from, to) {
    const next = from.pop()
    if (!next) return
    to.push(current)
    current = next
    fill(next.lines)
    select(next.at)
    lastAt = 0
    told()
  }

  function told() { look(); drawFoot(); onchange(get()) }
  function changed(typing = false) {
    if (!edit.firstElementChild) edit.append(line())
    for (const n of [...edit.childNodes]) if (n.nodeName !== 'LI') { const li = line(); li.replaceChildren(n.cloneNode(true)); n.replaceWith(li) }
    remember(typing)
    told()
  }
  /** Takes the picked words out. The sentences at both ends become one. */
  function cut() {
    const p = picked()
    if (!p || p.same) return p?.a
    const r = document.createRange()
    r.setStart(...point(p.a))
    r.setEnd(...point(p.b))
    r.deleteContents()
    if (p.a[0] !== p.b[0]) join(p.a[0])
    const li = items()[p.a[0]]
    if (isEmpty(li)) li.replaceChildren(h('br'))
    select(p.a)
    return p.a
  }
  /** Joins the sentence after `n` to it. */
  function join(n) {
    const [a, b] = [items()[n], items()[n + 1]]
    if (!a || !b) return
    const at = isEmpty(a) ? 0 : a.textContent.length
    if (isEmpty(a)) a.replaceChildren()
    if (!isEmpty(b)) a.append(...b.childNodes)
    b.remove()
    if (!a.firstChild) a.append(h('br'))
    a.normalize()
    select([n, at])
  }
  /** Puts lines where the caret is. The first goes on with the sentence, the last takes what followed. */
  function insert(lines) {
    const at = cut() ?? [items().length - 1, items().at(-1).textContent.length]
    if (!lines.length) return
    const li = items()[at[0]]
    const r = document.createRange()
    r.setStart(...point(at))
    r.setEnd(li, li.childNodes.length)
    const rest = r.extractContents()
    li.querySelectorAll('br').forEach((b) => b.remove())
    if (one) lines = [lines.join(' ')]
    li.append(...richNodes(lines[0]))
    let last = li
    for (const x of lines.slice(1)) { const next = line(x); last.after(next); last = next }
    const end = [items().indexOf(last), last.textContent.length]
    last.append(rest)
    last.normalize()
    select(end)
  }

  edit.addEventListener('beforeinput', (e) => {
    if (e.isComposing || e.inputType === 'insertCompositionText') return
    const p = picked()
    const type = e.inputType
    if (type === 'historyUndo') { e.preventDefault(); return travel(past, ahead) }
    if (type === 'historyRedo') { e.preventDefault(); return travel(ahead, past) }
    if (!p) return
    if (type === 'insertParagraph' || type === 'insertLineBreak') {
      e.preventDefault()
      if (one) return
      const [n, off] = cut()
      const li = items()[n]
      const r = document.createRange()
      r.setStart(...point([n, off]))
      r.setEnd(li, li.childNodes.length)
      const next = line()
      const rest = r.extractContents()
      if (rest.textContent) next.replaceChildren(rest)
      if (isEmpty(li)) li.replaceChildren(h('br'))
      li.after(next)
      select([n + 1, 0])
      return changed()
    }
    if (type.startsWith('format')) {
      if (!/^format(Bold|Italic|Underline)$/.test(type)) e.preventDefault()
      return
    }
    if (type.startsWith('delete')) {
      if (!p.same) { if (p.a[0] !== p.b[0]) { e.preventDefault(); cut(); changed() } return }
      const [n, off] = p.a
      if (type.endsWith('Backward') && off === 0) { e.preventDefault(); if (n > 0) { join(n - 1); changed() } }
      if (type.endsWith('Forward') && off === items()[n].textContent.length) { e.preventDefault(); if (n + 1 < items().length) { join(n); changed() } }
      return
    }
    if (type === 'insertText' && p.a[0] !== p.b[0]) { e.preventDefault(); insert([escapeText(e.data ?? '')]); changed(true) }
    if (type === 'insertFromDrop') e.preventDefault()
  })
  edit.addEventListener('input', (e) => { if (!e.isComposing) changed(true); else { look(); onchange(get()) } })
  edit.addEventListener('compositionstart', () => { composing = true; const p = picked(); if (p && p.a[0] !== p.b[0]) cut(); look() })
  edit.addEventListener('compositionend', () => { composing = false; changed(true) })
  edit.addEventListener('paste', (e) => { e.preventDefault(); insert(pastedLines(e.clipboardData)); changed() })
  edit.addEventListener('click', (e) => { if (e.target.closest('a')) e.preventDefault() })
  edit.addEventListener('keydown', (e) => {
    const cmd = (e.metaKey || e.ctrlKey) && !e.altKey
    const key = e.key.toLowerCase()
    if (cmd && key === 'z') { e.preventDefault(); e.shiftKey ? travel(ahead, past) : travel(past, ahead) }
    if (cmd && key === 'y') { e.preventDefault(); travel(ahead, past) }
    if (cmd && { b: 1, i: 1, u: 1 }[key]) { e.preventDefault(); format({ b: 'bold', i: 'italic', u: 'underline' }[key]) }
  })
  function format(command, value = null) {
    document.execCommand('styleWithCSS', false, false)
    document.execCommand(command, false, value)
    changed()
  }

  // ---------- the bar over picked words ----------
  let bar = null
  function hideBar() { bar?.remove(); bar = null; paint('held', edit, []) }
  function placeBar() {
    const p = picked()
    if (!edit.isConnected) { document.removeEventListener('selectionchange', onselect); return hideBar() }
    if (bar?.contains(document.activeElement)) return
    drawFoot()
    if (!p || p.same || composing || document.activeElement !== edit || String(getSelection()) === '[__]') return hideBar()
    const r = getSelection().getRangeAt(0).getBoundingClientRect()
    if (!bar) {
      const hold = { onpointerdown: (e) => e.preventDefault() }
      const face = (icon, name, command) => icoBtn(icon, t('ui.fmt.' + name), () => { format(command); mark() }, { ...hold, 'data-c': command })
      bar = h('div', { class: 'fmt', role: 'toolbar', 'aria-label': t('ui.fmt.bar') }, face('bold', 'bold', 'bold'), face('italic', 'italic', 'italic'), face('under', 'under', 'underline'),
        icoBtn('chain', t('ui.fmt.link'), linkInput, { ...hold, 'data-c': 'link' }), ai && !ai.need() && h('button', { class: 'btn', type: 'button', ...hold, onclick: openRewrite }, svg('spark', 14), t('ui.ai.rewrite')))
      byId('layer').append(bar)
    }
    mark()
    bar.style.left = `${Math.min(innerWidth - bar.offsetWidth - 8, Math.max(8, r.left + r.width / 2 - bar.offsetWidth / 2))}px`
    bar.style.top = `${r.top - bar.offsetHeight - 8 > 4 ? r.top - bar.offsetHeight - 8 : r.bottom + 8}px`
  }
  const linkAt = () => { const n = getSelection().anchorNode; return (n?.nodeType === 1 ? n : n?.parentElement)?.closest('a') ?? null }
  function mark() {
    for (const b of bar?.querySelectorAll('[data-c]') ?? []) b.setAttribute('aria-pressed', String(b.dataset.c === 'link' ? !!linkAt() : document.queryCommandState(b.dataset.c)))
  }
  function linkInput() {
    const p = picked()
    paint('held', edit, [getSelection().getRangeAt(0).cloneRange()])
    const field = h('input', { class: 'in', value: linkAt()?.getAttribute('href') ?? '', placeholder: 'https://', 'aria-label': t('ui.fmt.link') })
    const done = (set) => {
      const typed = field.value.trim()
      hideBar()
      select(p.a, p.b)
      if (!set) return
      const url = safeLink(typed) ?? (typed && !/\s/.test(typed) ? safeLink(/^[^/]+@[^/]+$/.test(typed) ? `mailto:${typed}` : `https://${typed}`) : null)
      if (typed && !url) return say(t('ui.fmt.bad_link'), { error: true })
      format(url ? 'createLink' : 'unlink', url)
    }
    field.addEventListener('keydown', (e) => {
      if (e.isComposing) return
      if (e.key === 'Enter') { e.preventDefault(); done(true) }
      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); done(false) }
    })
    bar.replaceChildren(field, icoBtn('ok', t('ui.fmt.set_link'), () => done(true)), icoBtn('x', t('ui.cancel'), () => done(false)))
    field.focus()
    field.select()
  }
  let selecting
  const onselect = () => { clearTimeout(selecting); selecting = setTimeout(placeBar, 120) }
  document.addEventListener('selectionchange', onselect)
  edit.addEventListener('blur', () => setTimeout(() => { if (bar && !bar.contains(document.activeElement)) hideBar() }))

  // ---------- what the model offers ----------
  let job = null // { mode, state: 'busy' | 'ready' | 'failed', text, was: the sentence it goes in place of, turn }
  let turns = 0
  const refused = []
  const lastLine = () => items().findLast((li) => !isEmpty(li)) ?? null
  /** A short last sentence is one that is not finished yet. */
  const unfinished = () => {
    const words = lastLine()?.textContent.trim() ?? ''
    if (!words) return false
    return /[\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af]/.test(words) ? [...words].length < 20 : words.split(/\s+/).length < 4
  }
  async function next(mode) {
    if (job?.state === 'ready') refused.push(job.text)
    const li = mode === 'finish' ? lastLine() : null
    const mine = { mode, state: 'busy', was: li && htmlOf(li), turn: ++turns }
    job = mine
    drawJob()
    const r = await ai.next({ mode, did: get(), not: refused.slice(-8) }).catch((e) => ({ ok: false, why: errorText(e) }))
    if (job !== mine) return
    job = r?.ok && r.text ? { ...mine, state: 'ready', text: r.text } : { ...mine, state: 'failed', why: r?.why }
    drawJob()
  }
  const isLost = () => job?.was != null && !all().includes(job.was)
  function take() {
    const n = job.was != null ? all().lastIndexOf(job.was) : -1
    if (isLost()) return drawJob()
    const li = line(job.text)
    const empty = items().at(-1)
    if (n >= 0) items()[n].replaceWith(li)
    else if (isEmpty(empty)) empty.replaceWith(li)
    else edit.append(li)
    job = null
    drawJob()
    select([items().indexOf(li), li.textContent.length])
    changed()
    pickBlank(li)
  }
  function pickBlank(li) {
    const at = li.textContent.indexOf('[__]')
    if (at >= 0) select([items().indexOf(li), at], [items().indexOf(li), at + 4])
  }
  function drop() { if (job?.text) refused.push(job.text); job = null; drawJob(); edit.focus() }

  function openRewrite() {
    const p = picked()
    const li = p && items()[p.a[0]]
    if (!li || isEmpty(li)) return
    hideBar()
    items().forEach((x) => x.classList.toggle('src', x === li))
    const words = h('textarea', { class: 'in', rows: '1', placeholder: t('ui.ai.ask_ph'), 'aria-label': t('ui.ai.ask') })
    job = { mode: 'rewrite', state: 'ask', was: htmlOf(li), words, turn: ++turns }
    words.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing && e.keyCode !== 229) { e.preventDefault(); rewrite() } })
    words.addEventListener('input', () => { words.style.height = '38px'; words.style.height = `${Math.min(110, words.scrollHeight + 2)}px` })
    drawJob()
    words.focus()
  }
  async function rewrite() {
    const mine = (job = { ...job, state: 'busy', list: null, turn: ++turns })
    drawJob()
    const r = await ai.rewrite({ text: mine.was, ask: mine.words.value.trim() }).catch((e) => ({ ok: false, why: errorText(e) }))
    if (job !== mine) return
    job = r?.ok && r.list?.length ? { ...mine, state: 'ready', list: r.list } : { ...mine, state: 'failed', why: r?.why }
    drawJob()
  }
  function swap(text) {
    const n = all().indexOf(job.was)
    if (n < 0) return drawJob()
    const li = line(text)
    items()[n].replaceWith(li)
    job = null
    drawJob()
    select([n, li.textContent.length])
    changed()
    pickBlank(li)
  }
  function stop() {
    if (job?.mode === 'rewrite') { job = { ...job, state: 'ask' }; drawJob(); return job.words.focus() }
    job = null
    drawJob()
  }

  let shown = ''
  function drawJob() {
    if (plain) return
    if (job?.mode !== 'rewrite') items().forEach((x) => x.classList.remove('src'))
    if (!job) under.replaceChildren()
    else if (job.mode === 'rewrite') {
      const lost = isLost()
      const typing = document.activeElement === job.words
      under.replaceChildren(h('div', { class: 'again' }, h('div', { class: 'old' }, richNodes(job.was)),
        h('div', { class: 'row' }, job.words, job.state === 'busy' ? btn(t('ui.stop'), stop) : btn('', rewrite, 'main', { 'aria-label': t('ui.ai.rewrite') })),
        lost ? h('div', { class: 'hint' }, t('ui.ai.lost')) : job.list?.map((x) => h('div', { class: 'alt' }, h('span', {}, richNodes(x, true)), btn(t('ui.ai.use'), () => swap(x), 'small'))),
        job.state === 'busy' && h('div', { class: 'busy' }, spin(), t('ui.ai.rewriting')),
        job.state === 'failed' && h('div', { class: 'fail-line' }, job.why ?? t('ui.ai.failed'), btn(t('ui.ai.retry'), rewrite, 'small')),
        h('div', {}, btn(t('ui.ai.refuse'), drop, 'small'))))
      under.querySelector('.row .main')?.append(svg('send', 16))
      if (typing) job.words.focus()
    } else {
      const lost = isLost()
      under.replaceChildren(...(job.state === 'ready' ? [h('div', { class: 'tip-ai' + (lost ? ' lost' : ''), 'aria-live': 'polite' }, lost ? t('ui.ai.lost') : richNodes(job.text, true))] : []))
    }
    shown = ''
    drawFoot()
    if (job) under.firstChild?.scrollIntoView({ block: 'nearest' })
  }
  function drawFoot() {
    if (plain) return
    if (job?.mode === 'finish' && job.state === 'ready' && under.firstChild?.classList.contains('lost') !== isLost()) return drawJob()
    const need = ai?.need() ?? ''
    const sel = picked()
    const again = ai && !need && sel && !sel.same && !job
    const mode = again ? 'rewrite' : !one && unfinished() ? 'finish' : 'write'
    const state = JSON.stringify([need, mode, job?.state, job?.turn, job?.mode, job?.why, isLost(), items().length])
    if (state === shown) return
    shown = state
    const held = foot.contains(document.activeElement) ? document.activeElement.id : ''
    const hint = h('span', { class: 't' }, svg('bulb', 14), h('span', {}, tip))
    if (!ai) return foot.replaceChildren(...(tip ? [hint] : []))
    const more = (e) => menu(e.currentTarget, [
      { label: t('ui.ai.blanks'), note: t('ui.ai.blanks_note'), on: () => next('blanks') },
      ai.many && { label: t('ui.ai.many'), note: t('ui.ai.many_note'), on: () => ai.many({ add: (lines) => { if (lines.length) addLines(lines) } }) },
    ].filter(Boolean))
    const keep = { onpointerdown: (e) => { if (again) e.preventDefault() } }
    const pill = (text, on) => h('span', { class: 'pill' + (need ? ' off' : '') }, h('button', { id: 'ai-next', type: 'button', disabled: !!need, onclick: on, ...keep }, svg('spark', 15), text),
      !need && h('button', { id: 'ai-menu', type: 'button', 'aria-label': t('ui.ai.more'), title: t('ui.ai.more'), 'aria-haspopup': 'menu', onclick: more }, svg('down', 14)))
    let parts
    if (job && job.mode !== 'rewrite' && job.state === 'busy') parts = [h('span', { class: 't busy' }, spin(), t('ui.ai.writing')), btn(t('ui.stop'), stop, '', { id: 'ai-stop' })]
    else if (job && job.mode !== 'rewrite' && job.state === 'failed') parts = [h('span', { class: 't fail' }, svg('warn', 14), h('span', {}, job.why ?? t('ui.ai.failed'))), btn(t('ui.close'), stop), btn(t('ui.ai.retry'), () => next(job.mode), '', { id: 'ai-retry' })]
    else if (job && job.mode !== 'rewrite') parts = [hint, !isLost() && btn(t('ui.ai.take'), take, '', { id: 'ai-take' }), btn(t('ui.ai.drop'), drop, '', { id: 'ai-drop' }), pill(t('ui.ai.again'), () => next(job.mode))]
    else parts = [hint, job ? null : pill(need || t(`ui.ai.${mode}`), again ? openRewrite : () => next(mode))]
    foot.replaceChildren(...parts.filter(Boolean))
    if (held) byId(held)?.focus()
  }
  function addLines(lines) {
    if (isEmpty(items().at(-1))) items().at(-1).remove()
    edit.append(...lines.map((x) => line(x)))
    select([items().length - 1, items().at(-1).textContent.length])
    changed()
  }

  function set(lines) { fill(lines); past.length = 0; ahead = []; current = now(); drawJob() }
  /** Selects the `at`th sentence that has words, or the first `word` in it. */
  function pick(at, word) {
    const li = items().filter((x) => !isEmpty(x))[at]
    if (!li) return edit.focus()
    const n = items().indexOf(li)
    const from = word ? li.textContent.toLowerCase().indexOf(word.toLowerCase()) : -1
    select([n, Math.max(0, from)], [n, from >= 0 ? from + word.length : li.textContent.length])
  }
  set(list)
  return { el, edit, get, set, pick, replace: (lines) => { fill(lines); changed() }, refresh: () => { shown = ''; drawFoot() }, focus: () => { const n = items().length - 1; select([n, items()[n].textContent.length]) }, close: () => { document.removeEventListener('selectionchange', onselect); hideBar(); paint('blank', edit, []) } }
}
