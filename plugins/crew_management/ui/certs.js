// Certificates: the list with its filters, the totals, and one certificate in the side box.
const C0 = { type: null, within: 'all', vessel: null, class: null, aboard: null, rank: null, nation: null, q: '', basis: null, state: null }
const C = { mode: 'list', filter: { ...C0, within: '2' } }
VIEWS.certs = {
  load: () => (C.mode === 'list' ? call('certs', C.filter) : call('stats')),
  draw: (X) => [certBar(), C.mode === 'list' ? h('div', { class: 'part', id: 'cert-rows' }, certTable(X)) : totals(X)],
  set: (o) => { C.mode = o.mode ?? C.mode; if (o.filter) C.filter = { ...C0, ...o.filter } },
  at: () => [C.mode],
  to: ([mode]) => ({ mode: mode === 'stats' ? mode : 'list' }),
}
const sift = (o) => { Object.assign(C.filter, o); reread() }
/** Reads a list again and draws only its rows: a box being typed in is left alone, or a half written syllable breaks. */
async function relist(read, id, make) {
  if (U.tab !== U.drawn || !byId(id)) return // a late key must not stop the way to another screen
  const mine = ++turn
  try {
    const X = await read()
    if (mine !== turn) return
    shown = X
    put(id, make(X))
  } catch (e) { sayError(e) }
}
const siftTyped = (o) => { Object.assign(C.filter, o); relist(() => call('certs', C.filter), 'cert-rows', certTable) }
let dayTimer
/** A year being typed passes through 0002 and 0020, so the list waits for a day that can be meant. */
const siftDay = (v) => { clearTimeout(dayTimer); if (!v || v >= '1950') dayTimer = setTimeout(() => siftTyped({ basis: v }), 400) }
/** `where` keeps the ids of the line and of the window apart. */
function certPick(key, options, where, extra = {}) {
  const now = C.filter[key], label = t('filter.' + key), num = ['type', 'vessel'].includes(key)
  return select(now ?? '', [['', label], ...options], (v) => sift({ [key]: v ? (num ? Number(v) : v) : null, state: null }), { id: where + key, 'aria-label': label, ...extra, class: [now ? 'set' : '', extra.class].filter(Boolean).join(' ') || null })
}
const certPicks = (where, extra) => [
  certPick('vessel', S.vessels.map((v) => [v.id, v.name]), where, extra),
  certPick('class', ['officer', 'rating'].map((x) => [x, t('class.' + x)]), where, extra),
  certPick('aboard', ['yes', 'no'].map((x) => [x, t('aboard.' + x)]), where, extra),
  certPick('rank', S.ranks.map((r) => [r.id, rankFull(r.id)]), where, extra),
  certPick('nation', S.nationalities.map((x) => [x, nation(x)]), where, extra),
]
const MORE = ['vessel', 'class', 'aboard', 'rank', 'nation', 'basis']
const basisBox = (id, extra = {}) => dateBox(C.filter.basis ?? S.today, siftDay, { id, title: t('filter.basis'), 'aria-label': t('filter.basis'), ...extra })
function certBar() {
  const F = C.filter
  const seg = h('div', { class: 'seg', role: 'group' }, ['list', 'stats'].map((m) => h('button', { type: 'button', id: 'certs-' + m, 'aria-pressed': String(C.mode === m), onclick: () => { C.mode = m; reread() } }, t('certs.' + m))))
  if (C.mode === 'stats') return h('div', { class: 'bar' }, seg, h('span', { class: 'gap' }), btn(t('types.title'), () => openTypes(), '', { id: 'types-open' }))
  return h('div', { class: 'bar certbar' }, seg,
    certPick('type', S.types.map((x) => [x.id, x.name]), 'f-'),
    select(F.within, ['all', 'past', '1', '2', '3', '6'].map((x) => [x, t('within.' + (/\d/.test(x) ? 'months' : x), { n: Number(x) })]), (v) => sift({ within: v, state: null }), { id: 'f-within', 'aria-label': t('filter.within'), class: F.within !== 'all' ? 'set' : null }),
    certPicks('f-', { class: 'narrow-no' }),
    btn(t('filter.more', { n: MORE.length }), openFilters, 'narrow-only' + (MORE.some((k) => F[k]) ? ' set' : ''), { id: 'f-more' }),
    h('input', { type: 'search', id: 'f-q', value: F.q, placeholder: t('filter.who'), title: t('filter.who'), 'aria-label': t('filter.who'), oninput: later((e) => siftTyped({ q: e.target.value })) }),
    basisBox('f-basis', { class: 'narrow-no' }),
    icoBtn('sheet', t('common.excel'), () => exportSheet('certs', C.filter), { id: 'certs-excel' }), icoBtn('plus', t('cert.add'), () => openCertForm({}), { id: 'cert-add' }))
}
const certPicture = () => picture(80, 80, '<rect x="14" y="8" width="44" height="58" rx="4" fill="var(--hull)"/><path d="M24 22h24M24 32h24M24 42h14" stroke="var(--sea)" stroke-width="3"/><circle cx="56" cy="56" r="14" fill="var(--green)"/><path d="m50 56 4.5 4.5L63 52" stroke="var(--panel)" stroke-width="3"/>')
const letGo = (id) => btn(t('filter.reset'), () => { C.filter = { ...C0 }; reread() }, id ? 'small' : '', { id })
function certTable({ rows, total }) {
  const F = C.filter, narrowed = ['type', 'q', 'state', ...MORE].some((k) => F[k])
  if (!rows.length && !S.counts.certs) return h('div', { class: 'first' }, certPicture(), h('p', {}, t('person.no_certs')), h('div', { class: 'set' }, btn(t('cert.add'), () => openCertForm({}), 'accent'), btn(t('read.title'), () => openRead())))
  if (!rows.length) return h('div', { class: 'first' }, certPicture(), h('p', {}, t(narrowed ? 'certs.no_match' : 'certs.empty')), h('div', { class: 'set' }, F.within !== 'all' && btn(t('certs.widen'), () => sift({ within: { past: '1', 1: '3', 2: '6', 3: '6', 6: 'all' }[F.within], state: null })), narrowed && letGo()))
  const cols = [
    { w: 90, label: t('col.code'), cls: 'mid' }, { w: CJK() ? 112 : 124, label: t('col.name'), cls: 'stick0' }, { w: CJK() ? 104 : 72, label: t('col.rank') }, { label: t('col.type') }, { w: 94, label: t('col.issued'), cls: 'mid' }, { w: 154, label: t('col.expires') },
    { w: 90, label: t('col.vessel') }, { w: 66, label: t('col.aboard'), cls: 'mid' }, { w: 100, label: t('col.number') }, { w: 88, label: t('col.copies') },
  ]
  return [F.state && h('div', { class: 'banner' }, h('span', { class: 'cut' }, [typeName(F.type), t('stats.' + F.state)].filter(Boolean).join(' · ')), letGo('f-reset')),
  sheet(cols, rows.map((c) => h('tr', { class: rowClass(c), tabindex: 0, id: c.id && 'row-c' + c.id, 'data-cert': c.id, 'data-id': c.id ?? `none-${c.person_id}-${c.type_id}`, onclick: (e) => { mark(e.currentTarget); c.id ? openCert(c.id) : openCertForm(c) } },
    td('mid num', c.code), cutTd('strong stick0', c.name, rowBtn(c.name)), h('td', { title: rankFull(c.rank) }, rankName(c)), cutTd('', c.type), td('date mid', d(c.issued)),
    td('date', c.id ? [h('span', { class: urgency(c.left) && urgency(c.left) + ' strong' }, d(c.expires)), ' ', h('span', { class: 'hint ' + (c.left != null && c.left < 0 ? 'red' : '') }, daysLeft(c.left))] : h('span', { class: 'tag red' }, t('check.none'))),
    cutTd('', c.vessel), td('mid', c.aboard ? t('aboard.short') : ''), cutTd('', c.number), td('', copyButtons(c.copies)))), { wide: true, cls: 'certs-wide' }),
  rows.length < total && h('div', { class: 'banner' }, t('certs.first', { n: rows.length, total }))]
}
const rowClass = (c) => 'go' + (c.id && U.side?.cert === c.id ? ' on' : '')
const brief = (name) => { const s = name.replace(/\.[^.]+$/, ''); return s.length > 5 ? s.slice(0, 5) + '…' : s }
const copyButtons = (copies) => [copies.slice(0, 2).map((x) => h('button', { type: 'button', class: 'file', title: x.name, onclick: (e) => { e.stopPropagation(); openCopy(x) } }, brief(x.name))), copies.length > 2 && h('span', { class: 'hint' }, ' +' + (copies.length - 2))]
function totals({ rows, people }) {
  if (!people) return firstScreen()
  const cell = (r, state, cls) => h('td', { class: 'end edit' }, r[state] ? h('button', { type: 'button', style: 'justify-content:flex-end', class: 'num ' + cls, 'data-stat': `${r.type_id}-${state}`, onclick: () => go('certs', { mode: 'list', filter: { type: r.type_id, within: 'all', state } }) }, comma(r[state])) : h('span', { class: 'hint', style: 'padding:0 8px' }, '0'))
  return sheet([{ w: 24, label: t('col.type') }, { w: 11, label: t('stats.valid'), cls: 'end' }, { w: 16, label: t('stats.soon'), cls: 'end' }, { w: 11, label: t('stats.past'), cls: 'end' }, { w: 11, label: t('stats.none'), cls: 'end' }, { w: 27, label: t('stats.share', { n: people }) }],
    rows.map((r) => h('tr', { 'data-id': r.type_id }, cutTd('strong', r.name), cell(r, 'valid', 'green'), cell(r, 'soon', 'amber strong'), cell(r, 'past', 'red strong'), cell(r, 'none', 'red'),
      td('', h('div', { class: 'share', role: 'img', 'aria-label': `${t('stats.valid')} ${r.valid}, ${t('stats.soon')} ${r.soon}, ${t('stats.past')} ${r.past}, ${t('stats.none')} ${r.none}` }, [['valid', '--green'], ['soon', '--amber'], ['past', '--red'], ['none', '--ink3']].map(([k, c]) => r[k] > 0 && h('i', { style: `width:${(r[k] / people) * 100}%;background:var(${c})` })))))))
}

