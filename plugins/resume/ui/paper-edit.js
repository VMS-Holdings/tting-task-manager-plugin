// Writing on the paper itself, and moving its sections and entries by hand.
const NEED = { experience: ['company'], projects: ['title'], education: ['degree'], certifications: ['name'], coursework: ['name'], involvement: ['role', 'org'], awards: ['name', 'issuer'], publications: ['type', 'title'], skills: ['text'], references: ['name', 'email', 'relation'], military: ['rank', 'branch'], agents: ['name'] }
/** Written as one block of text that wraps. The others stay on one line. */
const LONG = ['did', 'about', 'text']
const HOLD = '…'
const kindOf = (part) => part.split('/')[0]
const entryOf = (part) => section(kindOf(part))?.entries.find((e) => String(e.id) === part.split('/')[1])
const spotKey = (s) => [s.part, s.field, s.n ?? ''].join('|')
const richFrom = (node) => writeSpans(spansOf(node))
const FONT_FILES = { serif: 'SourceSerif4', sans: 'SourceSans3', classic: 'Tinos', round: 'Carlito', hand: 'ComicNeue', typewriter: 'CourierPrime', mono: 'RobotoMono' }
/** The faces of one chosen font, in the order the paper tries them. */
function familyOf(font, style = 'Regular') {
  const own = { ko: 'KR', ja: 'JP', 'zh-Hans': 'SC' }[O.doc.about.lang] ?? 'KR'
  const kin = ['serif', 'classic'].includes(font) ? 'NotoSerif' : 'NotoSans'
  loadFace(`${FONT_FILES[font]}-${style}`)
  return [`paper-${FONT_FILES[font]}-${style}`, ...[own, 'KR', 'JP', 'SC'].map((l) => `paper-${kin}${l}`)].join(',')
}

