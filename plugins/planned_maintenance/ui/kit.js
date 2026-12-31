// Pieces that more than one screen draws: dates, ships, ranks, numbers, flags, the table of jobs, windows and side panels.

// ---------- dates and numbers ----------
const day = (iso) => new Date(iso + 'T00:00:00')
const dateFmt = (iso, o) => new Intl.DateTimeFormat(lang, o).format(day(iso))
/** The year only when it is not this one. */
const date = (iso) => (iso ? dateFmt(iso, { month: 'short', day: 'numeric', ...(iso.slice(0, 4) !== S.today.slice(0, 4) && { year: 'numeric' }) }) : '')
const dateLong = (iso) => (iso ? dateFmt(iso, { dateStyle: 'long' }) : '')
const monthName = (m, o = 'short') => new Intl.DateTimeFormat(lang, { month: o }).format(new Date(2026, m, 1))
const weekdayName = (n, o = 'short') => new Intl.DateTimeFormat(lang, { weekday: o }).format(new Date(2026, 5, n)) // 1 June 2026 is a Monday
const moment = (ms) => new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }).format(ms)
const days = (a, b) => Math.round((day(a) - day(b)) / 864e5)
const hours = (n) => t('unit.hours', { n })
const money = (n, short = false) => new Intl.NumberFormat(lang, { style: 'currency', currency: S.settings.currency, maximumFractionDigits: short ? 1 : 0, minimumFractionDigits: 0, ...(short && n >= 10000 && { notation: 'compact' }) }).format(n)
const took = (min) => [min >= 60 && t('unit.h', { n: Math.floor(min / 60) }), min % 60 > 0 && t('unit.min', { n: min % 60 })].filter(Boolean).join(' ')

// ---------- ships ----------
const HULL = '<path d="M4 25h32l-3.6 7H8.2z" fill="#22303c"/><path d="M4 25h32l-.7 1.4H4.8z" fill="#c8402f"/><path d="M0 32q5-2.2 10 0t10 0 10 0 10 0v8H0z" fill="#fff" opacity=".35"/>'
const SHIPS = {
  container: ['#3f86bd', '<path d="M29 14h5v11h-5z" fill="#fff"/><path d="M7 19h6v3H7zM13.500 16h6v3h-6zM20 19h6v3h-6z" fill="#ffb13d"/><path d="M7 22h6v3H7zM13.500 19h6v3h-6zM20 22h6v3h-6z" fill="#e0564a"/><path d="M7 16h6v3H7zM13.500 22h6v3h-6zM20 16h6v3h-6z" fill="#e8f0f5"/>'],
  bulk: ['#8a7a55', '<path d="M29 13h5v12h-5z" fill="#fff"/><path d="M7 22.500h20V25H7z" fill="#d9b36a"/><path d="M11 22.500v-9l5 5M19 22.500v-9l5 5" fill="none" stroke="#fff" stroke-width="1.500"/>'],
  tanker: ['#4c8f7d', '<path d="M28 13h6v12h-6z" fill="#fff"/><path d="M6 22h21v3H6z" fill="#cfe3dc"/><path d="M8 20.500h18M12 20.500V25M17 18v7M22 20.500V25" stroke="#e0564a" stroke-width="1.500"/>'],
  general: ['#6e7fa6', '<path d="M17 14h7v11h-7z" fill="#fff"/><path d="M10 25V12M30 25V12M10 13l6 7M30 13l-5 7" stroke="#ffb13d" stroke-width="1.500" fill="none"/><path d="M18.500 16h4v2h-4z" fill="#22303c"/>'],
  gas: ['#5a9ab0', '<path d="M29 13h5v12h-5z" fill="#fff"/><circle cx="10" cy="22" r="3.600" fill="#f3f6f8"/><circle cx="17.500" cy="22" r="3.600" fill="#f3f6f8"/><circle cx="25" cy="22" r="3.600" fill="#f3f6f8"/>'],
  car: ['#a0705e', '<path d="M6 13h28v12H6z" fill="#f3f6f8"/><path d="M6 17h28M6 21h28" stroke="#a0705e" stroke-width="1"/>'],
  passenger: ['#4f79b8', '<path d="M8 20h26v5H8zM11 16h20v4H11zM15 12.500h12V16H15z" fill="#fff"/><path d="M10 22.500h22M13 18h16" stroke="#4f79b8" stroke-width="1.400" stroke-dasharray="1.500 1.500"/>'],
  other: ['#7b8792', '<path d="M14 17h10v8H14z" fill="#fff"/><path d="M16 19h6v2h-6z" fill="#22303c"/><path d="M27 25V13" stroke="#ffb13d" stroke-width="1.500"/>'],
}
const KINDS = Object.keys(SHIPS)
const shipPic = (v, size = 28) => {
  if (v?.photo) return el('img', { class: 'ship', src: v.photo, width: size, height: size, alt: '' })
  const [sky, body] = SHIPS[v?.kind] ?? SHIPS.other
  return picture(`<rect width="40" height="40" fill="${sky}"/><path d="M0 0h40v20L0 30z" fill="#fff" opacity=".14"/>${body}${HULL}`, size, 40, 'ship')
}
const vesselOf = (id) => S.vessels.find((v) => v.id === id)
const vesselName = (v) => (v ? `${String(v.no).padStart(2, '0')}. ${v.name}` : '')

