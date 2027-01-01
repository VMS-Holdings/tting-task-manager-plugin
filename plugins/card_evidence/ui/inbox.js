// Proof that belongs to no card use yet: what was read from it beside the card use it seems to belong to.

// ---------- what the screens of this file and the next three share ----------
/** Only what differs, as the saving methods take it: `base` stood there when the person began, `set` is new. Null when nothing differs. */
function changesOf(was, now) {
  const keys = Object.keys(now).filter((k) => JSON.stringify(now[k]) !== JSON.stringify(was[k]))
  const some = (o) => Object.fromEntries(keys.map((k) => [k, o[k]]))
  return keys.length ? { base: some(was), set: some(now) } : null
}
/**
 * A window with fields. `rows(form, bad, set)` draws them, `save(changes, form)` calls the server, `done(out, form)` comes after it.
 * What the server refuses stands under its field: `bad.<name>`, or where `at` says. `check(form)` answers such a key before saving.
 */
function formWindow(id, { title, width = 460, was, rows, check, save, done, show = (_, v) => String(v ?? ''), at = {}, more }) {
  const form = { ...was }
  let wrong = null, conflict = null, busy = false
  const set = (name, value, again = false) => { form[name] = value; if (again) win.draw() }
  const refuse = (key) => { wrong = key; win.draw(); win.box.querySelector('[aria-invalid]')?.focus() }
  async function send(force = false) {
    if (busy) return
    const early = check?.(form)
    if (early) return refuse(early)
    const changes = changesOf(was, form)
    if (!changes) return win.close(true)
    busy = true
    wrong = conflict = null
    win.draw()
    try {
      const out = await save({ ...changes, force }, form)
      if (out?.conflict) conflict = out.conflict
      else { await win.close(true); await done(out, form) }
    } catch (e) {
      wrong = /bad\.[a-z_]+/.exec(e.message)?.[0] ?? null
      if (!wrong) sayError(e)
    }
    busy = false
    if (!win.closed) wrong ? refuse(wrong) : win.draw()
  }
  const take = () => { for (const c of conflict) was[c.field] = form[c.field] = c.now; conflict = null; win.draw() }
  const win = dialog(id, {
    title, width,
    canClose: () => !changesOf(was, form) || confirmAsk(t('detail.leave_title'), '', t('detail.discard'), true),
    body: () => [conflict && conflictBox(conflict, show, { keep: () => send(true), take }), rows(form, (name) => (wrong && (at[wrong] ?? wrong.slice(4)) === name ? wrong : null), set)],
    foot: () => [more?.(() => win), h('span', { class: 'grow' }), btn(t('act.cancel'), () => win.close()), btn(t('act.save'), () => send(), 'main', { id: id + '-save', disabled: busy })],
  })
  win.box.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing && e.target.matches('input:not([type=checkbox], [type=radio])')) { e.preventDefault(); send() } })
  return win
}
const textInput = (value, on, props = {}) => h('input', { value: value ?? '', autocomplete: 'off', oninput: (e) => on(e.target.value), ...props })
const askDelete = (title, body) => confirmAsk(title, body, t('act.delete'), true)
/** Why a list of changes left everything out, in words for the person. */
const leftOutText = ([first]) => t({ settled: 'error.locked', gone: 'error.gone' }[first?.why] ?? 'error.nothing')

// ---------- taking files in ----------
/** `work` hands the files over. They are read as soon as they are in, so the person knows first what goes to the model. */
async function takeIn(work) {
  if (U.taking || (S.reader !== 'missing' && !await tellOnce())) return
  U.taking = true
  redraw()
  const out = await run(work)
  U.taking = false
  if (out?.files?.length) {
    U.paper = out.files[0].id
    say(t('act.saved'), { act: undoAct(out.undo) })
  }
  redraw()
}
const pickPapers = () => pickFiles(PROOF_FILES, (files) => takeIn(() => takeFiles(files)))
const dropPlace = (el) => dropOn(el, (files) => takeIn(() => takeFiles(files)))

function trayPicture() {
  const box = document.createElement('template')
  box.innerHTML = '<svg width="180" height="116" viewBox="0 0 180 116" fill="none" stroke-width="2" stroke-linejoin="round" stroke-linecap="round" aria-hidden="true"><path d="M30 66 44 40h92l14 26v36a6 6 0 0 1-6 6H36a6 6 0 0 1-6-6z" fill="var(--st-asked)" stroke="var(--st-asked-ink)"/><path d="M68 8h44v62H68z" fill="var(--panel)" stroke="var(--ink2)"/><path d="M77 22h26M77 32h26M77 42h14" stroke="var(--ink2)"/><path d="M77 54h26" stroke="var(--accent)" stroke-width="3"/><path d="M30 66h32c2 9 9 14 28 14s26-5 28-14h32v36a6 6 0 0 1-6 6H36a6 6 0 0 1-6-6z" fill="var(--st-asked)" stroke="var(--st-asked-ink)"/></svg>'
  return box.content.firstChild
}

