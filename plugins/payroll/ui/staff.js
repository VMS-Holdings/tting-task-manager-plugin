// The staff tab, and the window of one person: who they are, and what they are paid from each month on.
let P = null
const F = { find: '', left: false }

// An empty ledger tab has buttons with the same ids, so this one holds nothing while it is hidden.
new MutationObserver(() => { if (byId('view-staff').hidden) clear('view-staff') }).observe(byId('view-staff'), { attributes: true, attributeFilter: ['hidden'] })

const sinceText = (month) => t('staff.since', { month: monthText(month) })
const fold = (id, text, open, onclick) => h('button', { type: 'button', class: 'fold', id, 'aria-expanded': String(open), onclick }, h('span', { class: 'turn' + (open ? ' on' : '') }, svg('right', 14)), text)
/** A month as two lists: WebKit has no field for one. */
function monthPick(id, label, value, onpick, { bad = null, hint = null } = {}) {
  const at = value.split('-'), now = Number(S.today.slice(0, 4))
  const from = Math.min(2026, now, +at[0]), to = Math.max(now + 2, +at[0])
  const pick = (n) => (v) => { at[n] = v; onpick(at.join('-')) }
  const years = Array.from({ length: to - from + 1 }, (_, i) => String(from + i)), months = Array.from({ length: 12 }, (_, i) => two(i + 1))
  return h('div', { class: 'field', role: 'group', 'aria-label': label }, h('span', { class: 'label' }, label), h('div', { class: 'months' },
    select(at[0], years.map((y) => [y, dates({ year: 'numeric' }).format(dateOf(y + '-01'))]), pick(0), { id: id + '-year', 'aria-label': `${label} ${t('staff.year')}`, 'aria-invalid': bad && 'true' }),
    select(at[1], months.map((m) => [m, t('common.months').split('|')[m - 1]]), pick(1), { id: id + '-month', 'aria-label': `${label} ${t('staff.month')}`, 'aria-invalid': bad && 'true' })),
  bad ? h('span', { class: 'bad' }, bad) : hint && h('span', { class: 'hint' }, hint))
}

// ---------- the table ----------
const staffStart = () => [
  btn(t('staff.paste'), openRoster, 'accent', { id: 'open-roster' }),
  btn(t('staff.add'), () => openPerson(null), '', { id: 'add-staff' }),
  S.can_sample && btn(t('staff.sample'), loadSample, '', { id: 'load-sample' })]