// ---------- ranks, numbers, flags ----------
const rankOf = (id) => S.ranks.find((r) => r.id === id)
const rankDot = (id, size = '') => { const r = rankOf(id); return el('span', { class: `rank ${size}`.trim(), title: r?.name }, r?.abbr ?? '-') }
const TONES = ['moved', 'soon', 'overdue', 'critical']
/** A number in a colored square. `tone`: moved, soon, overdue, critical. */
const square = (n, tone, onclick, label) => el(onclick ? 'button' : 'span', { class: `sq ${n ? tone : 'zero'}`, type: onclick ? 'button' : null, onclick, title: label, 'aria-label': label && `${label} ${n}` }, n > 999 ? '999+' : comma(n))
const arrow = (way) => el('span', { class: 'trend', title: way ? t(`status.trend_${way}`) : null }, way && svg(way === 'up' ? 'up_arrow' : 'down_arrow', 12))
const FLAG = {
  critical: ['#d92d48', '<path d="M10 4.200 16.200 15H3.800z" fill="#fff"/><path d="M10 8v3.400M10 13.100v.4" stroke="#d92d48" stroke-width="1.500" stroke-linecap="round"/>'],
  class: ['#1f6fb2', '<g fill="none" stroke="#fff" stroke-width="1.500" stroke-linecap="round"><circle cx="10" cy="5.500" r="1.500"/><path d="M10 7v8M7.500 9h5M4.800 11.300c.4 2.300 2.500 3.800 5.200 3.800s4.800-1.500 5.200-3.800"/></g>'],
  safety: ['#c96a00', '<path d="M10 3.800 15.200 5.700v3.700c0 3.200-2.100 5.500-5.200 6.800-3.100-1.300-5.200-3.600-5.200-6.800V5.700z" fill="#fff"/><path d="m7.800 9.900 1.600 1.600 2.900-3" fill="none" stroke="#c96a00" stroke-width="1.500"/>'],
  env: ['#5b8c1f', '<path d="M15.500 4.500c.4 6-2 9.200-5.600 9.200-2.500 0-4.200-1.700-4.200-4 0-3.600 4-5 9.800-5.200z" fill="#fff"/><path d="M4.600 15.800c1.600-3.200 3.800-5.200 7-6.700" fill="none" stroke="#5b8c1f" stroke-width="1.300"/>'],
  approval: ['#4a5460', '<path d="M8.200 9.600C8.800 8 7.300 7.300 7.300 5.800a2.700 2.700 0 0 1 5.400 0c0 1.500-1.500 2.200-.9 3.800l3 .8v2.400H5.200v-2.400z" fill="#fff"/><path d="M5.200 15.200h9.600" stroke="#fff" stroke-width="1.500"/>'],
}
const FLAG_KEYS = Object.keys(FLAG)
const flagPic = (k) => el('span', { class: 'flag', title: t(`flag.${k}`) }, picture(`<rect width="20" height="20" rx="4" fill="${FLAG[k][0]}"/>${FLAG[k][1]}`, 20, 20), el('span', { class: 'only-read' }, t(`flag.${k}`)))
const flagRow = (flags) => el('span', { class: 'flags' }, FLAG_KEYS.filter((k) => flags[k]).map(flagPic))
const conditionDot = (c) => (c === 'bad' || c === 'fair' ? el('span', { class: `cond ${c}`, title: t(`condition.${c}`) }) : null)

