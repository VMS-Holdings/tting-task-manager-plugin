// Values as people read them, and changing one where it stands.
const DECIMALS = { KRW: 0, USD: 2, JPY: 0, CNY: 2, EUR: 2, BRL: 2 }
const scale = () => 10 ** DECIMALS[S.settings.currency]
/** An amount of the smallest unit, without decimals that are zero. */
function money(n) {
  if (n == null) return t('none')
  const whole = n % scale() === 0
  const digits = whole ? 0 : DECIMALS[S.settings.currency]
  return t(`money.${S.settings.currency}`, { n: new Intl.NumberFormat(lang, { minimumFractionDigits: digits, maximumFractionDigits: digits }).format(n / scale()) })
}
/** What a person wrote as an amount, in the smallest unit. Null when empty, NaN when it is no amount. */
function readMoney(text) {
  const s = text.replace(/[\s\u00a0\u202f']/g, '')
  if (!s) return null
  const point = new Intl.NumberFormat(lang).formatToParts(1.5).find((p) => p.type === 'decimal').value
  const n = s.replaceAll(point === ',' ? '.' : ',', '').replace(point, '.')
  const [, part = ''] = n.split('.')
  if (!/^\d+(\.\d+)?$/.test(n) || /[1-9]/.test(part.slice(DECIMALS[S.settings.currency]))) return NaN
  return Math.round(Number(n) * scale())
}
/** A whole number, also with points or commas between its thousands. Undefined for 7.5: the point is no thousands sign there. */
function readWhole(text) {
  const s = text.replace(/[\s\u00a0\u202f'%]/g, '')
  if (!s) return null
  return /^(\d+|\d{1,3}(\.\d{3})+|\d{1,3}(,\d{3})+)$/.test(s) ? Number(s.replace(/[.,]/g, '')) : undefined
}
/** Why what is written in a field of this type is no value. */
const badKey = (type) => ({ date: 'bad.date', int: 'bad.whole', percent: 'bad.percent' })[type] ?? 'bad.number'
const editMoney = (n) => (n == null ? '' : new Intl.NumberFormat(lang, { maximumFractionDigits: DECIMALS[S.settings.currency] }).format(n / scale()))

// ---------- days and times ----------
const asDate = (iso) => { const [y, m, d] = iso.split('-').map(Number); return new Date(y, m - 1, d) }
const isoOf = (date) => `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`
const isoDay = (ms) => isoOf(new Date(ms))
const plusDays = (iso, n) => { const d = asDate(iso); d.setDate(d.getDate() + n); return isoOf(d) }
/** The same day `n` months later, or the last day of that month. */
function plusMonths(iso, n) {
  const [y, m, d] = iso.split('-').map(Number)
  const last = new Date(y, m - 1 + n + 1, 0)
  return isoOf(new Date(last.getFullYear(), last.getMonth(), Math.min(d, last.getDate())))
}
const daysBetween = (a, b) => Math.round((asDate(b) - asDate(a)) / 864e5)
const NEAR = { '-1': 'when.yesterday', 0: 'when.today', 1: 'when.tomorrow' }
/** Today, tomorrow and yesterday by name, the year only for a day of another year that is far away. */
function dayText(iso, { near = true } = {}) {
  if (!iso) return t('none')
  const word = near && NEAR[daysBetween(S.today, iso)]
  if (word) return t(word)
  return new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', ...(iso.slice(0, 4) !== S.today.slice(0, 4) && Math.abs(daysBetween(S.today, iso)) > 180 && { year: 'numeric' }) }).format(asDate(iso))
}
const timeText = (ms) => new Intl.DateTimeFormat(lang, { timeStyle: 'short' }).format(ms)
const clockText = (hhmm) => { const [a, b] = hhmm.split(':').map(Number); return timeText(new Date(2026, 0, 1, a, b)) }
const momentText = (ms) => (ms == null ? t('none') : `${dayText(isoDay(ms))} ${timeText(ms)}`)
const dueText = (act) => (act.due ? [dayText(act.due), act.due_time && clockText(act.due_time)].filter(Boolean).join(' ') : t('none'))
/** For `<input type=date>` and `<input type=time>`, and back. */
const dayTime = (ms) => { const d = new Date(ms); return [isoOf(d), `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`] }
const msOf = (day, time) => { const d = asDate(day); const [a, b] = (time || '00:00').split(':').map(Number); d.setHours(a, b); return d.getTime() }

// ---------- fields ----------
const fieldOf = (kind, key) => S.fields[kind].find((f) => f.key === key)
const stageOf = (id) => S.stages.find((s) => s.id === id)
const stageCls = (s) => (s.kind === 'open' ? `c${s.color}` : s.kind)
const stagePill = (id) => { const s = stageOf(id); return s ? pill(s.name, stageCls(s)) : pill(t('none')) }
const LIFE_CLS = { subscriber: 'c8', lead: 'c1', prospect: 'c2', qualified: 'c3', opportunity: 'c5', customer: 'c7', evangelist: 'c6', other: 'c8' }
/** The value of any field of a record, worked out or saved. */
function valueOf(rec, key) {
  if (key === 'name') return rec.name
  if (key === 'created') return rec.created_at
  if (key === 'company') return rec.kind === 'deal' || rec.kind === 'contact' ? (rec.primary?.kind === 'company' ? rec.primary : null) : null
  if (key === 'contact') return rec.contact ?? null
  if (key === 'next_activity') return rec.calc.next
  if (key in rec.v) return rec.v[key]
  return rec.calc[key] ?? null
}
/** One value as plain text. */
function plain(kind, key, value) {
  if (value === null || value === undefined || value === '') return t('none')
  const { type } = fieldOf(kind, key) ?? { type: 'text' }
  if (key === 'next_activity') return value.at ? momentText(value.at) : [dayText(value.date), value.time && clockText(value.time)].filter(Boolean).join(' ')
  if (type === 'money') return money(value)
  if (type === 'date') return dayText(value)
  if (type === 'moment') return dayText(isoDay(value))
  if (type === 'choice') return t(`opt.${key}.${value}`)
  if (type === 'stage') return stageOf(value)?.name ?? t('none')
  if (type === 'percent') return t('percent', { n: value })
  if (type === 'flag') return t(value ? 'flag.yes' : 'flag.no')
  if (key === 'quiet_days' || key === 'stage_days') return t('days', { n: value })
  if (type === 'int') return comma(value)
  if (type === 'company') return value.name
  return String(value)
}
const levelMark = (p) => h('span', { class: 'level ' + p }, t(`opt.priority.${p}`))
/** One value with its colors and links. */
function showValue(rec, key) {
  const value = valueOf(rec, key)
  if (value == null || value === '') return h('span', { class: 'none' }, t('none'))
  const { type } = fieldOf(rec.kind, key)
  if (type === 'stage') return stagePill(value)
  if (key === 'lifecycle') return pill(t(`opt.lifecycle.${value}`), LIFE_CLS[value])
  if (key === 'priority') return levelMark(value)
  if (type === 'company') return h('button', { class: 'link', type: 'button', onclick: () => openRecord(value.id) }, value.name)
  if (type === 'url') return h('button', { class: 'link', type: 'button', onclick: () => openUrl(/^https?:/.test(value) ? value : `https://${value}`) }, value)
  if (key === 'close' && rec.calc.close_late) return h('span', { class: 'late' }, `${dayText(value)} · ${t('when.late')}`)
  return plain(rec.kind, key, value)
}

// ---------- a field to write in ----------
/**
 * The control for a field: `{ node, read, focus }`. `read()` gives the value to save, or `undefined` when what is written is no value.
 * `extra` goes onto the control; its id is `f-<key>`.
 */
function control(kind, key, value, extra = {}) {
  const f = fieldOf(kind, key)
  const base = { id: `f-${key}`, 'aria-label': t(`field.${key}`), ...extra }
  const select = (options) => {
    const node = h('select', base, options.map(([v, text]) => h('option', { value: v ?? '' }, text)))
    node.value = value ?? ''
    return node
  }
  const text = (more = {}) => h('input', { ...base, value: value ?? '', maxlength: 300, autocomplete: 'off', ...more })
  const plainRead = (node) => () => node.value.trim() || null
  let node, read
  if (f.type === 'choice') { node = select([[null, t('edit.empty')], ...f.options.map((o) => [o, t(`opt.${key}.${o}`)])]); read = plainRead(node) }
  else if (f.type === 'stage') { node = select(S.stages.map((s) => [s.id, s.name])); read = () => Number(node.value) }
  else if (f.type === 'owner') { node = ownerSelect(value, base); read = () => node.value || null }
  else if (f.type === 'long') { node = h('textarea', { ...base, rows: 3, maxlength: 5000 }, value ?? ''); read = plainRead(node) }
  else if (f.type === 'date') { node = h('input', { ...base, type: 'date', value: value ?? '', max: '2200-12-31' }); read = () => (node.validity.badInput ? undefined : node.value || null) }
  else if (f.type === 'money') { node = text({ value: editMoney(value), inputmode: 'decimal' }); read = () => { const n = readMoney(node.value); return Number.isNaN(n) ? undefined : n } }
  else if (f.type === 'int' || f.type === 'percent') { node = text({ inputmode: 'numeric' }); read = () => readWhole(node.value) }
  else { node = text({ type: { email: 'email', phone: 'tel', url: 'url' }[f.type] ?? 'text' }); read = plainRead(node) }
  return { node, read, focus: () => { node.focus(); node.select?.() } }
}
const NEW_OWNER = '\u0000new'
/** The names there are, those of the staff list, and a line for writing a new one. */
function ownerSelect(value, extra = {}) {
  const names = [...new Set([...S.owners.map((o) => o.name), ...(value ? [value] : [])])]
  const node = h('select', extra)
  const fill = (chosen) => {
    const staff = (SUGGESTED.staff ?? []).filter((p) => !names.includes(p.name))
    node.replaceChildren(h('option', { value: '' }, t('edit.empty')), ...names.map((n) => h('option', { value: n }, n)),
      ...(staff.length ? [h('optgroup', { label: t('from.hr_records') }, staff.map((p) => h('option', { value: p.name, 'data-staff': p.id }, p.dept ? `${p.name} · ${p.dept}` : p.name)))] : []), h('option', { value: NEW_OWNER }, t('owner.new')))
    node.value = chosen ?? ''
  }
  let last = value ?? ''
  fill(last)
  suggestNames().then(() => { if (node.isConnected && document.activeElement !== node) fill(node.value) })
  node.addEventListener('change', async () => {
    if (node.value === NEW_OWNER) {
      node.value = last
      const name = await askText(node, t('owner.new'))
      if (!name) return
      names.push(name)
      S.owners = (await call('owner.add', { name })).owners
      fill(name)
      node.dispatchEvent(new Event('change', { bubbles: true }))
    } else {
      const id = node.selectedOptions[0]?.dataset.staff
      if (id) S.owners = (await call('owner.add', { name: node.value, plugin: 'hr_records', row: id })).owners
    }
    last = node.value
  })
  return node
}
/** Names other plugins have. Asked once a minute at most, and never waited for by the screen. */
const SUGGESTED = { at: 0, asking: null, staff: [], companies: [], read_on: null }
function suggestNames() {
  if (SUGGESTED.asking || Date.now() - SUGGESTED.at < 60_000) return SUGGESTED.asking ?? Promise.resolve(SUGGESTED)
  SUGGESTED.asking = call('suggest.names').then((got) => Object.assign(SUGGESTED, got), () => {}).then(() => { SUGGESTED.at = Date.now(); SUGGESTED.asking = null; return SUGGESTED })
  return SUGGESTED.asking
}
/** One short text asked for next to `anchor`. Null when the person closes it. */
function askText(anchor, label, value = '') {
  return new Promise((resolve) => {
    const input = h('input', { 'aria-label': label, value, maxlength: 80 })
    const done = () => { const v = input.value.trim(); own.remove(); resolve(v || null) }
    input.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); done() } })
    const own = popover(anchor, h('div', { class: 'edit' }, field(label, input), h('div', { class: 'edit-foot' }, btn(t('do.save'), done, 'accent small'))), { cls: 'edit-box', label, onclose: () => resolve(null) })
  })
}

