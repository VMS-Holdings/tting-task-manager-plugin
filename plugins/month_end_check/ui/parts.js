// What several screens of this plugin use: icons, buttons, how amounts, dates and items are written, dialogs.
// lucide (ISC)
const ICONS = {
  left: '<path d="m15 18-6-6 6-6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  ok: '<path d="M20 6 9 17l-5-5"/>',
  differs: '<path d="M5 9h14"/><path d="M5 15h14"/><path d="m17 4-10 16"/>',
  find: '<circle cx="11" cy="11" r="7"/><path d="m21 21-4.3-4.3"/>',
  link: '<path d="M9 17H7A5 5 0 0 1 7 7h2"/><path d="M15 7h2a5 5 0 1 1 0 10h-2"/><path d="M8 12h8"/>',
  spark: '<path d="m12 3 1.9 5.6 5.6 1.9-5.6 1.9L12 18l-1.9-5.6-5.6-1.9 5.6-1.9z"/>',
  lock: '<rect x="4" y="11" width="16" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>',
  bring: '<path d="M12 3v12"/><path d="m7 10 5 5 5-5"/><path d="M4 21h16"/>',
  plus: '<path d="M12 5v14"/><path d="M5 12h14"/>',
  pen: '<path d="m4 20 1-4L16.5 4.5a2.1 2.1 0 0 1 3 3L8 19z"/>',
  copy: '<rect x="8" y="8" width="13" height="13" rx="2"/><path d="M16 8V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h3"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** `cls`: 'go' for the one main action of a screen, 'quiet', 'danger'. */
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))
const field = (label, control, hint) => h('label', { class: 'field' }, h('span', {}, label), control, hint && h('small', { class: 'hint' }, hint))
const aiTag = () => h('span', { class: 'ai' }, svg('spark', 12), t('ai.tag'))
/** `kind`: look, fit or off. The mark is drawn by the class, so no state is told by its color alone. */
const stateTag = (kind, text) => h('span', { class: `state ${kind}` }, text)

// ---------- how things are written ----------
const money = (n) => (n == null ? t('unit.none') : t('unit.won', { n }))
const hours = (minutes) => t('unit.hours', { n: new Intl.NumberFormat(lang, { maximumFractionDigits: 1 }).format(minutes / 60) })
const utc = (iso) => new Date(`${iso.length === 7 ? `${iso}-01` : iso}T00:00:00Z`)
const dateText = (iso, options) => (iso ? new Intl.DateTimeFormat(lang, { timeZone: 'UTC', ...options }).format(utc(iso)) : t('unit.none'))
/** December 18 */
const day = (iso) => dateText(iso, { month: 'long', day: 'numeric' })
/** 12. 18. in a table */
const shortDay = (iso) => dateText(iso, { month: 'numeric', day: 'numeric' })
const fullDay = (iso) => dateText(iso, { dateStyle: 'medium' })
const monthName = (month) => dateText(month, { year: 'numeric', month: 'long' })
const when = (at) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(at)
const moveMonth = (month, by) => { const [y, m] = month.split('-').map(Number); return new Date(Date.UTC(y, m - 1 + by, 1)).toISOString().slice(0, 7) }

/** What a figure is called and how its value reads. The value of `minutes` is shown in hours. */
const figureName = (f) => { const [id] = f.id.split('.'); return t(`figure.${id}`, { project: f.project ?? '' }) }
function unitValue(unit, value, of) {
  if (unit === 'won') return money(value)
  if (unit === 'minutes') return hours(value)
  if (unit === 'signs') return of == null ? t('unit.times', { n: value }) : t('figure.signed_of', { signed: value, needed: of })
  return t(`unit.${unit}`, { n: value })
}
const figureValue = (f, value = f.value) => unitValue(f.unit, value, f.of)

