// The fields of a card, a question and an event, and how a field that saves itself behaves.
// A box is { el, read, write, changed }: `read` gives undefined while the value cannot be saved, `changed(ms)` is set by who listens.
// One that is `live` may be written while the person is in it.
const options = (group, keys, none = null) => [...(none ? [['', t(none)]] : []), ...keys.map((k) => [k, t(`${group}.${k}`)])]

function textBox(value, { label, max, area = false, wait = 1200, needed = null, ...rest }) {
  const el = h(area ? 'textarea' : 'input', { value: value ?? '', maxlength: max, 'aria-label': label, autocomplete: 'off', rows: area ? 1 : null, ...rest })
  const box = { el, wait, live: true, write: (v) => { writeInto(el, v ?? ''); if (area) grow(el) } }
  box.read = () => needed && !el.value.trim() ? undefined : el.value
  el.addEventListener('input', () => { el.removeAttribute('aria-invalid'); if (area) grow(el); box.changed?.(wait) })
  el.addEventListener('change', () => {
    if (needed && !el.value.trim()) { el.setAttribute('aria-invalid', 'true'); say(t(needed), { error: true }) }
    box.changed?.(0)
  })
  if (!area) el.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) box.changed?.(0) })
  return box
}
/** As tall as what is in it. Without `field-sizing` the height is measured, and the page may not jump while it is. */
const sizesItself = CSS.supports('field-sizing', 'content')
function grow(el) {
  if (sizesItself || !el.isConnected) return
  const page = document.scrollingElement, top = page.scrollTop
  el.style.height = 'auto'
  el.style.height = `${el.scrollHeight + 2}px`
  page.scrollTop = top
}
const growAll = (root) => root.querySelectorAll('textarea.grows').forEach(grow)

function pickBox(value, list, { label, ...rest }) {
  const el = select(value ?? '', list, () => box.changed?.(0), { 'aria-label': label, ...rest })
  const box = { el, read: () => el.value || null, write: (v) => { el.value = v ?? '' } }
  return box
}

/** `{ kind, date, time }` */
function deadlineBox(value, { id = null, wait = 800 } = {}) {
  const kind = select(value.kind, options('deadline', DEADLINES), () => { show(); box.changed?.(0); if (kind.value === 'date' && !date.value) date.focus() }, { id, 'aria-label': t('field.deadline_kind') })
  const typed = () => box.changed?.(wait)
  const date = h('input', { type: 'date', max: '2999-12-31', 'aria-label': t('field.date'), value: value.date ?? '', oninput: typed })
  const time = h('input', { type: 'time', 'aria-label': t('field.time'), value: value.time ?? '', oninput: typed })
  const show = () => { date.hidden = time.hidden = kind.value !== 'date' }
  show()
  const box = { el: h('div', { class: 'deadline' }, kind, date, time) }
  box.read = () => {
    if (kind.value !== 'date') return { kind: kind.value, date: null, time: null }
    return isDay(date.value) ? { kind: 'date', date: date.value, time: time.value || null } : undefined
  }
  box.write = (v) => { kind.value = v.kind; date.value = v.date ?? ''; time.value = v.time ?? ''; show() }
  box.show = (v) => v.kind === 'date' ? whenText(v.date, v.time) : t('deadline.' + v.kind)
  return box
}

/** `{ limit, unit, spaces }`. A number that cannot be a limit is told and the one before it stays. */
function limitBox(value, { id = null } = {}) {
  const only = ({ limit, unit, spaces }) => ({ limit: limit ?? null, unit, spaces })
  let good = only(value)
  const limit = h('input', { id, class: 'num', inputmode: 'numeric', autocomplete: 'off', maxlength: 9, 'aria-label': t('field.limit'), placeholder: t('count.no_limit'), value: value.limit ?? '', onchange: () => set() })
  const unit = select(value.unit, options('unit', UNITS), () => set(), { 'aria-label': t('field.unit') })
  const spaces = h('input', { type: 'checkbox', checked: value.spaces, onchange: () => set() })
  const counted = h('label', { class: 'check' }, spaces, h('span', {}, t('field.spaces')))
  const show = () => { counted.hidden = unit.value === 'words' }
  function numberOf() {
    const raw = limit.value.replace(/[,\s]/g, '')
    if (!raw || /^0+$/.test(raw)) return null
    return /^\d+$/.test(raw) && Number(raw) <= 20000 ? Number(raw) : undefined
  }
  function set() {
    const n = numberOf()
    if (n === undefined) { say(t('error.limit'), { error: true, ms: 6000 }); limit.value = good.limit ?? '' }
    good = { limit: n === undefined ? good.limit : n, unit: unit.value, spaces: spaces.checked }
    show()
    box.changed?.(0)
  }
  limit.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); set() } })
  show()
  const box = { el: h('div', { class: 'limit' }, limit, unit, counted), read: () => ({ ...good }) }
  box.write = (v) => { good = only(v); limit.value = v.limit ?? ''; unit.value = v.unit; spaces.checked = v.spaces; show() }
  box.show = limitText
  return box
}

/** The kind, the day and the time of an event. */
const eventWhen = (x, set) => h('div', { class: 'when' },
  select(x.kind, options('kind', KINDS), (v) => set('kind', v), { 'data-field': 'kind', 'aria-label': t('field.event_kind') }),
  h('input', { type: 'date', max: '2999-12-31', 'data-field': 'date', value: x.date ?? '', 'aria-label': t('field.date'), oninput: (e) => set('date', e.target.value || null) }),
  h('input', { type: 'time', 'data-field': 'time', value: x.time ?? '', 'aria-label': t('field.time'), oninput: (e) => set('time', e.target.value || null) }))