// ---------- cycles ----------
function intervalText(i) {
  if (i.kind === 'every') return t(`interval.every_${i.unit}`, { n: i.n })
  if (i.kind === 'hours') return t('interval.hours', { n: i.n })
  if (i.kind === 'yearly') return t('interval.yearly', { dates: i.dates.map((d) => dateFmt(`2028-${d}`, { month: 'short', day: 'numeric' })).join(', ') })
  if (i.kind === 'weekday') return t('interval.weekday', { days: i.days.map((n) => weekdayName(n)).join(' · ') })
  if (i.kind === 'condition') return t('interval.condition', { at: t(`condition.${i.at}`), n: i.n })
  if (i.kind === 'once') return t('interval.once', { on: date(i.on) })
  return t('interval.call')
}
const intervalPills = (list) => (list.length ? list.map((i) => el('span', { class: 'pill blue' }, intervalText(i))) : el('span', { class: 'pill' }, t('interval.none')))
const timePill = (min) => min > 0 && el('span', { class: 'pill' }, svg('clock', 12), took(min))

// ---------- when a job is due ----------
/** The small line under the date. */
function dueNote(j) {
  if (j.waiting) return el('span', { class: 'note done' }, t('due.waiting'))
  if (j.problem) return el('span', { class: 'note' }, t(`due.${j.problem}`))
  if (j.state === 'overdue') return el('span', { class: 'note late' }, j.hours_left != null && j.hours_left < 0 ? t('due.hours_over', { n: -j.hours_left }) : t('due.over', { n: -j.days }))
  if (j.hours_left != null) return el('span', { class: 'note' }, t('due.hours_left', { n: j.hours_left }), j.forecast && ` · ${t('due.forecast')}`)
  if (j.days == null) return null
  return el('span', { class: `note${j.state === 'soon' ? ' soon' : ''}` }, j.days === 0 ? t('due.today') : t('due.left', { n: j.days }))
}
const moveMark = (j) => j.move && el('span', { class: `moved ${j.move}`, title: t(j.move === 'wait' ? 'due.move_waiting' : 'due.moved', { n: j.moves }) }, svg('clock', 13), j.moves > 0 && comma(j.moves))

/** The table of jobs. `o.narrow` leaves out columns that do not fit next to a tree. */
function jobTable(rows, o = {}) {
  const picked = U.picked
  const pick = (id, on) => { on ? picked.add(id) : picked.delete(id); draw() }
  const all = rows.length > 0 && rows.every((j) => picked.has(j.id))
  return el('table', { class: `jobs${o.narrow ? ' narrow' : ''}` },
    el('thead', {}, el('tr', {},
      el('th', { class: 'c-pick' }, el('input', { type: 'checkbox', checked: all, 'aria-label': t('jobs.pick_all'), onchange: (e) => { rows.forEach((j) => (e.target.checked ? picked.add(j.id) : picked.delete(j.id))); draw() } })),
      el('th', { class: 'c-rank' }, el('span', { class: 'only-read' }, t('col.rank'))),
      el('th', {}, t('col.job')), el('th', { class: 'c-part' }, t('col.part')), el('th', { class: 'c-due' }, t('col.due')),
      !o.narrow && el('th', { class: 'c-last' }, t('col.last')), !o.narrow && el('th', { class: 'c-code' }, t('col.class_code')), !o.narrow && el('th', { class: 'c-count' }, t('col.counter')),
      el('th', { class: 'c-flags' }, t('col.flags')), el('th', { class: 'c-do' }, el('span', { class: 'only-read' }, t('act.complete'))))),
    el('tbody', {}, rows.map((j) => el('tr', { key: j.id, 'data-job': j.id, class: [j.band, U.panel?.kind === 'job' && U.panel.id === j.id && 'on', U.leaving?.has(j.id) && 'leaving'].filter(Boolean).join(' '), onclick: () => openJob(j.id) },
      el('td', { class: 'c-pick', onclick: (e) => e.stopPropagation() }, el('input', { type: 'checkbox', checked: picked.has(j.id), 'aria-label': t('jobs.pick', { name: j.name }), onchange: (e) => pick(j.id, e.target.checked) })),
      el('td', { class: 'c-rank' }, rankDot(j.rank)),
      el('td', { class: 'c-name' }, el('button', { class: 'name', type: 'button' }, j.name), el('span', { class: 'marks' }, j.checklist > 0 && [svg('list', 12), comma(j.checklist)], j.comments > 0 && [svg('talk', 12), comma(j.comments)], j.files > 0 && [svg('clip', 12), comma(j.files)])),
      el('td', { class: 'c-part' }, el('span', { class: 'line' }, j.component_name), !o.one && el('span', { class: 'note line' }, j.vessel_name)),
      el('td', { class: 'c-due num' }, el('span', { class: 'due' }, j.due ? date(j.due) : t('due.none'), moveMark(j)), dueNote(j)),
      !o.narrow && el('td', { class: 'c-last num' }, date(j.last_on)), !o.narrow && el('td', { class: 'c-code' }, j.class_code), !o.narrow && el('td', { class: 'c-count num' }, j.counter != null && comma(j.counter)),
      el('td', { class: 'c-flags' }, flagRow(j.flags)),
      el('td', { class: 'c-do', onclick: (e) => e.stopPropagation() }, el('button', { class: 'round', type: 'button', disabled: j.waiting, 'aria-label': t('jobs.complete_one', { name: j.name }), title: t('act.complete'), onclick: () => openComplete([j]) }, svg('check', 15)))))))
}

