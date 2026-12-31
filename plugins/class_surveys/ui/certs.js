// The certificates: the list with its filters, packing some of them for somebody, and the panel of one.
// The first part is what every panel here that takes typing stands on.

// ---------- panels that are typed into ----------
/**
 * `redraw` keeps the box being written in. This keeps the other long texts as they were: their place, and the height somebody gave them.
 * `p.soon()` is for a box that is being left: the focus has to arrive in the next one first.
 */
function steady(p) {
  const kept = new Map(), texts = () => p.el.querySelectorAll('textarea')
  p.el.addEventListener('scroll', (e) => { if (e.target.matches?.('textarea[id]')) kept.set(e.target.id, { ...kept.get(e.target.id), top: e.target.scrollTop }) }, true)
  p.el.addEventListener('pointerup', () => { for (const x of texts()) if (x.id && x.style.height && !x.matches('.grows')) kept.set(x.id, { ...kept.get(x.id), height: x.style.height }) })
  new MutationObserver(() => {
    for (const x of texts()) {
      const { top, height } = kept.get(x.id) ?? {}
      if (x.matches('.grows')) fitText(x)
      else if (height && !x.style.height) x.style.height = height
      if (top && !x.scrollTop) x.scrollTop = top
    }
  }).observe(p.el, { childList: true, subtree: true })
  p.soon = (work = p.redraw) => setTimeout(work)
  p.up = () => panels.includes(p)
  return p
}
const fitText = (x) => { x.style.height = 'auto'; x.style.height = `${x.scrollHeight + 2}px` }
/** One line that grows with its text, for lines that must be readable to the end. */
const longLine = (value, oninput, extra = {}) => h('textarea', { rows: 1, ...extra, class: `grows ${extra.class ?? ''}`, value: value ?? '', oninput: (e) => { fitText(e.target); oninput(e.target.value) }, onkeydown: (e) => { if (e.key === 'Enter' && !composing(e)) e.preventDefault() } })

/** `930`, `9:30` and `0930` are times too. Null when it is not one. */
function readClock(text) {
  const m = /^\s*(\d{1,2})\D?(\d{2})\D?\s*$/.exec(text)
  return m && m[1] < 24 && m[2] < 60 ? `${m[1].padStart(2, '0')}:${m[2]}` : null
}
/** What a box writes to: `{ now, bad, set }`, the same shape `editing` gives. */
const boxOf = (p, now) => ({ now, bad: {}, set(k, v) { now[k] = v; p.dirty = true } })
/** A day or a time. What cannot be read stays as typed, and `unread` stops the saving until it can. */
function whenBox(p, o, k, { clock = false, on, ...extra } = {}) {
  o.raw ??= {}
  const done = (v) => {
    const box = whole.matches('input') ? whole : whole.querySelector('input')
    if (v === null) { o.raw[k] = box.value; o.bad[k] = clock ? 'bad.time' : 'bad.date'; p.dirty = true; return p.soon() }
    delete o.raw[k]; delete o.bad[k]
    if ((o.now[k] ?? '') !== v) { o.set(k, v || null); on?.(v || null) }
    p.soon()
  }
  const shown = o.raw[k] ?? o.now[k]
  const whole = clock
    ? h('input', { class: 'clock', inputmode: 'numeric', autocomplete: 'off', placeholder: 'HH:MM', maxlength: 8, ...extra, value: shown ?? '', onchange: (e) => done(e.target.value.trim() ? readClock(e.target.value) : '') })
    : dateBox(shown, done, extra)
  return whole
}
const whenField = (p, o, k, label, { hint, need, wide, ...extra } = {}) => field(label, whenBox(p, o, k, { id: `${p.el.dataset.panel}-${k}`, ...extra }), { hint, need, wide, bad: o.bad[k] })
function unread(p, ...boxes) {
  if (!boxes.some((o) => Object.keys(o.raw ?? {}).length)) return false
  p.redraw()
  toWrong(p)
  return true
}
/** What the last try said is forgotten, but not the boxes that still cannot be read. */
function clearBad(...boxes) { for (const o of boxes) o.bad = Object.fromEntries(Object.entries(o.bad ?? {}).filter(([k]) => k in (o.raw ?? {}))) }
function toWrong(p) {
  const at = p.el.querySelector('[aria-invalid]') ?? p.el.querySelector('.bad')
  at?.scrollIntoView({ block: 'center' })
  at?.focus?.()
}
/** `f.notice()`, with something to do once the other person's version is taken. */
function noticeOf(f, onTake) {
  const el = f.notice()
  el?.querySelector('#take')?.addEventListener('click', onTake)
  return el
}
const opening = new Set()
/** A second click while the first is still reading would open the same panel twice. */
async function once(key, work) {
  if (opening.has(key)) return
  opening.add(key)
  try { return await work() } catch (e) { sayError(e) } finally { opening.delete(key) }
}
/** Files that are only in the plugin's folder yet: they join the certificate when it is saved. */
function heldFiles(p, files) {
  return [files.length > 0 && h('ul', { class: 'group' }, files.map((x, i) => h('li', { 'data-id': `held-${x.path}` }, svg('file'), h('span', { class: 'grow name', title: x.name }, x.name), h('span', { class: 'sub' }, sizeText(x.size)), icoBtn('x', t('certificate.remove_file', { name: x.name }), () => { files.splice(i, 1); p.dirty = true; p.redraw() })))),
    dropZone(t('certificate.drop'), (items) => {
      if (files.length + items.length > 20) say(t('bad.file_many'), { error: true })
      files.push(...items.slice(0, 20 - files.length))
      p.dirty = true
      p.redraw()
    })]
}
async function download(work) {
  try {
    const { file } = await work()
    const got = await saveFile(file)
    if (got?.name) say(t('common.saved_to', { name: got.name }))
    return true
  } catch (e) { sayError(e); return false }
}