const Edit = {
  now: null,
  step: 0,
  composing: null,

  /** Resolves when no letter is being composed: a new paper then would cut it in half. */
  async calm() { while (this.composing) await this.composing.done },

  draft() {
    const e = this.now
    if (!e || e.field === 'title') return {}
    // An empty place has no spot on the paper, and the pen needs one to stand on.
    const body = spare(e.body)
    if (e.blank()) e.write(body, HOLD)
    return { draft: { part: e.part, body } }
  },

  async open(spot, { select = null, at = null } = {}) {
    if (this.now && spotKey(this.now) === spotKey(spot)) return
    if (!(await this.close())) return
    spot = Fin.paper?.spots.find((s) => spotKey(s) === spotKey(spot))
    if (!spot || !Fin.on) return
    const e = penAt(spot)
    if (!e) return
    this.now = e
    this.step++
    if (e.pick) return e.pick()
    this.build(e, select, at)
  },

  build(e, select, at) {
    const el = h('div', { class: 'f-pen' + (e.caps ? ' f-caps' : ''), role: 'textbox', contenteditable: 'true', 'data-field': e.field, 'aria-label': fieldName(e), 'data-placeholder': fieldName(e), spellcheck: 'false' })
    e.el = el
    this.fill(e)
    el.addEventListener('compositionstart', () => { let end; const done = new Promise((r) => { end = r }); this.composing = { done, end } })
    el.addEventListener('compositionend', () => this.rest())
    el.addEventListener('input', () => this.typed())
    el.addEventListener('keydown', (ev) => this.key(ev))
    el.addEventListener('beforeinput', (ev) => { if (!e.rich && ev.inputType.startsWith('format')) ev.preventDefault() })
    el.addEventListener('paste', (ev) => this.paste(ev))
    el.addEventListener('drop', (ev) => ev.preventDefault())
    el.addEventListener('blur', () => {
      this.rest()
      // Going to another window is not leaving the text.
      setTimeout(() => { if (this.now === e && !e.asking && document.activeElement !== el && document.hasFocus()) this.close() }, 0)
    })
    Fin.pens.replaceChildren(el)
    this.place()
    el.focus({ preventScroll: true })
    const s = getSelection()
    if (select == null || !this.selectWords(select)) {
      s.selectAllChildren(el)
      s.collapseToEnd()
      const point = at && document.caretRangeFromPoint?.(at.x, at.y)
      if (point && el.contains(point.startContainer)) s.collapse(point.startContainer, point.startOffset)
    }
    Fin.stack.classList.add('f-writing')
    el.scrollIntoView({ block: 'nearest' })
  },
  fill(e) {
    if (e.rich) e.el.innerHTML = e.read(e.body)
    else e.el.textContent = e.read(e.body)
  },
  selectWords(words) {
    const walk = document.createTreeWalker(this.now.el, NodeFilter.SHOW_TEXT)
    for (let n; (n = walk.nextNode());) {
      const at = n.data.indexOf(words)
      if (at >= 0) { getSelection().setBaseAndExtent(n, at, n, at + words.length); return true }
    }
    return false
  },
  rest() { const c = this.composing; this.composing = null; c?.end() },

  /** Puts the pen where its text is now. */
  place() {
    const e = this.now
    if (!e?.el) return
    const mine = Fin.paper.spots.filter((s) => spotKey(s) === spotKey(e))
    if (mine.length) {
      const [first] = mine
      e.spot = { ...first, h: mine.reduce((sum, s) => sum + s.h, 0) }
      const rows = Math.max(1, Math.round(first.h / first.size / (e.long ? O.doc.look.line : 1.45)))
      e.row = first.h / rows
      e.wrap = e.long || rows > 1
    }
    const s = e.spot
    const f = FACES[s.face] ?? {}
    const { font } = O.doc.look
    const lean = e.field === 'about' ? 'Italic' : ''
    const bold = f.weight === 700 && !e.long
    e.el.classList.toggle('f-wrap', e.wrap)
    e.el.style.cssText = `${spotStyle(s)};height:auto;min-height:calc(var(--k) * ${e.row}px);font-family:${familyOf(font, (bold ? 'Bold' : '') + lean || 'Regular')};font-weight:${bold ? 700 : 400};font-size:calc(var(--k) * ${s.size}px);line-height:calc(var(--k) * ${e.row}px);color:${s.color};text-align:${s.align};background-image:linear-gradient(${light(s.color) ? `${O.doc.look.accent} 0 100%` : '#fff 0 100%'});--b:${familyOf(font, 'Bold')};--i:${familyOf(font, 'Italic')};--bi:${familyOf(font, 'BoldItalic')}`
    if (e.wrap) return
    e.el.style.width = 'max-content'
    e.el.style.minWidth = `calc(var(--k) * ${Math.max(s.w, 12)}px)`
    const wide = e.el.offsetWidth - s.w * Fin.k
    if (wide > 0 && s.align !== 'left') e.el.style.transform = `translateX(${s.align === 'right' ? -wide : -wide / 2}px)`
  },

  typed() {
    const e = this.now
    if (!e) return
    e.write(e.body, e.rich ? richFrom(e.el) : e.el.textContent.replace(/\s+/g, ' '))
    e.el.classList.toggle('f-blank', !e.el.textContent.trim())
    clearTimeout(e.drawing)
    e.drawing = setTimeout(loadPaper, 220)
    if (!e.wrap) this.place()
    clearTimeout(e.saving)
    e.saving = setTimeout(() => this.idle(e), 2000)
  },
  async idle(e) {
    await this.calm()
    if (this.now === e && !e.lacks()) await this.store(e)
  },

  key(ev) {
    const e = this.now
    if (!e || ev.isComposing || ev.keyCode === 229) return
    ev.stopPropagation()
    if (ev.key === 'Escape') { ev.preventDefault(); this.close({ back: true }) }
    if (ev.key === 'Enter') {
      ev.preventDefault()
      if (e.field === 'did') this.splitHere(e)
      else this.close({ focus: true })
    }
    if (ev.key === 'Backspace' && e.field === 'did' && e.n > 0 && atStart(e.el)) { ev.preventDefault(); this.join(e) }
    if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === 's') { ev.preventDefault(); this.close({ focus: true }) }
  },
  splitHere(e) {
    if (e.body.did.length >= 20) return say(t('fin.did_full'))
    if (!e.el.textContent.trim()) return
    const s = getSelection()
    s.deleteFromDocument()
    const rest = document.createRange()
    rest.setStart(s.anchorNode, s.anchorOffset)
    rest.setEnd(e.el, e.el.childNodes.length)
    const box = h('div')
    box.append(rest.extractContents())
    this.spread(e, [richFrom(e.el), richFrom(box)], false)
  },
  /** One sentence becomes several, and the pen goes to the last of them. */
  spread(e, list, end) {
    const room = 20 - e.body.did.length + 1
    e.body.did.splice(e.n, 1, ...list.slice(0, room))
    const by = Math.min(list.length, room) - 1
    const tall = e.el.offsetHeight / Fin.k
    e.n += by
    e.spot = { ...e.spot, y: e.spot.y + tall * by }
    this.turn(e, end)
  },
  join(e) {
    const words = e.body.did[e.n]
    const before = e.body.did[e.n - 1]
    e.body.did.splice(e.n - 1, 2, before + words)
    e.n--
    this.turn(e, plainOf(before).length)
  },
  /** The pen goes on with another sentence. `at`: true for its end, false for its start, or how many letters in. */
  turn(e, at) {
    this.step++
    this.fill(e)
    e.el.classList.toggle('f-blank', !e.el.textContent.trim())
    const s = getSelection()
    s.selectAllChildren(e.el)
    if (at === true) s.collapseToEnd()
    else if (at === false) s.collapseToStart()
    else {
      const walk = document.createTreeWalker(e.el, NodeFilter.SHOW_TEXT)
      let left = at
      for (let n; (n = walk.nextNode()); left -= n.length) if (left <= n.length) { s.collapse(n, left); break }
    }
    this.place()
    clearTimeout(e.saving)
    e.saving = setTimeout(() => this.idle(e), 2000)
    loadPaper()
  },
  paste(ev) {
    ev.preventDefault()
    const e = this.now
    if (!e.rich) return void document.execCommand('insertText', false, ev.clipboardData.getData('text/plain').replace(/\s+/g, ' ').trim())
    const lines = pastedLines(ev.clipboardData)
    if (!lines.length) return
    const many = e.field === 'did' && lines.length > 1
    document.execCommand('insertHTML', false, many ? lines[0] : lines.join(' '))
    if (many) this.spread(e, [richFrom(e.el), ...lines.slice(1)], true)
  },

  /** Somebody else changed the entry the pen is in: what was not written here follows. */
  follow(e = this.now, shut = false) {
    // The box of the dates holds on to what it was opened with, until it is shut.
    if (!e || e.busy || e.asking || (e.pick && !shut)) return
    const next = penAt({ ...e.spot, part: e.part, field: e.field, n: e.n })
    if (!next || next.rev === e.rev) return
    const { body, clear } = merge(JSON.parse(e.kept), e.body, next.body)
    if (!clear) return e.told === next.rev || (e.told = next.rev, sayClash())
    const words = e.read(e.body)
    Object.assign(e, { body, first: next.first, kept: next.kept, rev: next.rev })
    if (e.field === 'did') e.n = Math.max(0, Math.min(e.n, body.did.length - 1))
    if (e.el && e.read(body) !== words) { this.fill(e); getSelection().selectAllChildren(e.el); getSelection().collapseToEnd() }
  },

  /** Saves what is written. False when it could not be kept as it is. */
  async store(e) {
    while (e.busy) await e.busy
    const now = JSON.stringify(e.body)
    if (now === e.kept) return true
    const run = (async () => {
      const r = await e.save(e.body)
      if (r.ok) { e.kept = now; e.stored = true; e.renew(r.open.doc) }
      return r
    })()
    e.busy = run.then(() => { e.busy = null }, () => { e.busy = null })
    try {
      const r = await run
      if (r.ok) return await apply(r)
      // The window that asks takes the focus, and that is not leaving the pen. Going back in it goes back to the pen.
      e.asking = true
      let dropped = false
      const drop = () => { dropped = true }
      const kept = await apply(r, { mine: spare(e.body), again: e.again, theirs: drop, drop })
      e.asking = false
      if (kept || dropped) this.end(e)
      else e.el?.focus({ preventScroll: true })
      return kept || dropped
    } catch (err) { e.asking = false; sayError(err); return false }
  },
  end(e) {
    clearTimeout(e.saving)
    clearTimeout(e.drawing)
    this.now = null
    this.step++
    Fin.stack?.classList.remove('f-writing')
    // The pen covers its place until the new paper is there.
    asked++
    loadPaper().then(() => { if (this.now?.el !== e.el) e.el?.remove() })
  },
  /** Puts the pen away. `back`: with what was there before it. */
  async close({ back = false, focus = false } = {}) {
    if (this.closing) return this.closing
    const e = this.now
    if (!e) return true
    if (e.asking) return false
    this.closing = (async () => {
      this.rest()
      if (back) { e.body = spare(e.first); if (!e.stored) { this.end(e); return true } }
      while (e.field === 'did' && !back && e.body.did.length > 1 && !plainOf(e.body.did[e.n] ?? '').trim()) { e.body.did.splice(e.n, 1); e.n = Math.max(0, e.n - 1) }
      if (e.lacks()) { say(t('fin.need', { name: fieldName(e) })); e.body = spare(e.first) }
      const ok = await this.store(e)
      if (ok && this.now === e) this.end(e)
      return ok
    })()
    try { return await this.closing } finally {
      this.closing = null
      e.shut?.()
      if ((focus || back) && Fin.on) Fin.layer.querySelector(`[data-key="${CSS.escape(spotKey(e))}"]`)?.focus({ preventScroll: true })
    }
  },
}