// ---------- one certificate, in the side box ----------
let certTurn = 0
async function openCert(id) {
  if (!await leaveSide()) return
  await showCert(id)
  tellPlace()
}
async function showCert(id) {
  const mine = ++certTurn, tab = U.tab, open = U.side?.key
  let X
  try { X = await call('cert', { id }) } catch (e) { return U.side?.cert === id ? sideLost(U.side, e) : sayError(e) }
  if (mine !== certTurn || U.tab !== tab || U.side?.key !== open) return
  openSide('cert' + id, () => certBox(X), { reload: () => X.sending || showCert(U.side.cert) })
  Object.assign(U.side, { cert: id, drop: (files) => attachCopies(X, files) })
}
const isContract = (id) => S.types.find((x) => x.id === id)?.kind === 'contract'
const span = (x) => `${d(x.issued) || '–'} ~ ${d(x.expires) || t('left.never')}`
function certBox(X) {
  const contract = X.kind === 'contract'
  return {
    title: [X.type, ' ', h('span', { class: 'hint' }, X.name)],
    body: [
      h('section', { class: 'between' }, h('span', { class: 'tag ' + (urgency(X.left) || 'green') }, daysLeft(X.left)), link(t('stint.person'), () => go('people', { id: X.person_id }), { id: 'cert-man' })),
      h('section', {}, h('dl', { class: 'facts' }, h('dt', {}, t('col.rank')), h('dd', {}, rankFull(X.rank)), h('dt', {}, t('col.vessel')), h('dd', {}, X.vessel || t('status.' + (X.status ?? 'idle'))), h('dt', {}, t(contract ? 'cert.from' : 'col.issued')), h('dd', {}, d(X.issued) || '–'), h('dt', {}, t(contract ? 'cert.to' : 'col.expires')), h('dd', { class: 'strong ' + urgency(X.left) }, d(X.expires) || '–'), h('dt', {}, t('col.number')), h('dd', { class: 'wrap' }, X.number || '–'))),
      h('section', {}, h('h3', {}, t('col.copies')),
        X.copies.length ? X.copies.map((x) => h('div', { class: 'copy', 'data-id': x.id }, h('button', { type: 'button', class: 'open', onclick: () => openCopy(x) }, svg('doc', 15), h('span', { class: 'cut' }, x.name)), icoBtn('x', `${t('cert.copy_delete')}: ${x.name}`, () => dropCopy(X, x)))) : h('p', { class: 'hint' }, t('cert.no_copies')),
        X.sending ? h('p', { class: 'hint busy' }, spin(), t('cert.sending')) : X.copies.length < 10 && dropBox('copy-files', t('cert.attach'), (files) => attachCopies(X, files), { accept: COPY_KINDS, multiple: true, cls: 'thin' }),
        X.wrong && h('p', { class: 'wrong', role: 'alert' }, X.wrong)),
      X.history.length > 0 && h('section', {}, h('h3', {}, t('cert.history')), h('ul', {}, X.history.map((x) => h('li', { class: 'past num' }, h('span', {}, span(x)), h('span', { class: 'hint cut' }, x.number), copyButtons(x.copies ?? []))))),
    ],
    foot: [btn(t('common.delete'), () => removeCert(X), 'danger', { id: 'cert-delete' }), h('span', { class: 'gap' }), btn(t('common.edit'), () => openCertForm(X), '', { id: 'cert-edit' }), btn(t('cert.renew'), () => openCertForm(X, true), 'accent', { id: 'cert-renew' })],
  }
}
async function removeCert(X) {
  if (!await confirmAsk(t('cert.delete_ask'), t('cert.delete_body', { n: X.copies.length }), t('common.delete'), true)) return
  try {
    const r = await call('cert.delete', { id: X.id, rev: X.rev })
    if (r.conflict) say(t('conflict.title'), { error: true })
    else {
      if (U.side?.cert === X.id) { U.side = null; drawSide() }
      savedLine(t('common.deleted'), r.undo)
    }
  } catch (e) { sayError(e) }
  reread()
}