// ---------- windows and panels ----------
/** One field with its name above. The key keeps the box the same one when a field before it comes or goes. */
const field = (label, control, { need = false, bad = null, wide = '', hint = null } = {}) => {
  const box = control.matches('input, select, textarea') ? control : control.querySelector('input, select, textarea')
  if (bad) box?.setAttribute('aria-invalid', 'true')
  if (need) box?.setAttribute('aria-required', 'true')
  return el('label', { class: `field ${wide}`.trim(), key: label }, el('span', { class: 'label' }, label, need && el('b', { class: 'need', 'aria-hidden': 'true' }, ' *')), control, bad ? el('span', { class: 'bad' }, bad) : hint && el('span', { class: 'hint' }, hint))
}
/** A window over the screen. `foot` is drawn at the bottom. */
const dialog = (o, ...body) => el('div', { class: 'veil', key: o.key ?? o.id, onmousedown: (e) => { if (e.target === e.currentTarget) closeTop() } },
  el('section', { class: `dialog ${o.class ?? ''}`.trim(), id: o.id, role: 'dialog', tabindex: '-1', 'aria-modal': 'true', 'aria-label': o.title, style: `--w:${o.width ?? 480}px` },
    el('header', {}, el('h2', {}, o.title), o.head, icoBtn('x', t('act.close'), closeTop, { size: 18 })),
    o.side, el('div', { class: 'body' }, body), o.foot && el('footer', {}, o.foot)))
/** A panel at the right side. */
const panel = (o, ...body) => el('aside', { class: 'panel', id: o.id, key: o.id, 'aria-label': o.title, style: `--w:${o.width ?? 420}px` },
  el('header', {}, o.head ?? el('h2', {}, o.title), icoBtn('x', t('act.close'), closePanel, { size: 18 })), el('div', { class: 'body' }, body), o.foot && el('footer', {}, o.foot))
const empty = (text, ...acts) => el('div', { class: 'empty' }, el('p', {}, text), acts.length > 0 && el('div', { class: 'acts' }, acts))
/** What was asked for is deleted: asking again does not bring it back. */
const goneNow = () => empty(t('window.gone'))
/** What is asked for is not here yet, or could not be read. */
const loading = () => (failed.size ? isGone([...failed][0].error) ? goneNow() : el('div', { class: 'empty', role: 'alert' }, el('p', {}, errorText([...failed][0].error)), el('div', { class: 'acts' }, btn(t('error.retry'), () => { for (const x of failed) x.rev = null; draw() }))) : el('div', { class: 'loading', role: 'status' }, spin(), t('act.loading')))
const count = (n) => el('span', { class: 'n' }, comma(n))
/** Tabs. `list`: [key, label, count] */
const tabs = (cls, list, on, go) => el('div', { class: cls, role: 'tablist', onkeydown: stepTabs }, list.map(([k, label, n]) => el('button', { type: 'button', role: 'tab', id: `${cls}-${k}`, tabindex: k === on ? '0' : '-1', 'aria-selected': String(k === on), onclick: () => go(k) }, label, n != null && count(n))))
function stepTabs(e) {
  const step = { ArrowLeft: 'previousElementSibling', ArrowRight: 'nextElementSibling' }[e.key]
  if (!step) return
  e.preventDefault()
  document.activeElement[step]?.focus()
}