// ---------- the list ----------
const hasValues = (f) => !!(f.shop || f.day || f.amount != null)
const paperName = (f) => f.shop || f.name || f.doc_number
const READ_STATES = { none: 'inbox.not_yet', waiting: 'inbox.waiting', reading: 'inbox.reading', failed: 'inbox.not_read' }
function fitTag(f) {
  if (f.reading === 'reading') return spin()
  if (!hasValues(f)) return null
  const sign = { sure: 'ready', near: 'check', many: 'list' }[f.match]
  return h('span', { class: 'fit-tag ' + f.match }, sign && icon(sign, 13), t('inbox.' + f.match, { n: f.offers.length }))
}
function paperRow(f, on) {
  const state = !hasValues(f) && READ_STATES[f.reading]
  return h('button', { class: 'paper', type: 'button', 'data-id': f.id, 'aria-pressed': on, onclick: () => choosePaper(f.id) }, picture(f, { cls: 'thumb' }),
    h('span', { class: 'grow' }, h('b', { class: 'cut' }, paperName(f)),
      h('span', { class: 'cut dim num' }, [f.kind !== 'receipt' && t('proof.' + f.kind), state ? t(state) : dayText(f.day)].filter(Boolean).join(' · ')),
      f.amount != null && money(f.amount, f.currency)),
    fitTag(f))
}
function choosePaper(id) {
  Object.assign(U, { paper: id, offer: null })
  redraw()
  // In a narrow window it stands under the list.
  if (byId('match').offsetTop > byId('papers').offsetTop) byId('match').scrollIntoView({ block: 'nearest' })
}
/** The chosen proof. When it is gone, the one that took its place, so that the next is there after linking. */
function paperNow(files) {
  let n = files.findIndex((f) => f.id === U.paper)
  if (n < 0) { n = Math.min(U.paperAt ?? 0, files.length - 1); U.offer = null }
  Object.assign(U, { paperAt: n, paper: files[n]?.id })
  return files[n]
}

// ---------- one proof and the card use beside it ----------
const offerNow = (f) => f.offers.find((o) => o.id === U.offer) ?? (f.match === 'many' ? null : f.offers[0])
function versus(f, offer) {
  // A receipt of what is left after a refund is as right as one of the first amount.
  const amount = offer && (offer.amount === f.amount ? offer.amount : offer.left)
  const lines = [
    ['shop', f.shop, offer?.shop], ['day', dayTime(f.day, f.time, 'full'), offer && dayTime(offer.day, offer.time, 'full')],
    ['amount', f.amount != null && moneyText(f.amount, f.currency), offer && moneyText(amount, offer.currency)], ['approval', f.approval, offer?.approval],
  ]
  if (f.doc_number) lines.push(['doc_number', f.doc_number])
  return h('table', { class: 'versus' },
    h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, h('span', { class: 'sr' }, t('inbox.values'))), h('th', { scope: 'col' }, t('proof.' + f.kind)), offer && h('th', { scope: 'col' }, t('inbox.card')))),
    h('tbody', {}, lines.map(([key, mine, theirs]) => {
      const fit = ['same', 'differs'].find((s) => offer?.[s].includes(key))
      const cell = (value, sign) => h('td', { class: fit }, h('span', { class: 'fit' }, h('span', {}, value || h('span', { class: 'dim' }, t('inbox.missing'))), sign && h('span', { role: 'img', 'aria-label': t('inbox.' + fit), title: t('inbox.' + fit) }, icon(fit === 'same' ? 'ready' : 'check', 14))))
      return h('tr', {}, h('th', { scope: 'row' }, t(key === 'amount' ? 'field.money' : key === 'doc_number' ? 'doc.number' : 'field.' + key)), cell(mine), offer && (theirs === undefined ? h('td') : cell(theirs, fit)))
    })))
}
const cardLine = (c, props, ...more) => h('button', { type: 'button', class: 'card-line', 'data-id': c.id, ...props },
  h('span', { class: 'num dim' }, dayTime(c.day, c.time)), h('b', { class: 'cut grow' }, c.shop), more, money(c.left ?? c.amount, c.currency))