// ---------- copies ----------
const COPY_KINDS = 'image/png,image/jpeg,image/gif,image/webp,application/pdf'
/** Why this file cannot be a copy, when `n` are there already. */
const copyFault = (file, n) => (!/\.(png|jpe?g|gif|webp|pdf)$/i.test(file.name) ? t('error.copy_kind') : file.size > 20 * 1024 * 1024 ? t('error.too_big') : n >= 10 ? t('bad.copies') : null)
async function attachCopies(X, files) {
  if (X.sending) return
  const fine = files.filter((f, i) => { const wrong = copyFault(f, X.copies.length + i); if (wrong) X.wrong = wrong; return !wrong })
  if (fine.length === files.length) X.wrong = null
  X.sending = fine.length > 0
  const again = () => { if (U.side?.cert === X.id) drawSide() }
  again()
  if (!fine.length) return
  try {
    const tokens = []
    for (const f of fine) tokens.push(await f.send())
    await call('copy.add', { cert_id: X.id, tokens })
    X.sending = false
    say(t('common.saved'))
    if (!X.wrong) return reread()
    reread()
  } catch (e) { X.sending = false; X.wrong = errorText(e) }
  again()
}
async function dropCopy(X, x) {
  if (!await confirmAsk(t('cert.copy_delete'), x.name, t('common.delete'), true)) return
  try { const r = await call('copy.delete', { id: x.id }); savedLine(t('common.deleted'), r.undo) } catch (e) { sayError(e) }
  reread()
}
async function openCopy(x) {
  if (!x.image) {
    const from = document.activeElement
    from?.setAttribute('aria-busy', 'true')
    try { await saveFile((await call('copy.export', { id: x.id })).file); say(t('cert.pdf_saved')) } catch (e) { sayError(e) }
    return from?.removeAttribute('aria-busy')
  }
  let body = h('p', { class: 'none busy' }, spin())
  const win = openWin({ title: () => x.name, w: 860, cls: 'viewer', make: () => ({ body }) })
  try { body = h('img', { src: (await call('copy.read', { id: x.id })).url, alt: x.name }) } catch (e) { body = h('p', { class: 'none' }, errorText(e)) }
  if (!win.closed) win.draw()
}

