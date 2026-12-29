// Choosing a subject by writing part of its name, or making one that is not there.
const sameName = (s) => s.replace(/\s+/g, '').toLowerCase()
const usable = () => S.subjects.filter((s) => !s.archived)
let pickers = 0

/** `onpick({ id, name, color })`: `id` is null for no subject. `onmake(name)` takes a new name; without it the subject is made at once. */
function picker({ id, label, onpick, onmake, cls = '' }) {
  let value = { id: null }
  const listId = `options-${++pickers}`
  const button = h('button', { type: 'button', class: 'pick ' + cls, id, 'aria-haspopup': 'listbox' })
  const set = (v) => {
    value = v ?? { id: null }
    button.replaceChildren(dot(value.color), h('span', { class: 'what' }, nameOf(value)), svg('down', 14))
    button.setAttribute('aria-label', `${label}: ${nameOf(value)}`)
  }
  const el = popover(button, (pop, close) => {
    let at = 0, options = []
    const take = (o) => { close(true); o.make ? (onmake ?? make)(o.make) : (set(o), onpick(o)) }
    const make = once(async (name) => {
      const subject = await makeSubject({ name })
      if (!subject) return
      set(subject)
      onpick(subject)
    })
    const draw = () => {
      const text = clean(input.value), q = sameName(text)
      const found = usable().filter((s) => sameName(s.name).includes(q))
      options = [!q && { id: null }, ...found, q && !found.some((s) => sameName(s.name) === q) && { make: text }].filter(Boolean)
      at = Math.max(0, options.findIndex((o) => q ? o.name && sameName(o.name) === q : o.id === value.id))
      list.replaceChildren(...options.map((o, n) => h('button', { type: 'button', role: 'option', id: `${listId}-${n}`, tabindex: -1, class: 'option' + (o.make ? ' new' : ''), onclick: () => take(o) },
        o.make ? svg('plus', 14) : dot(o.color), h('span', { class: 'what' }, o.make ? t('entry.make_subject', { name: o.make }) : nameOf(o)))))
      mark()
    }
    const mark = () => {
      [...list.children].forEach((o, n) => o.setAttribute('aria-selected', String(n === at)))
      input.setAttribute('aria-activedescendant', `${listId}-${at}`)
      list.children[at]?.scrollIntoView({ block: 'nearest' })
    }
    const input = h('input', { type: 'text', role: 'combobox', autocomplete: 'off', 'aria-expanded': 'true', 'aria-controls': listId, 'aria-autocomplete': 'list', 'aria-label': t('entry.find_subject'), placeholder: t('entry.find_subject'), oninput: draw,
      onkeydown: (e) => {
        if (e.isComposing) return
        const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
        if (step) { at = (at + step + options.length) % options.length; mark() }
        else if (e.key === 'Enter') take(options[at])
        else return
        e.preventDefault()
      } })
    const list = h('div', { role: 'listbox', id: listId, class: 'options', 'aria-label': label })
    pop.append(input, list)
    draw()
    input.focus({ preventScroll: true })
  })
  set(null)
  return { el, button, set, get value() { return value } }
}

/** Saves a new subject. One with the same name that was put away is brought back, if the person says so. */
async function makeSubject(set) {
  const r = await call('subject.save', set)
  if (r.wrong) { say(t(r.wrong[0].key), { error: true, ms: 6000 }); return null }
  if (r.archived && !await confirmAsk(t('subject.is_archived_title'), t('subject.is_archived_body', { name: r.archived.name }), t('subject.restore'))) return null
  const { subject } = r.archived ? await call('subject.archive', { id: r.archived.id, on: false }) : r
  await load()
  return subject
}
