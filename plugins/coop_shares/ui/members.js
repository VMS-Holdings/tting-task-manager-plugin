// The register of a day, the dialog of one member, and what the dialogs of the people screens share.

// ---------- what the people screens share ----------
/** Says what was done, then reads the screen again. */
function sayAfter(text, r) { sayResult(text, r); return load() }
/** Asks, deletes, and says so. `text` may look at what the server gave. */
async function askDelete(title, body, method, args, text = () => t('common.deleted')) {
  if (!(await confirmAsk(title, body, t('common.delete'), true))) return false
  let r
  try { r = await call(method, args) } catch (e) { sayError(e); await load(); return false }
  await sayAfter(text(r), r)
  return true
}
const isToday = () => !U.at || U.at === today()
/** A day a screen reads by. One the server would refuse goes back to what it was, or every screen of that day would only show the error. */
const readBy = (value, onpick, extra) => dateBox(value, (v) => {
  if (!v || (v >= '1900' && v <= today())) return onpick(v)
  say(t(v < '1900' ? 'bad.date' : 'bad.date_future'), { error: true })
  redraw()
}, extra)
const atField = () => h('div', { class: 'day' }, h('label', { class: 'hint', for: 'at' }, t('common.at')), readBy(U.at || today(), setDay, { id: 'at' }))
/** Says that this is the register of another day. */
const onDay = (shares, amount) => !isToday() && h('div', { class: 'banner onday' }, h('span', {}, t('members.on_day', { date: U.at, shares, money: money(amount) })), btn(t('common.today'), () => setDay(''), 'small', { id: 'to-today' }))
/** Wide enough for its own hint in every language. */
function viewSearch(view, placeholder) {
  const box = searchBox(view.q, (q) => { if (q !== view.q) { view.q = q; load() } }, placeholder, { id: 'find' })
  box.style.flexBasis = `max(220px, ${placeholder.length * 0.82}ch + 46px)`
  return box
}
/** Opens one member. The keyboard way to what pressing the row does. */
const nameButton = (m, extra = null) => h('div', { class: 'who' }, h('button', { type: 'button', class: 'name', id: `open-${m.id}`, onclick: (e) => { e.stopPropagation(); go('member', { id: m.id }) } }, m.name), h('span', {}, tellApart(m), extra))
const pressRow = (m, props, ...cells) => h('tr', { class: 'press', 'data-id': m.id, onclick: (e) => { if (!e.target.closest('button, a, input') && !String(getSelection())) go('member', { id: m.id }) }, ...props }, cells)
const gapCell = (n) => h('td', { class: `n ${gapClass(n)}` }, h('b', {}, signed(n)))
/** Pressed twice, a delete would ask again about what is already gone. */
let deleting = false
const deleteOnce = (work) => async () => { if (deleting) return; deleting = true; try { await work() } finally { deleting = false } }
/** Edit and delete at the end of a row. */
const rowEnds = (key, label, edit, remove) => h('div', { class: 'ends' },
  edit && btn(t('common.edit'), edit, 'small', { id: `edit-${key}`, 'data-edit': key, 'aria-label': `${t('common.edit')}: ${label}` }),
  remove && btn(t('common.delete'), deleteOnce(remove), 'small bad', { id: `del-${key}`, 'data-delete': key, 'aria-label': `${t('common.delete')}: ${label}` }))

/**
 * A dialog for one record. `title()` gives its name, `f` holds every field as typed (text or yes/no), `fields()` are `[key, label, show?]`.
 * `check()` gives `{ key: what is wrong }`. `send(ver)` saves, or gives `null` when the person took it back. `read()` gives `{ ver, f }` as saved now.
 * `add` opens a new record from what was typed, when this one is gone. `at` tells which field an error of the server belongs to.
 * `again()` says in the new language what `body` only puts in its place.
 */