let rows = []
function drawStaff() {
  drawAround(() => paint('view-staff', [P.people, S.can_sample, HR], () => {
    rows = []
    if (!P.people.length) return h('div', { class: 'first' }, h('h1', {}, t('staff.empty_title')), h('p', {}, t('staff.empty')), h('div', { class: 'acts' }, HR?.rows.length > 0 && btn(t('hr.bring'), openHr, '', { id: 'open-hr' }), staffStart()), HR?.old && h('p', { class: 'hint' }, t('hr.old')))
    const cols = ['name', 'dept', 'title', 'joined', 'left', 'base', 'fixed', 'hourly', 'family', 'status'], nums = ['base', 'fixed', 'hourly', 'family']
    const head = { base: t('item.base'), fixed: t('staff.fixed'), hourly: t('staff.hourly'), family: t('staff.family_short'), status: t('staff.status') }
    const cell = { joined: (p) => dayText(p.joined), left: (p) => dayText(p.left), family: (p) => p.family == null ? '' : comma(p.family), status: (p) => p.status === 'here' ? t('staff.here') : tag(t('staff.' + p.status), p.status === 'no_terms' ? 'warn' : ''),
      dept: (p) => p.dept, title: (p) => p.title }
    const line = (p) => {
      const tr = h('tr', { 'data-id': p.id, onclick: () => openPerson(p.id) },
        h('th', { scope: 'row' }, h('button', { type: 'button', class: 'staff-name', 'data-key': 'person' + p.id }, p.name), p.number && h('span', { class: 'opt' }, p.number)),
        cols.slice(1).map((k) => h('td', { class: nums.includes(k) ? 'num' : '' }, cell[k] ? cell[k](p) : p[k] == null ? '' : money(p[k]))))
      rows.push({ tr, left: p.status === 'left', text: [p.name, p.number, p.dept].join('\n').toLowerCase() })
      return tr
    }
    return [
      h('div', { class: 'bar' },
        h('input', { type: 'search', id: 'staff-find', value: F.find, placeholder: t('staff.find'), 'aria-label': t('staff.find'), oninput: (e) => { F.find = e.target.value; sift() } }),
        check(t('staff.with_left'), F.left, (on) => { F.left = on; sift() }, { id: 'with-left' }),
        h('span', { class: 'hint', id: 'staff-count', role: 'status' }), h('span', { class: 'gap' }),
        btn(t('staff.export'), exportStaff, '', { id: 'export-staff' }), btn(t('staff.paste'), openRoster, '', { id: 'open-roster' }), btn([svg('plus', 15), t('staff.add')], () => openPerson(null), 'accent', { id: 'add-staff' })),
      hrNote(),
      h('div', { class: 'scroll', id: 'staff-scroll' }, h('table', { class: 'table pin press' },
        h('thead', {}, h('tr', {}, cols.map((k) => h('th', { scope: 'col', class: nums.includes(k) ? 'num' : '' }, head[k] ?? t('common.' + k))))), h('tbody', {}, P.people.map(line)))),
      h('p', { class: 'empty', id: 'staff-none', hidden: true }, t('staff.not_found'))]
  }))
  sift()
}
function sift() {
  if (!rows.length) return
  const words = F.find.toLowerCase().split(/\s+/).filter(Boolean)
  let n = 0
  for (const r of rows) { r.tr.hidden = (r.left && !F.left) || !words.every((w) => r.text.includes(w)); n += !r.tr.hidden }
  show('staff-scroll', n > 0)
  show('staff-none', !n)
  put('staff-count', t('staff.count', { n }))
}
const exportStaff = () => once('export-staff', async () => { if (await confirmAsk(t('staff.export_title'), t('common.has_pay'), t('staff.export'))) await saveFiles({ what: 'staff' }) })

// ---------- one person ----------
/** `v`: what is typed about the person, `was` as it is saved. `set`: the terms in the fields, the same way. `bad`: reasons, by field. */
let M = null
const INFO = ['name', 'number', 'dept', 'title', 'joined', 'left'], BASES = ['pension_base', 'health_base'], INSURED = ['pension', 'health', 'employ'], RARE = ['hours', 'day_hours', 'health_base', 'tax']
const bare = (f) => JSON.stringify({ ...f, since: '' })
const typedWon = (n) => n == null ? '' : comma(n)
function setOf(terms, was) {
  const f = { ...terms, amounts: Object.fromEntries(P.items.map((i) => [i.id, terms.amounts[i.id] ? comma(terms.amounts[i.id]) : ''])) }
  for (const k of BASES) f[k] = typedWon(terms[k])
  for (const k of ['hours', 'day_hours', 'family', 'kids', 'infants', 'tax']) f[k] = decimal(terms[k])
  return { was, f, first: structuredClone(f), moved: false, copied: false }
}
const setDirty = () => bare(M.set.f) !== bare(M.set.first) || M.set.moved
const infoDirty = () => INFO.some((k) => M.v[k] !== M.was[k])
const infoOf = (p) => Object.fromEntries(INFO.map((k) => [k, p?.[k] ?? '']))
/** Rarely changed, so folded away. Open from the start when this person has something else in it. */
const rareUsed = (terms) => INSURED.some((k) => !terms[k]) || RARE.some((k) => terms[k] !== P.blank[k])