// ---------- the list ----------
const certFilter = { find: '', state: '', kind: '', vessel: '', old: false, picked: new Set() }
const CERT_KINDS = [
  ['survey', ['class', 'safety_construction', 'safety_equipment', 'safety_radio', 'load_line', 'passenger', 'ibc', 'igc']],
  ['environment', ['iopp', 'nls', 'iapp', 'bwm', 'ispp', 'ihm', 'afs', 'iee']],
  ['audit', ['smc', 'issc', 'mlc', 'doc']],
  ['other', ['bunker', 'wreck', 'sanitation', 'tonnage', 'other']],
]
/** What a company holds itself; the rest are ships'. */
const COMPANY_KINDS = ['doc', 'other']
const kindOptions = (kind, company = false) => CERT_KINDS.map(([g, kinds]) => [g, company ? kinds.filter((k) => COMPANY_KINDS.includes(k)) : kinds]).filter(([, kinds]) => kinds.length).map(([g, kinds]) => h('optgroup', { label: t(`certgroup.${g}`) }, kinds.map((k) => h('option', { value: k, selected: k === kind }, t(`cert.${k}`)))))
const formOptions = () => ['full', 'interim', 'short', 'none'].map((k) => [k, t(`form.${k}`)])
const ownerOptions = (first) => [first, ...S.vessels.map((v) => [String(v.id), v.name]), ['company', S.company || t('common.company')]].filter(Boolean)