function recordDialog({ title, f, ver = null, fields, body, check, send, read, add = null, at = {}, done, focus = null, again = () => {} }) {
  const form = { f, was: { ...f }, wrong: {}, ver }
  /** What the server said about a field, to say it again in another language. */
  let heard = {}
  const idOf = (key) => `v-${key}`
  form.set = (key, value) => {
    f[key] = value
    if (!form.wrong[key]) return
    delete form.wrong[key]
    byId(idOf(key))?.removeAttribute('aria-invalid')
    byId(`${idOf(key)}-h`)?.remove()
  }
  form.field = (key, label, box, options = {}) => field(label, box, { ...options, error: form.wrong[key] })
  form.text = (key, extra = {}) => h('input', { id: idOf(key), value: f[key], autocomplete: 'off', oninput: (e) => form.set(key, e.target.value), ...extra })
  form.day = (key, extra = {}) => dateBox(f[key], (v) => { form.set(key, v); extra.then?.() }, { id: idOf(key), ...(extra.max === null && { max: null }) })
  form.money = (key, then = () => {}) => moneyBox(f[key], (_, text) => { form.set(key, text); then() }, { id: idOf(key) })
  form.tick = (key, label, then = null) => h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: idOf(key), checked: f[key], onchange: (e) => { f[key] = e.target.checked; then?.(); d.redraw() } }), label)
  /** A day half typed looks empty to the page: the field itself knows. */
  form.dayWrong = (key) => (byId(idOf(key))?.validity.badInput ? t('bad.date') : !f[key] ? t('bad.date_missing') : f[key] > today() ? t('bad.date_future') : null)
  form.moneyWrong = (key) => { const n = readMoney(f[key]); return !f[key].trim() ? t('bad.amount_missing') : n == null ? t('bad.amount') : n > 1e12 * 10 ** digits() ? t('error.amount_top') : null }
  form.countWrong = (key, least = 1) => { const n = readCount(f[key]); return !f[key].trim() ? t('bad.shares_missing') : n == null ? t('bad.shares') : n < least ? t('error.shares_bad') : n > 1e6 ? t('error.shares_top') : null }

  const point = () => { d.redraw(); const first = fields().find(([key]) => form.wrong[key]); byId(first && idOf(first[0]))?.focus() }
  const warn = (make) => { const node = d.warn(make); node?.scrollIntoView({ block: 'nearest' }); (node?.querySelector('button') ?? d.el.querySelector('.dialog')).focus() }
  const show = (key, value, how) => (how ? how(value) : value)
  async function save() {
    heard = {}
    form.wrong = Object.fromEntries(Object.entries(check(form)).filter(([, text]) => text))
    d.warn(null)
    if (Object.keys(form.wrong).length) { point(); return false }
    let r
    try { r = await send(form.ver) } catch (e) { return trouble(e) }
    if (!r) return false
    // After the dialog has closed and given the focus back.
    setTimeout(() => done(r))
    return true
  }
  async function trouble(e) {
    const key = errorKey(e)
    if (key === 'error.gone') { const anew = ver == null ? null : await add?.(); warn(() => goneNote(anew)); return false }
    if (at[key]) { heard[at[key]] = e; form.wrong[at[key]] = errorText(e); point(); return false }
    if (key !== 'error.changed') { warn(() => h('p', { class: 'wrong', role: 'alert' }, errorText(e))); return false }
    let now
    try { now = await read() } catch (e2) { return trouble(e2) }
    // Fields I did not touch follow what is saved now.
    const mine = fields().map(([k]) => k).filter((k) => f[k] !== form.was[k] && f[k] !== now.f[k]), own = { ...f }
    for (const k of Object.keys(now.f)) if (f[k] === form.was[k]) f[k] = now.f[k]
    form.was = { ...now.f }
    if (!mine.length) { form.ver = now.ver; return save() }
    d.redraw()
    warn(() => staleNote(fields().filter(([k]) => mine.includes(k)).map(([k, label, how]) => [label, show(k, now.f[k], how), show(k, own[k], how)]),
      () => { form.ver = now.ver; d.save() },
      () => { form.ver = now.ver; for (const k of mine) f[k] = now.f[k]; d.redraw(); warn(null) }))
    return false
  }
  const d = dialog({ title, body: () => body(form), save: ['common.save', save], dirty: () => fields().filter(([k]) => f[k] !== form.was[k]).map(([, label]) => label),
    again: () => { const now = check(form); for (const k of Object.keys(form.wrong)) form.wrong[k] = heard[k] ? errorText(heard[k]) : now[k] || form.wrong[k]; again() } })
  // Pressing beside a field keeps the keys (Esc, Tab) in the dialog.
  d.el.querySelector('.dialog').tabIndex = -1
  if (focus) byId(idOf(focus))?.focus()
  form.redraw = d.redraw
  return form
}
/** `좌수 × 1좌 금액` as it is typed. */
const worth = (text) => { const n = readCount(text); return n == null ? '-' : money(n * S.setup.unit) }