function fillPerson(id, since) {
  const p = P.people.find((x) => x.id === id) ?? null
  const all = p?.terms ?? [], terms = all.find((x) => x.since === since) ?? all.findLast((x) => x.since <= P.month) ?? all[0]
  const first = terms ?? { ...P.blank, since: p?.joined > P.since ? p.joined.slice(0, 7) : P.since }
  return { id, p, v: infoOf(p), was: infoOf(p), set: setOf(first, terms?.since ?? null), bad: {}, more: rareUsed(first) }
}
async function openPerson(id) {
  await once('open-person', async () => {
    P = await call('people')
    if (id != null && !P.people.some((x) => x.id === id)) throw new Error('error.no_staff')
    M = fillPerson(id)
    const mine = M.dialog = openDialog({ id: 'person', side: true, wide: true, place: () => [`person-${id ?? 'new'}`], title: () => M.p?.name ?? t('staff.add'), make: makePerson, guard: () => setDirty() || infoDirty(), onclose: () => { M = null; clearTimeout(guessTimer) } })
    follow(mine, () => freshPerson(mine))
    guess()
  })
}
/** Somebody else changed something: what is typed here stays, and the rest goes with it. */
async function freshPerson(mine) {
  let fresh
  try { fresh = await call('people') } catch { return say(t('error.behind'), { error: true, ms: 6000 }) }
  while (running.has('person')) await new Promise((r) => setTimeout(r, 100))
  if (M?.dialog !== mine) return
  P = fresh
  const { id, set } = M, p = P.people.find((x) => x.id === id) ?? null
  if (id != null && !p) return overFor(mine, 'gone.staff', { name: M.p.name })
  let both = merge(M.v, M.was, id == null ? M.was : infoOf(p))
  M.p = p
  const now = p?.terms.find((x) => x.since === set.was)
  if (now) both = freshSet(set, setOf(now, set.was).f) || both
  else if (set.was) {
    sayGone('gone.terms', { month: monthText(set.was) })
    // What was typed can still be kept, as terms of their own.
    if (setDirty()) Object.assign(set, { was: null, copied: true }); else M.set = fillPerson(id).set
  } else if (p?.terms.length && !set.copied && !setDirty()) M.set = fillPerson(id).set
  for (const i of P.items) for (const x of [M.set.f, M.set.first]) x.amounts[i.id] ??= ''
  if (both) sayBoth()
  mine.draw(true)
  guess()
}
function freshSet(set, { amounts, since, ...now }) {
  const both = merge(set.f.amounts, set.first.amounts, amounts)
  return merge(set.f, set.first, now) || both
}