function drawCerts() {
  const f = certFilter
  const have = new Set(V.rows.map((c) => c.id))
  for (const id of f.picked) if (!have.has(id)) f.picked.delete(id)
  if (!V.rows.length) {
    return h('section', { class: 'card' }, h('div', { class: 'empty-drop' }, dropZone(t('certs.empty'), (files) => openRead({ files })),
      h('div', { class: 'acts' }, btn([svg('scan'), t('head.read')], () => openRead(), 'fill'), btn(t('certs.add'), () => openCert(null, {}), '', { id: 'add-cert' }))))
  }
  const kinds = [...new Map(V.rows.map((c) => [c.kind, c.kind === 'other' ? t('common.other') : t(`cert.${c.kind}`)]))]
  const owners = [...new Map(V.rows.map((c) => [String(c.vessel ?? 'company'), whose(c)]))]
  if (f.kind && !kinds.some(([k]) => k === f.kind)) f.kind = ''
  if (f.vessel && !owners.some(([k]) => k === f.vessel)) f.vessel = ''
  const list = h('div', { id: 'cert-list' }, certList())
  // Only the list is drawn again while somebody types, so that an input method can finish its syllable.
  const fill = drawCertList
  const pick = (key, all, options, label) => select(f[key], [['', all], ...options], (v) => { f[key] = v; fill() }, { id: `cert-${key}`, 'aria-label': label })
  return h('div', {},
    h('div', { class: 'filters' },
      h('div', { class: 'find', style: `--n:${t('certs.search').length}` }, svg('search'), input(f.find, (v) => { f.find = v; fill() }, { id: 'find-cert', type: 'search', placeholder: t('certs.search'), 'aria-label': t('certs.search') })),
      pick('state', t('certs.state_all'), STATES.map((s) => [s, t(`state.${s}`)]), t('table.status')), pick('kind', t('certs.kind_all'), kinds, t('table.kind')), pick('vessel', t('certs.vessel_all'), owners, t('table.vessel')),
      h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: 'cert-old', checked: f.old, onchange: (e) => { f.old = e.target.checked; load() } }), t('certs.old')),
      h('span', { class: 'gap' }), btn([svg('plus'), t('certs.add')], () => openCert(null, {}), 'fill', { id: 'add-cert' })),
    list)
}
const drawCertList = () => redraw(byId('cert-list'), certList())
function certList() {
  const fill = drawCertList
  const f = certFilter
  const find = f.find.trim().toLowerCase()
  const rows = V.rows.filter((c) => (!f.state || (c.state === f.state && !c.old)) && (!f.kind || c.kind === f.kind) && (!f.vessel || String(c.vessel ?? 'company') === f.vessel) && (!find || [c.name, c.number, whose(c), c.issuer].some((x) => (x ?? '').toLowerCase().includes(find))))
  const n = rows.filter((c) => f.picked.has(c.id)).length, every = n > 0 && n === rows.length
  const picked = () => V.rows.filter((c) => f.picked.has(c.id)).map((c) => c.id)
  const row = (c) => h('tr', { 'data-id': `cert-${c.id}`, 'data-go': c.id, class: c.old ? 'older' : '', onclick: () => openCert(c.id) },
    h('td', { class: 'pick', onclick: (e) => e.stopPropagation() }, h('label', {}, h('input', { type: 'checkbox', id: `pick-${c.id}`, 'aria-label': t('certs.pick_one', { name: `${whose(c)} ${c.name}` }), checked: f.picked.has(c.id), onchange: () => { f.picked.has(c.id) ? f.picked.delete(c.id) : f.picked.add(c.id); fill() } }))),
    h('td', { class: 'side state-cell' }, c.old ? h('span', { class: 'tag' }, t('certs.older')) : stateWord(c.state)),
    h('td', { class: 'main' }, h('button', { type: 'button', class: 'link' }, c.name), ['interim', 'short'].includes(c.form) && [' ', h('span', { class: 'tag' }, t(`form.${c.form}`))]),
    h('td', { class: 'rest ship' }, two(whose(c))), h('td', { class: 'rest number' }, c.number ?? ''), h('td', { class: 'rest' }, two(c.issuer)),
    h('td', { class: 'side date' }, c.form === 'none' ? h('span', { class: 'hint' }, t('certs.never')) : c.expires ?? '', c.extended && h('div', { class: 'sub' }, t('certificate.extended_to', { date: c.extended }))),
    h('td', { class: `side date ${c.old ? '' : leftClass(c.left)}` }, c.old ? '' : leftText(c.left)),
    h('td', { class: 'rest' }, c.files > 0 && t('certs.files', { n: c.files })))
  return [h('section', { class: 'card' }, rows.length ? h('table', { class: 'folds picks' },
    h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, someBox(n > 0 && !every, { id: 'pick-all', 'aria-label': t('certs.pick_all'), checked: every, onchange: () => { for (const c of rows) every ? f.picked.delete(c.id) : f.picked.add(c.id); fill() } })), ['status', 'cert', 'vessel', 'number', 'issuer', 'expires', 'left', 'files'].map((k) => h('th', { scope: 'col' }, t(`table.${k}`))))),
    h('tbody', {}, rows.map(row)))
    : nothing(t('certs.none'), btn(t('common.clear_filters'), () => { Object.assign(f, { find: '', state: '', kind: '', vessel: '' }); draw() }))),
  f.picked.size > 0 && h('div', { class: 'picked', role: 'group', 'aria-label': t('certs.picked', { n: f.picked.size }) }, h('b', {}, t('certs.picked', { n: f.picked.size })), icoBtn('x', t('certs.unpick'), () => { f.picked.clear(); fill() }, { id: 'unpick' }), h('span', { class: 'gap' }),
    btn([svg('download'), t('certs.csv')], (e) => { const at = e.currentTarget; at.disabled = true; download(() => call('csv.make', { ids: picked() })).then(() => { at.disabled = false }) }, '', { id: 'csv' }), btn(t('certs.bundle'), () => openBundle(picked()), 'fill', { id: 'bundle' }))]
}