addEventListener('pagehide', () => Edit.close())
document.addEventListener('visibilitychange', () => { if (document.hidden && Edit.now?.el) Edit.idle(Edit.now) })

function atStart(el) {
  const s = getSelection()
  if (!s.isCollapsed || !s.rangeCount) return false
  const r = document.createRange()
  r.selectNodeContents(el)
  r.setEnd(s.anchorNode, s.anchorOffset)
  return !r.toString()
}
function light(color) {
  const n = parseInt(String(color ?? '').slice(1), 16)
  return Number.isFinite(n) && 0.299 * (n >> 16) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255) > 200
}
const fieldName = ({ part, field }) => {
  if (field === 'title' && !part.includes('/') && part !== 'contact') return t('fin.field.section')
  const kind = kindOf(part)
  return [`fin.field.${kind}_${field}`, `fin.field.${field}`].map((k) => raw(k)).find((v) => typeof v === 'string') ?? tabName(kind)
}

/** How one place is read, written and saved. */
function penAt(spot) {
  const { part, field, n } = spot
  const { id, doc } = O
  const kind = kindOf(part)
  const e = { part, field, n, id, long: LONG.includes(field), rich: field === 'did' || part === 'summary' && field === 'text', lacks: () => false }
  e.blank = () => !plainOf(e.read(e.body)).trim()
  const begin = (body, rev, renew) => {
    e.body = spare(body)
    e.first = spare(body)
    e.kept = JSON.stringify(body)
    e.rev = rev
    e.renew = (d) => { e.rev = renew(d) ?? e.rev }
    return e
  }
  if (field === 'title' && !part.includes('/') && part !== 'contact') {
    const s = section(kind)
    e.caps = !['ko', 'ja', 'zh-Hans'].includes(doc.about.lang)
    const usual = textAt(spot)
    e.read = (b) => b.title
    e.write = (b, v) => { b.title = v.trim() }
    e.save = (b) => call('section.save', { id, section: kind, title: b.title })
    return begin({ title: s.title || (e.caps ? usual.slice(0, 1) + usual.slice(1).toLowerCase() : usual) }, s.rev, (d) => section(kind, d)?.rev)
  }
  if (part === 'contact') {
    e.caps = field === 'name' && doc.look.template.startsWith('columns')
    e.read = (b) => b.contact[field] ?? ''
    e.write = (b, v) => { b.contact[field] = v }
    e.save = (b) => call('contact.save', { id, rev: e.rev, contact: b.contact })
    e.again = (more) => call('contact.save', { id, rev: e.rev, contact: e.body.contact, ...more })
    return begin({ contact: doc.contact }, doc.contact.rev, (d) => d.contact.rev)
  }
  if (part === 'summary') {
    e.read = (b) => b.text
    e.write = (b, v) => { b.text = v }
    e.save = (b) => call('summary.save', { id, rev: e.rev, text: b.text })
    e.again = (more) => call('summary.save', { id, rev: e.rev, text: e.body.text, ...more })
    return begin({ text: doc.summary.text }, doc.summary.rev, (d) => d.summary.rev)
  }
  const it = entryOf(part)
  if (!it) return null
  const { f, did, about_on } = it
  const save = (b, { asNew = false, ...more } = {}) => call('entry.save', { id, section: kind, entry: asNew ? null : it.id, rev: e.rev, ...b, did: b.did.filter((d) => plainOf(d).trim()), ...more })
  e.save = (b) => save(b)
  e.again = (more) => save(e.body, more)
  begin({ f, did, about_on }, it.rev, (d) => d.sections.find((s) => s.kind === kind)?.entries.find((x) => x.id === it.id)?.rev)
  if (field === 'did') { e.read = (b) => b.did[e.n] ?? ''; e.write = (b, v) => { b.did[e.n] = v } }
  else { e.read = (b) => b.f[field] ?? ''; e.write = (b, v) => { b.f[field] = v } }
  e.lacks = () => (NEED[kind] ?? []).includes(field) && !e.body.f[field]?.trim()
  if (field === 'dates' || field === 'year') e.pick = () => dateBox(e, kind)
  return e
}