// ---------- what the forms share ----------
/** Sends a change. What was kept comes back, else `form` holds why not: `errors` by box, or `clash`. */
async function sendChange(form, method, args) {
  Object.assign(form, { busy: true, errors: {}, clash: null })
  try {
    const r = await call(method, args)
    if (r.ok !== false) return r
    Object.assign(form, { errors: r.errors ?? {}, clash: r.conflict ?? null })
  } catch (e) { sayError(e) } finally { form.busy = false }
  return null
}
/** A box under its name, with what is wrong with it. */
function field(label, box, error, cls = '') {
  if (error) { box.setAttribute('aria-invalid', 'true'); box.setAttribute('aria-describedby', box.id + '-wrong') }
  const line = errorLine(error)
  if (line) line.id = box.id + '-wrong'
  return h('div', { class: 'field ' + cls }, h('label', { for: box.id }, label), box, line)
}
/** Draws a window with what was wrong, and goes to the first box of it. */
function showWrong(win) {
  if (win.closed) return
  win.draw()
  win.box.querySelector('[aria-invalid=true]')?.focus()
}
const enterSaves = (save) => (e) => { if (e.key === 'Enter' && !e.isComposing && e.target.matches('input:not([type=file]):not([role=combobox])')) { e.preventDefault(); save() } }
/** The last day of `n` months from `date`. A day the last month does not have counts as its last one. */
function monthsFrom(date, n) {
  const [y, m, day] = date.split('-').map(Number)
  const last = new Date(Date.UTC(y, m + n, 0)).getUTCDate()
  return new Date(Date.UTC(y, m - 1 + n, Math.min(day, last) - 1)).toISOString().slice(0, 10)
}
/** Finds a seafarer by name or code. `F.person_id` stays empty until one of the list is chosen. */
function personFinder(id, F) {
  let rows = [], at = 0, asked = 0
  const list = h('ul', { class: 'found', role: 'listbox', id: id + '-list', hidden: true })
  const close = () => { list.hidden = true; box.setAttribute('aria-expanded', 'false') }
  const take = (p) => { Object.assign(F, { person_id: p.id, name: p.name || p.name_en }); box.value = F.name; close() }
  const show = () => {
    list.replaceChildren(...rows.map((p, i) => h('li', { role: 'option', id: `${id}-${i}`, 'data-person': p.id, 'aria-selected': String(i === at), onmousedown: (e) => { e.preventDefault(); take(p) } }, h('span', { class: 'cut' }, p.name || p.name_en), h('span', { class: 'hint num' }, `${rankOf(p.rank).short} ${p.code}`))), ...(rows.length ? [] : [h('li', { class: 'hint' }, t('person.nobody'))]))
    list.hidden = false
    box.setAttribute('aria-expanded', 'true')
    box.setAttribute('aria-activedescendant', rows.length ? `${id}-${at}` : '')
    list.children[at]?.scrollIntoView({ block: 'nearest' })
  }
  const find = async () => {
    const mine = ++asked
    try { const r = await call('people', { q: F.person_id ? '' : box.value, status: null, rank: null }); if (mine !== asked || document.activeElement !== box) return; rows = r.rows.slice(0, 50); at = 0; show() } catch (e) { sayError(e) }
  }
  const soon = later(find, 200)
  const box = h('input', { id, value: F.name ?? '', role: 'combobox', autocomplete: 'off', 'aria-expanded': 'false', 'aria-controls': id + '-list', placeholder: t('filter.who'),
    oninput: () => { F.person_id = null; F.name = box.value; soon() }, onfocus: find, onblur: close,
    onkeydown: (e) => {
      if (list.hidden || e.isComposing) return
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); at = Math.max(0, Math.min(rows.length - 1, at + (e.key === 'ArrowDown' ? 1 : -1))); show() }
      if (e.key === 'Enter' && rows[at]) { e.preventDefault(); take(rows[at]) }
      if (e.key === 'Escape') { e.stopPropagation(); close() }
    } })
  return [box, list]
}