// ---------- saving what a window holds ----------
const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null)
const badText = (b) => t(b.error, Object.fromEntries(Object.entries(b.vars ?? {}).map(([k, v]) => [k, /^\d{4}-\d\d-\d\d$/.test(v) ? date(v) : v])))
/** `openDraft(w, answer)` once when the answer is there: `w.was` stays as it was opened and `w.draft` is what the person changes. */
function openDraft(w, was) {
  if (w.draft) return w.draft
  w.was = was
  w.rev = was.rev
  return (w.draft = structuredClone(was))
}
/** Only the fields that differ from when the window was opened. */
const changesOf = (w) => Object.fromEntries(Object.entries(w.draft).filter(([k, v]) => !same(v, w.was?.[k])))
/** `const out = await saveDraft(w, 'part.save', { id, set: changesOf(w) }, force)`. Undefined when nothing was saved: `trouble(w, …)` and `badOf(w, field)` then say why. */
async function saveDraft(w, method, args, force = false) {
  const out = await run(() => call(method, { ...args, ...(args.id && { rev: w.rev }), ...(force && { force: true }) }), method)
  if (!out) return
  Object.assign(w, { bad: out.bad ?? null, conflict: out.conflict ?? null, gone: !!out.gone })
  if (out.bad || out.conflict || out.gone) return showBad(w)
  w.dirty = false
  return out
}
/** Draws a window that could not be saved, and goes to the first thing that is wrong in it. */
const showBad = (w) => { w.look = true; draw() }
const badOf = (w, name) => { const b = w.bad?.find((x) => x.field === name); return b ? badText(b) : null }
/** The first thing in a window: `trouble(w, { read: () => call('part.get', { id }), save: (force) => save(w, force), fields: ['name', …] })`. Says what another place changed or deleted, and what was blocked in a field not in `fields`. Hide the save button when `w.gone`. */
function trouble(w, { read, save, fields = [] }) {
  if (w.gone) return el('div', { class: 'trouble', role: 'alert', key: 'trouble' }, el('b', {}, t('window.gone')), el('p', {}, t('window.gone_body')), btn([svg('copy', 13), t('act.copy')], () => copyText(Object.values(w.was ? changesOf(w) : w.draft ?? w).filter((v) => typeof v === 'string' && v).join('\n')), 'small'))
  if (w.conflict) {
    const c = w.conflict
    // The answer has only the fields sent from here. What another place changed may be among the others.
    if (!c.asked) { c.asked = true; run(read, 'fresh').then((now) => { c.fresh = now; draw() }) }
    const changed = c.fresh ? Object.keys(w.was).filter((k) => fieldName(k) !== k && !same(w.was[k], c.fresh[k])) : []
    const take = async () => {
      const now = await run(() => read(), 'read')
      if (now) { Object.assign(w, { draft: null, conflict: null, dirty: false }); openDraft(w, now); draw() }
    }
    return el('div', { class: 'trouble', role: 'alert', key: 'trouble' }, el('b', {}, t('window.changed')), el('p', {}, t('window.changed_body')),
      changed.length > 0 && el('dl', {}, changed.map((k) => el('div', { key: k }, el('dt', {}, fieldName(k)), el('dd', {}, valueText(k, c.fresh[k]))))),
      el('div', { class: 'acts' }, btn(t('window.take_new'), take, 'small'), btn(t('window.keep_mine'), () => save(true), 'small')))
  }
  const rest = w.bad?.filter((b) => !fields.includes(b.field)) ?? []
  return rest.length > 0 && el('ul', { class: 'trouble', role: 'alert', key: 'trouble' }, rest.map((b) => el('li', {}, badText(b))))
}
const FIELD_NAMES = { warn_n: 'warn', warn_unit: 'warn', fleet_id: 'fleet', ord: 'order' }
const fieldName = (k) => { const key = [`change.${k}`, `change.${FIELD_NAMES[k]}`].find((x) => typeof raw(x) === 'string'); return key ? t(key) : k }
/** A saved value as a person reads it. */
function valueText(k, v) {
  if (v == null || v === '' || (Array.isArray(v) && !v.length)) return '-'
  if (typeof v === 'boolean') return t(v ? 'card.on' : 'card.off')
  if (k === 'photo') return t('vessel.photo')
  if (k === 'rank') return rankOf(v)?.name ?? '-'
  if ((k === 'parent' || k === 'component') && typeof v === 'number') return ask('part.get', { id: v })?.name ?? ''
  if (k === 'cost' || k === 'budget') return money(v)
  if (k === 'intervals') return v.map(intervalText).join(', ')
  if (k === 'flags') return FLAG_KEYS.filter((x) => v[x]).map((x) => t(`flag.${x}`)).join(', ') || '-'
  for (const [name, group] of [['kind', 'kind'], ['kind', 'stay'], ['condition', 'condition'], ['by', 'def.by'], ['timing', 'def.when']]) {
    const key = group.startsWith('def.') ? `${group}_${v}` : `${group}.${v}`
    if (k === name && typeof raw(key) === 'string') return t(key)
  }
  if (Array.isArray(v)) return v.map((x) => (typeof x === 'object' ? x.name : x)).join(', ')
  if (typeof v === 'number') return comma(v)
  return /^\d{4}-\d\d-\d\d$/.test(v) ? date(v) : String(v)
}

