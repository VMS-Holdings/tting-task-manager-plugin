// The buttons, boxes and messages the parts of the screen share.
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const select = (value, options, onpick, extra = {}) => h('select', { value: value ?? '', onchange: (e) => onpick(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
/** A list whose chosen name wraps instead of being cut. */
const wrapSelect = (value, options, onpick, extra = {}) => h('span', { class: 'cover' + (extra.class ? ' ' + extra.class : '') },
  h('span', { 'aria-hidden': 'true' }, options.find(([v]) => String(v) === String(value))?.[1] ?? ''), select(value, options, onpick, { ...extra, class: null }))
/** One of a few, all in sight. */
const choice = (name, label, value, options, onpick, { disabled = false } = {}) => h('div', { class: 'seg', role: 'radiogroup', 'aria-label': label }, options.map(([v, text]) =>
  h('label', { 'data-k': `${name}-${v}` }, h('input', { type: 'radio', name, value: v, checked: v === value, disabled, onchange: () => onpick(v) }), h('span', {}, text))))

/** Whether a key belongs to the letters being composed. WebKit sends the Enter that picks them after composing is over, as key 229. */
const composing = (e) => e.isComposing || e.keyCode === 229
/** The second press of a double click lands on whatever took the button's place. */
const single = (work) => (e) => { if (!(e?.detail > 1)) work(e) }
const letters = (s) => [...s].length
function grow(box, most = 200) { box.style.height = 'auto'; box.style.height = `${Math.min(box.scrollHeight + box.offsetHeight - box.clientHeight, most)}px` }

/** A named box with what is wrong with it below. `group` when the box is more than one input. */
const field = (label, control, { bad, tags = null, notes = [], group = false, cls = '' } = {}) =>
  h(group ? 'div' : 'label', { class: 'field ' + cls, role: group ? 'group' : null, 'aria-label': group ? label : null },
    h('span', { class: 'name' }, label, tags), control, notes.filter(Boolean).map((x) => h('span', { class: 'hint' }, x)), bad && h('span', { class: 'bad', role: 'alert' }, t(bad)))
const invalid = (bad) => ({ 'aria-invalid': bad ? 'true' : null })
/** Goes to the first box marked as wrong. */
const toWrong = (root) => root?.querySelector('[aria-invalid]')?.focus()

let sayTimer
const unsay = () => { clearTimeout(sayTimer); paint('say') }
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  unsay()
  paint('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { unsay(); act[1]() }, 'plain')))
  sayTimer = setTimeout(unsay, ms)
}
/** Two sentences one after the other. */
const andThen = (a, b) => a + (['ja', 'zh-Hans'].includes(lang) ? '。' : '. ') + b
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