// ---------- packing some of them ----------
function openBundle(ids) {
  const known = V.rows ?? []
  const list = ids.map((id) => known.find((c) => c.id === id)).filter(Boolean)
  const f = { to: 'charterer', recipient: '', title: t('bundle.default_subject'), busy: false }
  const p = steady(openPanel({ width: 560, name: 'bundle', draw: () => {
    const move = (i, by) => { const c = list[i]; list.splice(i, 1); list.splice(i + by, 0, c); p.dirty = true; p.redraw(); const at = byId(`${by < 0 ? 'up' : 'down'}-${c.id}`); (at?.disabled ? byId(`${by < 0 ? 'down' : 'up'}-${c.id}`) : at)?.focus() }
    const late = list.filter((c) => c.left != null && c.left < 0).length
    return {
      title: t('bundle.title'),
      body: [h('div', { class: 'fields' },
        field(t('bundle.to'), select(f.to, ['charterer', 'port', 'flag', 'insurer', 'other'].map((k) => [k, t(`bundle.${k}`)]), (v) => { f.to = v }, { id: 'bundle-to', 'data-first': '' })),
        field(t('bundle.recipient'), input(f.recipient, (v) => { f.recipient = v; p.dirty = true }, { id: 'bundle-recipient', maxlength: 80 })),
        field(t('bundle.subject'), input(f.title, (v) => { f.title = v; p.dirty = true }, { id: 'bundle-subject', maxlength: 120 }), { wide: true })),
      h('section', {}, h('header', { class: 'row' }, h('h3', {}, t('bundle.order'), ' ', h('span', { class: 'hint' }, comma(list.length))), btn(t('bundle.recall'), recall, 'small quiet', { id: 'bundle-recall' })),
        late > 0 && h('p', { class: 'note-line warn' }, svg('warn'), t('bundle.expired', { n: late })),
        list.length ? h('ol', { class: 'group order' }, list.map((c, i) => h('li', { 'data-id': `cert-${c.id}` }, h('span', { class: 'nth' }, comma(i + 1)), h('span', { class: 'grow' }, h('b', {}, c.name), h('span', { class: 'sub' }, whose(c), c.number && ` · ${c.number}`)),
          c.left != null && c.left < 0 && h('span', { class: 't-overdue sub' }, leftText(c.left)), !c.files && h('span', { class: 'tag' }, t('bundle.no_file')),
          h('span', { class: 'tools' }, icoBtn('up', `${t('bundle.up')}: ${c.name}`, () => move(i, -1), { id: `up-${c.id}`, disabled: i === 0 }), icoBtn('down', `${t('bundle.down')}: ${c.name}`, () => move(i, 1), { id: `down-${c.id}`, disabled: i === list.length - 1 }),
            icoBtn('x', t('bundle.remove', { name: c.name }), () => { list.splice(i, 1); p.dirty = true; p.redraw(); p.el.querySelectorAll('.order .tools button:last-child')[Math.min(i, list.length - 1)]?.focus() })))))
          : nothing(t('bundle.empty')))],
      foot: [btn(t('common.cancel'), () => p.close()), btn(f.busy ? [spin(), t('bundle.making')] : [svg('download'), t('bundle.make')], make, 'fill', { id: 'make-bundle', disabled: f.busy || !list.length })],
    }
  } }))
  const recall = () => once('recall', async () => {
    const last = await call('bundle.recall', { to: f.to })
    const more = last.certs.map((id) => known.find((x) => x.id === id)).filter((c) => c && !list.includes(c))
    list.push(...more)
    f.recipient ||= last.recipient ?? ''
    if (last.title && f.title === t('bundle.default_subject')) f.title = last.title
    if (more.length) p.dirty = true
    p.redraw()
    say(t('bundle.recalled', { n: more.length }))
  })
  async function make() {
    if (f.busy) return
    f.busy = true; p.redraw()
    const ok = await download(() => call('bundle.make', { ids: list.map((c) => c.id), to: f.to, recipient: f.recipient, title: f.title }))
    f.busy = false
    if (ok) p.close(true); else p.redraw()
  }
}