/** An item of the list: `title`, `diff` on the right, `sub` under them. */
function issueWords({ kind, amount, vars: v }) {
  const won = money(amount)
  switch (kind) {
    case 'share': return {
      title: t('issue.share.title', { name: v.name }),
      diff: v.rest < v.amount ? t('issue.share.short', { amount: money(v.rest) }) : won,
      sub: v.candidates ? t(v.candidates === 1 ? 'issue.share.one' : 'issue.share.many', { n: v.candidates, payer: v.payer }) : t('issue.share.none'),
    }
    case 'stray': return { title: t('issue.stray.title', { payer: v.payer }), diff: won, sub: t('issue.stray.sub', { date: day(v.date) }) }
    case 'spend': return {
      title: t('issue.spend.title', { code: v.code }),
      diff: t(`issue.spend.${v.case}`, { amount: money(Math.abs(v.diff)) }),
      sub: v.parts.length ? t('issue.spend.sub', { parts: v.parts.map((p) => `${p.project} ${comma(p.amount)}`).join(' + '), net: comma(v.net) }) : t('issue.spend.sub_none', { net: comma(v.net) }),
    }
    case 'sign': return {
      title: t('issue.sign.title', { user_no: v.user_no, date: day(v.date) }),
      diff: t('issue.sign.diff'),
      sub: [v.project, v.minutes != null && t('unit.minutes', { n: v.minutes }), t(v.journal ? 'issue.sign.journal' : 'issue.sign.no_journal')].filter(Boolean).join(' · '),
    }
    case 'voucher': return { title: t('issue.voucher.title', { date: day(v.date) }), diff: won, sub: v.summary }
    case 'tx': return { title: t(`issue.tx.${v.dir}`, { date: day(v.date) }), diff: won, sub: t('issue.tx.sub', { payer: v.payer, memo: v.memo }) }
    case 'balance': return { title: t('issue.balance.title'), diff: money(Math.abs(v.diff)), sub: t('issue.balance.sub', { book: money(v.book), bank: money(v.bank) }) }
    case 'approval': return { title: t(`issue.approval.${v.case}`, { no: v.no, status: v.status ? t(`value.${v.status}`) : '' }), diff: won, sub: t('issue.approval.sub', { date: day(v.date), summary: v.summary }) }
    case 'doc': return {
      title: t('issue.doc.title', { doc: v.doc, figure: figureName({ id: v.figure, project: v.project }) }),
      diff: t(v.diff < 0 ? 'issue.doc.less' : 'issue.doc.more', { amount: unitValue(v.unit, Math.abs(v.diff)) }),
      sub: t('issue.doc.sub', { value: unitValue(v.unit, v.value), now: unitValue(v.unit, v.now) }),
    }
  }
}
/** A value of a column as a person reads it. */
function columnValue(name, value) {
  if (value === null || value === '' || value === undefined) return t('unit.empty')
  if (['amount', 'balance', 'plan', 'opening', 'book_balance', 'cancelled'].includes(name) && typeof value !== 'boolean' && /^-?\d+$/.test(value)) return money(Number(value))
  if (typeof raw(`value.${value}`) === 'string') return t(`value.${value}`)
  if (/^\d{4}-\d\d-\d\d$/.test(value)) return fullDay(value)
  return String(value)
}
/** One line of the history. The server sends amounts and dates as they are. */
function logWords({ act, vars }) {
  const v = { ...vars }
  if (v.table) v.table = t(`table.${v.table}`)
  if (v.field) { for (const k of ['was', 'now']) v[k] = columnValue(v.field, v[k]); v.field = t(`field.${v.field}`) }
  if (typeof v.amount === 'number') v.amount = money(v.amount)
  return t(`log.${act}`, v)
}

// ---------- the line at the bottom ----------
let sayTimer
/** `act`: `[label, work]`, one thing to do about it. With one the line stays longer. */
function say(text, { error = false, act = null, ms = act ? 8000 : 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  // An open dialog covers everything outside of it.
  ;(document.querySelector('dialog.own[open]') ?? document.body).append(byId('say'))
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() })))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
/** After a change: what happened, and the way back when the server gave one. */
const sayDone = (text, undo) => say(text, undo ? { act: [t('said.undo'), () => run(async () => { await call('undo', { token: undo }); say(t('said.undone')) })] } : {})
async function copyText(text, said = t('said.copied')) {
  try { await navigator.clipboard.writeText(text) } catch {
    const box = h('textarea', { value: text, 'aria-hidden': 'true', style: 'position:fixed;opacity:0' })
    ;(document.querySelector('dialog[open]') ?? document.body).append(box)
    box.select()
    const ok = document.execCommand('copy')
    box.remove()
    if (!ok) { say(t('said.copy_failed'), { error: true, ms: 6000 }); return false }
  }
  if (said) say(said)
  return true
}

// ---------- dialogs ----------
/**
 * Opens a dialog over the screen and gives back `{ box, body, foot, close }`. Escape and the cross close it, and the focus goes back
 * to the button that opened it. `dirty()` true: asks before what was typed is lost.
 */
function openDialog({ title, body = [], foot = [], id, dirty = () => false, onclose = () => {} }) {
  const from = document.activeElement
  const inner = h('div', { class: 'body' }, body)
  const footer = h('footer', {}, foot)
  const shut = () => { if (box.contains(byId('say'))) document.body.append(byId('say')); box.close(); box.remove(); onclose(); if (from?.isConnected) from.focus() }
  const close = async (sure = false) => { if (sure === true || !dirty() || await confirmAsk(t('ask.leave_title'), t('ask.leave_body'), t('ask.leave_yes'), true)) shut() }
  const box = h('dialog', { id, class: 'own', 'aria-label': title, oncancel: (e) => { e.preventDefault(); close() } },
    h('header', {}, h('h2', {}, title), icoBtn('x', t('edit.close'), () => close())), inner, footer)
  document.body.append(box)
  box.showModal()
  return { box, body: inner, foot: footer, close }
}