/** What the company looks for: a few short lines. */
function wantsBox(value) {
  const rows = h('div', { class: 'wants' })
  const adder = btn([svg('plus', 14), t('panel.add_want')], () => { rows.append(line('')); full(); rows.lastElementChild.querySelector('textarea').focus() }, 'small quiet')
  const full = () => { adder.hidden = rows.children.length >= 5 }
  const line = (text) => {
    const el = h('textarea', { class: 'grows', rows: 1, value: text, maxlength: 60, 'aria-label': t('field.wants'), oninput: () => { grow(el); box.changed?.(1200) }, onchange: () => box.changed?.(0), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) e.preventDefault() } })
    const row = h('div', { class: 'want' }, el, icoBtn('x', t('common.remove'), () => { row.remove(); full(); box.changed?.(0); adder.focus() }))
    return row
  }
  const box = { el: h('div', {}, rows, adder) }
  box.read = () => [...rows.querySelectorAll('textarea')].map((x) => x.value.trim().replace(/\s+/g, ' ')).filter(Boolean)
  box.write = (v) => { into(rows, v.map(line)); full() }
  box.show = (v) => v.join('\n')
  box.write(value)
  return box
}

// ---------- fields that save themselves ----------
/**
 * Something saved whose fields are changed in place. Its saves go one after another. What a person typed stays in its box
 * until it is saved. `pick` finds the saved thing in an answer, `ongone` hears that it is in the trash or deleted.
 */
function keeper({ id, method, values, pick, ongone }) {
  const k = { id, values, gone: null, fields: [], chain: Promise.resolve() }
  k.field = (name, box, from) => {
    const f = { name, box, from, base: from(values), clash: false, note: h('div', { class: 'fieldnote' }), timer: 0 }
    f.dirty = () => { const v = box.read(); return v !== undefined && !same(v, f.base) }
    f.save = (force = false) => {
      clearTimeout(f.timer)
      k.chain = k.chain.then(() => send(f, force))
      return k.chain
    }
    box.changed = (ms) => { clearTimeout(f.timer); if (ms) f.timer = setTimeout(f.save, ms); else f.save() }
    box.el.addEventListener('focusout', () => setTimeout(() => { if (!box.el.contains(document.activeElement)) { if (f.dirty()) f.save(); else settle(f) } }))
    k.fields.push(f)
    return f
  }
  /** Somebody else may have changed it: shown at once, or when the person has left a box that holds more than one line of text. */
  function settle(f) {
    const now = f.from(k.values), v = f.box.read()
    if (f.clash || v === undefined || !same(v, f.base) || same(now, f.base) || (document.hasFocus() && f.box.el.contains(document.activeElement) && !(f.box.live && !TYPED.composing))) return
    f.base = now
    f.box.write(now)
  }
  async function send(f, force) {
    const value = f.box.read()
    if (value === undefined || k.gone || (!force && (f.clash || same(value, f.base)))) return
    let out
    try { out = await call(method, { id, base: { [f.name]: f.base }, set: { [f.name]: value }, ...(force && { force: true }) }) } catch (e) {
      into(f.note, notice(errorText(e), [[t('write.save_again'), () => f.save(force)]]))
      return
    }
    if (out.gone) { k.gone = out.gone; ongone(out.gone); return }
    if (out.conflict && !same(out.conflict[f.name], value)) {
      const now = out.conflict[f.name]
      f.clash = true
      into(f.note, clashNotice(f.box.show ? f.box.show(now) : now, {
        mine: () => f.save(true),
        take: () => { f.clash = false; f.base = now; f.box.write(now); into(f.note); load() },
      }))
      return
    }
    if (!out.conflict) k.values = pick(out)
    f.clash = false
    f.base = out.conflict ? value : f.from(k.values)
    into(f.note)
    load()
  }
  k.sync = (now) => { k.values = now; k.fields.forEach(settle) }
  k.dirty = () => k.fields.filter((f) => f.dirty())
  /** Resolves when all that can be saved is saved. */
  k.flush = () => { k.fields.forEach((f) => { if (f.dirty() && !f.clash) f.save() }); return k.chain }
  k.written = () => k.dirty().map((f) => { const v = f.box.read(); return f.box.show ? f.box.show(v) : String(v ?? '') }).join('\n\n')
  return k
}

/** A form with a save button. Gives a function that saves only what was changed, and shows why it could not. */
function formSaver({ method, id, was, read, fill, note, names, renew, done }) {
  return async function save(force = false) {
    const now = read()
    const set = Object.fromEntries(Object.entries(now).filter(([k, v]) => !same(v, was[k])))
    if (!Object.keys(set).length) return done(null)
    const out = await call(method, { id, base: Object.fromEntries(Object.keys(set).map((k) => [k, was[k]])), set, ...(force && { force: true }) })
    if (out.gone) return into(note, notice(t(out.gone === 'trash' ? 'clash.in_trash' : 'clash.gone'), [await renew(out.gone), [t('clash.copy_mine'), () => toClipboard(Object.values(now).flat().filter(Boolean).join('\n')), 'copy-mine']]))
    if (!out.conflict) return done(out)
    const theirs = Object.entries(out.conflict).map(([k, v]) => `${t(names[k])}: ${Array.isArray(v) ? v.join(', ') : v ?? '-'}`).join('\n')
    into(note, clashNotice(theirs, {
      mine: () => once('form', () => save(true)),
      take: () => { Object.assign(was, out.conflict); fill(out.conflict); into(note) },
    }))
  }
}