/** A field of the window. `at` holds the text under `k`; `key` names its reason in `M.bad`. */
function typeBox(at, k, key, { after, ...extra } = {}) {
  return h('input', { type: 'text', id: 'p-' + key, value: at[k], autocomplete: 'off', 'aria-invalid': M.bad[key] && 'true', ...extra, oninput: (e) => {
    at[k] = e.target.value
    if (M.bad[key]) { delete M.bad[key]; e.target.removeAttribute('aria-invalid'); e.target.closest('.field').querySelector('.bad')?.remove() }
    after?.(e.target)
  } })
}
const wonBox = (at, k, key, { after, ...extra } = {}) => {
  const el = typeBox(at, k, key, { inputmode: 'numeric', class: 'num', placeholder: '0', ...extra, after: (x) => { after?.(x); termsTyped() } })
  el.addEventListener('blur', () => { const n = readMoney(el.value); if (n && M) at[k] = el.value = comma(n) })
  return el
}
function termsTyped() {
  show('p-closed', closedUse() && setDirty())
  clearTimeout(guessTimer)
  guessTimer = setTimeout(guess, 180)
}
/** A closed ledger was made with these terms. */
function closedUse() {
  const { was } = M.set, next = M.p?.terms.find((x) => x.since > was)?.since ?? '9999'
  return !!was && P.closed.some((m) => m >= was && m < next)
}
function makePerson(close) {
  const { v, bad, set } = M, f = set.f
  const one = (k, el, hint) => field(t('common.' + k), el, { bad: bad[k], hint })
  const listed = (k, list) => one(k, typeBox(v, k, k, { maxlength: 40, list: `p-${k}-list` }))
  const lists = [['dept', P.depts], ['title', P.titles]].map(([k, all]) => h('datalist', { id: `p-${k}-list` }, all.map((x) => h('option', { value: x }))))
  const amounts = (side) => P.items.filter((i) => i.side === side).map((i) => field(i.kind === 'month' ? i.name : t(i.kind === 'hours' ? 'staff.unit_hour' : 'staff.unit_day', { name: i.name }), wonBox(f.amounts, i.id, 'amount-' + i.id, side === 'pay' && M.p && !M.p.terms.length && i.code === 'base' ? { 'data-first': true } : {}), { bad: bad['amount-' + i.id] }))
  const count = (k) => field(t('staff.' + k), typeBox(f, k, k, { class: 'num', inputmode: 'numeric', maxlength: 2, after: termsTyped }), { bad: bad[k], hint: k === 'family' && t('staff.family_hint') })
  const pay = amounts('pay'), off = amounts('deduct')
  const baseHint = h('span', { class: 'hint' }, t('staff.pension_base_hint'))
  const hideHint = (el) => { baseHint.style.visibility = el.value.trim() ? 'hidden' : '' }
  const pensionBase = wonBox(f, 'pension_base', 'pension_base', { placeholder: null, after: hideHint })
  hideHint(pensionBase)
  return {
    body: h('div', { class: 'person', onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && e.target.matches('input:not([type=checkbox])')) savePerson() } }, lists,
      h('section', {}, h('h3', {}, t('staff.info')), h('div', { class: 'form' },
        one('name', typeBox(v, 'name', 'name', { maxlength: 40, 'data-first': !M.p })), one('number', typeBox(v, 'number', 'number', { maxlength: 20 })), listed('dept'), listed('title'),
        one('joined', typeBox(v, 'joined', 'joined', { type: 'date', max: '9999-12-31', after: followJoined })), one('left', typeBox(v, 'left', 'left', { type: 'date', max: '9999-12-31' }), t('staff.left_hint')))),
      h('section', {}, h('h3', {}, t('staff.terms')), termsBar(),
        h('p', { class: 'note', id: 'p-closed', role: 'status', hidden: !(closedUse() && setDirty()) }, t('staff.closed_stays')),
        monthPick('p-since', t('staff.since_label'), f.since, (m) => { f.since = m; set.moved = true; delete bad.since; termsTyped() }, { bad: bad.since }),
        h('h4', {}, t('staff.pays')), h('div', { class: 'form' }, pay),
        off.length > 0 && [h('h4', {}, t('staff.offs')), h('div', { class: 'form' }, off)],
        h('h4', {}, t('staff.tax_and')), h('div', { class: 'form' }, count('family'), count('infants'), count('kids'),
          h('label', { class: 'field' }, h('span', { class: 'label' }, t('staff.pension_base')), pensionBase, bad.pension_base ? h('span', { class: 'bad' }, bad.pension_base) : baseHint)),
        fold('p-more', t('staff.more'), M.more, () => { M.more = !M.more; M.dialog.draw() }),
        M.more && h('div', { class: 'form' },
          field(t('staff.hours'), typeBox(f, 'hours', 'hours', { class: 'num', inputmode: 'decimal', maxlength: 6, after: termsTyped }), { bad: bad.hours }),
          field(t('staff.day_hours'), typeBox(f, 'day_hours', 'day_hours', { class: 'num', inputmode: 'decimal', maxlength: 5, after: termsTyped }), { bad: bad.day_hours, hint: t('staff.day_hours_hint') }),
          field(t('staff.tax'), select(f.tax, ['80', '100', '120'].map((n) => [n, n + '%']), (x) => { f.tax = x; termsTyped() }, { id: 'p-tax' })),
          field(t('staff.health_base'), wonBox(f, 'health_base', 'health_base', { placeholder: null }), { bad: bad.health_base, hint: t('staff.health_base_hint') }),
          h('fieldset', { class: 'field wide' }, h('legend', { class: 'label' }, t('staff.insured')), h('div', { class: 'acts checks' },
            INSURED.map((k) => check(k === 'health' ? t('staff.health_care') : t('item.' + k), f[k], (on) => { f[k] = on; termsTyped() }, { id: 'p-' + k }))))))),
    foot: [
      h('div', { class: 'guess', id: 'p-guess', role: 'status' }, guessed(M.guess)),
      h('div', { class: 'acts' }, M.p && btn(t('common.delete'), dropPerson, 'quiet danger', { id: 'person-delete' }), btn(t('common.cancel'), () => close(), '', { id: 'person-cancel' }), btn(t('common.save'), savePerson, 'accent', { id: 'person-save' }))],
  }
}
/** Every month the terms changed in, the newest first, and a copy of these to change from another month on. */
function termsBar() {
  const all = M.p?.terms ?? []
  if (!all.length) return M.p && h('p', { class: 'hint' }, t('staff.no_terms_yet'))
  const now = all.findLast((x) => x.since <= P.month)
  const last = all.at(-1).since, next = monthPlus(last > P.month ? last : P.month, 1)
  const swap = (make) => async () => {
    if (setDirty() && !await confirmAsk(t('leave.title'), t('leave.body'), t('leave.ok'), true)) return
    M.set = make()
    for (const k of Object.keys(M.bad)) if (!INFO.includes(k)) delete M.bad[k]
    M.dialog.draw()
    guess()
  }
  return h('div', { class: 'sets' },
    [...all].reverse().map((x) => h('button', { type: 'button', class: 'terms-set', 'data-key': 'set' + x.since, 'aria-pressed': String(M.set.was === x.since), onclick: swap(() => setOf(x, x.since)) }, sinceText(x.since), x === now && all.length > 1 && h('span', { class: 'opt' }, t('staff.now')))),
    M.set.copied ? h('button', { type: 'button', class: 'terms-set', 'aria-pressed': 'true', 'data-key': 'set-new' }, t('staff.new_set'))
      : btn([svg('plus', 14), t('staff.change_from', { month: monthText(next) })], swap(() => { const from = all.find((x) => x.since === M.set.was) ?? now ?? all[0]; return { ...setOf({ ...from, since: next }, null), copied: true } }), 'small', { id: 'terms-new' }),
    all.length > 1 && M.set.was && btn(t('staff.drop_set'), dropTerms, 'small quiet danger', { id: 'terms-delete' }))
}
/** A new person is paid from the month they come in, unless another was picked. */
function followJoined() {
  if (M.set.was || M.set.moved || M.set.copied || !isDay(M.v.joined)) return
  const month = M.v.joined.slice(0, 7)
  M.set.f.since = month > P.since ? month : P.since
  const [y, m] = M.set.f.since.split('-')
  if (![...byId('p-since-year').options].some((o) => o.value === y)) return M.dialog.draw()
  byId('p-since-year').value = y
  byId('p-since-month').value = m
}

