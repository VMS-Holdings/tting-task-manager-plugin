// What the screen and the widget are made of: icons, buttons, forms that keep what is typed, and the line at the bottom. It stands on core.js.
/** The server adds what the other program said after `|`. */
function failText(e) {
  const [said, ...detail] = String(e?.message ?? e).split('|')
  return errorText(said) + (detail.length ? ` (${detail.join('|')})` : '')
}

// lucide (ISC)
const ICONS = {
  check: '<path d="M20 6 9 17l-5-5"/>',
  alert: '<circle cx="12" cy="12" r="10"/><path d="M12 8v4"/><path d="M12 16h.01"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** While its work runs, a second press does nothing. */
const btn = (text, work, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick: async (e) => {
  const el = e.currentTarget
  if (el.ariaBusy === 'true') return
  el.ariaBusy = 'true'
  try { await work() } finally { el.ariaBusy = null }
}, ...extra }, text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const outside = (url, text) => link(text, () => openUrl(url))
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}
/** What a person opened or shut stays so when the screen is drawn anew. */
const FOLDS = {}
const fold = (key, open, title, ...children) => h('details', { open: FOLDS[key] ?? open }, h('summary', { onclick: (e) => { FOLDS[key] = !e.currentTarget.parentNode.open } }, title), children)

const field = (label, control, hint) => h('label', { class: 'field' }, h('span', {}, label), control, hint && h('span', { class: 'hint' }, hint))
const input = (name, value = '', extra = {}) => h('input', { name, value, autocomplete: 'off', spellcheck: 'false', ...extra })
const area = (name, value = '', extra = {}) => h('textarea', { name, value, ...extra })

/** What was typed into each form and is not saved yet, by name. The screen may be drawn anew at any time. */
const FORMS = {}
const formOf = (id) => (FORMS[id] ??= { values: {}, wrong: '', busy: false })
/** A form with one button. The button waits for the work, and what went wrong stays under it. `work` gets all fields, those a person
 * changed, and a function that forgets these once they are saved. */
function form(id, children, label, work, extra = []) {
  const now = formOf(id)
  const key = (f) => (f.type === 'checkbox' ? 'checked' : 'value')
  const el = h('form', { id, novalidate: true, oninput: (e) => { if (e.target.name) now.values[e.target.name] = e.target[key(e.target)] }, onsubmit: async (e) => {
    e.preventDefault()
    if (now.busy) return
    const sent = { ...now.values }
    Object.assign(now, { busy: true, wrong: '' })
    show()
    try {
      await work(Object.fromEntries([...new FormData(el)].map(([k, v]) => [k, v])), sent, () => {
        for (const k in sent) if (now.values[k] === sent[k]) delete now.values[k]
        const at = document.activeElement
        if (at?.form?.id === id && !(at.name in now.values)) TYPED.saved(at)
      })
    } catch (x) { now.wrong = failText(x) }
    now.busy = false
    show()
  } }, children, h('div', { class: 'bar' }, h('button', { class: 'btn accent go', type: 'submit' }), extra), h('p', { class: 'bad', role: 'alert' }))
  /** The form may have been drawn anew while the work ran. */
  const show = (at = byId(id) ?? el) => {
    const go = at.querySelector('.go')
    go.disabled = now.busy
    go.replaceChildren(...(now.busy ? [spin()] : []), label)
    at.querySelector('.bad[role=alert]').textContent = now.wrong
  }
  for (const f of el.elements) if (f.name in now.values) f[key(f)] = now.values[f.name]
  show(el)
  return el
}

let sayTimer
/** A line at the bottom of the screen. */
function say(text, { error = false, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text)))
  sayTimer = setTimeout(() => put('say'), ms)
}
const sayError = (e) => say(failText(e), { error: true, ms: 6000 })