/** The words the paper has at a place: the usual title of a section is known only there. */
function textAt({ p, x, y, w, h: tall }) {
  return Fin.paper.pages[p].items.filter(([kind, ix, iy]) => kind === 't' && ix >= x - 1 && ix <= x + w + 1 && iy >= y - 1 && iy <= y + tall + 1).map((i) => i[6]).join('')
}

// ---------- dates ----------
let escaped = false
// `main.js` closes the box itself on Esc. This listener is there before it and remembers why.
addEventListener('keydown', (e) => { if (e.key === 'Escape') { escaped = true; setTimeout(() => { escaped = false }) } }, true)

/** The dates of an entry in a small box, with the calendar of the forms. The paper follows what is chosen. */
function dateBox(e, kind) {
  const { f } = e.body
  const names = e.field === 'year' ? ['year'] : ['start', 'end']
  const warn = h('p', { class: 'err', hidden: true })
  const changed = async () => {
    loadPaper()
    if (names.length < 2) return
    const odd = (v) => !!v?.trim() && v !== 'now' && monthNo(v) == null
    const late = f.start && f.end && !odd(f.start) && !odd(f.end) && (await call('date.check', { start: f.start, end: f.end }).catch(() => ({}))).late
    warn.textContent = odd(f.start) || odd(f.end) ? t('ui.date_odd') : late ? t('ui.date_late') : ''
    warn.hidden = !warn.textContent
  }
  const field = (name) => {
    const label = name === 'year' ? fieldName(e) : t(`ui.${name}`)
    const input = h('input', { class: 'in', id: `pen-${name}`, value: showDate(f[name]), placeholder: name === 'year' ? '' : t('ui.date_ph'), autocomplete: 'off', 'aria-haspopup': 'dialog' })
    let shut = null
    let typed = false
    const set = (value) => { typed = false; f[name] = value; input.value = showDate(value); shut?.(); changed(); if (name === 'start' && !f.end) byId('pen-end').focus() }
    const cal = () => {
      if (shut || input.readOnly) return
      const was = F
      // The calendar reads the other date from the open form, and there is no form here.
      F = { body: e.body }
      try { shut = calendar(input, { name, year: name === 'year', value: f[name], set, focus: false, onclose: () => { shut = null } }) } finally { F = was }
    }
    const read = async () => {
      if (!typed) return
      typed = false
      const text = input.value
      const r = name !== 'year' && text.trim() ? await call('date.read', { text, lang: O.doc.about.lang }).catch(() => null) : null
      if (r?.split && name === 'start') { [f.start, f.end] = r.split; byId('pen-end') && (byId('pen-end').value = showDate(f.end)) }
      else f[name] = r?.ok ? r.value : text
      input.value = showDate(f[name])
      lock()
      changed()
    }
    input.addEventListener('input', () => { typed = true; f[name] = input.value; shut?.() })
    input.addEventListener('focus', cal)
    input.addEventListener('click', cal)
    input.addEventListener('blur', read)
    input.addEventListener('keydown', async (ev) => { if (ev.key === 'Enter' && !ev.isComposing) { ev.preventDefault(); shut?.(); await read(); close() } })
    e.reads = [...(e.reads ?? []), read]
    return { input, el: h('label', { class: 'f-date' }, h('span', {}, label), input) }
  }
  const all = names.map(field)
  let last = f.end === 'now' ? '' : f.end
  const now = names[1] && switchBox(t(kind === 'experience' ? 'ui.now_work' : 'ui.now_on'), () => f.end === 'now', (on) => { if (on) last = f.end; f.end = on ? 'now' : last ?? ''; all[1].input.value = showDate(f.end); lock(); changed() })
  const lock = () => { if (!names[1]) return; all[1].input.readOnly = f.end === 'now'; now.querySelector('input').checked = f.end === 'now' }
  lock()
  const anchor = Fin.layer.querySelector(`[data-key="${CSS.escape(spotKey(e))}"]`)
  const close = popover(anchor, h('div', { class: 'f-dates' }, h('div', {}, all.map((x) => x.el)), warn, now), { onclose: async () => {
    const back = escaped
    if (!back) for (const read of e.reads) await read()
    Edit.follow(e, true)
    if (Edit.now === e) Edit.close({ back, focus: true })
  } })
  e.shut = close
}