function match(files, f) {
  const offer = offerNow(f), busy = ['waiting', 'reading'].includes(f.reading), blank = !hasValues(f)
  const canRead = S.reader !== 'missing' && f.name && !busy
  return h('div', { class: 'match', id: 'match' },
    h('button', { class: 'pic', type: 'button', 'aria-label': t('viewer.title'), onclick: () => viewer(files, files.indexOf(f)) }, picture(f, { size: 'large' })),
    f.match === 'many' && h('div', { id: 'offers' }, h('h2', { class: 'lab' }, t('inbox.pick_title')), h('div', { class: 'rows' }, f.offers.map((o) => cardLine(o, { 'aria-pressed': o.id === offer?.id, onclick: () => { U.offer = o.id; redraw() } })))),
    blank ? h('p', { class: 'dim row' }, f.reading === 'reading' && spin(), t(READ_STATES[f.reading] ?? 'inbox.not_read')) : versus(f, offer),
    h('div', { class: 'acts' },
      offer || f.match === 'many' ? btn(t('inbox.link'), () => linkPaper(f, offer.id), 'main', { id: 'inbox-link', disabled: !offer, title: offer ? null : t('inbox.pick_title') }) : blank && !busy && btn(t('inbox.write_values'), () => openValues(f), 'main'),
      btn(t('inbox.pick_other'), () => pickCard(f), offer || blank || f.match === 'many' ? 'tall' : 'main', { id: 'inbox-other' }),
      h('span', { class: 'grow' }),
      canRead && btn(t(f.reading === 'none' ? 'inbox.read' : 'inbox.read_again'), () => readPaper(f), 'bare tall', { id: 'inbox-read' }),
      !blank && btn(t('inbox.values'), () => openValues(f), 'bare tall', { id: 'inbox-values' }),
      iconBtn('trash', t('viewer.delete'), () => deletePaper(f), { id: 'inbox-delete' })))
}
async function linkPaper(f, card) {
  const out = await run(() => call('files.link', { links: [{ file: f.id, card }] }))
  if (out) say(out.n ? t('inbox.linked', { n: out.n }) : leftOutText(out.skipped), { act: out.n ? undoAct(out.undo) : null })
}
async function linkSure() {
  const out = await run(() => call('files.link', { sure: true }))
  if (out) say(out.n ? t('inbox.linked', { n: out.n }) : leftOutText(out.skipped), { act: out.n ? undoAct(out.undo) : null })
}
async function readPaper(f) {
  if (await tellOnce()) run(() => call('files.read', { ids: [f.id] }))
}
async function deletePaper(f) {
  if (await askDelete(t('viewer.delete_title'), t('viewer.delete_body', { name: f.name || f.doc_number }))) run(() => call('files.delete', { ids: [f.id] }))
}

