// The history: who changed what and when. Nothing here can be changed.
const L = { args: null, member: null, from: '', to: '', pages: 1 }
const logOpen = new Set()

SCREENS.log = {
  async load(args) {
    if (L.args !== args) {
      Object.assign(L, { args, member: null, from: '', to: '', pages: 1 })
      if (args.member_id) L.member = (await call('members.get', { id: args.member_id, at: '' })).member
    }
    const rows = []
    let more = true
    for (let i = 0; i < L.pages && more; i++) {
      const page = await call('log', { member_id: L.member?.id ?? null, from: L.from, to: L.to, before: rows.at(-1)?.id ?? null })
      rows.push(...page.rows)
      more = page.more
    }
    return { rows, more }
  },
  draw(d) {
    const wrong = L.from && L.to && L.from > L.to
    const pick = memberBox(L.member, (m) => { if (m?.id !== L.member?.id) { L.member = m; L.pages = 1; load() } }, { id: 'log-member', label: t('log.member_all') })
    pick.querySelector('input').placeholder = t('log.member_all')
    const day = (key) => (v) => { L[key] = v; L.pages = 1; load() }
    const days = []
    for (const row of d.rows) { const on = logDay(row.at); if (days.at(-1)?.on !== on) days.push({ on, rows: [] }); days.at(-1).rows.push(row) }
    return [titleLine(t('log.title'), t('log.lead')),
      h('div', { class: 'bar' }, h('div', { class: 'logwho' }, pick), L.member && icoBtn('x', t('log.member_all'), () => { L.member = null; L.pages = 1; load() }, { id: 'log-clear' }),
        h('div', { class: 'range' }, dateBox(L.from, day('from'), { id: 'log-from', label: t('common.from'), blank: t('common.blank_from') }), h('span', { class: 'hint', 'aria-hidden': 'true' }, '~'), dateBox(L.to, day('to'), { id: 'log-to', label: t('common.to'), blank: t('common.today') }))),
      wrong ? h('p', { class: 'wrong', role: 'alert' }, t('moves.order'))
        : !d.rows.length ? h('p', { class: 'quiet' }, t(L.member || L.from || L.to ? 'common.none' : 'log.empty'))
          : days.map((g) => h('section', { class: 'logday' }, h('h2', {}, g.on), g.rows.map((row) => logLine(row, { day: false })))),
      !wrong && d.more && h('div', { class: 'bar middle' }, btn(t('common.more'), () => { L.pages++; load() }, '', { id: 'more' }))]
  },
}

const logDay = (at) => { const d = new Date(at); return dayOf(d.getFullYear(), d.getMonth() + 1, d.getDate()) }
const logTime = (at) => { const d = new Date(at); return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}` }
const MONEY_FIELDS = ['unit', 'amount', 'paid', 'closed']
const kindName = (k) => [`split.${k}`, `change.${k}`, `kind.${k}`].map((key) => (typeof raw(key) === 'string' ? t(key) : null)).find(Boolean) ?? k
function logValue(key, v) {
  if (v == null || v === '' || (Array.isArray(v) && !v.length)) return '-'
  if (Array.isArray(v)) return v.join(', ')
  if (typeof v === 'number') return MONEY_FIELDS.includes(key) ? money(v) : comma(v)
  return key === 'kind' ? kindName(v) : String(v)
}
function logText({ act, vars = {}, twin = null }) {
  const v = { ...vars }
  if ('name' in v) v.name = v.name ?? t('log.gone')
  if (vars.name && twin) v.name = `${vars.name} (${tellApart(twin)})`
  if ('payer' in v) v.payer = v.payer || t('deposits.no_name')
  if (typeof v.money === 'number') v.money = money(v.money)
  if (v.kind) v.kind = kindName(v.kind)
  return t(`log.${act}`, v)
}
/** One line of the history: when, who, what, and unfolded what it was before and after. Also used on the page of a member. */
function logLine(row, options) {
  const withDay = options?.day !== false
  const keys = [...new Set([...Object.keys(row.before ?? {}), ...Object.keys(row.after ?? {})])]
  const text = logText(row)
  const open = () => logOpen.has(row.id)
  const more = h('div', { class: 'logmore', hidden: !open() }, keys.length > 0 && h('table', {}, h('thead', {}, h('tr', {}, h('td'), h('th', { scope: 'col' }, t('log.before')), h('th', { scope: 'col' }, t('log.after')))),
    h('tbody', {}, keys.map((k) => h('tr', {}, h('th', { scope: 'row' }, t(`field.${k}`)), h('td', {}, logValue(k, row.before?.[k])), h('td', {}, logValue(k, row.after?.[k])))))))
  const chev = keys.length > 0 && h('button', { type: 'button', class: 'icon', id: `log-${row.id}`, 'aria-expanded': open() ? 'true' : 'false', 'aria-label': `${text} ${t(open() ? 'common.shut' : 'common.open')}`, onclick: toggle }, h('span', { class: 'chev' }, svg('down', 16)))
  async function toggle() {
    const to = !open()
    to ? logOpen.add(row.id) : logOpen.delete(row.id)
    chev.setAttribute('aria-expanded', String(to))
    chev.setAttribute('aria-label', `${text} ${t(to ? 'common.shut' : 'common.open')}`)
    if (to) more.hidden = false
    await fold(more, { open: to })
    if (!to && !open()) { more.hidden = true; more.getAnimations().forEach((a) => a.cancel()) }
  }
  return h('div', { class: `logline ${keys.length ? 'press' : ''}`, 'data-id': row.id },
    h('div', { class: 'logrow', onclick: keys.length ? (e) => { if (!e.target.closest('button') && !String(getSelection())) toggle() } : null },
      h('span', { class: 'when' }, withDay && h('span', {}, `${logDay(row.at)} `), logTime(row.at)), chip(t(`log.${row.who}`), { person: '', assistant: 'ai', auto: 'ok' }[row.who] ?? ''), h('span', { class: 'what' }, text), chev || h('span')), more)
}