// ---------- writing, changing and renewing ----------
/** `from`: nothing, a seafarer (`person_id`, `name`), one who lacks a paper (also `type_id`), or a certificate. */
function openCertForm(from = {}, renew = false) {
  const KEYS = ['person_id', 'type_id', 'issued', 'expires', 'number']
  const some = (x) => Object.fromEntries(KEYS.map((k) => [k, x[k] ?? (k === 'number' ? '' : null)]))
  const dayAfter = (date) => new Date(ms(date) + 864e5).toISOString().slice(0, 10)
  // A new contract begins where the old one ends; for other papers the day is on the paper.
  const F = { ...some(renew ? { person_id: from.person_id, type_id: from.type_id, issued: from.kind === 'contract' && from.expires ? dayAfter(from.expires) : null } : from), name: from.name, rev: from.rev, files: [], errors: {}, clash: null, busy: false, wrong: null }
  const known = !!from.person_id, kept = !!from.id && !renew
  let base = some(F)
  const changed = () => KEYS.filter((k) => F[k] !== base[k])
  const waiting = () => F.busy || F.files.some((x) => !x.token)
  const save = async () => {
    if (waiting()) return
    const mine = some(F)
    const args = renew ? { id: from.id, rev: F.rev, issued: mine.issued, expires: mine.expires, number: mine.number } : kept ? { id: from.id, rev: F.rev, ...Object.fromEntries(changed().map((k) => [k, mine[k]])) } : mine
    const sent = sendChange(F, renew ? 'cert.renew' : 'cert.save', { ...args, tokens: F.files.map((x) => x.token) })
    win.draw()
    const r = await sent
    if (!r) return showWrong(win)
    await win.close(true)
    savedLine(t(renew ? 'cert.renewed' : 'cert.saved'), r.undo)
    if (U.side?.cert) U.side.cert = r.id ?? from.id
    reread()
  }
  const again = async () => {
    try { const X = await call('cert', { id: from.id }); await win.close(true); openCertForm(X, renew) } catch (e) { sayError(e) }
  }
  const mineOnly = () => {
    const now = F.clash.now, mine = changed()
    F.rev = now.rev
    if (!renew) { for (const k of KEYS) if (!mine.includes(k) && k in now) F[k] = now[k]; base = some({ ...base, ...now }) }
    save()
  }
  const valueOf = (k, x) => (k === 'type_id' ? typeName(x.type_id) : ['issued', 'expires'].includes(k) ? d(x[k]) : k === 'person_id' ? x.name : x[k])
  // Sending a file must not touch the boxes: someone may be typing in them.
  const copies = h('div', { class: 'field wide' })
  const drawCopies = () => {
    copies.replaceChildren(...[h('span', { class: 'label' }, t('col.copies')), kept && from.copies?.length > 0 && h('p', {}, copyButtons(from.copies)),
      F.files.map((x) => h('div', { class: 'copy' }, h('span', { class: 'open' }, x.token ? svg('doc', 15) : spin(), h('span', { class: 'cut' }, x.name), !x.token && h('span', { class: 'hint' }, t('cert.sending'))), icoBtn('x', `${t('common.remove')}: ${x.name}`, () => { F.files = F.files.filter((y) => y !== x); drawCopies() }))),
      dropBox('cert-files', t('cert.drop'), addFiles, { accept: COPY_KINDS, multiple: true }),
      F.wrong && h('p', { class: 'wrong', role: 'alert' }, F.wrong), errorLine(F.errors.tokens)].flat(2).filter(Boolean))
    const button = byId('cert-save')
    if (button) button.disabled = waiting()
  }
  const addFiles = (files) => {
    F.wrong = null
    for (const f of files) {
      const wrong = copyFault(f, (kept ? from.copies?.length ?? 0 : 0) + F.files.length)
      if (wrong) { F.wrong = wrong; continue }
      const x = { name: f.name, token: null }
      F.files.push(x)
      f.send().then((token) => { x.token = token }, (e) => { F.wrong = errorText(e); F.files = F.files.filter((y) => y !== x) }).then(() => { if (!win.closed) drawCopies() })
    }
    drawCopies()
  }
  const win = openWin({
    title: () => t(renew ? 'cert.renew_title' : kept ? 'cert.edit' : 'cert.add'), w: 520, dirty: () => changed().length > 0 || F.files.length > 0,
    make: () => {
      const contract = isContract(F.type_id)
      const fill = [6, 12, 60].map((n) => btn(n < 12 ? t('cert.months', { n }) : t('cert.years', { n: n / 12 }), () => { F.expires = monthsFrom(F.issued, n); delete F.errors.expires; win.draw() }, 'small', { id: 'cert-fill-' + n, 'data-months': n, disabled: !F.issued }))
      const issued = dateBox(F.issued, (v) => { F.issued = v; for (const b of fill) b.disabled = !v }, { id: 'cert-issued' })
      const expires = dateBox(F.expires, (v) => { F.expires = v }, { id: 'cert-expires' })
      const [who, found] = known ? [h('input', { id: 'cert-person', value: F.name ?? '', readOnly: true }), null] : personFinder('cert-person', F)
      const person = field(t('cert.person'), who, F.errors.person_id)
      if (found) person.append(found)
      drawCopies()
      return {
        body: [F.clash && conflictBox(F.clash, (F.clash.fields ?? []).map((k) => [t({ person_id: 'cert.person', type_id: 'col.type' }[k] ?? 'col.' + k), valueOf(k, F.clash.now ?? {})]), { reopen: again, mine: mineOnly }),
          h('div', { class: 'grid2', onkeydown: enterSaves(save) }, person,
            field(t('col.type'), select(F.type_id ?? '', [...(F.type_id ? [] : [['', t('cert.choose_type')]]), ...S.types.map((x) => [x.id, x.name])], (v) => { F.type_id = v ? Number(v) : null; delete F.errors.type_id; win.draw() }, { id: 'cert-type', disabled: renew }), F.errors.type_id),
            renew && h('p', { class: 'hint num wide' }, `${t('conflict.now')}: ${span(from)}`),
            field(t(contract ? 'cert.from' : 'col.issued'), issued, F.errors.issued), field(t(contract ? 'cert.to' : 'col.expires'), expires, F.errors.expires),
            h('div', { class: 'set wide' }, h('span', { class: 'hint' }, t('cert.fill')), fill),
            field(t('col.number'), h('input', { id: 'cert-number', value: F.number, maxlength: 60, autocomplete: 'off', oninput: (e) => { F.number = e.target.value } }), F.errors.number, 'wide'), copies)],
        foot: F.clash?.gone ? [h('span', { class: 'gap' }), btn(t('common.close'), () => win.close(true))] : [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn([F.busy && spin(), t('common.save')], save, 'accent', { id: 'cert-save', disabled: waiting() })],
      }
    },
  })
  win.drop = addFiles
  byId(!known ? 'cert-person' : !F.type_id ? 'cert-type' : 'cert-issued').focus()
}