function readTerms(f) {
  const bad = {}, out = { since: f.since, amounts: {}, tax: Number(f.tax) }
  const take = (into, k, key, n, fits, why) => { if (fits(n)) into[k] = n; else bad[key] = t('bad.' + why) }
  const won = (n) => n >= 0 && n <= 1e9
  const whole = (text, empty) => text.trim() === '' ? empty : /^\s*\d+\s*$/.test(text) ? Number(text) : NaN
  for (const i of P.items) take(out.amounts, i.id, 'amount-' + i.id, readMoney(f.amounts[i.id]) ?? 0, won, 'amount')
  for (const k of BASES) take(out, k, k, readMoney(f[k]), (n) => n === null || won(n), 'amount')
  for (const k of INSURED) out[k] = f[k]
  take(out, 'hours', 'hours', readHours(f.hours) ?? P.blank.hours, (n) => n >= 1 && n <= 209, 'hours_month')
  take(out, 'day_hours', 'day_hours', readHours(f.day_hours) ?? P.blank.day_hours, (n) => n >= .25 && n <= 24, 'hours_day')
  take(out, 'family', 'family', whole(f.family, 1), (n) => n >= 1 && n <= 30, 'family')
  for (const k of ['infants', 'kids']) take(out, k, k, whole(f[k], 0), (n) => n >= 0, 'number_only')
  if (out.kids + out.infants > out.family - 1) bad[out.kids ? 'kids' : 'infants'] = t('bad.children')
  return { out, bad }
}