// ---------- changing one value ----------
/** Shows what stood in the way of a change and gives false. `ctx`: `{ kind, again(more), restore() }`. */
function answerOk(answer, ctx = {}) {
  if (!answer) return true
  if (answer.dup) {
    const { id, name, trashed } = answer.dup
    say(t(trashed ? 'dup.trash' : 'dup.title', { name }), { error: true, ms: 10_000, acts: [trashed ? [t('do.restore'), () => run(() => call('rec.restore', { ids: [id] })).then(() => openRecord(id))] : [t('do.open'), () => openRecord(id)]] })
  } else if (answer.bad) say(answer.bad.map((b) => `${t(`field.${b.field}`)}: ${t(b.error)}`).join(' '), { error: true })
  else if (answer.clash) say(t('clash.title', { value: answer.clash.now_text }), { error: true, ms: 30_000, acts: [...(ctx.again ? [[t('clash.mine'), () => ctx.again(answer.clash)]] : []), [t('clash.theirs'), reload]] })
  else if (answer.gone) {
    const again = { trash: ctx.restore && [t('gone.restore'), ctx.restore], merged: [t('gone.see'), () => openRecord(answer.into)] }[answer.gone]
    say(t(`gone.${answer.gone}`), { error: true, ms: 30_000, acts: again ? [again] : [] })
  } else return !answer.missing
  return false
}
/** Saves fields of a record. Gives the answer when it was saved, else null, with the reason on the screen. */
async function saveFields(rec, set, was, more = {}) {
  const answer = await run(() => call('rec.edit', { id: rec.id, set, was, ...more }))
  if (!answer) return null
  if (answer.missing) {
    const fill = await askMissing(answer, rec)
    return fill ? saveFields(rec, { ...set, ...fill }, was, more) : null
  }
  const ok = answerOk(answer, {
    again: ({ field: key, now }) => saveFields(rec, set, { ...was, [key]: now }, more),
    restore: async () => { await run(() => call('rec.restore', { ids: [rec.id] })); saveFields(rec, set, was, more) },
  })
  return ok ? answer : null
}
/** A small box over the value: Enter or a press outside saves, Escape leaves it as it was. */
function editValue(anchor, rec, key) {
  const f = fieldOf(rec.kind, key)
  if (!f?.edit) return
  if (f.type === 'email' || f.type === 'domain') return editAddresses(anchor, rec, f.type)
  if (key === 'stage') return menu(anchor, S.stages.map((s) => ({ text: s.name, on: s.id === rec.v.stage, work: () => s.id !== rec.v.stage && moveDeals([rec.id], s.id, { was: rec.v.stage }) })))
  const was = rec.v[key] ?? null
  const c = control(rec.kind, key, was)
  const bad = h('span', { class: 'bad', role: 'alert' })
  const save = async () => {
    const value = c.read()
    if (value === undefined) return wrong(badKey(f.type))
    if (value === was) return own.remove()
    const answer = await call('rec.edit', { id: rec.id, set: { [key]: value }, was: { [key]: was } }).catch((e) => (sayError(e), null))
    if (answer?.bad) return wrong(answer.bad[0].error)
    own.remove()
    if (!answer) return
    if (answerOk(answer, { again: ({ now }) => saveFields(rec, { [key]: value }, { [key]: now }), restore: () => run(() => call('rec.restore', { ids: [rec.id] })).then(() => saveFields(rec, { [key]: value }, {})) })) {
      undoable(t('say.saved'), answer.batch)
      reload()
    }
  }
  const wrong = (error) => { bad.textContent = t(error); c.node.setAttribute('aria-invalid', 'true'); c.node.focus() }
  const own = popover(anchor, h('div', { class: 'edit' }, field(t(`field.${key}`), c.node), bad, h('div', { class: 'edit-foot' }, icoBtn('clock', t('history.title'), () => { own.remove(); openHistory(rec.id, key) }), h('span', { class: 'gap' }), btn(t('do.cancel'), () => own.remove(), 'quiet small'), btn(t('do.save'), save, 'accent small'))), { cls: 'edit-box', label: t('edit.title', { name: t(`field.${key}`) }) })
  own.node.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.isComposing && e.target === c.node && (f.type !== 'long' || e.metaKey || e.ctrlKey)) { e.preventDefault(); save() }
  })
  if (c.node.tagName === 'SELECT') c.node.addEventListener('change', () => { if (c.node.value !== NEW_OWNER) save() })
  own.close = (by) => { if (by === 'escape') own.remove(); else save() }
  c.focus()
  return own
}
/** The emails of a contact or the domains of a company: add, remove, choose the main one. */
function editAddresses(anchor, rec, type) {
  const list = () => (type === 'email' ? rec.emails : rec.domains)
  const input = h('input', { type: type === 'email' ? 'email' : 'text', maxlength: 254, 'aria-label': t(`address.new_${type}`), placeholder: t(`address.new_${type}`) })
  const bad = h('span', { class: 'bad', role: 'alert' })
  const box = h('div', { class: 'edit' })
  const send = async (op, value) => {
    const answer = await call('address', { id: rec.id, op, value }).catch((e) => (sayError(e), null))
    if (answer?.bad) { bad.textContent = t(answer.bad[0].error); return }
    if (!answer || !answerOk(answer)) return
    rec = answer.rec
    input.value = ''
    fill()
    reload()
  }
  const add = () => { if (input.value.trim()) send(list().length ? 'add' : 'main', input.value.trim()) }
  const fill = () => {
    bad.textContent = ''
    box.replaceChildren(...list().map((a) => h('div', { class: 'address' }, h('span', { class: 'gap cut', title: a.value }, a.value),
      a.main ? pill(t('address.main'), 'brand') : btn(t('address.make_main'), () => send('main', a.value), 'quiet small'), icoBtn('x', t('address.remove', { value: a.value }), () => send('remove', a.value), { class: 'small' }))),
    h('div', { class: 'address' }, input, btn(t('address.add'), add, 'small')), bad)
  }
  input.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); add() } })
  fill()
  const own = popover(anchor, box, { cls: 'edit-box', label: t(`field.${type}`) })
  input.focus()
  return own
}