// ---------- the windows ----------
/** The amount as it can be typed again: always with a comma between the thousands, whatever the language. */
const amountText = (n, currency) => n == null ? '' : new Intl.NumberFormat('en', { minimumFractionDigits: digitsOf(currency), maximumFractionDigits: digitsOf(currency) }).format(n / 10 ** digitsOf(currency))
function openValues(f) {
  const { kind, shop, day, time, amount, approval, doc_number, doc_state } = f
  const was = { kind, shop, day, time, amount, currency: f.currency || S.filters.currencies[0] || t('sampledata.currency'), approval, doc_number, doc_state }
  let typed = amountText(amount, was.currency)
  const show = (name, v) => v == null || v === '' ? t('inbox.missing') : name === 'kind' ? t('proof.' + v) : name === 'doc_state' ? t('doc.' + v) : name === 'day' ? dayText(v) : name === 'amount' ? moneyText(v, was.currency) : v
  formWindow('values', {
    title: t(hasValues(f) ? 'inbox.values' : 'inbox.write_values'), was, show,
    check: (form) => Number.isNaN(form.amount) && 'bad.amount',
    rows: (form, bad, set) => h('div', { class: 'fields' },
      field(t('inbox.kind'), select(form.kind, PROOFS.map((k) => [k, t('proof.' + k)]), (v) => set('kind', v, true)), { wide: true }),
      field(t('field.shop'), textInput(form.shop, (v) => set('shop', v), { maxlength: 100 }), { wide: true, bad: bad('shop') }),
      field(t('field.day'), dateInput(form.day, (v) => set('day', v)), { bad: bad('day') || bad('future') }),
      field(t('field.time'), h('input', { type: 'time', value: form.time ?? '', onchange: (e) => set('time', e.target.value || null) }), { bad: bad('time') }),
      field(t('field.money'), textInput(typed, (v) => { typed = v; set('amount', amountOf(v, form.currency)) }, { inputmode: 'decimal', class: 'num' }), { bad: bad('amount') }),
      field(t('field.currency'), textInput(form.currency, (v) => { set('currency', v.trim().toUpperCase()); set('amount', amountOf(typed, form.currency)) }, { maxlength: 3 }), { bad: bad('currency') }),
      field(t('field.approval'), textInput(form.approval, (v) => set('approval', v), { maxlength: 30, class: 'num' }), { wide: form.kind === 'receipt' }),
      form.kind !== 'receipt' && field(t('doc.number'), textInput(form.doc_number, (v) => set('doc_number', v), { maxlength: 60 }), { bad: bad('doc_number') }),
      form.kind !== 'receipt' && field(t('doc.state'), select(form.doc_state, [['', t('field.none')], ...['waiting', 'going', 'done'].map((s) => [s, t('doc.' + s)])], (v) => set('doc_state', v || null)))),
    save: (changes) => call('file.save', { id: f.id, ...changes }),
    done: async (out) => { say(t('act.saved'), { act: undoAct(out.undo) }); await load() },
  })
}
/** Every card use of the list, to find the one the proof belongs to. Pressing one links it. */
function pickCard(f) {
  let text = '', rows = null, total = 0, asked = 0, timer
  async function look(page = 1) {
    const mine = ++asked
    try {
      const out = await call('cards', { place: 'list', text, page, size: 30 })
      if (mine !== asked || win.closed) return
      rows = page > 1 ? [...rows, ...out.rows] : out.rows
      total = out.total
      win.draw()
    } catch (e) { sayError(e) }
  }
  const win = dialog('pick-card', {
    title: t('inbox.pick_title'), width: 620,
    body: () => [
      h('label', { class: 'find' }, icon('find'), h('input', { id: 'pick-find', value: text, placeholder: t('cards.find'), 'aria-label': t('cards.find'), autocomplete: 'off', oninput: (e) => { text = e.target.value; clearTimeout(timer); timer = setTimeout(look, 200) } })),
      h('div', { class: 'rows', id: 'pick-rows' }, !rows ? h('p', { class: 'wait' }, spin()) : !rows.length ? h('p', { class: 'wait dim' }, t('cards.no_match'))
        : rows.map((r) => cardLine(r, { disabled: r.locked, title: r.locked ? t('detail.locked') : null, onclick: async () => { await win.close(true); linkPaper(f, r.id) } }, stateTag(r.state)))),
      rows?.length < total && btn(t('projects.more_n', { n: total - rows.length }), () => look(rows.length / 30 + 1), 'bare'),
    ],
  })
  look()
}

SCREENS.inbox = {
  read: () => call('inbox'),
  draw({ files }) {
    // What is dropped inside the app is in the plugin's folder already.
    DROP.on = (items) => { if (U.screen === 'inbox') takeIn(() => call('files.take', { items })) }
    const { on, n, all } = S.reading, f = files.length ? paperNow(files) : null
    const sure = files.filter((x) => x.match === 'sure').length
    return [
      h('div', { class: 'top' }, h('h1', {}, t('nav.inbox')),
        on && h('span', { class: 'progress', role: 'status' }, spin(), t('inbox.progress', { n, all }), btn(t('act.stop'), () => run(() => call('files.stop')), 'small', { id: 'inbox-stop' })),
        h('span', { class: 'grow' }),
        btn([U.taking ? spin() : icon('plus'), t('inbox.add')], pickPapers, f ? '' : 'main', { id: 'inbox-add', disabled: U.taking }),
        f && btn(t('inbox.link_sure'), linkSure, '', { id: 'inbox-sure', disabled: !sure })),
      S.reader === 'missing' && h('p', { class: 'note' }, t('inbox.no_reader')),
      f ? h('div', { class: 'halves' },
        dropPlace(h('div', { id: 'papers' }, h('button', { class: 'slot', type: 'button', disabled: U.taking, onclick: pickPapers }, t('inbox.drop')), files.map((x) => paperRow(x, x === f)))),
        match(files, f))
        : dropPlace(h('div', { class: 'empty', id: 'papers' }, h('button', { class: 'slot big', type: 'button', disabled: U.taking, onclick: pickPapers }, trayPicture(), h('h2', {}, t('inbox.drop')), h('span', {}, t('inbox.drop_hint'))))),
    ]
  },
  key(e) {
    const by = { ArrowDown: 1, ArrowUp: -1 }[e.key], next = by && U.data?.files[U.paperAt + by]
    if (!next) return
    e.preventDefault()
    choosePaper(next.id)
    const row = document.querySelector(`#papers [data-id="${next.id}"]`)
    row.focus()
    row.scrollIntoView({ block: 'nearest' })
  },
}