// ---------- files ----------
const FILE_MOST = 20 * 1024 * 1024
const PIECE = 512 * 1024
const fileSize = (n) => (n >= 1e6 ? `${tenths(n / 1e6)} MB` : `${comma(Math.max(1, Math.round(n / 1e3)))} KB`)
/** Asks for files and gives them to `done`. */
function pickFiles(done, { accept = '', many = true } = {}) {
  const box = byId('pick')
  Object.assign(box, { value: '', accept, multiple: many, onchange: () => box.files.length && done([...box.files]) })
  box.click()
}
const base64 = (blob) => new Promise((ok, no) => {
  const r = new FileReader()
  r.onload = () => ok(r.result.slice(r.result.indexOf(',') + 1))
  r.onerror = () => no(new Error('error.file'))
  r.readAsDataURL(blob)
})
const filesFit = (files, had = 0) => {
  const why = files.some((f) => f.size > FILE_MOST) ? 'error.file_big' : had + files.length > 20 ? 'error.file_many' : null
  if (why) sayError(new Error(why))
  return !why
}
/** Attaches files to a definition, a part or a finished job. A file with `path` is one the app already put in the data folder. */
async function addFiles(owner, id, files) {
  if (!files.length || !filesFit(files)) return
  const n = await run(async () => {
    for (const f of files) {
      if (f.path) { await call('file.add', { owner, id, path: f.path }); continue }
      let token
      for (let at = 0; at === 0 || at < f.size; at += PIECE) {
        const out = await call('file.put', { owner, id, name: f.name, size: f.size, at, data: f.size ? await base64(f.slice(at, at + PIECE)) : '', ...(token && { token }) })
        token = out.token ?? token
      }
    }
    return files.length
  }, `files-${owner}-${id}`)
  if (n) say(t('files.added', { n }))
  return n
}
/** The files of one owner. While it is on the screen, files dropped on the window go to it. */
function fileList(owner, id, list) {
  const add = (files) => filesFit(files, list.length) && addFiles(owner, id, files)
  onDrop(add)
  const busy = U.busy.has(`files-${owner}-${id}`)
  const keep = (f) => run(async () => { if (!(await saveFile((await call('file.get', { id: f.id })).file))) say(t('act.saved_file')) }, `file-${f.id}`)
  const drop = async (f) => { const out = await commit('file.delete', { id: f.id }); if (out) sayUndo(t('files.deleted'), () => commit('file.restore', { removed: out.removed })) }
  return el('div', { class: 'files' }, list.map((f) => el('div', { key: f.id }, el('button', { class: 'name', type: 'button', title: t('files.save'), onclick: () => keep(f) }, svg('clip', 13), el('span', { class: 'line' }, f.name)), el('span', { class: 'note' }, fileSize(f.size)), icoBtn('x', t('files.delete', { name: f.name }), () => drop(f)))),
    el('div', { class: 'files-add' }, btn(busy ? [spin(), t('files.sending')] : [svg('plus', 13), t('files.add')], () => pickFiles(add), 'small', { disabled: busy }), el('span', { class: 'hint' }, t('files.drop'))))
}
let dropped = null
/** Who gets files dropped on the window: the last one drawn, and only of the window on top. */
const onDrop = (take) => { dropped = take }
const takeFiles = (items) => { if (items.length) dropped ? dropped(items) : say(t('files.no_place'), { error: true }) }
