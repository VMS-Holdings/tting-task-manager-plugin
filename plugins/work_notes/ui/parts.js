// The state of the screen, and the pieces more than one part of it uses.
/** What the server says. */
let S = null
/** What only the screen knows. */
const U = {
  preview: null, reading: null, saving: false, open: false, boxError: '', active: true,
  query: '', found: null, ask: null, place: 'list', trash: null, led: null,
  menu: null, adding: null, limit: 200, failed: false, fresh: new Set(), drag: null, down: false, viewing: 0,
}
const KINDS = ['meeting', 'log', 'guide', 'memo']
const STATUSES = ['todo', 'doing', 'done']
const UNDO_MS = 10000
const day = (d, weekday) => dayText(d, S?.today ?? d, weekday)
const titleOf = (n) => n.title || t('list.untitled')

// ---------- elements ----------
// lucide (ISC)
const ICONS = {
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  left: '<path d="m12 19-7-7 7-7"/><path d="M19 12H5"/>',
  up: '<path d="m5 12 7-7 7 7"/><path d="M12 19V5"/>',
  down: '<path d="M12 5v14"/><path d="m19 12-7 7-7-7"/>',
  chevron: '<path d="m6 9 6 6 6-6"/>',
  file: '<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
  search: '<path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/>',
  sparkles: '<path d="M11.017 2.814a1 1 0 0 1 1.966 0l1.051 5.558a2 2 0 0 0 1.594 1.594l5.558 1.051a1 1 0 0 1 0 1.966l-5.558 1.051a2 2 0 0 0-1.594 1.594l-1.051 5.558a1 1 0 0 1-1.966 0l-1.051-5.558a2 2 0 0 0-1.594-1.594l-5.558-1.051a1 1 0 0 1 0-1.966l5.558-1.051a2 2 0 0 0 1.594-1.594z"/><path d="M20 2v4"/><path d="M22 4h-4"/><circle cx="4" cy="20" r="2"/>',
  edit: '<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/>',
  trash: '<path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>',
  note: '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M16 13H8"/><path d="M16 17H8"/>',
  copy: '<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
  users: '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>',
  tag: '<path d="M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704 8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42z"/><circle cx="7.5" cy="7.5" r=".5" fill="currentColor"/>',
  table: '<path d="M3 5h18"/><path d="M3 12h18"/><path d="M3 19h18"/>',
  board: '<rect width="6" height="16" x="3" y="4" rx="1.5"/><rect width="6" height="10" x="15" y="4" rx="1.5"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
/** `data-id` names an element so that the focus finds it again after a redraw. */
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}
const fill = (el, ...children) => el.replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false))
const percent = (n) => new Intl.NumberFormat(lang, { style: 'percent' }).format(n / 100)

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'plain')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })

// ---------- drawing without getting in the way ----------
const stale = new Set()
const isTextBox = (el) => el.matches('textarea, input:not([type=checkbox], [type=radio])')
/** Someone is in the middle of something here: a redraw would break the typing, close a list or lose a click. */
function held(id) {
  if (U.down || U.drag) return true
  const at = document.activeElement
  if (!byId(id).contains(at)) return false
  if ('live' in at.dataset) return true
  if (isTextBox(at)) return at.value !== (at.dataset.was ?? '')
  try { return at.matches('select:open') } catch { return false }
}
function paint(id, draw, children, force = false) {
  if (!force && held(id)) return stale.add(draw)
  stale.delete(draw)
  const root = byId(id), at = document.activeElement
  const key = root.contains(at) ? at.id ? '#' + CSS.escape(at.id) : at.dataset.id && `[data-id="${CSS.escape(at.dataset.id)}"]` : null
  const range = key && isTextBox(at) && at.type !== 'date' ? [at.selectionStart, at.selectionEnd] : null
  const top = root.querySelector('.scroll')?.scrollTop
  put(id, ...children)
  growAll(root)
  if (top) root.querySelector('.scroll')?.scrollTo(0, top)
  if (!key || document.activeElement === at) return
  const next = root.querySelector(key)
  next?.focus({ preventScroll: true })
  if (range && next && isTextBox(next) && next.type !== 'date') next.setSelectionRange(...range)
}
/** What is typed in a line is saved before a drawing that does not wait for it. */
function leaveLine(id) {
  const at = document.activeElement
  if (byId(id).contains(at) && isTextBox(at) && !at.form && !at.classList.contains('write') && at.value !== (at.dataset.was ?? '')) at.blur()
}
function free() { for (const draw of [...stale]) { stale.delete(draw); draw() } }
const later = () => setTimeout(free)
const release = () => { if (U.down) { U.down = false; later() } }
addEventListener('pointerdown', (e) => { U.down = !e.target.closest?.('select') }, true)
addEventListener('pointerup', release, true)
addEventListener('pointercancel', release, true)
// A list the system opens keeps the release of the button to itself.
addEventListener('pointermove', (e) => { if (!e.buttons) release() }, true)
addEventListener('blur', release)
addEventListener('focusout', later)