// ---------- places on the paper ----------
function spotButtons() {
  const seen = new Set()
  return Fin.paper.spots.map((s) => {
    const key = spotKey(s)
    const again = seen.has(key)
    seen.add(key)
    const press = (at) => Edit.open(s, { at })
    return h('button', { type: 'button', class: 'f-spot', 'data-key': again ? null : key, 'data-part': s.part, 'data-field': s.field, 'data-n': s.n, tabindex: again ? '-1' : '0', style: spotStyle(s), 'aria-label': t('fin.edit', { name: fieldName(s) }) + (s.n == null ? '' : ` ${s.n + 1}`),
      // A click would come after the paper is drawn again for the text left behind, and miss this button.
      onpointerdown: (e) => { if (e.button) return; e.preventDefault(); press({ x: e.clientX, y: e.clientY }) },
      onclick: (e) => { if (!e.detail) press() } })
  })
}

// ---------- moving ----------
/** What moves together with `part`: the sections on the paper, or the entries of one section, from top to bottom. */
function rowsOf(part) {
  const mine = part.includes('/') ? (b) => b.part.startsWith(`${kindOf(part)}/`) : (b) => !b.part.includes('/') && b.part !== 'contact'
  const rows = new Map()
  for (const b of Fin.paper.blocks) if (mine(b)) rows.set(b.part, [...(rows.get(b.part) ?? []), b])
  return [...rows].map(([name, blocks]) => ({ part: name, blocks }))
}
const partName = (part) => {
  if (!part.includes('/')) return tabName(part)
  const e = entryOf(part)
  const v = e ? [e.f.role, e.f.title, e.f.degree, e.f.name, e.f.rank, e.f.text, e.f.company, e.f.org].find((x) => x?.trim()) : ''
  return v ? (v.length > 40 ? `${v.slice(0, 40)}…` : v) : tabName(kindOf(part))
}
function handles() {
  const parts = [...new Set(Fin.paper.blocks.map((b) => b.part))].filter((p) => p !== 'contact' && rowsOf(p).length > 1)
  return parts.map((part) => {
    const b = Fin.paper.blocks.find((x) => x.part === part)
    const entry = part.includes('/')
    const label = t('fin.move', { name: partName(part) })
    const el = h('button', { type: 'button', class: 'f-hand' + (entry ? ' f-inner' : ''), 'data-key': `hand|${part}`, 'data-part': part, style: spotStyle({ ...b, w: 0, h: 0 }), title: label, 'aria-label': label, 'aria-keyshortcuts': 'Alt+ArrowUp Alt+ArrowDown' }, svg('updown', 15))
    el.addEventListener('pointerdown', (e) => drag(e, el, part))
    el.addEventListener('keydown', (e) => {
      if (!e.altKey || !['ArrowUp', 'ArrowDown'].includes(e.key)) return
      e.preventDefault()
      if (stuck(part)) return whyStuck(el, part)
      moveBy(part, e.key === 'ArrowUp' ? -1 : 1)
    })
    return el
  })
}
/** Shows the handles of the section and the entry under the pointer. */
function nearHandles(e) {
  if (!Fin.paper || Fin.dragging) return
  const at = e && paperAt(e.clientX, e.clientY)
  const near = new Set()
  if (at) {
    const under = Fin.paper.blocks.filter((b) => b.p === at.p && at.y >= b.y - 4 && at.y <= b.y + b.h + 4)
    const entry = under.find((b) => b.part.includes('/'))
    if (entry) near.add(entry.part)
    const around = under.find((b) => !b.part.includes('/'))
    if (around) near.add(around.part)
  }
  for (const el of Fin.layer.querySelectorAll('.f-hand')) el.classList.toggle('f-near', near.has(el.dataset.part))
}