// ---------- one member's dialog ----------
const memberFields = () => [['name', t('members.name')], ['joined', t('members.joined')], ['no', t('members.no')], ['shares', t('members.shares')], ['phone', t('members.phone')], ['due', t('members.due')], ['aliases', t('members.aliases')], ['note', t('members.note')]]
const memberForm = (m) => ({ name: m.name, joined: m.joined, no: m.no, shares: '', phone: m.phone4 ?? '', due: m.due ?? '', aliases: (m.aliases ?? []).join(', '), note: m.note ?? '' })
const aliasList = (text) => [...new Set(text.split(/[,、，]/).map((s) => s.trim()).filter(Boolean))]
const plainName = (s) => s.normalize('NFKC').replace(/\s/g, '').toLowerCase()

/** Adds a member, or edits `member`. `start` fills the fields of a new one. */
function openMember(member = null, start = {}) {
  const id = member?.id
  const f = member ? memberForm(member) : { ...memberForm({ name: '', joined: today(), no: '' }), ...start }
  const same = h('p', { class: 'aside', id: 'v-same', 'aria-live': 'polite' })
  let timer, turn = 0
  async function look() {
    const mine = ++turn, name = plainName(f.name)
    const rows = name ? (await call('members.find', { q: f.name.trim() }).catch(() => ({ rows: [] }))).rows : []
    if (mine !== turn) return
    const n = rows.filter((m) => m.id !== id && plainName(m.name) === name).length
    put(same, n > 0 && t('members.same_name', { n }))
  }
  const form = recordDialog({
    title: () => t(member ? 'members.edit' : 'members.add'), f, ver: member?.ver, fields: memberFields, focus: 'name', again: look,
    at: { 'error.no_taken': 'no', 'error.join_late': 'joined', 'error.name_missing': 'name', 'error.joined_missing': 'joined', 'error.shares_bad': 'shares', 'error.shares_top': 'shares', 'error.amount_top': 'shares' },
    body: (x) => [
      h('div', {}, x.field('name', t('members.name'), x.text('name', { maxlength: 60, oninput: (e) => { x.set('name', e.target.value); clearTimeout(timer); timer = setTimeout(look, 250) } }), { need: true }), same),
      h('div', { class: 'beside' }, x.field('joined', t('members.joined'), x.day('joined'), { need: true }), x.field('no', t('members.no'), x.text('no', { maxlength: 20 }), { hint: t('members.no_hint') })),
      member ? h('p', { class: 'hint' }, t('members.shares_later')) : sharesField(x, t('members.shares')),
      h('div', { class: 'beside' }, x.field('phone', t('members.phone'), x.text('phone', { inputmode: 'numeric', maxlength: 20, onchange: (e) => { const last = e.target.value.replace(/\D/g, '').slice(-4); x.set('phone', last); e.target.value = last } })), x.field('due', t('members.due'), x.day('due', { max: null }), { hint: t('members.due_hint') })),
      x.field('aliases', t('members.aliases'), x.text('aliases', { maxlength: 700 }), { hint: t('members.aliases_hint') }),
      x.field('note', t('members.note'), h('textarea', { id: 'v-note', rows: 2, maxlength: 500, value: f.note, oninput: (e) => x.set('note', e.target.value) })),
    ],
    check: (x) => ({ name: !f.name.trim() && t('bad.name'), joined: x.dayWrong('joined'), shares: !member && x.countWrong('shares', 0), due: byId('v-due')?.validity.badInput && t('bad.date') }),
    send: (ver) => call('members.save', { ...(member ? { id, ver } : { shares: readCount(f.shares) }), name: f.name.trim(), no: f.no.trim(), joined: f.joined, phone: f.phone, aliases: aliasList(f.aliases), due: f.due, note: f.note.trim() }),
    read: async () => { const { member: now } = await call('members.get', { id, at: '' }); return { ver: now.ver, f: memberForm(now) } },
    add: () => () => { closeDialog(true); openMember(null, { ...f, no: '' }) },
    done: (r) => sayAfter(member ? t('common.saved') : t('members.added', { name: f.name.trim() }), r),
  })
  if (f.name) look()
  return form
}
/** Shares with their amount beside, as they are typed. `then` runs at every key. */
function sharesField(x, label, then = () => {}) {
  const sum = h('b', { class: 'num', id: 'v-worth', 'aria-live': 'polite' }, worth(x.f.shares))
  const input = x.text('shares', { class: 'num', inputmode: 'numeric', maxlength: 11, oninput: (e) => { x.set('shares', e.target.value); put(sum, worth(x.f.shares)); then() } })
  return x.field('shares', label, h('div', { class: 'worth' }, input, sum), { need: true })
}
async function deleteMember(m) {
  let c
  try { c = await call('members.delete_check', { id: m.id }) } catch (e) { sayError(e); return load() }
  const body = [c.deposits > 0 && t('members.delete_deposits', { n: c.deposits }), c.records > 0 && t('members.delete_records', { n: c.records }), c.left && t('members.delete_left')].filter(Boolean).join('\n')
  return askDelete(t('members.delete_title', { name: c.name }), body, 'members.delete', { id: m.id }, () => t('members.deleted', { name: c.name }))
}