const grow = (box) => { box.style.height = 'auto'; box.style.height = `${box.scrollHeight + box.offsetHeight - box.clientHeight}px` }
const growAll = (root) => root.querySelectorAll('textarea[data-grow]').forEach(grow)
addEventListener('resize', () => growAll(document))
const focusKey = (key) => document.querySelector(`[data-id="${CSS.escape(key)}"]`)?.focus()

const going = new Set()
/** The same thing is not begun again while it is still going on. */
async function once(name, work) {
  if (going.has(name)) return
  going.add(name)
  try { return await work() } catch (e) { sayError(e) } finally { going.delete(name) }
}
/** One change, then what is saved is read again. */
async function run(work) {
  try { await work() } catch (e) { sayError(e) }
  await load()
}
const undoable = (text, back) => say(text, { ms: UNDO_MS, act: [t('undo'), back] })
/** Marks what is new for a moment. */
function freshen({ notes = [], tasks = [] }) {
  const mine = U.fresh = new Set([...notes.map((id) => 'n' + id), ...tasks.map((id) => 't' + id)])
  setTimeout(() => { if (U.fresh === mine) U.fresh = new Set() }, 3000)
}
async function toClipboard(text) {
  try { await navigator.clipboard.writeText(text); return say(t('panel.copied')) } catch { /* the app may not allow it: the older way */ }
  const at = document.activeElement
  const box = h('textarea', { class: 'unseen', 'aria-hidden': 'true', value: text })
  document.body.append(box)
  box.select()
  const ok = document.execCommand('copy')
  box.remove()
  at?.focus?.()
  ok ? say(t('panel.copied')) : say(t('panel.copy_failed'), { error: true, ms: 6000 })
}

// ---------- marks ----------
const HUES = 8
/** The same name has the same color everywhere. */
const hue = (name) => { let n = 7; for (const c of name.toLowerCase()) n = (n * 31 + c.codePointAt(0)) % 65521; return 'hue' + n % HUES }
const tagMark = (name) => h('span', { class: 'tag ' + hue(name) }, name)
const badge = (what, value) => h('span', { class: `badge ${what}-${value}` }, t(`${what}.${value}`))
/** A badge that is pressed to choose another. `onpick`, like every `onsave`, gets the new value and the one it stands for. */
const pick = (what, value, onpick, key) => h('span', { class: `badge pick ${what}-${value}` },
  select(value, (what === 'kind' ? KINDS : STATUSES).map((v) => [v, t(`${what}.${v}`)]), (v) => { const was = value; value = v; onpick(v, was) }, { 'aria-label': t('list.change_' + what), 'data-id': key }))
const doneBox = (item, onchange, key) => h('input', { type: 'checkbox', checked: item.status === 'done', 'aria-label': t('list.finish', { text: item.text }), 'data-id': key, onchange: (e) => onchange(e.target.checked ? 'done' : 'todo', item.status) })