const stuck = (part) => part.includes('/') && section(kindOf(part)).by_date
function whyStuck(anchor, part) {
  const kind = kindOf(part)
  const close = popover(anchor, h('div', { class: 'f-why' }, h('p', {}, t('fin.sorted')), btn(t('fin.sort_off'), async () => { close(); await sortOff(kind) }, 'main')))
}
async function sortOff(section) {
  try { await apply(await call('section.save', { id: O.id, section, by_date: false })) } catch (e) { sayError(e) }
}
/** One place up or down among what is on the paper. */
function moveBy(part, by) {
  const rows = rowsOf(part)
  const from = rows.findIndex((r) => r.part === part)
  const to = from + by
  if (from < 0 || to < 0 || to >= rows.length) return
  return moveTo(part, rows.map((r) => r.part), to)
}
/** `rows`: the parts a person sees in this list. What is hidden between them keeps its neighbours. */
async function moveTo(part, rows, to) {
  const { id } = O
  const rest = rows.filter((r) => r !== part)
  const after = rest[to]
  const place = (all) => { const left = all.filter((x) => x !== part); return after ? left.indexOf(after) : left.indexOf(rest.at(-1)) + 1 }
  await lookRun
  try {
    const kind = kindOf(part)
    if (part.includes('/')) {
      const all = section(kind).entries.map((e) => `${kind}/${e.id}`)
      await apply(await call('entry.move', { id, section: kind, entry: entryOf(part).id, to: place(all) }))
    } else {
      const order = O.doc.sections.map((s) => s.kind)
      const at = place(order)
      const left = order.filter((k) => k !== kind)
      left.splice(at, 0, kind)
      await apply(await call('order.save', { id, order: left }))
    }
  } catch (e) { sayError(e) }
}