// ---------- one certificate ----------
/** Pictures of files, read once: a panel is drawn many times. */
const shots = new Map()
function openShot(x) {
  openPanel({ width: 860, name: 'shot', draw: () => ({ title: x.name, body: h('img', { class: 'shot', src: shots.get(x.id), alt: x.name }) }) })
}

/** `start` is what a new one begins with: `{ vessel, cert, files }`. With `past` the first past survey without a day is gone to. */
const openCert = (id, start = {}) => once(`cert ${id}`, async () => {
  let data = { cert: null, items: [], past: [], files: [], older: [] }
  if (id) data = await call('cert', { id })
  const owner = 'vessel' in start ? (start.vessel === 'company' ? null : start.vessel) : S.vessels.length === 1 ? S.vessels[0].id : undefined
  let record = data.cert ?? { id: null, rev: null, vessel: owner, kind: owner === null ? 'doc' : 'class', custom: '', form: 'full', number: '', issuer: '', issued: null, expires: null, cycle: null, extended: null, note: '', ...start.cert }
  let look = null, extend = !!record.extended, turn = 0, busy = false
  // What goes to the server: the day as it came, which it knows whether the rule or a person wrote, until somebody types another.
  let sentCycle = record.cycle ?? null, ownCycle = false
  let past = data.past.map((x) => ({ ...x })), files = data.files
  const held = [...(start.files ?? [])]
  const LABELS = ['kind', 'form', 'custom', 'number', 'issuer', 'issued', 'expires', 'cycle', 'extended', 'note']
  let f
  const p = steady(openPanel({ width: 520, name: 'cert', onclose: () => { turn = -1 }, draw: () => {
    const c = f.now
    const forever = c.form === 'none'
    const items = look?.items ?? data.items
    const day = (k, extra = {}) => whenField(p, f, k, t(`certificate.${k}`), { id: `cert-${k}`, on: preview, ...extra })
    return {
      title: id ? f.base.name : t('certificate.new'),
      sub: id ? [whose(f.base), ' · ', f.base.old ? t('certs.older') : t(`state.${f.base.state}`), !f.base.old && f.base.left != null && ` · ${leftText(f.base.left)}`] : null,
      body: [noticeOf(f, preview),
        !f.base.old && items.some((i) => i.state === 'overdue' && (i.handled ?? 'open') === 'open') && h('p', { class: 'note-line warn' }, svg('warn'), t('item.overdue_note')),
        h('div', { class: 'fields' },
          !id && field(t('certificate.owner'), select(c.vessel === undefined ? '' : c.vessel === null ? 'company' : String(c.vessel), ownerOptions(c.vessel === undefined && ['', t('booking.pick_vessel')]), pickOwner, { id: 'cert-owner', 'data-first': '' }), { wide: true, need: true, bad: f.bad.vessel }),
          field(t('certificate.kind'), h('select', { id: 'cert-kind-pick', onchange: (e) => pickKind(e.target.value) }, kindOptions(c.kind, c.vessel === null)), { wide: true, bad: f.bad.kind }),
          c.kind === 'other' && field(t('certificate.custom'), input(c.custom, (v) => f.set('custom', v), { id: 'cert-custom', maxlength: 80 }), { wide: true, bad: f.bad.custom, need: true }),
          field(t('certificate.form'), select(c.form ?? 'full', formOptions(), (v) => { f.set('form', v); p.soon(); preview() }, { id: 'cert-form' }), { bad: f.bad.form }),
          field(t('certificate.number'), input(c.number, (v) => f.set('number', v), { maxlength: 60, id: 'cert-number' }), { bad: f.bad.number }),
          day('issued'),
          forever ? h('div', { class: 'field' }, h('span', { class: 'label' }, t('certificate.expires')), h('p', { class: 'hint stand' }, t('certificate.no_expiry')))
            : h('div', { class: 'under' }, day('expires', { need: true }), !c.expires && look?.expires && c.issued && link(t('certificate.by_rule', { date: look.expires }), () => { f.set('expires', look.expires); preview(); p.redraw(); byId('cert-expires')?.focus() }, { id: 'cert-by-rule', class: 'link small' })),
          !forever && (look?.cycle_shown ?? c.cycle_shown) && day('cycle', { wide: true, hint: t('certificate.cycle_hint'), on: (v) => { sentCycle = v; ownCycle = !!v; preview() } }),
          !forever && extend && day('extended', { wide: true, hint: t('certificate.extend_note') }),
          field(t('certificate.issuer'), input(c.issuer, (v) => f.set('issuer', v), { id: 'cert-issuer', maxlength: 60 }), { wide: true, bad: f.bad.issuer }),
          field(t('certificate.note'), area(c.note, (v) => f.set('note', v), { id: 'cert-note', maxlength: 1000, rows: 2 }), { wide: true, bad: f.bad.note })),
        look?.short_mid && h('p', { class: 'note-line' }, svg('warn'), t('certificate.short_mid')),
        items.length > 0 && h('section', {}, h('h3', {}, t(id && !look ? 'certificate.items' : 'certificate.preview')), h('ul', { class: 'group items' }, items.map(itemLine)), h('p', { class: 'hint' }, t('common.manual_first'))),
        past.length > 0 && h('section', {}, h('header', { class: 'row' }, h('h3', {}, t('certificate.past')), id && past.some((x) => !x.done_on) && h('span', { class: 'hint' }, t('vessel.norecord', { n: past.filter((x) => !x.done_on).length }))), h('p', { class: 'hint before' }, t('certificate.past_hint')), h('ul', { class: 'group items' }, past.map(pastLine)), f.bad.past && h('p', { class: 'bad' }, t(f.bad.past))),
        h('section', {}, h('h3', {}, t('certificate.files')), id ? [files.length > 0 && h('ul', { class: 'group' }, files.map(fileRow)), files.length < 20 && dropZone(t('certificate.drop'), addFiles)] : heldFiles(p, held), h('p', { class: 'hint after' }, t('certificate.files_limit'))),
        data.older.length > 0 && h('section', {}, h('h3', {}, t('certificate.older')), h('ul', { class: 'group' }, data.older.map((o) => h('li', { 'data-id': `cert-${o.id}` }, link(o.number || o.name, () => openCert(o.id)), h('span', { class: 'date' }, o.issued ? t('plan.period', { from: o.issued, to: o.expires ?? '' }) : o.expires ?? '')))))],
      foot: [id && moreButton([!forever && !extend && [t('certificate.extend'), () => { extend = true; p.redraw(); byId('cert-extended')?.focus() }], [t('common.delete'), remove, { danger: true }]]), h('span', { class: 'gap' }),
        btn(t('common.cancel'), () => p.close()), btn(t('common.save'), save, 'fill', { id: 'save-cert' })],
    }
  } }))
  const edit = () => { f = editing(p, record, (k) => LABELS.includes(k) && t(`certificate.${k}`), (k, v) => (k === 'kind' ? t(`cert.${v}`) : k === 'form' ? t(`form.${v ?? 'full'}`) : shownValue(v))); f.now.custom ??= '' }
  edit()
  const itemLine = (i) => h('li', { 'data-id': i.id && `item-${i.id}` }, statePic(i.state, { size: 15, named: true }), h('span', { class: 'grow' }, i.id && !look ? link(i.name, () => openItem(i.id)) : i.name, i.manual && [' ', h('span', { class: 'tag' }, t('item.manual'))], i.recheck && [' ', h('span', { class: 'tag look' }, t('item.recheck'))]),
    h('span', { class: 'date' }, i.handled === 'done' ? t('item.done', { date: i.done_on ?? '' }) : i.handled && i.handled !== 'open' ? t(`item.${i.handled}`) : windowLines(i)))
  const pastLine = (x) => {
    x.box ??= boxOf(p, x)
    return h('li', {}, h('span', { class: 'grow' }, x.name, h('div', { class: 'sub date' }, windowLines(x)), x.box.bad.done_on && h('div', { class: 'bad' }, t(x.box.bad.done_on))),
      h('span', { class: 'narrow' }, whenBox(p, x.box, 'done_on', { id: `past-${x.key}`, 'aria-label': `${x.name}: ${t('item.received_on')}`, 'aria-invalid': x.box.bad.done_on ? '' : null })))
  }
  const fileRow = (x) => h('li', { 'data-id': `file-${x.id}` }, x.image && shots.has(x.id) ? h('button', { type: 'button', class: 'thumb', 'aria-label': t('certificate.see_file', { name: x.name }), title: t('certificate.see_file', { name: x.name }), onclick: () => openShot(x) }, h('img', { alt: '', src: shots.get(x.id) })) : svg('file'), h('span', { class: 'grow name', title: x.name }, x.name), h('span', { class: 'sub' }, sizeText(x.size)),
    icoBtn('download', `${t('common.download')}: ${x.name}`, () => download(() => call('files.save', { id: x.id }))),
    icoBtn('x', t('certificate.remove_file', { name: x.name }), async () => { await change(() => call('files.delete', { id: x.id }), t('common.deleted')); if (p.dirty) reread() }))
  async function addFiles(items) {
    if (files.length + items.length > 20) return say(t('bad.file_many'), { error: true })
    if (await change(() => call('files.add', { cert: id, files: items }), t('common.saved')) && p.dirty) reread()
  }
  async function pictures() {
    for (const x of files) if (x.image && !shots.has(x.id)) try { shots.set(x.id, (await call('files.view', { id: x.id })).data); if (p.up()) p.redraw() } catch (e) { console.warn(e) }
  }
  async function reread(own) {
    try { data = await call('cert', { id }) } catch (e) { return leavePanel(p, e, own) }
    if (!p.up()) return
    files = data.files
    if (!p.dirty) { record = data.cert; const old = new Map(past.map((x) => [x.key, x])); past = data.past.map((x) => Object.assign(old.get(x.key) ?? {}, x)); extend = !!record.extended; sentCycle = record.cycle ?? null; ownCycle = false; look = null; edit() }
    // Adding a file counts as a change of the certificate; it must not look like somebody else's.
    else if (Object.keys(f.base).every((k) => k === 'rev' || k === 'files' || JSON.stringify(f.base[k]) === JSON.stringify(data.cert[k]))) { f.base.rev = f.now.rev = data.cert.rev }
    p.redraw()
    pictures()
  }
  function pickOwner(v) {
    const was = f.now.vessel, company = v === 'company'
    f.set('vessel', company ? null : v ? Number(v) : undefined)
    if (company && !COMPANY_KINDS.includes(f.now.kind)) return pickKind('doc')
    if (was === null && !company && f.now.kind === 'doc') return pickKind('class')
    preview()
  }
  function pickKind(kind) {
    f.set('kind', kind)
    if (!['interim', 'short'].includes(f.now.form)) f.now.form = null
    p.soon()
    preview()
  }
  /** The surveys the dates give show before anything is saved. */
  async function preview() {
    const mine = ++turn, c = f.now
    if (c.form !== 'none' && c.issued && c.expires && c.issued >= c.expires) { f.bad.expires = 'bad.expires_order'; return p.soon() }
    if (f.bad.expires === 'bad.expires_order') delete f.bad.expires
    try {
      const got = await call('cert.preview', { id: id ?? null, vessel: c.vessel ?? null, kind: c.kind, form: c.form, issued: c.issued, expires: c.expires, cycle: sentCycle, extended: c.extended })
      if (mine !== turn) return
      look = got
      c.form = got.form ?? c.form
      if (!ownCycle) c.cycle = got.cycle ?? null
      const typed = new Map(past.map((x) => [x.key, x]))
      past = got.past.map((x) => typed.get(x.key) ?? { ...x })
      p.redraw()
    } catch (e) { if (mine === turn) sayError(e) }
  }
  p.el.addEventListener('keydown', saveOnEnter(() => save()))
  const save = () => once('save cert', async () => {
    const c = f.now
    if (c.form === 'none') f.raw = {}
    clearBad(f, ...past.map((x) => x.box ?? {}))
    if (c.vessel === undefined) f.bad.vessel = 'bad.vessel_empty'
    if (c.kind === 'other' && !c.custom.trim()) f.bad.custom = 'bad.name_empty'
    if (c.form !== 'none' && !f.raw?.expires) { if (!c.expires) f.bad.expires = 'bad.expires_empty'; else if (c.issued >= c.expires) f.bad.expires = 'bad.expires_order' }
    for (const x of past) if (x.done_on > today()) (x.box ??= boxOf(p, x)).bad.done_on = 'bad.done_future'
    if (unread(p, f, ...past.map((x) => x.box ?? {}))) return
    if (Object.keys(f.bad).length || past.some((x) => x.box?.bad.done_on)) { p.redraw(); return toWrong(p) }
    const none = c.form === 'none'
    const out = await f.send('cert.save', { vessel: c.vessel, kind: c.kind, custom: c.kind === 'other' ? c.custom.trim() : null, form: c.form, number: c.number, issuer: c.issuer, issued: c.issued, expires: none ? null : c.expires, cycle: none ? null : sentCycle, extended: none ? null : c.extended, note: c.note, past: past.map(({ key, done_on }) => ({ key, done_on: done_on ?? null })) })
    if (!out) return
    let failed = null
    if (held.length) try { await call('files.add', { cert: out.id, files: held }) } catch (e) { failed = e }
    await p.close(true)
    await change(() => out, t('common.saved'))
    if (failed) { sayError(failed); openCert(out.id) }
  })
  const remove = () => once('look', async () => {
    const more = await call('delete.look', { what: 'cert', id })
    const also = goesWith(more, ['items', 'files'])
    const body = [also, data.older.length > 0 && t('certificate.older_stay'), more.open?.length > 0 && t('item.delete_booking', { names: more.open.join(', ') })].filter(Boolean).join('\n')
    if (await confirmAsk(t('certificate.delete_title', { name: f.base.name }), body, t('common.delete'), true)) { await p.close(true); change(() => call('delete', { what: 'cert', ids: [id] }), t('common.deleted')) }
  })
  p.reread = (own) => id && !p.dirty && reread(own)
  pictures()
  if (!id) preview()
  if (start.past) setTimeout(() => {
    const box = [...p.el.querySelectorAll('[id^="past-"]')].find((x) => !x.value)
    box?.scrollIntoView({ block: 'center' })
    box?.focus({ preventScroll: true })
  })
  return p
})