// ---------- saving what was changed in place ----------
const TOLD_MS = 20000
const valueText = (key, v) => key === 'kind' || key === 'status' ? t(`${key}.${v}`) : !v ? '-' : key === 'date' || key === 'due' ? day(v, true) : v
/** Saves fields of a note or a task. `seen` is what stood there: when someone else wrote another value meanwhile, the person learns of it and can take it. */
async function writeFields(method, id, set, seen) {
  const { theirs = {} } = await call(method, { id, set, seen }), lost = Object.entries(theirs)
  if (lost.length) say(t('panel.replaced', { value: lost.map(([k, v]) => `${t('field.' + k)}: ${valueText(k, v)}`).join(', ') }), { ms: TOLD_MS, act: [t('panel.use_theirs'), () => run(() => call(method, { id, set: theirs }))] })
}
/** The same for a value whose box is gone by then: a failure offers to save it once more. */
async function saveFields(method, id, set, seen) {
  try { await writeFields(method, id, set, seen) } catch (e) {
    say(errorText(e), { error: true, ms: TOLD_MS, act: /error\.gone/.test(e.message) ? null : [t('error.retry'), () => run(() => saveFields(method, id, set, seen))] })
  }
}
const setTask = (id, set, seen) => run(() => saveFields('task.update', id, set, seen))

/** Shows the words that were looked for. */
function marked(text, words = []) {
  const list = words.filter(Boolean).sort((a, b) => b.length - a.length).map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/\s+/g, '\\s+'))
  if (!list.length) return [text]
  return text.split(new RegExp(`(${list.join('|')})`, 'gi')).map((part, i) => i % 2 ? h('mark', {}, part) : part)
}

// ---------- boxes ----------
/** One line of writing that wraps instead of being cut. `onsave` when it is left, `ontype` at each letter. */
function lineBox(value, { label, max, onsave, ontype, ...extra }) {
  return h('textarea', { rows: 1, 'data-grow': true, 'data-was': value, value, maxlength: max, 'aria-label': label, ...extra,
    onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); e.target.blur() } },
    oninput: (e) => {
      if (/\n/.test(e.target.value)) e.target.value = e.target.value.replace(/\s*\n\s*/g, ' ')
      grow(e.target)
      ontype?.(e.target.value)
    },
    onblur: (e) => { const v = e.target.value.trim(), { was } = e.target.dataset; if (v !== was) { e.target.dataset.was = v; e.target.value = v; onsave?.(v, was) } } })
}

/** A value that turns into a box when it is pressed. `what`: date or owner. */
function inPlace(what, value, { label, empty = '-', needed = false, onsave, key, cls = '', after }) {
  const face = () => h('button', { type: 'button', class: `value ${cls}${value ? '' : ' none'}`, 'data-id': key, 'aria-label': value ? `${label} ${what === 'date' ? day(value, true) : value}` : label, onclick: open }, !value ? empty : what === 'date' ? day(value, true) : value, value && after)
  function open(e) {
    let over = false, keyed = false
    const box = h('input', { 'data-live': true, 'data-id': key, 'aria-label': label, value: value ?? '', autocomplete: 'off', ...(what === 'date' ? { type: 'date', min: '2000-01-01', max: '2099-12-31' } : { type: 'text', maxlength: 20, list: 'names-owners' }) })
    const finish = (keep, focus) => {
      if (over) return
      over = true
      const v = box.value.trim()
      const changed = keep && v !== (value ?? '') && !(needed && !v), was = value || null
      if (changed) value = v
      const next = face()
      box.replaceWith(next)
      if (focus) next.focus()
      if (changed) onsave(v || null, was)
      later()
    }
    box.addEventListener('keydown', (k) => {
      if (k.isComposing) return
      if (k.key === 'Enter') { k.preventDefault(); finish(true, true) } else if (k.key === 'Escape') { k.stopPropagation(); finish(false, true) } else if (k.key !== 'Tab') keyed = true
    })
    // Typing a date reports a new day at each digit; choosing one in the calendar reports it once.
    box.addEventListener('change', () => { if (what === 'date' && !keyed) finish(true, true) })
    box.addEventListener('blur', () => finish(true))
    e.currentTarget.replaceWith(box)
    box.focus()
    if (what === 'date' && e.detail) try { box.showPicker() } catch { /* the box is enough */ }
  }
  return face()
}