function drag(ev, el, part) {
  if (ev.button) return
  ev.preventDefault()
  if (Edit.now) return void Edit.close()
  el.focus({ preventScroll: true })
  const { desk, stack, under } = Fin
  const begin = { y: ev.clientY, top: desk.scrollTop }
  let d = null
  let pointer = ev.clientY
  let told = false

  const lift = () => {
    if (stuck(part)) { told = true; whyStuck(el, part); return }
    const base = stack.getBoundingClientRect()
    const sheetsNow = [...under.children].map((s) => ({ s, r: s.getBoundingClientRect() }))
    const board = h('div', { class: 'f-board' })
    const rows = rowsOf(part).map((row) => {
      const pieces = row.blocks.map((b) => {
        const hole = h('div', { class: 'f-hole', style: spotStyle(b) })
        const piece = h('div', { class: 'f-piece', style: spotStyle(b) })
        const { s, r } = sheetsNow[Fin.tops ? 0 : b.p]
        const copy = s.cloneNode(true)
        copy.style.cssText = `position:absolute;box-shadow:none;margin:0;width:${r.width}px;height:${r.height}px`
        piece.append(copy)
        board.append(hole, piece)
        const top = Fin.tops ? (Fin.tops[b.p] + b.y) * Fin.k : (b.p * Fin.paper.h + b.y) * Fin.k + b.p * PAGE_GAP
        copy.style.left = `${r.left - base.left - b.x * Fin.k}px`
        copy.style.top = `${r.top - base.top - top}px`
        return { piece, top, bottom: top + b.h * Fin.k }
      })
      board.append(...pieces.map((p) => p.piece))
      return { part: row.part, pieces, top: pieces[0].top, bottom: pieces.at(-1).bottom, tall: pieces.reduce((sum, p) => sum + p.bottom - p.top, 0) }
    })
    const from = rows.findIndex((r) => r.part === part)
    const next = rows[from + 1] ?? rows[from]
    const prev = rows[from + 1] ? rows[from] : rows[from - 1]
    const gap = Math.max(0, Math.min(40, next.top - prev.bottom))
    d = { board, rows, from, to: from, span: rows[from].tall + gap, gap }
    for (const { piece } of rows[from].pieces) piece.classList.add('f-held')
    Fin.dragging = V.drag = true
    stack.append(board)
    stack.classList.add('f-moving')
  }
  const follow1 = () => {
    if (!d) return
    const by = pointer - begin.y + desk.scrollTop - begin.top
    const mine = d.rows[d.from]
    // The edge that goes first decides, so that a tall section passes a short one at once.
    d.to = d.rows.filter((r, i) => i !== d.from && (r.top + r.bottom) / 2 < (i < d.from ? mine.top + by : mine.top + mine.tall + by)).length
    for (const { piece } of mine.pieces) piece.style.transform = `translateY(${by}px)`
    d.rows.forEach((r, i) => {
      if (i === d.from) return
      const off = i > d.from && i <= d.to ? -d.span : i < d.from && i >= d.to ? d.span : 0
      for (const { piece } of r.pieces) piece.style.transform = off ? `translateY(${off}px)` : ''
    })
  }
  const roll = setInterval(() => {
    if (!d) return
    const r = desk.getBoundingClientRect()
    const by = pointer < r.top + 40 ? -12 : pointer > r.bottom - 40 ? 12 : 0
    if (by) { desk.scrollTop += by; follow1() }
  }, 16)
  const move = (e) => {
    pointer = e.clientY
    if (!d && !told && Math.abs(pointer - begin.y) > 4) lift()
    follow1()
  }
  const done = async (keep) => {
    clearInterval(roll)
    removeEventListener('pointermove', move)
    removeEventListener('pointerup', up)
    removeEventListener('pointercancel', cancel)
    removeEventListener('keydown', escape, true)
    if (!d) return
    const { rows, from, board } = d
    const to = keep ? d.to : from
    if (!keep) { d.to = from; rows.forEach((r, i) => { if (i !== from) for (const { piece } of r.pieces) piece.style.transform = '' }) }
    const passed = to > from ? rows.slice(from + 1, to + 1) : rows.slice(to, from)
    const way = passed.reduce((sum, r) => sum + r.tall + d.gap, 0) * (to > from ? 1 : -1)
    for (const { piece } of rows[from].pieces) { piece.classList.add('f-landing'); piece.style.transform = `translateY(${way}px)` }
    await pause(calm() ? 0 : 180)
    if (to !== from) { await moveTo(part, rows.map((r) => r.part), to); while (asking) await pause(16) }
    board.remove()
    stack.classList.remove('f-moving')
    Fin.dragging = V.drag = false
  }
  const up = () => done(true)
  const cancel = () => done(false)
  const escape = (e) => { if (e.key === 'Escape' && d) { e.preventDefault(); e.stopPropagation(); cancel() } }
  addEventListener('pointermove', move)
  addEventListener('pointerup', up)
  addEventListener('pointercancel', cancel)
  addEventListener('keydown', escape, true)
}