// ---------- the filters that do not fit a narrow line ----------
function openFilters() {
  const win = openWin({
    title: () => t('filter.title'), w: 420,
    make: () => ({
      body: h('div', { class: 'grid2' }, certPicks('more-').map((box) => { box.addEventListener('change', () => win.draw()); return field(box.getAttribute('aria-label'), box) }), field(t('filter.basis'), basisBox('more-basis'))),
      foot: [btn(t('filter.reset'), () => { for (const k of MORE) C.filter[k] = null; win.draw(); reread() }, 'quiet', { id: 'more-reset' }), h('span', { class: 'gap' }), btn(t('common.close'), () => win.close(), 'accent', { id: 'more-close' })],
    }),
  })
}

// ---------- the names of certificates ----------
function openTypes() {
  const T = { edit: null, base: null, errors: {}, clash: null, busy: false }
  const KEYS = ['name', 'kind', 'needed']
  const changed = () => (T.edit ? KEYS.filter((k) => T.edit[k] !== T.base[k]) : [])
  const edit = async (x) => {
    if (changed().length && !await leave()) return
    Object.assign(T, { edit: x && { ...x }, base: x, errors: {}, clash: null })
    win.draw()
    byId('type-name')?.focus()
  }
  const add = () => edit({ id: null, name: '', kind: 'paper', needed: 'none' })
  const after = async (text, undoToken) => { T.edit = null; savedLine(text, undoToken); await reread(); win.draw() }
  const save = async () => {
    if (T.busy) return
    const { id, rev } = T.edit, mine = id ? changed() : KEYS
    if (id && !mine.length) return edit(null)
    const sent = sendChange(T, 'type.save', { ...(id ? { id, rev } : {}), ...Object.fromEntries(mine.map((k) => [k, T.edit[k]])) })
    win.draw()
    const r = await sent
    r ? after(t('common.saved'), r.undo) : showWrong(win)
  }
  const remove = async () => {
    if (!await confirmAsk(t('types.delete_ask'), T.base.name, t('common.delete'), true)) return
    const r = await sendChange(T, 'type.delete', { id: T.edit.id, rev: T.edit.rev })
    r ? after(t('common.deleted'), r.undo) : win.draw()
  }
  const mineOnly = () => {
    const mine = changed(), now = T.clash.now
    T.base = { ...T.base, ...now }
    T.edit = { ...T.base, ...Object.fromEntries(mine.map((k) => [k, T.edit[k]])) }
    save()
  }
  const reopen = async () => { const { id } = T.edit; T.edit = null; await reread(); edit(S.types.find((x) => x.id === id) ?? null) }
  const say1 = (k, x) => (k === 'name' ? x.name : t(`${k}.${x[k]}`))
  const form = () => {
    const E = T.edit
    return h('tr', { class: 'on' }, h('td', { colspan: 3, class: 'form-cell' },
      T.clash && conflictBox(T.clash, (T.clash.fields ?? []).map((k) => [t('types.' + k), say1(k, T.clash.now ?? {})]), { reopen, mine: mineOnly }),
      h('div', { class: 'grid2 three', onkeydown: enterSaves(save) },
        field(t('types.name'), h('input', { id: 'type-name', value: E.name, maxlength: 60, autocomplete: 'off', oninput: (e) => { E.name = e.target.value } }), T.errors.name),
        field(t('types.kind'), select(E.kind, ['license', 'paper', 'training', 'appointment', 'contract'].map((x) => [x, t('kind.' + x)]), (v) => { E.kind = v }, { id: 'type-kind' }), T.errors.kind),
        field(t('types.needed'), select(E.needed, ['all', 'officers', 'none'].map((x) => [x, t('needed.' + x)]), (v) => { E.needed = v }, { id: 'type-needed' }), T.errors.needed)),
      h('div', { class: 'set' }, E.id && [btn(t('common.delete'), remove, 'danger small', { id: 'type-delete', disabled: E.used || T.busy }), E.used && h('span', { class: 'hint' }, t('types.used'))],
        h('span', { class: 'gap' }), btn(t('common.cancel'), () => edit(null), 'quiet small'), btn([T.busy && spin(), t('common.save')], save, 'accent small', { id: 'type-save', disabled: T.busy }))))
  }
  const win = openWin({
    title: () => t('types.title'), w: 600, cls: 'fixed', flat: true, dirty: () => changed().length > 0,
    make: () => ({
      body: sheet([{ w: 40, label: t('types.name') }, { w: 25, label: t('types.kind') }, { w: 35, label: t('types.needed') }],
        [S.types.map((x) => T.edit?.id === x.id ? form() : h('tr', { class: 'go', tabindex: 0, 'data-type': x.id, 'data-id': x.id, onclick: () => edit(x) }, cutTd('strong', x.name, rowBtn(x.name)), cutTd('', t('kind.' + x.kind)), cutTd('', t('needed.' + x.needed)))), T.edit && !S.types.some((x) => x.id === T.edit.id) && form()].flat().filter(Boolean)),
      foot: [btn([svg('plus', 14), t('types.add')], add, '', { id: 'type-add', disabled: !!T.edit && !T.edit.id }), h('span', { class: 'gap' }), btn(t('common.close'), () => win.close(), 'quiet')],
    }),
  })
}

// ---------- once a day: what runs out ----------
function alertWindow(A) {
  const win = openWin({
    title: () => t('alert.title'), w: 440, cls: 'alert', flat: true, onclose: () => call('alert.seen').catch(() => {}),
    make: () => ({
      body: [h('p', { class: 'lead' }, A.past ? t('alert.lead_both', { soon: A.soon, past: A.past }) : t('alert.lead', { soon: A.soon })),
        sheet([{ w: 27, label: t('col.name') }, { label: t('col.type') }, { w: 26, label: t('col.expires'), cls: 'mid' }], A.rows.map((c) => h('tr', { class: 'go', tabindex: 0, 'data-id': c.id, onclick: async () => { await win.close(true); await go('certs', { mode: 'list', filter: { within: '1' } }); openCert(c.id) } }, cutTd('', c.name, rowBtn(c.name)), cutTd('', c.type), td('date mid', d(c.expires)))))],
      foot: [h('span', { class: 'gap' }), btn(t('common.close'), () => win.close(true), 'quiet', { id: 'alert-close' }), btn(t('alert.see'), async () => { await win.close(true); go('certs', { mode: 'list', filter: { within: '1' } }) }, 'accent', { id: 'alert-see' })],
    }),
  })
}