/** Names with a cross, and a box for one more. `what`: people or tags. */
function names(what, list, onchange, key) {
  const max = what === 'tags' ? 10 : 20
  const root = h('div', { class: 'names' })
  const set = (next, focus) => { const was = list; list = next; draw(); if (focus) root.querySelector('input')?.focus(); onchange(list, was) }
  const add = (box, focus) => {
    const known = (S?.[what] ?? []).map((x) => x.name)
    const next = [...list]
    for (let name of box.value.split(/[,，、]/)) {
      name = [...name.trim().replace(/^#+\s*/, '')].slice(0, 20).join('')
      const same = (x) => x.toLowerCase() === name.toLowerCase()
      if (name && !next.some(same) && next.length < max) next.push(what === 'tags' ? known.find(same) ?? name : name)
    }
    box.value = ''
    if (next.length !== list.length) set(next, focus)
  }
  const draw = () => fill(root,
    list.map((name) => h('span', { class: what === 'tags' ? 'tag ' + hue(name) : 'person', 'data-id': `${what}:${name}` }, name,
      h('button', { type: 'button', class: 'cross', 'aria-label': t('panel.remove_name', { name }), onclick: () => set(list.filter((x) => x !== name), true) }, svg('x', 12)))),
    list.length < max && h('input', { type: 'text', list: 'names-' + what, maxlength: 20, size: 1, autocomplete: 'off', 'data-id': key, 'aria-label': t('field.' + what), placeholder: t(what === 'tags' ? 'panel.add_tag' : 'panel.add_name'),
      onkeydown: (e) => {
        if (e.isComposing) return
        if (e.key === 'Enter') { e.preventDefault(); add(e.target, true) } else if (e.key === 'Backspace' && !e.target.value && list.length) set(list.slice(0, -1), true)
      },
      onblur: (e) => { if (e.target.value.trim()) add(e.target) } }))
  draw()
  return root
}
function drawNames() {
  put('names', ['owners', 'people', 'tags'].map((k) => h('datalist', { id: 'names-' + k }, S[k].filter((x) => x.name).map((x) => h('option', { value: x.name })))))
}

// ---------- the writing of a note ----------
const MARK = /^(?:# |(?:- )?\[[ xX]\] |- |\d{1,3}\. |> )/
const bold = (text, words) => text.split(/(\*\*[^*]+\*\*)/).map((part, i) => i % 2 ? h('strong', {}, marked(part.slice(2, -2), words)) : marked(part, words))
/** Draws the lines. `extra(n)` is what stands after line `n`; `onpick(n)` runs when a line that has a source is pressed. */
function bodyView(body, { links = [], onpick, hit = null, words, extra } = {}) {
  return h('div', { class: 'body' }, body.split('\n').map((line, n) => {
    const m = /^(# |- |\d{1,3}\. |> )/.exec(line)
    const kind = line.trim() === '---' ? 'rule' : !line.trim() ? 'blank' : m ? { '#': 'head', '-': 'bullet', '>': 'quote' }[m[1][0]] ?? 'step' : 'text'
    const linked = onpick && links[n]?.length > 0
    const go = () => { if (getSelection().isCollapsed) onpick(n) }
    return h('div', { class: `bodyline ${kind}${linked ? ' linked' : ''}${hit === n ? ' hit' : ''}`, 'data-line': n, ...(kind === 'head' && !linked && { role: 'heading', 'aria-level': 3 }),
      ...(linked && { role: 'button', tabindex: 0, onclick: go, onkeydown: (e) => { if (e.target === e.currentTarget && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); onpick(n) } } }) },
    kind === 'step' && h('span', { class: 'n' }, m[1].trim()), kind === 'rule' || kind === 'blank' ? null : h('span', {}, bold(m ? line.slice(m[0].length) : line, words)), extra?.(n))
  }))
}
const sourceView = (text, lit = []) => h('div', { class: 'source', role: 'group', 'aria-label': t('field.source') }, text.split('\n').map((line, n) => h('div', { class: lit.includes(n + 1) ? 'lit' : null }, line || '\u00a0')))
function showLit(root) { root?.querySelector('.source .lit')?.scrollIntoView({ block: 'nearest' }) }

/** A line without its marks. */
const bare = (line) => line.trim().replace(MARK, '').replace(/\*\*/g, '').trim()
/** For each new line, the old line with the same words, or -1. The plugin keeps the links of a saved note by the same rule. */
function sameLines(was, now) {
  const old = new Map()
  was.split('\n').forEach((line, i) => { const key = bare(line); if (key) old.set(key, [...(old.get(key) ?? []), i]) })
  return now.split('\n').map((line) => old.get(bare(line))?.shift() ?? -1)
}

/** A box for the writing, with buttons that put the marks in. */
function writer(value, { id, label, ontype, onsave }) {
  const box = h('textarea', { id, class: 'write', 'data-grow': true, 'data-was': value, value, rows: 6, maxlength: 50000, 'aria-label': label,
    oninput: (e) => { grow(e.target); ontype?.(e.target.value) },
    onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) { e.preventDefault(); onsave?.() } } })
  /** `insertText` keeps the undo of the box. */
  const swap = (from, to, text, sel) => {
    box.focus()
    box.setSelectionRange(from, to)
    if (!document.execCommand('insertText', false, text)) { box.setRangeText(text, from, to, 'end'); box.dispatchEvent(new Event('input')) }
    box.setSelectionRange(...sel)
  }
  const mark = (make, is) => () => {
    const { value: all, selectionStart: a, selectionEnd: b } = box
    const from = all.lastIndexOf('\n', a - 1) + 1
    const end = all.indexOf('\n', b > a && all[b - 1] === '\n' ? b - 1 : b)
    const to = end < 0 ? all.length : end
    const lines = all.slice(from, to).split('\n')
    const full = lines.length > 1 ? lines.filter((x) => x.trim()) : lines
    const off = full.every((x) => is.test(x))
    let n = 0
    const text = lines.map((x) => lines.length > 1 && !x.trim() ? x : (off ? '' : make(++n)) + x.replace(MARK, '')).join('\n')
    swap(from, to, text, lines.length > 1 ? [from, from + text.length] : [from + text.length, from + text.length])
  }
  const strong = () => {
    const { value: all, selectionStart: a, selectionEnd: b } = box
    const inner = all.slice(a, b), on = /^\*\*[^]+\*\*$/.test(inner)
    const text = on ? inner.slice(2, -2) : `**${inner}**`
    swap(a, b, text, inner ? [a, a + text.length] : [a + 2, a + 2])
  }
  const tool = (key, onclick) => h('button', { type: 'button', class: 'btn small quiet', onmousedown: (e) => e.preventDefault(), onclick }, t('panel.' + key))
  const el = h('div', { class: 'writer' }, h('div', { class: 'tools' },
    tool('h', mark(() => '# ', /^# /)), tool('li', mark(() => '- ', /^- (?!\[[ xX]\] )/)), tool('num', mark((n) => `${n}. `, /^\d+\. /)), tool('bold', strong), tool('check', mark(() => '[ ] ', /^(- )?\[[ xX]\] /))), box)
  return { el, box }
}

// ---------- a small window ----------
let P = null
/** `leave` says whether it may be shut. `task` is the one it shows, and `follow` gets it when it was read again. */
function openPop(title, children, { leave, task, follow, back = document.activeElement?.dataset.id } = {}) {
  U.menu = null
  P = { leave, back, task, follow }
  put('pop', h('div', { class: 'scrim', onclick: closePop }), h('div', { class: 'window', role: 'dialog', 'aria-modal': 'true', 'aria-label': title },
    h('header', {}, h('h2', {}, title), icoBtn('x', t('panel.close'), closePop)), children))
  growAll(byId('pop'))
  drawInert()
  byId('pop').querySelector('[data-first]')?.focus()
}
async function closePop() {
  const mine = P
  if (!mine || mine.asking) return
  mine.asking = true
  const go = !mine.leave || await mine.leave()
  mine.asking = false
  if (go && P === mine) shutPop()
}
function shutPop() {
  const back = P?.back
  P = null
  put('pop')
  drawInert()
  if (back) focusKey(back)
}

/** One task: `task` to change it, or null for a new one. */
function openTask(task) {
  const st = { text: task?.text ?? '', status: task?.status ?? 'todo', owner: task?.owner ?? '', due: task?.due ?? null }
  const was = { ...st }, box = {}
  const mine = () => Object.keys(st).filter((k) => st[k] !== was[k])
  const of = (all, keys) => Object.fromEntries(keys.map((k) => [k, all[k]]))
  const follow = (now) => {
    for (const k of Object.keys(st)) {
      if (now[k] === was[k] || st[k] !== was[k]) continue
      st[k] = was[k] = now[k]
      box[k].value = now[k] ?? ''
    }
    grow(box.text)
  }
  const field = (key, control) => h('label', { class: 'field' }, h('span', { class: 'name' }, t('field.' + key)), control)
  const save = () => once('task', async () => {
    st.text = st.text.trim()
    if (!st.text) { say(t('bad.text'), { error: true }); return byId('pop').querySelector('textarea').focus() }
    if (task && mine().length) await writeFields('task.update', task.id, of(st, mine()), of(was, mine()))
    const ids = task ? [] : (await call('task.add', { items: [st] })).ids
    shutPop()
    await showTasks(ids)
  })
  box.due = h('input', { type: 'date', min: '2000-01-01', max: '2099-12-31', value: st.due ?? '', oninput: (e) => { st.due = e.target.value || null } })
  openPop(t(task ? 'panel.task' : 'list.new_task'), h('form', { onsubmit: (e) => { e.preventDefault(); save() } },
    field('text', box.text = h('textarea', { rows: 1, 'data-grow': true, 'data-first': true, maxlength: 80, value: st.text,
      oninput: (e) => { st.text = e.target.value.replace(/\n/g, ' '); grow(e.target) }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); save() } } })),
    h('div', { class: 'two' },
      field('status', box.status = select(st.status, STATUSES.map((v) => [v, t('status.' + v)]), (v) => { st.status = v })),
      field('owner', box.owner = h('input', { type: 'text', maxlength: 20, list: 'names-owners', autocomplete: 'off', value: st.owner, oninput: (e) => { st.owner = e.target.value } }))),
    field('due', box.due),
    task?.note && h('div', { class: 'field' }, h('span', { class: 'name' }, t('field.note')), link(titleOf(task.note), async () => { await closePop(); if (!P) openNote(task.note.id) })),
    h('footer', {}, task && btn(t('panel.delete'), () => { shutPop(); removeTask(task) }, 'danger'), h('span', { class: 'gap' }), h('button', { type: 'submit', class: 'btn accent' }, t('panel.save')))),
  { task: task?.id, follow, leave: () => !mine().length || confirmAsk(t('panel.leave_title'), st.text, t('panel.leave'), true) })
}
const removeTask = (task) => once('remove', async () => {
  const { removed } = await call('task.delete', { ids: [task.id] })
  await load()
  undoable(t('panel.task_deleted'), () => run(async () => { freshen({ tasks: (await call('task.restore', { removed })).ids }) }))
})
