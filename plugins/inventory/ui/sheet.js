// Stock in, out and adjust: the form, its windows, and the list of saved drafts.
const Sheet = (() => {
  const narrow = () => innerWidth < 720
  const newToken = () => [...crypto.getRandomValues(new Uint32Array(4))].map((n) => n.toString(36)).join('')
  const partnerKind = (kind) => ({ in: 'supplier', out: 'customer' })[kind] ?? null
  const FILES = 10, FILE_BYTES = 10 * 1024 * 1024, MEMO = 2000
  let F = null

  // ---------- quantities ----------
  /** The quantity that was typed, or null when it is empty or cannot be used for this kind. */
  const qtyOf = (kind, text) => { const n = parseNum(text); return n == null || (kind !== 'adjust' && n <= 0) ? null : n }
  const badQty = (kind, text) => String(text ?? '').trim() !== '' && qtyOf(kind, text) == null
  const qtyError = (kind, text) => t(numFault(text, kind === 'adjust' ? 'bad.new_qty' : 'bad.qty'))
  /** Chooses the whole number when its field is entered. Letting go of the mouse would drop the choice. */
  function grab(input, onenter = null) {
    let fresh = false
    input.addEventListener('focus', () => { onenter?.(); fresh = true; input.select(); setTimeout(() => { fresh = false }, 400) })
    input.addEventListener('mouseup', (e) => { if (fresh) e.preventDefault(); fresh = false })
    return input
  }
  const refOf = (item) => ({ id: item.id, name: item.name, line: item.line, photo: item.photo, gone: !!item.deleted_at })
  const live = (line) => itemOf(line.id) ?? { ...line.ref, gone: true }
  const past = () => F.at != null || !!F.tx
  /** The stock shown beside a line: today's, or that of the chosen moment once it is known. */
  const baseOf = (line) => (past() ? line.before ?? null : itemOf(line.id)?.stock ?? null)
  function overOf(line) {
    const n = qtyOf(F.kind, line.text)
    if (F.kind !== 'out' || n == null) return null
    const have = baseOf(line)
    if (have != null && n > have) return have
    return past() && line.overAt === n ? line.now ?? have : null
  }

  // ---------- the form ----------
  const blank = (kind) => ({ kind, token: newToken(), at: null, partner: null, lines: [], memo: '', files: [], draft: null, tx: null, had: new Set(), agreed: false, busy: false, adding: 0, base: '' })
  const makeLine = (ref, text = '', seen = null) => ({ id: ref.id, ref, text, seen })
  const picture = (f) => JSON.stringify([f.at, f.partner, f.lines.map((l) => [l.id, l.text]), f.memo, f.files.map((x) => x.id)])
  const dirty = () => F && !F.loading && picture(F) !== F.base

  async function fill(kind, args) {
    const f = blank(kind)
    if (args.tx) {
      const tx = await call('tx.get', { id: args.tx })
      if (tx.deleted_at) throw new Error('error.gone')
      Object.assign(f, { kind: tx.kind, at: tx.at, partner: tx.partner?.id ?? null, memo: tx.memo, files: tx.files, tx: { id: tx.id, version: tx.latest } })
      f.lines = tx.lines.map((l) => ({ ...makeLine(l.item, plain(l.qty)), before: l.before }))
      f.had = new Set(f.lines.map((l) => l.id))
    } else if (args.draft) {
      const d = (await call('drafts.list', { kind })).drafts.find((x) => x.id === args.draft)
      if (!d) throw new Error('gone')
      Object.assign(f, { at: d.at, partner: d.partner?.id ?? null, memo: d.memo, files: d.files, draft: { id: d.id, rev: d.rev } })
      f.lines = d.lines.map((l) => makeLine(l.item, plain(l.qty), l.seen))
    } else {
      for (const id of args.items ?? []) { const i = itemOf(id); if (i) f.lines.push(makeLine(refOf(i), kind === 'adjust' ? plain(Math.max(0, i.stock)) : '1', i.stock)) }
    }
    f.base = picture(f)
    return f
  }
  async function draw(root, args) {
    F = { loading: true, kind: args.kind }
    const mine = F
    const wait = setTimeout(() => refill(root, h('div', { class: 'empty' }, spin())), 200)
    let f
    try { f = await fill(args.kind, args) } catch (e) {
      if (F !== mine || !root.isConnected) return
      say(args.draft && e.message === 'gone' ? t('draft.gone') : args.tx && /error\.gone/.test(e.message) ? t('sheet.tx_gone') : errorText(e), { error: true, ms: 6000 })
      return args.tx ? go('history') : args.draft ? go('drafts', { kind: args.kind }) : null
    } finally { clearTimeout(wait) }
    if (F !== mine || !root.isConnected) return
    F = f
    build(root)
    if (past()) check(true)
  }

  /** What was saved elsewhere meanwhile, as long as nothing was typed here. Else saving asks. */
  async function follow(root, args) {
    const f = F
    if (!(f.draft || f.tx) || f.busy || f.adding || dirty()) return
    const now = await fill(f.kind, args).catch(() => null)
    if (!now || F !== f || f.busy || f.adding || dirty() || !root.isConnected) return
    if (now.draft?.rev === f.draft?.rev && now.tx?.version === f.tx?.version) return
    F = now
    drawAround(() => build(root))
    if (past()) check(true)
  }

  function build(root) {
    const { kind } = F, edit = !!F.tx
    const quiet = (text, run, id) => btn(text, run, { cls: 'text', id })
    const reset = () => quiet(t('sheet.reset'), async () => {
      if (dirty() && !await confirmAsk(t('sheet.reset_title'), t('item.leave_body'), t('sheet.reset'), true)) return
      F = blank(kind); F.base = picture(F); U.route.args = { kind }
      build(root)
    }, 'reset')
    F.el = { root }
    const el = F.el
    el.rows = h('div', { class: 'rows' })
    el.now = h('span', {})
    el.pick = itemPicker({ id: 'pick', taken: (i) => F.lines.some((l) => l.id === i.id), onpick: (i) => addItem(i),
      onadd: (typed) => newItem({ name: typed }, (i) => addItem(i)) })
    el.finish = btn('', () => finish(), { cls: 'main', id: 'finish' })
    el.preview = btn(t('sheet.preview'), preview, { cls: 'text pri', id: 'preview' })
    el.save = !edit && btn(t(F.draft ? 'act.save' : 'sheet.draft'), () => saveDraft(), { id: 'save-draft' })
    el.count = h('span', {})
    el.total = h('b', { class: `c-${kind}` })
    const allOut = icoBtn('x', t('sheet.remove_all'), async () => {
      if (F.lines.length && await confirmAsk(t('sheet.remove_all_title'), '', t('act.remove'), true)) { F.lines = []; rows() }
    }, { cls: 'round', size: 12 })
    const tool = (icon, text, run, extra) => btn(h('span', { class: 'cut' }, text), run, { icon, title: text, ...extra })
    refill(root, h('div', { class: 'sheet form' },
      (F.draft || edit) && h('p', { class: 'crumb' }, t(edit ? 'nav.history' : 'draft.title')),
      h('div', { class: `top ${kind}` }, h('h1', {}, svg(kind, 22, 2), t(edit ? `sheet.edit_${kind}` : `kind.${kind}`)), h('span', { class: 'busy' }), h('span', { class: 'gap' }),
        F.draft ? quiet(t('act.delete'), dropDraft, 'delete-draft') : !edit && reset()),
      h('div', { class: 'fields' },
        partnerKind(kind) && h('div', { class: 'field' }, h('span', { class: 'lab' }, t('field.partner')), partnerField(F.partner, partnerKind(kind), (id) => { F.partner = id }, 'partner')),
        h('div', { class: 'field' }, h('span', { class: 'lab' }, t('field.date')), el.when = whenPicker({ id: 'pick-date', value: F.at, fixed: edit, onchange: (at) => { F.at = at; dateMoved() } }))),
      h('div', { class: 'sheet-tools' }, h('b', {}, t('field.item')), h('span', { class: 'gap' }),
        tool('spark', t('sheet.read'), () => openReader(api), { cls: 'ai', id: 'read-text' }), tool('list', t('sheet.bulk'), bulk, { id: 'bulk' }),
        tool('sheet', t('act.import'), () => (typeof openImport === 'function' ? openImport({ target: 'qty', kind }, (lines) => addMany(lines)) : say(t('error.failed'), { error: true })), { id: 'import-qty' }),
        tool('scan', t('sheet.scan'), scan, { id: 'scan' })),
      h('div', { class: `lines ${kind}` }, h('div', { class: 'hd' }, allOut, h('span', {}, t('field.item')), el.now, h('span', {}, t(kind === 'adjust' ? 'sheet.new_qty' : 'sheet.qty'))), el.rows,
        h('div', { class: 'add' }, h('span'), el.pick)),
      memoBox(),
      h('div', { class: 'finish' },
        edit && h('div', { class: 'agree' }, checkbox(t('sheet.edit_check'), F.agreed, (on) => { F.agreed = on; totals() }, { id: 'edit-check' })),
        el.finish, el.save, edit && btn(t('act.cancel'), () => go('history', { tx: F.tx.id, keep: true })), el.preview,
        h('span', { class: 'gap' }), h('span', { class: 'sums' }, el.count, kind !== 'adjust' && h('span', {}, t('sheet.total'), el.total)))))
    rows()
  }

  /** Lines are built once; typing only changes the marks beside them. */
  function rows() {
    refill(F.el.rows, F.lines.map(row))
    marks()
    totals()
  }
  function row(line) {
    const { kind } = F
    const input = h('input', { class: 'num', value: line.text, 'data-qty': line.id, inputmode: 'decimal', autocomplete: 'off', 'aria-label': `${line.ref.name} ${t(kind === 'adjust' ? 'sheet.new_qty' : 'sheet.qty')}`,
      oninput: () => typed(line, input.value),
      onkeydown: (e) => {
        if (e.isComposing) return
        if (e.key === 'Enter') { e.preventDefault(); F.el.pick.input.focus() }
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); F.lines[F.lines.indexOf(line) + (e.key === 'ArrowDown' ? 1 : -1)]?.el.input.focus() }
      } })
    grab(input)
    const it = h('span', { class: 'it' }), now = h('span', { class: 'now' }), note = h('span', { class: 'mark', role: 'status' })
    const tap = h('button', { class: 'tap num', type: 'button', onclick: () => qtyWindow(line) })
    const node = h('div', { class: 'ln', 'data-id': line.id }, icoBtn('x', t('sheet.file_remove', { name: line.ref.name }), () => { F.lines.splice(F.lines.indexOf(line), 1); node.remove(); totals() }, { cls: 'round', size: 12 }), it, now, input, tap, note)
    it.addEventListener('click', () => { if (narrow()) qtyWindow(line); else input.focus() })
    line.el = { node, input, it, now, note, tap }
    return node
  }
  function typed(line, text) {
    line.text = text
    line.fresh = false
    line.seen = baseOf(line) ?? line.seen
    mark(line)
    totals()
    if (past()) checkSoon()
  }
  const marks = () => { refill(F.el.now, t(past() && F.at !== null ? 'sheet.stock_then' : 'sheet.stock_now')); for (const l of F.lines) { face(l); mark(l) } }
  const face = (line) => refill(line.el.it, thing(live(line), 36))
  const barred = (line) => !itemOf(line.id) && !F.had.has(line.id)
  function mark(line) {
    const { kind } = F, { input, now, note, tap } = line.el
    const base = baseOf(line), have = overOf(line), bad = badQty(kind, line.text), gone = barred(line)
    refill(now, base == null ? '–' : stockOf(base, 'at'), kind === 'adjust' && h('span', { class: 'arrow c-adjust' }, '→'))
    input.classList.toggle('over', have != null)
    input.setAttribute('aria-invalid', String(bad))
    const n = qtyOf(kind, line.text)
    refill(tap, n == null ? h('span', { class: bad ? 'err' : 'sub' }, line.text || t('field.qty')) : h('b', { class: have == null ? `c-${kind}` : 'c-soon' }, amount(n)))
    note.className = `mark ${gone || bad ? 'err' : 'warn'}`
    refill(note, gone ? t('sheet.gone') : bad ? qtyError(kind, line.text) : have != null ? t('sheet.over', { n: amount(have).replace('-', '−') }) : null)
    note.hidden = !note.firstChild
  }
  const complete = () => F.lines.length > 0 && F.lines.every((l) => qtyOf(F.kind, l.text) != null && !barred(l)) && F.memo.length <= MEMO && !F.adding
  function totals() {
    const { el, kind } = F, ok = complete()
    refill(el.finish, F.busy && spin(), t(F.tx ? 'act.save' : `sheet.finish_${kind}`))
    el.finish.disabled = !ok || F.busy || (!!F.tx && !F.agreed)
    if (el.save) el.save.disabled = F.busy || !!F.adding
    el.preview.hidden = !ok
    refill(el.count, t('sheet.items', { n: F.lines.length }))
    refill(el.total, amount(sum(F.lines.map((l) => qtyOf(kind, l.text)))))
  }

  // ---------- the stock at another moment ----------
  let checkTimer
  const checkSoon = () => { clearTimeout(checkTimer); checkTimer = setTimeout(check, 200) }
  /** `anew`: the person chose the moment, so what is shown now is what they have seen. */
  async function check(anew = false) {
    const f = F
    clearTimeout(checkTimer)
    if (anew === true) f.anew = true
    if (!past() || !f.lines.length) return
    const mine = f.checking = {}
    const asked = f.lines.map((l) => ({ item: l.id, qty: qtyOf(f.kind, l.text) }))
    let got
    try { got = await call('tx.check', { kind: f.kind, at: f.at, tx: f.tx?.id ?? null, lines: asked }) } catch (e) { return sayError(e) }
    if (F !== f || f.checking !== mine) return
    for (const a of got.lines) {
      const line = f.lines.find((l) => l.id === a.item)
      if (!line) continue
      Object.assign(line, { before: a.before, now: a.now, overAt: a.over ? asked.find((x) => x.item === a.item)?.qty : undefined })
      if (f.anew || line.seen == null) line.seen = a.before
      if (line.fresh && f.kind === 'adjust') { line.text = plain(Math.max(0, a.before)); line.el.input.value = line.text; if (document.activeElement === line.el.input) line.el.input.select() }
      line.fresh = false
    }
    f.anew = false
    marks()
    totals()
  }
  function dateMoved() {
    if (past()) { for (const l of F.lines) { l.before = undefined; l.overAt = undefined } marks(); return check(true) }
    F.checking = null
    for (const l of F.lines) l.seen = itemOf(l.id)?.stock ?? l.seen
    marks()
  }

  // ---------- putting items in ----------
  function enter(line) {
    if (narrow()) return qtyWindow(line)
    line.el.input.focus()
    line.el.node.scrollIntoView({ block: 'nearest' })
  }
  function add(item, text, flash = true) {
    const line = makeLine(refOf(item), text, itemOf(item.id)?.stock ?? null)
    F.lines.push(line)
    const node = row(line)
    if (flash) node.classList.add('new')
    F.el.rows.append(node)
    face(line); mark(line)
    return line
  }
  function addItem(item) {
    let line = F.lines.find((l) => l.id === item.id)
    if (!line) {
      const adjust = F.kind === 'adjust'
      line = add(item, adjust ? (past() ? '' : plain(Math.max(0, itemOf(item.id)?.stock ?? 0))) : '1')
      line.fresh = adjust && past()
      totals()
      if (past()) { line.seen = null; check() }
    }
    enter(line)
  }
  /** Lines from a window or a file. In and out add up; an adjustment takes the new number. */
  async function addMany(list) {
    if (!list.length) return
    if (list.some((l) => !itemOf(l.item))) await load({ quiet: true })
    for (const { item: id, qty } of list) {
      const item = itemOf(id), line = F.lines.find((l) => l.id === id)
      if (!item && !line) continue
      if (!line) { add(item, plain(qty)); continue }
      const had = qtyOf(F.kind, line.text)
      line.text = plain(F.kind === 'adjust' || had == null || qty == null ? qty ?? had : sum([had, qty]))
      line.el.input.value = line.text
      line.seen = baseOf(line) ?? line.seen
      mark(line)
    }
    totals()
    if (past()) check()
  }
  /** The window for a new item. `done` gets the item once it is in the state. */
  function newItem(start, done) {
    if (typeof openItemForm !== 'function') return say(t('error.failed'), { error: true })
    openItemForm(start, async (item) => { if (!itemOf(item.id)) await load({ quiet: true }); const i = itemOf(item.id); if (i) done(i) })
  }
  function partnerField(value, kind, onchange, id) {
    return partnerPicker({ id, kind, value, onchange, onadd: (name, pick) => {
      if (typeof openPartnerForm !== 'function') return say(t('error.failed'), { error: true })
      openPartnerForm({ kind, name }, async (made) => { if (!partnerOf(made)) await load({ quiet: true }); pick(made) })
    } })
  }

  // ---------- the date ----------
  /** Shows the moment; the button beside it opens a calendar and a time. */
  function whenPicker({ id, value, onchange, fixed = false }) {
    const shown = h('input', { disabled: true, placeholder: t('sheet.now'), 'aria-label': t('field.date'), value: value == null ? '' : stamp(value) })
    const set = (at) => { value = at; shown.value = at == null ? '' : stamp(at); onchange(at) }
    const open = () => {
      if (popped?.anchor === wrap) return closePop()
      let month = value ?? Date.now()
      const box = h('div', { class: 'menu when' }), err = h('p', { class: 'err', hidden: true }, t('bad.future'))
      const time = h('input', { type: 'time', 'aria-label': t('sheet.time'), onchange: () => {
        const [hh, mm] = time.value.split(':').map(Number)
        if (!time.value || value == null) return
        const at = new Date(value).setHours(hh, mm, 0, 0)
        err.hidden = at <= Date.now()
        if (err.hidden) set(at)
      }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { time.dispatchEvent(new Event('change')); if (err.hidden) closePop() } } })
      const month1 = h('div')
      const drawMonth = () => {
        refill(month1, calendar({ month, from: value == null ? null : dayStart(value), max: dayStart(Date.now()), onmonth: (m) => { month = m; drawMonth() },
          onpick: (day) => { err.hidden = true; set(day === dayStart(Date.now()) ? Date.now() : new Date(day).setHours(12, 0, 0, 0)); drawMonth(); sync() } }))
      }
      const back = !fixed && btn(t('sheet.date_now'), () => { closePop(); set(null) }, { cls: 'text small' })
      const sync = () => { time.value = value == null ? '' : hm(value); time.disabled = value == null; if (back) back.hidden = value == null }
      drawMonth(); sync()
      refill(box, month1, h('div', { class: 'time' }, h('span', { class: 'sub' }, t('sheet.time')), time, h('span', { class: 'gap' }), back), err)
      pop(wrap, box)
    }
    const wrap = h('span', { class: 'moment' }, shown, icoBtn('calendar', t('sheet.pick_date'), open, { id }))
    wrap.set = (at) => { value = at; shown.value = at == null ? '' : stamp(at) }
    return wrap
  }

  // ---------- note and files ----------
  function memoBox() {
    const f = F, err = h('p', { class: 'err memo-err', hidden: true }, t('bad.memo_long'))
    const text = h('textarea', { id: 'memo', rows: 2, value: f.memo, placeholder: t('sheet.memo_hint'), 'aria-label': t('field.memo'), oninput: () => { f.memo = text.value; long(); totals() } })
    const long = () => { err.hidden = f.memo.length <= MEMO; text.setAttribute('aria-invalid', String(!err.hidden)) }
    const bar = h('div', { class: 'files' })
    const show = () => refill(bar, f.files.map((x) => fileChip(x, () => { f.files = f.files.filter((y) => y !== x); show() })), f.adding > 0 && spin(),
      h('button', { class: 'attach', type: 'button', onclick: () => pickFiles(take, { many: true }) }, svg('clip', 15), h('span', {}, t('sheet.files_hint'))))
    const each = async (list, send) => {
      if (f.files.length + f.adding + list.length > FILES) say(t('bad.file_count'), { error: true, ms: 6000 })
      const room = list.slice(0, Math.max(0, FILES - f.files.length - f.adding))
      f.adding += room.length
      show(); totals()
      for (const x of room) {
        try { f.files = [...f.files, await send(x)] } catch (e) { sayError(e) }
        f.adding--
        if (F === f) { show(); totals() }
      }
    }
    const take = (list) => each(list, async (x) => {
      if (x.size > FILE_BYTES) throw new Error('bad.file_size')
      const { name, mime, b64 } = await readFile(x)
      const file = await call('files.add', { name, mime, b64 })
      if (/^image\//.test(mime)) thumbs.set(file.id, `data:${mime};base64,${b64}`)
      return file
    })
    f.take = (paths) => each(paths, (x) => call('files.add', { path: x.path, name: x.name ?? String(x.path).split(/[\\/]/).pop() }))
    text.addEventListener('paste', (e) => { const got = [...(e.clipboardData?.files ?? [])]; if (got.length) { e.preventDefault(); take(got) } })
    show(); long()
    return [dropFiles(h('div', { class: 'memo' }, text, bar), take), err]
  }
  document.addEventListener('appfiles', (e) => { if (U.route.name === 'sheet' && !dialogs.length && e.detail?.length) F?.take?.(e.detail) })
  const thumbs = new Map()
  /** A file by its name, small when it is a picture. Pressing the name keeps it in Downloads. */
  function fileChip(file, onremove = null) {
    const pic = h('span', { class: 'thumb' }, svg('clip', 14))
    if (/^image\//.test(file.mime)) {
      const show = (url) => pic.replaceChildren(h('img', { src: url, alt: '' }))
      if (thumbs.has(file.id)) show(thumbs.get(file.id))
      else call('file.data', { id: file.id }).then((d) => { if (d.b64) { const url = `data:${d.mime};base64,${d.b64}`; thumbs.set(file.id, url); show(url) } }).catch(console.error)
    }
    return h('span', { class: 'filechip', 'data-id': `file-${file.id}` }, h('button', { type: 'button', title: file.name, onclick: () => keepFile(() => call('file.save', { id: file.id })) }, pic, h('span', { class: 'cut' }, file.name)),
      onremove && icoBtn('x', t('sheet.file_remove', { name: file.name }), onremove, { size: 13 }))
  }

  // ---------- one quantity, on a narrow screen ----------
  function qtyWindow(line) {
    const { kind } = F, start = line.text
    let text = line.text
    const change = h('p', { class: 'num change' })
    const input = h('input', { class: 'num', value: text, inputmode: 'decimal', 'aria-label': t('field.qty'), autocomplete: 'off', oninput: () => { text = input.value; show() },
      onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); if (!ok.disabled) ok.click() } } })
    grab(input)
    const step = (n) => { const v = sum([parseNum(text) ?? 0, n]); text = plain(Math.max(kind === 'adjust' ? 0 : 1, v)); input.value = text; show() }
    const ok = btn(t('act.apply'), () => { d.close(); line.el.input.value = text; typed(line, text) }, { cls: 'main', id: 'qty-ok' })
    const show = () => {
      const n = qtyOf(kind, text), base = baseOf(line)
      input.setAttribute('aria-invalid', String(badQty(kind, text)))
      ok.disabled = n == null
      refill(change, badQty(kind, text) ? h('span', { class: 'err' }, qtyError(kind, text)) : [base == null ? '–' : stockOf(base, ''), '→', h('b', { class: `c-${kind}` }, n == null || base == null ? '–' : stockOf(kind === 'adjust' ? n : kind === 'in' ? sum([base, n]) : minus(base, n), ''))])
    }
    const d = dialog({ title: line.ref.name, cls: 'ask', focus: 'input', body: [photo(live(line), 52), h('h2', {}, line.ref.name),
      h('div', { class: 'big-step' }, icoBtn('minus', t('scan.less'), () => step(-1)), input, icoBtn('plus', t('scan.more'), () => step(1))), change],
      foot: [btn(t('act.cancel'), () => { text = start; d.close() }), ok] })
    d.box.classList.add('qty')
    show()
  }

  // ---------- several at once ----------
  /** Puts long lists on the screen a piece at a time as they are scrolled. */
  function pieces(box, list, make, size = 80) {
    let at = 0
    const end = h('div', { style: 'height:1px' })
    const more = () => { end.before(...list.slice(at, at + size).map(make)); at += size; if (at >= list.length) { eye.disconnect(); end.remove() } }
    const eye = new IntersectionObserver((e) => { if (e.some((x) => x.isIntersecting)) more() }, { rootMargin: '300px' })
    refill(box, end)
    more()
    if (end.isConnected || at < list.length) eye.observe(end)
  }
  function bulk() {
    const { kind } = F, had = new Map(F.lines.map((l) => [l.id, l.text])), now = new Map(had)
    let query = '', inStock = false
    const list = h('div', { class: 'bulk-list' }), chosen = h('span', { class: 'sub' })
    const used = () => [...now].filter(([, v]) => v.trim() !== '')
    const changed = () => S.items.some((i) => (now.get(i.id) ?? '').trim() !== (had.get(i.id) ?? '').trim())
    const count = () => {
      const all = used()
      refill(chosen, t(kind === 'adjust' ? 'bulk.chosen_adjust' : 'bulk.chosen', { n: all.length, total: amount(sum(all.map(([, v]) => qtyOf(kind, v)))) }))
      ok.disabled = all.some(([, v]) => badQty(kind, v))
    }
    const line = (i) => {
      const input = h('input', { class: 'num', value: now.get(i.id) ?? '', placeholder: '0', inputmode: 'decimal', autocomplete: 'off', 'data-bulk': i.id, 'aria-label': `${i.name} ${t('field.qty')}`,
        oninput: () => { now.set(i.id, input.value); show(); count() },
        onkeydown: (e) => {
          if (e.isComposing || !['Enter', 'ArrowDown', 'ArrowUp'].includes(e.key)) return
          e.preventDefault()
          ;(e.key === 'ArrowUp' ? node.previousElementSibling : node.nextElementSibling)?.querySelector('input')?.focus()
        } })
      grab(input)
      const show = () => { node.classList.toggle('on', input.value.trim() !== ''); input.setAttribute('aria-invalid', String(badQty(kind, input.value))); input.title = badQty(kind, input.value) ? qtyError(kind, input.value) : '' }
      const node = h('div', { class: 'ln', 'data-id': i.id }, h('span', { class: 'it' }, thing(i, 36)), h('span', { class: 'now' }, stockOf(i.stock, 'at')), input)
      show()
      return node
    }
    const draw = () => {
      const all = S.items.filter((i) => (!inStock || i.stock > 0) && matches(i, query)).sort(byName)
      if (all.length) pieces(list, all, line)
      else refill(list, h('p', { class: 'empty' }, S.items.length ? t('find.none') : t('pick.no_items')))
    }
    const ok = btn(t('act.ok'), () => {
      for (const i of S.items) {
        const text = (now.get(i.id) ?? '').trim(), at = F.lines.findIndex((l) => l.id === i.id)
        if (!text && at >= 0 && (had.get(i.id) ?? '').trim()) F.lines.splice(at, 1)
        else if (text && at < 0) add(i, text)
        else if (text && F.lines[at].text !== text) { F.lines[at].text = text; F.lines[at].seen = baseOf(F.lines[at]) ?? F.lines[at].seen }
      }
      rows()
      if (past()) check()
      d.close()
    }, { cls: 'main', id: 'bulk-ok' })
    const d = dialog({ title: t('bulk.title'), cls: 'big2 full', keep: () => !changed() || confirmAsk(t('safety.leave'), t('item.leave_body'), t('act.close'), true),
      body: [h('div', { class: 'tools' }, finder({ id: 'bulk-find', oninput: (v) => { query = v; draw() } }), checkbox(t('find.in_stock'), false, (on) => { inStock = on; draw() }, { id: 'bulk-in-stock' }), h('span', { class: 'gap' }),
        btn(t('item.add'), () => newItem({ name: query }, (i) => { query = ''; d.box.querySelector('#bulk-find').value = ''; draw(); const at = list.querySelector(`[data-bulk="${i.id}"]`); at?.focus(); at?.scrollIntoView({ block: 'center' }) }), { icon: 'plus' })),
        h('div', { class: 'ln hd' }, h('span', {}, t('field.item')), h('span', {}, t('sheet.stock_now')), h('span', {}, t(kind === 'adjust' ? 'sheet.new_qty' : 'sheet.qty'))), list],
      foot: [chosen, h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.leave()), ok] })
    draw()
    count()
  }

  // ---------- the scanner ----------
  function scan() {
    const { kind } = F, least = kind === 'adjust' ? 0 : 1
    const seen = []
    const list = h('div', { class: 'scan-list' }), chosen = h('span', { class: 'sub' })
    const code = h('input', { id: 'scan-code', placeholder: t('scan.hint'), 'aria-label': t('scan.label'), autocomplete: 'off', spellcheck: 'false' })
    const found = (text) => S.items.filter((i) => i.barcode === text || S.attrs.some((a) => a.kind === 'barcode' && i.values[a.id] === text))
    /** One scan: everything here happens at once, so the next one is never missed. */
    function take(text) {
      text = text.trim()
      if (!text) return
      let r = seen.find((x) => x.code === text)
      if (r) { r.text = plain(sum([parseNum(r.text) ?? 0, 1])); r.input.value = r.text } else {
        const items = found(text)
        r = { code: text, text: '1', items, item: items.length === 1 ? items[0].id : null }
        if (!seen.length) refill(list)
        seen.push(r)
        r.node = h('div', { class: 'ln', 'data-id': r.code })
        list.append(r.node)
        face(r)
      }
      r.node.classList.remove('new'); void r.node.offsetWidth; r.node.classList.add('new')
      r.node.scrollIntoView({ block: 'nearest' })
      count()
    }
    function face(r) {
      const item = r.item && itemOf(r.item)
      r.input = h('input', { class: 'num', value: r.text, inputmode: 'decimal', autocomplete: 'off', 'aria-label': t('field.qty'), oninput: () => { r.text = r.input.value; r.input.setAttribute('aria-invalid', String(badQty(kind, r.text))); count() } })
      grab(r.input, () => { r.held = r.text })
      const step = (n) => { r.text = plain(Math.max(least, sum([parseNum(r.text) ?? 0, n]))); r.input.value = r.text; r.input.setAttribute('aria-invalid', 'false'); count(); code.focus() }
      const which = item ? thing(item)[1]
        : r.items.length > 1 ? h('span', { class: 'who' }, select('', [['', t('pick.choose')], ...r.items.map((i) => [String(i.id), [i.name, i.line].filter(Boolean).join(' · ')])], (v) => { r.item = Number(v) || null; face(r); count(); code.focus() }, { 'aria-label': t('pick.choose') }), h('span', { class: 'warn' }, t('scan.choose')))
          : h('span', { class: 'who' }, h('span', { class: 'err' }, t('scan.unknown')), link(t('item.add'), () => newItem({ barcode: r.code }, (i) => { r.item = i.id; r.items = [i]; face(r); count(); code.focus() })))
      r.node.classList.toggle('bad', !item && r.items.length < 2)
      refill(r.node, icoBtn('x', t('sheet.file_remove', { name: item?.name ?? r.code }), () => { seen.splice(seen.indexOf(r), 1); r.node.remove(); if (!seen.length) none(); count(); code.focus() }, { cls: 'round', size: 12 }),
        item ? photo(item, 36) : h('span', { class: 'photo', style: '--s:36px' }, svg('scan', 18)), h('span', { class: 'code num' }, r.code), which,
        h('span', { class: 'step' }, h('button', { type: 'button', 'aria-label': t('scan.less'), onclick: () => step(-1) }, svg('minus', 14)), r.input, h('button', { type: 'button', 'aria-label': t('scan.more'), onclick: () => step(1) }, svg('plus', 14))))
    }
    const good = () => seen.filter((r) => r.item && itemOf(r.item))
    function count() {
      const all = good(), lost = seen.length - all.length
      refill(chosen, t('scan.total', { n: new Set(all.map((r) => r.item)).size, total: amount(sum(all.map((r) => qtyOf(kind, r.text)))) }), lost > 0 && h('span', { class: 'err' }, ' · ', t('scan.skipped', { n: lost })))
      ok.disabled = !all.length || all.some((r) => qtyOf(kind, r.text) == null)
    }
    const none = () => refill(list, h('div', { class: 'empty' }, svg('scan', 44, 1.3), h('p', {}, t('scan.hint'))))
    const ok = btn(t('act.apply'), () => {
      const total = new Map()
      for (const r of good()) total.set(r.item, sum([total.get(r.item), qtyOf(kind, r.text)]))
      d.close()
      addMany([...total].map(([item, qty]) => ({ item, qty })))
    }, { cls: 'main', id: 'scan-ok' })
    const d = dialog({ title: t('scan.title'), cls: 'big2 full scan', focus: '#scan-code', keep: () => !seen.length || confirmAsk(t('safety.leave'), t('item.leave_body'), t('act.close'), true),
      body: [h('div', { class: 'find' }, svg('scan', 17), code), list], foot: [chosen, h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.leave()), ok] })
    // A scanner types a whole code within a few milliseconds a letter, wherever the cursor is.
    let burst = '', last = 0
    d.box.addEventListener('keydown', (e) => {
      if (e.isComposing || e.metaKey || e.ctrlKey || e.altKey) return
      const on = document.activeElement, field = on?.matches?.('input, select')
      if (e.key.length === 1) {
        burst = e.timeStamp - last < 40 ? burst + e.key : e.key
        last = e.timeStamp
        if (!field && e.key !== ' ') code.focus()
      }
      if (e.key !== 'Enter' || (!field && burst.length < 4)) return
      if (on === code) { e.preventDefault(); const text = code.value; code.value = ''; burst = ''; return take(text) }
      const r = seen.find((x) => x.input === on)
      if (!r) return
      e.preventDefault()
      if (burst.length >= 6 && e.timeStamp - last < 80) { r.text = r.held; r.input.value = r.held; r.input.setAttribute('aria-invalid', 'false'); take(burst) }
      burst = ''
      count()
      code.focus()
    }, true)
    d.box.addEventListener('click', (e) => { if (!e.target.closest('button, input, select, a')) code.focus() })
    none()
    count()
  }

  // ---------- looking before saving ----------
  function preview() {
    const { kind } = F
    const lines = F.lines.map((l) => {
      const qty = qtyOf(kind, l.text), before = baseOf(l), delta = kind === 'in' ? qty : kind === 'out' ? -qty : before == null ? null : minus(qty, before)
      return { item: live(l), qty, before, delta, after: before == null ? null : sum([before, delta]) }
    })
    const p = F.partner && partnerOf(F.partner)
    const d = dialog({ title: t('sheet.preview'), cls: 'mid', body: recordView({ kind, at: F.at, partner: p ? { id: p.id, name: p.name, gone: !!p.deleted_at } : null, lines, memo: F.memo, files: F.files }),
      foot: [btn(t('act.back'), () => d.close()), btn(t(F.tx ? 'act.save' : `sheet.finish_${kind}`), () => { d.close(); finish() }, { cls: 'main', id: 'preview-ok', disabled: !!F.tx && !F.agreed })] })
  }

  // ---------- saving ----------
  const names = (list, most = 5) => (list.length > most ? t('notice.low_more', { names: list.slice(0, most).join(', '), n: list.length - most }) : list.join(', '))
  /** Asks what the plugin wants to know before it goes on. Gives the arguments to add, or null. */
  async function answer(out) {
    const over = out.ask === 'over', most = 5, shown = (n) => amount(n).replace('-', '−')
    const named = (i) => { const line = itemOf(i.id)?.line; return line ? `${i.name} (${line})` : i.name }
    const text = out.items.slice(0, most).map((i) => (over ? t('sheet.over_line', { name: named(i), have: shown(i.have), after: shown(i.after) }) : t('sheet.moved_line', { name: named(i), from: shown(i.seen), now: shown(i.now), qty: amount(i.qty) })))
    const rest = out.items.length - most
    const body = over ? t('sheet.over_body', { names: rest > 0 ? t('notice.low_more', { names: text.join(', '), n: rest }) : text.join(', ') }) : [...text, rest > 0 && `+${rest}`].filter(Boolean).join('\n')
    const yes = await choose({ title: t(over ? 'sheet.over_title' : 'sheet.moved_title'), body, answers: [{ text: t('act.cancel'), value: false }, { text: t('sheet.go_on'), value: true, cls: 'main' }] })
    return yes ? (over ? { over_ok: true } : { moved_ok: true }) : null
  }
  const working = (on) => { F.busy = on; if (F.el?.root.isConnected) totals() }
  async function finish() {
    if (!F || F.busy || !complete() || (F.tx && !F.agreed)) return
    const f = F, { kind } = f
    working(true)
    let extra = {}, out
    try {
      for (;;) {
        out = await call('tx.save', { token: f.token, kind, at: f.at, partner: f.partner, memo: f.memo, files: f.files.map((x) => x.id),
          lines: f.lines.map((l) => ({ item: l.id, qty: qtyOf(kind, l.text), ...(kind === 'adjust' && l.seen != null ? { seen: l.seen } : {}) })),
          ...(f.tx ? { id: f.tx.id, version: f.tx.version } : {}), ...(f.draft ? { draft: f.draft.id, draft_rev: f.draft.rev } : {}), ...extra })
        if (out.ask) {
          const more = await answer(out)
          if (more) { extra = { ...extra, ...more }; continue }
          working(false)
          load()
          return enter(f.lines.find((l) => out.items.some((i) => i.id === l.id)) ?? f.lines[0])
        }
        if (out.conflict === 'changed') {
          const which = await askConflict()
          if (which === 'mine') { extra = { ...extra, force: true }; continue }
          working(false)
          if (which === 'theirs') { await load({ quiet: true }); draw(f.el.root, U.route.args) }
          return
        }
        break
      }
    } catch (e) { working(false); return sayError(e) }
    if (out.blocked) { working(false); await load(); return say([names(out.items ?? []), t('sheet.gone')].filter(Boolean).join(': '), { error: true, ms: 6000 }) }
    if (out.conflict) { await load({ quiet: true }); await go('history', {}, { force: true }); return say(t('sheet.tx_gone'), { error: true, ms: 6000 }) }
    await load({ quiet: true })
    if (out.already) { await go('history', { tx: out.already }, { force: true }); return say(t('draft.already')) }
    if (f.tx) { await go('history', { tx: f.tx.id, keep: true }, { force: true }); return say(t('sheet.edited')) }
    await go('sheet', { kind }, { force: true })
    doneWindow(kind, out)
  }
  function doneWindow(kind, out) {
    const d = dialog({ title: t(`sheet.done_${kind}`), cls: 'ask', focus: '#done-ok', body: [h('span', { class: 'badge' }, svg('check', 26, 2)), h('h2', {}, t(`sheet.done_${kind}`)),
      h('p', {}, t(`sheet.done_${kind}_body`, { n: out.n, total: amount(out.total) })), out.newly_low?.length > 0 && h('p', { class: 'c-low' }, t('sheet.newly_low', { names: names(out.newly_low) })),
      btn(t('sheet.see'), () => { d.close(); go('history', { tx: out.id }) }, { cls: 'small ai', id: 'done-see' })],
      foot: [btn(t('act.ok'), () => d.close(), { cls: 'main', id: 'done-ok' })] })
    d.box.classList.add('done')
  }
  /** Keeps the form for later. `stay`: another page opens next, so do not go to the list. */
  async function saveDraft({ stay = false } = {}) {
    if (F.busy || F.adding) return false
    const f = F, { kind } = f
    const wrong = f.lines.find((l) => badQty(kind, l.text))
    if (wrong) { enter(wrong); say(qtyError(kind, wrong.text), { error: true }); return false }
    if (f.memo.length > MEMO) { byId('memo')?.focus(); say(t('bad.memo_long'), { error: true }); return false }
    working(true)
    let extra = {}, out
    try {
      for (;;) {
        out = await call('draft.save', { ...(f.draft ? { id: f.draft.id, rev: f.draft.rev } : {}), kind, at: f.at, partner: f.partner, memo: f.memo, files: f.files.map((x) => x.id),
          lines: f.lines.map((l) => ({ item: l.id, qty: qtyOf(kind, l.text), seen: l.seen ?? null })), ...extra })
        if (out.conflict !== 'changed') break
        const which = await askConflict()
        if (which === 'mine') { extra = { force: true }; continue }
        working(false)
        if (which === 'theirs') draw(f.el.root, U.route.args)
        return false
      }
    } catch (e) { working(false); sayError(e); return false }
    f.busy = false
    f.base = picture(f)
    await load({ quiet: true })
    if (!stay) await go('drafts', { kind }, { force: true })
    say(t(out.conflict ? 'draft.gone' : 'draft.saved'), { error: !!out.conflict })
    return true
  }
  async function dropDraft() {
    if (F.busy) return
    const f = F
    if (!await confirmAsk(t('draft.delete_title', { n: 1 }), t('draft.delete_body'), t('act.delete'), true)) return
    try { await call('drafts.delete', { ids: [f.draft.id] }) } catch (e) { return sayError(e) }
    await load({ quiet: true })
    await go('drafts', { kind: f.kind }, { force: true })
    say(t('draft.deleted', { n: 1 }))
  }

  PAGES.sheet = {
    draw,
    refresh(root, args) { if (!F?.el) return; marks(); totals(); if (past()) check(); follow(root, args) },
    typed: () => !!F?.busy || dirty(),
    async guard() {
      if (F?.busy) return false
      if (!dirty()) return true
      if (F.tx) return confirmAsk(t('sheet.leave_edit'), t('item.leave_body'), t('item.leave'), true)
      const what = await choose({ title: t('sheet.leave_title'), body: t('sheet.leave_body'), answers: [{ text: t('sheet.leave_stay'), value: null }, { text: t('sheet.leave_drop'), value: 'drop' }, { text: t('sheet.leave_draft'), value: 'draft', cls: 'main' }] })
      return what === 'drop' || (what === 'draft' && saveDraft({ stay: true }))
    },
  }

  // ---------- saved drafts ----------
  const D = { kind: null, list: [], on: new Set(), open: new Set(), bad: new Set(), up: false }
  async function readDrafts(root) {
    const { kind } = D
    try { D.list = (await busy(() => call('drafts.list', { kind }))).drafts } catch (e) { return sayError(e) }
    if (D.kind !== kind || !root.isConnected) return
    const ids = new Set(D.list.map((d) => d.id))
    for (const s of [D.on, D.open, D.bad]) for (const id of s) if (!ids.has(id)) s.delete(id)
    drawAround(() => drawDrafts(root))
  }
  function drawDrafts(root) {
    const { kind } = D, adjust = kind === 'adjust'
    const fresh = btn(t(`draft.new_${kind}`), () => go('sheet', { kind }), { icon: 'plus', cls: 'main', id: 'new-sheet' })
    const again = () => drawAround(() => drawDrafts(root))
    const flip = (set, id) => { set.has(id) ? set.delete(id) : set.add(id); again() }
    const open = (d) => go('sheet', { kind, draft: d.id })
    const list = [...D.list].sort((a, b) => (D.up ? 1 : -1) * (a.created_at - b.created_at || a.id - b.id))
    const all = list.length > 0 && list.every((d) => D.on.has(d.id))
    const total = (d) => amount(sum(d.lines.map((l) => l.qty)))
    const count = (d) => h('button', { class: 'link more', type: 'button', 'aria-expanded': String(D.open.has(d.id)), onclick: (e) => { e.stopPropagation(); flip(D.open, d.id) } }, t('sheet.items', { n: d.n }), svg('down', 14))
    const tick = (d) => h('input', { type: 'checkbox', checked: D.on.has(d.id), 'aria-label': t('table.select', { name: stamp(d.created_at) }), 'data-pick-draft': d.id, onclick: (e) => e.stopPropagation(), onchange: () => flip(D.on, d.id) })
    const inside = (d) => (d.lines.length ? h('div', { class: 'draft-lines' }, d.lines.map((l) => h('div', { class: 'it' }, thing(l.item, 30), h('b', { class: `num c-${kind}` }, l.qty == null ? '–' : amount(l.qty))))) : h('p', { class: 'sub' }, t('sheet.no_items')))
    const row = (d) => [h('tr', { 'data-id': d.id, class: `draft ${D.on.has(d.id) ? 'on' : ''} ${D.bad.has(d.id) ? 'bad' : ''}`, onclick: () => open(d) },
      h('td', { class: 'tick', onclick: (e) => e.stopPropagation() }, tick(d)), h('td', {}, h('button', { class: 'open-draft num', type: 'button', 'data-draft': d.id }, stamp(d.created_at))), !adjust && h('td', {}, h('span', { class: `cut${d.partner?.gone ? ' gone' : ''}` }, d.partner?.name ?? '-')), h('td', {}, count(d)),
      !adjust && h('td', { class: 'num' }, total(d)), h('td', { class: 'memo-at' }, h('span', { class: 'cut' }, d.memo.split('\n')[0] || '-'))),
      D.open.has(d.id) && h('tr', { class: 'inside', 'data-id': `in-${d.id}` }, h('td', { colspan: adjust ? 4 : 6 }, inside(d)))]
    refill(root, h('p', { class: 'crumb' }, t(`kind.${kind}`)), heading(t('draft.title'), fresh),
      list.length ? h('div', { class: 'scroll drafts' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', { class: 'tick' }, partly(h('input', { type: 'checkbox', id: 'pick-drafts', checked: all, 'aria-label': t('table.select_page'), onchange: () => { D.on = new Set(all ? [] : list.map((d) => d.id)); again() } }), !all && D.on.size > 0)),
        h('th', {}, h('button', { type: 'button', id: 'sort-drafts', onclick: () => { D.up = !D.up; again() } }, t('draft.made'), svg(D.up ? 'up' : 'down', 13))), !adjust && h('th', {}, t('field.partner')), h('th', {}, t('draft.items')), !adjust && h('th', { class: 'num' }, t('sheet.total')), h('th', {}, t('field.memo')))),
        h('tbody', {}, list.map(row)))) : emptyView(t('draft.empty'), null, [btn(t(`draft.new_${kind}`), () => go('sheet', { kind }), { icon: 'plus' })]),
      D.on.size > 0 && h('div', { class: 'floatbar' }, h('span', { class: 'num' }, t('table.picked', { n: D.on.size })), btn(t('draft.finish_many'), () => finishMany(root), { icon: kind, id: 'finish-many' }),
        btn(t('act.excel'), () => keepFile(() => call('export', { what: 'drafts', kind, ids: [...D.on] })), { icon: 'download', id: 'excel-drafts' }), btn(t('act.delete'), deleteMany, { icon: 'trash', id: 'delete-drafts' }), icoBtn('x', t('table.unpick'), () => { D.on.clear(); again() }, { id: 'unpick-drafts' })))
  }
  let finishing = false
  async function finishMany(root) {
    if (finishing) return
    finishing = true
    const ids = [...D.on]
    let extra = {}, out
    try {
      for (;;) {
        out = await call('drafts.finish', { ids, ...extra })
        if (!out.ask) break
        const more = await answer(out)
        if (!more) return
        extra = { ...extra, ...more }
      }
      if (out.blocked) {
        D.bad = new Set(out.blocked.map((b) => b.draft))
        drawDrafts(root)
        root.querySelector('tr.bad')?.scrollIntoView({ block: 'nearest' })
        return say(t('draft.blocked', { why: [...new Set(out.blocked.map((b) => t(`draft.why_${b.why}`)))].join(', ') }), { error: true, ms: 6000 })
      }
      D.on.clear(); D.bad.clear()
      await load()
      say(t('draft.finished', { n: out.n }))
    } catch (e) { sayError(e) } finally { finishing = false }
  }
  async function deleteMany() {
    const ids = [...D.on]
    if (!await confirmAsk(t('draft.delete_title', { n: ids.length }), t('draft.delete_body'), t('act.delete'), true)) return
    const out = await run(() => call('drafts.delete', { ids }))
    if (out) say(t('draft.deleted', { n: out.n }))
  }
  PAGES.drafts = {
    draw(root, { kind }) { if (D.kind !== kind) Object.assign(D, { kind, list: [], on: new Set(), open: new Set(), bad: new Set() }); refill(root, h('p', { class: 'crumb' }, t(`kind.${kind}`)), heading(t('draft.title'))); readDrafts(root) },
    refresh: readDrafts,
  }

  /** What the reading window needs from the form that is open. */
  const api = {
    get kind() { return F.kind },
    /** Puts in what was read; the partner and the date only where nothing is chosen yet. */
    async take({ lines, partner, at }) {
      const f = F
      await addMany(lines)
      if (F !== f) return
      if (partner && !f.partner) { f.partner = partner; const old = byId('partner')?.closest('.combo'); old?.replaceWith(partnerField(partner, partnerKind(f.kind), (id) => { f.partner = id }, 'partner')) }
      if (at != null && f.at == null) { f.at = at; f.el.when.set(at); dateMoved() }
    },
  }
  return { grab, qtyOf, badQty, qtyError, whenPicker, partnerField, partnerKind, newItem, fileChip, narrow, answer }
})()