// ---------- what a month would come to ----------
let guessTimer, guessTurn = 0
const guessed = (r) => r ? [h('p', {}, t('staff.guess'), ' ', h('b', { class: 'num' }, won(r.net))), h('p', { class: 'hint' }, [r.hourly_step].flat().join(' ') || t('staff.guess_hint'))] : h('p', { class: 'hint' }, t('staff.guess_none'))
async function guess() {
  const mine = ++guessTurn, m = M
  if (!m) return
  const { out, bad } = readTerms(m.set.f)
  let r = null
  // What is wrong is said when it is saved, not in the middle of typing.
  if (!Object.keys(bad).length) try { r = await call('estimate', { staff: m.id, terms: out }) } catch (e) { console.warn(e) }
  if (mine !== guessTurn || M !== m) return
  m.guess = r?.pay ? r : null
  put('p-guess', guessed(m.guess))
}

// ---------- keeping it ----------
const REASON = { number_same: 'number', left_early: 'left', since_same: 'since', hours_month: 'hours', hours_day: 'day_hours', children: 'kids', tax_share: 'tax' }
function showBad(bad) {
  M.bad = bad
  M.more ||= RARE.some((k) => bad[k])
  M.dialog.draw()
  M.dialog.box.querySelector('[aria-invalid="true"]')?.focus()
}
const savePerson = () => once('person', async () => {
  // Only what was changed here goes, so nothing changed elsewhere meanwhile is put back.
  const m = M, bad = {}, args = Object.fromEntries(INFO.filter((k) => m.id == null || m.v[k] !== m.was[k]).map((k) => [k, m.v[k].trim()]))
  if (!m.v.name.trim()) bad.name = t('bad.name')
  if (!isDay(m.v.joined)) bad.joined = t('bad.joined')
  // A day that is only half typed reads as empty.
  if (byId('p-left').validity.badInput) bad.left = t('bad.left')
  if (setDirty() || m.set.copied) {
    const { out, bad: more } = readTerms(m.set.f)
    if (m.p?.terms.some((x) => x.since === out.since && x.since !== m.set.was)) more.since = t('bad.since_same')
    Object.assign(bad, more)
    args.terms = m.set.was ? { ...changedTerms(m.set, out), since: out.since, was: m.set.was } : out
  }
  if (Object.keys(bad).length) return showBad(bad)
  try { await change('staff.save', { ...(m.id != null && { id: m.id }), ...args }) } catch (e) {
    const key = /bad\.([a-z_]+)/.exec(String(e?.message))?.[1], at = REASON[key] ?? key
    if (M !== m || !at || !byId('p-' + at) && at !== 'since') throw e
    return showBad({ [at]: failText(e) })
  }
  m.dialog.close(true)
  say(t('common.saved'))
})
function changedTerms({ f, first }, out) {
  const of = (typed, was, all) => Object.fromEntries(Object.entries(all).filter(([k]) => typed[k] !== was[k]))
  return { ...of(f, first, out), amounts: of(f.amounts, first.amounts, out.amounts) }
}
const dropPerson = () => once('person', async () => {
  const m = M, c = await call('staff.delete_check', { id: m.id })
  if (c.closed) return showBad({ left: t('error.staff_closed') })
  if (!await confirmAsk(t('staff.delete_title', { name: c.name }), t('staff.delete_body', { n: c.records }), t('common.delete'), true)) return
  await owned(() => change('staff.delete', { id: m.id }))
  m.dialog.close(true)
  say(t('staff.deleted', { name: c.name }))
})
const dropTerms = () => once('person', async () => {
  const m = M
  if (!await confirmAsk(t('staff.drop_title', { month: monthText(m.set.was) }), t('staff.drop_body'), t('common.delete'), true)) return
  await change('terms.delete', { staff: m.id, since: m.set.was })
  P = await call('people')
  if (M !== m) return
  Object.assign(m, { ...fillPerson(m.id), v: m.v, was: m.was, dialog: m.dialog })
  m.dialog.draw()
  guess()
})