// ---------- the register ----------
const REGISTER = { q: '', status: 'in', from: '', to: '', range: false }
SCREENS.members = {
  load: () => call('members.list', { q: REGISTER.q, status: REGISTER.status, joined_from: REGISTER.from, joined_to: REGISTER.to, at: U.at }),
  draw({ counts, rows, total, day }) {
    const v = REGISTER
    const ranged = v.from || v.to
    const filtered = v.q || ranged
    const left = v.status !== 'in'
    const none = !counts.all && !filtered && isToday()
    return [
      titleLine(t('members.title'), t('members.lead'), [
        btn(t('members.add'), () => openMember(), 'go', { id: 'add-member' }),
        btn(t('members.import'), () => go('bring', { what: 'members' }), '', { id: 'import-members' }),
        !none && btn(t('common.download'), () => download(), '', { id: 'download' }),
      ]),
      none ? empty(artDone(), t('members.empty'), t('members.empty_hint')) : [
        h('div', { class: 'bar' },
          viewSearch(v, t('members.find')),
          seg(v.status, [['in', `${t('members.in')} ${comma(counts.in)}`], ['out', `${t('members.out')} ${comma(counts.out)}`], ['all', t('members.all')]], (s) => { v.status = s; load() }, { label: t('members.title'), id: 'status' }),
          h('button', { type: 'button', class: `btn fold${ranged ? ' line' : ''}`, id: 'joined-range', 'aria-expanded': String(v.range), 'aria-controls': 'range', onclick: () => { v.range = !v.range; redraw() } }, t('members.joined_between'), svg('down', 14)),
          h('span', { class: 'gap' }), atField()),
        v.range && h('div', { class: 'bar range', id: 'range' },
          h('span', { class: 'hint' }, t('members.joined_between')),
          readBy(v.from, (d) => { v.from = d; load() }, { id: 'joined-from', label: `${t('members.joined_between')} ${t('common.from')}`, blank: t('common.blank_from') }),
          h('span', { class: 'hint' }, '~'),
          readBy(v.to, (d) => { v.to = d; load() }, { id: 'joined-to', label: `${t('members.joined_between')} ${t('common.to')}` }),
          ranged && btn(t('common.all'), () => { v.from = v.to = ''; load() }, 'small quiet', { id: 'joined-any' })),
        onDay(day.shares, day.amount),
        rows.length ? h('div', { class: 'scroll list' }, h('table', { class: 'tall register' },
          h('thead', {}, h('tr', {}, h('th', { class: 'stick' }, t('members.name')), h('th', {}, t('members.joined')), left && h('th', {}, t('members.left')), ['shares', 'book', 'confirmed', 'gap'].map((k) => h('th', { class: 'n' }, t(`members.${k}`))), h('th'))),
          h('tbody', {}, rows.map((m) => pressRow(m, {}, h('td', { class: 'stick' }, nameButton(m)), h('td', { class: 'd' }, m.joined), left && h('td', { class: 'd' }, m.left ?? ''),
            h('td', { class: 'n' }, count(m.shares)), h('td', { class: 'n' }, money(m.book)), h('td', { class: 'n' }, money(m.confirmed)), gapCell(m.gap),
            h('td', {}, rowEnds(m.id, m.name, () => openMember(m), () => deleteMember(m)))))),
          h('tfoot', {}, h('tr', {}, h('td', { class: 'stick' }, t('common.total')), h('td'), left && h('td'), h('td', { class: 'n' }, count(total.shares)), h('td', { class: 'n' }, money(total.book)), h('td', { class: 'n' }, money(total.confirmed)), gapCell(total.gap), h('td')))))
          : h('p', { class: 'nothing' }, t('common.none')),
      ],
    ]
  },
}
