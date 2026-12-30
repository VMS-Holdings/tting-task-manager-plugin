// The windows any screen can open: reading a paste or a file, ships and their seats. And files given to the screen.

// ---------- files ----------
/** Every way a file comes in ends as `{ name, size, send }`, where `send()` gives its token. */
const fromBox = (file) => ({ name: file.name, size: file.size, send: () => sendFile(file) })
const fromApp = ({ path, name, size }) => ({ name: name || path.split(/[\\/]/).pop(), size: size ?? 0, send: async () => (await call('upload.take', { path, name })).token })
const dropBox = (id, text, onfiles, { accept, multiple = false, cls = '' } = {}) => h('label', { class: 'drop ' + cls },
  h('input', { type: 'file', id, accept, multiple, onchange: (e) => { const files = [...e.target.files].map(fromBox); e.target.value = ''; if (files.length) onfiles(files) } }), svg('file', cls === 'thin' ? 14 : 18), h('span', {}, text))
/** Dropped files go to the window or the box that is open, and are read when neither takes files. */
function takeFiles(files) {
  const top = U.wins.at(-1)
  if (top) top.drop?.(files)
  else if (U.side?.drop) U.side.drop(files)
  else openRead(files)
}
addEventListener('message', (e) => { if (e.source === parent && e.data?.kind === 'files' && e.data.items?.length && S) takeFiles(e.data.items.map(fromApp)) })
const dragging = (on) => document.body.classList.toggle('dragging', on)
addEventListener('dragover', (e) => { e.preventDefault(); dragging(!!e.dataTransfer?.types.includes('Files')) })
addEventListener('dragleave', (e) => { if (!e.relatedTarget) dragging(false) })
addEventListener('drop', (e) => { e.preventDefault(); dragging(false); if (S && e.dataTransfer?.files.length) takeFiles([...e.dataTransfer.files].map(fromBox)) })

// ---------- reading a paste or a file ----------
const READ_KINDS = '.xlsx,.csv,.tsv,.txt,.pdf'
/** What belongs to the seafarer, and so to every row of the same one. */
const OF_PERSON = ['name', 'name_en', 'rank', 'nationality', 'agency', 'born', 'vessel', 'on', 'due']
const HOW = { new: 'sea', add: 'green', renew: 'green', choose: 'amber', twin: '', same: '', none: '' }
function openRead(files = []) {
  if (U.read) return U.read(files)
  const J = { text: '', file: null, busy: false, by: null, items: null, error: null, saving: false, touched: false, ships: new Map(), docked: false }
  let turn = 0, asked = 0, dockTimer, checkTimer

  // ---------- the reading itself ----------
  const read = async () => {
    if (J.busy || (!J.file && !J.text.trim())) return
    const mine = ++turn
    Object.assign(J, { busy: true, error: null })
    win.draw()
    dockTimer = setTimeout(dock, 800)
    try {
      const r = await call('read', J.file ? { token: await J.file.send() } : { text: J.text })
      if (mine !== turn) return
      Object.assign(J, { by: r.by, cols: null, items: r.rows.map((row) => ({ row, seen: new Set(), pick: null })), touched: false, ships: new Map() })
    } catch (e) {
      if (mine !== turn) return
      J.error = errorText(e)
    }
    clearTimeout(dockTimer)
    J.busy = false
    J.away ? win.draw() : show()
  }
  const stop = () => { turn++; clearTimeout(dockTimer); J.busy = false; show() }
  const back = async () => { if (!J.touched || await leave()) { Object.assign(J, { items: null, touched: false }); show() } }
  // While it is read the window waits in the corner, so that the screens behind it can be used.
  const elsewhere = (e) => { if (!win.box.contains(e.target)) J.away = true }
  const watch = (on) => { for (const kind of ['pointerdown', 'keydown']) (on ? addEventListener : removeEventListener)(kind, elsewhere, true) }
  const dock = () => {
    J.docked = true
    J.away = false
    U.wins = U.wins.filter((x) => x !== win)
    win.box.parentElement.classList.add('docked')
    win.box.removeAttribute('aria-modal')
    win.draw()
    byId('read-stop')?.focus()
    watch(true)
  }
  const show = () => {
    if (J.docked) {
      watch(false)
      Object.assign(J, { docked: false, away: false })
      U.wins.push(win)
      win.box.parentElement.classList.remove('docked')
      win.box.setAttribute('aria-modal', 'true')
      byId('wins').append(win.box.parentElement)
    }
    win.draw()
    win.box.focus()
  }
  const take = ([file]) => {
    if (J.busy || J.items || !file) return
    J.error = /\.(png|jpe?g|gif|webp|heic|bmp|tiff?)$/i.test(file.name) ? t('error.no_text') : !/\.(xlsx|csv|tsv|txt|pdf)$/i.test(file.name) ? t('error.file_kind') : file.size > 20 * 1024 * 1024 ? t('error.too_big') : null
    if (!J.error) J.file = file
    win.draw()
  }

  // ---------- what was read ----------
  const wrongs = (row) => Object.entries(row.errors ?? {})
  const fits = (x) => !wrongs(x.row).length && ['new', 'add', 'renew', 'twin'].includes(x.row.how)
  const picked = (x) => fits(x) && (x.pick ?? (x.row.pick || (x.seen.size > 0 && x.row.how !== 'twin')))
  const who = (row) => row.person_id ?? `${(row.name || row.name_en || '').replace(/\s/g, '').toLowerCase()}|${row.born ?? ''}`
  const sameMan = (row) => { const me = who(row); return J.items.filter((x) => who(x.row) === me) }
  const fresh = (row) => !!row.vessel && row.new_vessel
  const unknown = (row) => !!row.type && !row.type_id
  /** What nobody has gets no column. One that was there stays. */
  const COLS = () => {
    const has = (...keys) => keys.some((k) => J.cols?.some((c) => c.key === k) || J.items.some(({ row }) => row[k] || row.flags.includes(k) || row.errors?.[k]))
    const paper = has('type', 'number', 'issued', 'expires'), stay = has('vessel', 'on', 'due')
    const cols = [
      { key: 'pick', w: 50 }, { key: 'name', w: 130, cls: 'stick2', label: t('col.name') }, { key: 'rank', w: 104, label: t('col.rank') },
      paper && { key: 'type', w: 170, label: t('col.type') }, paper && { key: 'issued', w: 96, label: t('col.issued') }, paper && { key: 'expires', w: 96, label: t('col.expires') }, has('number') && { key: 'number', w: 118, label: t('col.number') },
      stay && { key: 'vessel', w: 170, label: t('col.vessel') }, stay && { key: 'on', w: 92, label: t('col.on') }, stay && { key: 'due', w: 108, label: t('col.due') },
      has('nationality') && { key: 'nationality', w: 84, label: t('col.nationality') }, has('agency') && { key: 'agency', w: 84, label: t('col.agency') }, has('born') && { key: 'born', w: 96, label: t('person.born') },
      { key: 'how', w: 128, cls: 'stickr', label: t('read.how') },
    ].filter(Boolean)
    const wide = cols.find((c) => c.key === 'type') ?? cols[1]
    const room = win.box.clientWidth - 14 - cols.reduce((a, c) => a + c.w, 0)
    wide.w += Math.min(110, Math.max(0, room))
    // In a narrow window the columns give way so that the last day still shows.
    const upTo = cols.findIndex((c) => c.key === 'expires')
    let short = upTo < 0 ? 0 : cols.slice(0, upTo + 1).reduce((a, c) => a + c.w, 0) + cols.at(-1).w - (win.box.clientWidth - 2)
    for (const [key, least] of [['type', 132], ['issued', 91], ['expires', 91], ['name', 118], ['rank', 86]]) {
      const c = cols.find((o) => o.key === key), give = Math.min(Math.max(0, short), Math.max(0, (c?.w ?? 0) - least))
      if (give) { c.w -= give; short -= give }
    }
    return cols
  }
  const DAYS = ['born', 'on', 'due', 'issued', 'expires']
  const nameOf = (row) => row.name || row.name_en || ''
  const textOf = (row, key) => (key === 'name' ? nameOf(row) : key === 'rank' ? (row.rank ? rankFull(row.rank) : '') : key === 'nationality' ? nation(row.nationality) : DAYS.includes(key) ? d(row[key]) : row[key] ?? '')
  const cellOf = (x, { key, label, cls = '' }) => {
    const { row } = x, wrong = row.errors?.[key], look = row.flags.includes(key), text = textOf(row, key)
    return h('td', { class: `edit ${cls} ${DAYS.includes(key) ? 'date' : ''} ${wrong ? 'bad' : look ? 'look' : ''}` },
      h('button', { type: 'button', 'data-cell': key, 'aria-label': `${label}: ${text || t('common.none')}${wrong ? `, ${told(wrong)}` : look ? `, ${t('read.check')}` : ''}`, title: wrong ? told(wrong) : look ? t('read.check') : text || null },
        h('span', { class: 'cut' }, text), key === 'vessel' && fresh(row) && h('span', { class: 'tag amber' }, t('vessels.new')), key === 'type' && unknown(row) && h('span', { class: 'tag amber' }, t('read.new_type'))))
  }
  const howCell = (x) => {
    const { row } = x
    if (row.how !== 'choose') return h('td', { class: 'stickr' }, h('span', { class: 'tag ' + HOW[row.how] }, t('read.how_' + (row.how === 'none' ? 'same' : row.how))))
    return h('td', { class: 'stickr edit' }, select('', [['', t('read.how_choose')], ...row.choices.map((c) => [c.person_id, [c.name, c.code, rankOf(c.rank).short].filter(Boolean).join(' ')]), ['new', t('read.how_new')]], (v) => {
      for (const y of sameMan(row)) Object.assign(y.row, v === 'new' ? { how: 'new', person_id: null } : { how: 'add', person_id: Number(v) })
      changed()
    }, { class: 'set', 'aria-label': t('read.how_choose') }))
  }
  const draws = (x) => {
    const at = J.items.indexOf(x), { row } = x, look = row.flags.length > 0
    const again = at > 0 && who(J.items[at - 1].row) === who(row)
    const main = h('tr', { class: [at % 2 ? 'alt' : '', again ? 'again' : '', picked(x) ? '' : 'off'].join(' '), 'data-read': at },
      h('td', { class: 'stick1' }, h('span', { class: 'tick' }, h('input', { type: 'checkbox', checked: picked(x), disabled: !fits(x), title: fits(x) ? null : wrongs(row).length ? t('read.need') : null, 'aria-label': t('read.include', { name: nameOf(row) }), onchange: (e) => { x.pick = e.target.checked; J.touched = true; drawRow(x); drawFoot() } }),
        look && h('button', { type: 'button', class: 'dot', title: t('read.check'), 'aria-label': t('read.check'), onclick: () => { for (const k of row.flags) x.seen.add(k); row.flags = []; drawRow(x) } }))),
      J.cols.map((c) => (c.key === 'pick' ? null : c.key === 'how' ? howCell(x) : cellOf(x, c))))
    const wrong = wrongs(row)
    return [main, wrong.length > 0 && h('tr', { class: 'why' + (at % 2 ? ' alt' : '') }, h('td', { colspan: J.cols.length }, h('span', {}, wrong.map(([k, e]) => `${J.cols.find((c) => c.key === k)?.label ?? ''}: ${told(e)}`).join('  '))))].filter(Boolean)
  }
  const drawRow = (x) => { const [first, ...rest] = x.el; for (const old of rest) old.remove(); x.el = draws(x); first.replaceWith(...x.el) }
  const table = () => {
    J.cols = COLS()
    for (const x of J.items) x.el = draws(x)
    const box = sheet(J.cols.map((c) => ({ ...c, label: c.label ?? '', cls: c.key === 'pick' ? 'stick1' : c.cls })), J.items.map((x) => x.el), { cls: 'reads' })
    box.querySelector('table').style.width = J.cols.reduce((a, c) => a + c.w, 0) + 'px'
    box.querySelector('th').replaceChildren(h('span', { class: 'tick' }, J.all = h('input', { type: 'checkbox', id: 'read-all', 'aria-label': t('read.all'), onchange: (e) => { for (const x of J.items) if (fits(x)) { x.pick = e.target.checked; drawRow(x) } J.touched = true; drawFoot() } })))
    box.addEventListener('click', (e) => { const b = e.target.closest('button[data-cell]'); if (b) edit(b) })
    box.addEventListener('keydown', (e) => {
      const b = e.target.closest?.('button[data-cell]'), way = { ArrowUp: -1, ArrowDown: 1 }[e.key]
      if (!b || !way) return
      e.preventDefault()
      const next = J.items[Number(b.closest('tr').dataset.read) + way]
      next?.el[0].querySelector(`[data-cell=${b.dataset.cell}]`)?.focus()
    })
    const more = icoBtn('right', t('read.more'), () => box.scrollBy({ left: 260, behavior: 'smooth' }), { id: 'read-more' })
    box.querySelector('th.stickr').append(more)
    const mark = () => box.classList.toggle('more', box.scrollLeft + box.clientWidth < box.scrollWidth - 2)
    box.addEventListener('scroll', mark)
    new ResizeObserver(mark).observe(box)
    return J.box = box
  }
  /** A value or a fault in a column that is not there yet brings the column. */
  const widen = () => {
    if (byId('read-box') || COLS().every((c) => J.cols.some((o) => o.key === c.key))) return
    const old = J.box, at = [old.scrollLeft, old.scrollTop]
    keepFocus(win.box, () => old.replaceWith(table()))
    J.box.scrollTo(...at)
  }
  const edit = (button) => {
    const x = J.items[Number(button.closest('tr').dataset.read)], { row } = x
    const shown = button.dataset.cell, key = shown === 'name' && !row.name && row.name_en ? 'name_en' : shown
    const cell = button.parentElement, label = J.cols.find((c) => c.key === shown).label
    let over = false
    const done = (keep, stay = false) => {
      if (over) return
      over = true
      if (keep) set(x, key, box.value || (DAYS.includes(key) ? null : ''))
      else drawRow(x)
      if (stay) x.el[0].querySelector(`[data-cell=${shown}]`)?.focus()
    }
    const props = { 'aria-label': label, id: 'read-box', onblur: () => done(true), onkeydown: (e) => { if (e.isComposing) return; if (e.key === 'Enter') { e.preventDefault(); done(true, true) } if (e.key === 'Escape') { e.stopPropagation(); done(false, true) } } }
    const write = () => h('input', { ...props, type: DAYS.includes(key) ? 'date' : 'text', value: row[key] ?? '', maxlength: 60, list: { agency: 'read-agencies', vessel: 'read-vessels', type: 'read-types' }[key] })
    const put = (node) => { box = node; cell.replaceChildren(box); box.focus(); if (box.type === 'text') box.select() }
    let box = key === 'type' ? select(row.type ?? '', [...(row.type ? [] : [['', '–']]), ...(unknown(row) ? [[row.type, t('read.type_keep', { name: row.type })]] : []), ...S.types.map((o) => [o.name, o.name]), ['\n', t('read.type_write')]], (v) => { if (v !== '\n') return done(true, true); over = true; put(write()); over = false }, props)
      : key === 'rank' ? select(row.rank, [['', '–'], ...S.ranks.map((r) => [r.id, rankFull(r.id)])], () => done(true, true), props)
      : key === 'nationality' ? select(row.nationality, nations(row.nationality), () => done(true, true), props)
        : write()
    put(box)
  }
  const plain = (s) => (s ?? '').replace(/\s/g, '').toLowerCase()
  const set = (x, key, value) => {
    const { type } = x.row
    const mine = OF_PERSON.includes(key) ? sameMan(x.row) : key === 'type' && unknown(x.row) ? J.items.filter((y) => unknown(y.row) && plain(y.row.type) === plain(type)) : [x]
    const differs = (x.row[key] ?? '') !== (value ?? '')
    for (const y of mine) {
      y.seen.add(key)
      y.row.flags = y.row.flags.filter((f) => f !== key && !(f === 'name' && key === 'name_en'))
      if (!differs) continue
      y.row[key] = value
      if (y.row.errors) delete y.row.errors[key]
      if (key === 'type') y.row.type_id = S.types.find((o) => plain(o.name) === plain(value))?.id ?? null
      if (key === 'vessel') y.row.new_vessel = !!value && !S.vessels.some((v) => plain(v.name) === plain(value))
    }
    if (differs) return changed(mine)
    for (const y of mine) drawRow(y)
  }
  /** What a change means for each row (new, renewal, clash) is the server's to say. */
  const changed = (rows = J.items) => {
    J.touched = true
    const mine = ++asked
    for (const x of rows) drawRow(x)
    drawAsk()
    drawFoot()
    clearTimeout(checkTimer)
    checkTimer = setTimeout(async () => {
      try { const r = await call('read.check', { rows: J.items.map((x) => x.row) }); if (mine === asked && !win.closed && r.rows) merge(r.rows) } catch (e) { sayError(e) }
    }, 250)
  }
  const merge = (rows) => {
    rows.forEach((row, i) => {
      const x = J.items[i], before = JSON.stringify(x.row)
      x.row = { ...row, flags: row.flags.filter((f) => !x.seen.has(f)) }
      if (JSON.stringify(x.row) !== before && !x.el[0].contains(byId('read-box'))) drawRow(x)
    })
    widen()
    drawAsk()
    drawFoot()
  }

  // ---------- around the table ----------
  const top = h('div', { class: 'reads-top' })
  const drawAsk = () => {
    const ships = [...new Set(J.items.filter((x) => fresh(x.row)).map((x) => x.row.vessel))]
    top.replaceChildren(...[J.by === 'rules' && h('div', { class: 'banner amber' }, h('span', {}, t('read.by_rules'))),
      ships.length > 0 && h('div', { class: 'banner' }, ships.map((name) => h('label', {}, h('input', { type: 'checkbox', checked: J.ships.get(name), onchange: (e) => { J.ships.set(name, e.target.checked); J.touched = true } }), h('span', { class: 'strong' }, name), t('read.new_vessel'))))].filter(Boolean))
  }
  const foot = h('div', { class: 'inline' })
  const drawFoot = () => {
    const mine = J.items.filter(picked), some = mine.length > 0
    const people = new Set(mine.filter((x) => x.row.how === 'new').map((x) => who(x.row))).size
    const certs = mine.filter((x) => x.row.type || x.row.type_id).length
    if (J.all) Object.assign(J.all, { checked: some && J.items.filter(fits).every(picked), indeterminate: some && !J.items.filter(fits).every(picked) })
    foot.replaceChildren(h('span', { class: 'hint wraps' }, J.items.some((x) => wrongs(x.row).length) ? t('read.need') : t('read.count', { n: J.items.length })), h('span', { class: 'gap' }), btn(t('read.again'), back, 'quiet', { id: 'read-again', disabled: J.saving }),
      btn([J.saving && spin(), t('read.save', { people, certs })], save, 'accent', { id: 'read-save', disabled: !some || J.saving }))
  }
  const save = async () => {
    if (J.saving) return
    J.saving = true
    clearTimeout(checkTimer)
    asked++
    drawFoot()
    let r = null
    try { r = await call('read.save', { rows: J.items.map((x) => ({ ...x.row, pick: picked(x), new_vessel_ok: J.ships.get(x.row.vessel) === true })) }) } catch (e) { sayError(e) }
    J.saving = false
    if (!r?.rows && r?.ok !== false && r) {
      await win.close(true)
      const { n, vessels } = r.left
      savedLine([t('read.saved', { people: r.people, certs: r.certs }), n > 0 && h('div', {}, t('read.left', { n, vessels: vessels.slice(0, 3).join(', ') + (vessels.length > 3 ? ' …' : '') }))], r.undo)
      return refresh()
    }
    if (win.closed) return
    if (r?.rows) merge(r.rows)
    drawFoot()
    win.box.querySelector('td.bad button')?.focus()
  }

  // ---------- the window ----------
  const goBtn = () => btn([svg('spark', 14), t('read.go')], read, 'accent', { id: 'read-go', disabled: !J.file && !J.text.trim() })
  const asking = () => {
    const start = goBtn()
    return {
      body: h('div', { class: 'ask' }, h('div', { class: 'two' },
        h('textarea', { id: 'read-text', 'aria-label': t('read.paste'), placeholder: t('read.paste'), disabled: !!J.file, oninput: (e) => { J.text = e.target.value; start.disabled = !J.text.trim() } }, J.text),
        J.file ? h('div', { class: 'drop has' }, svg('doc', 22), h('span', { class: 'strong name' }, J.file.name), btn(t('common.remove'), () => { J.file = null; win.draw() }, 'small', { id: 'read-file-out' }))
          : h('div', { class: 'side' }, dropBox('read-file', t('read.drop'), take, { accept: READ_KINDS }), h('p', { class: 'hint' }, t('read.kinds')))),
      J.error && h('p', { class: 'wrong', role: 'alert' }, J.error), h('p', { class: 'hint' }, t('read.sent'))),
      foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), start],
    }
  }
  const waiting = () => ({
    body: h('div', { class: 'wait' }, spin(), h('div', {}, h('p', { class: 'strong' }, t('read.reading')), h('p', { class: 'hint' }, J.file?.name), h('p', { class: 'hint' }, t('read.meanwhile')))),
    foot: [h('span', { class: 'gap' }), btn(t('read.stop'), stop, '', { id: 'read-stop' })],
  })
  /** It came back while the reader was busy elsewhere: it is not opened over their work. */
  const arrived = () => ({
    body: h('p', { role: 'status' }, J.error ?? (J.items.length ? t('read.count', { n: J.items.length }) : t('read.nothing'))),
    foot: [h('span', { class: 'gap' }), btn(t('common.look'), show, 'accent', { id: 'read-look' })],
  })
  const result = () => {
    if (!J.items.length) return { body: h('div', { class: 'first' }, seaPicture(), h('p', {}, t('read.nothing')), btn(t('read.again'), back, '', { id: 'read-again' })) }
    const rows = table()
    drawAsk()
    drawFoot()
    const names = (id, list) => h('datalist', { id }, list.map((x) => h('option', { value: x })))
    return { body: [top, rows, names('read-agencies', S.agencies), names('read-vessels', S.vessels.map((v) => v.name)), names('read-types', S.types.map((x) => x.name))], foot }
  }
  const win = openWin({
    title: () => t('read.title'), w: 880, cls: 'read', flat: true, dirty: () => (J.items ? J.items.length > 0 : !!J.text.trim() || !!J.file),
    onclose: () => { turn++; asked++; clearTimeout(dockTimer); clearTimeout(checkTimer); watch(false); U.read = null },
    make: (w) => { w.box.style.maxWidth = (J.items ? 1008 : 880) + 'px'; return J.busy ? waiting() : J.docked ? arrived() : J.items ? result() : asking() },
  })
  win.drop = take
  U.read = (more) => { if (J.docked) show(); take(more) }
  files.length ? take(files) : byId('read-text')?.focus()
}

// ---------- ships and their seats ----------
function openVessels(first = null) {
  const V = { id: null, base: null, edit: null, used: {}, why: null, errors: {}, clash: null, busy: false }
  const seatsOf = (seats) => Object.fromEntries(S.ranks.map((r) => [r.id, seats?.[r.id] ?? 0]))
  const moved = () => S.ranks.filter((r) => V.edit.seats[r.id] !== V.base.seats[r.id]).map((r) => r.id)
  const changed = () => V.edit.name !== V.base.name || moved().length > 0
  const start = (id) => {
    const v = S.vessels.find((x) => x.id === id)
    const base = { rev: v?.rev, name: v?.name ?? '', seats: seatsOf(v ? v.seats : S.default_seats) }
    Object.assign(V, { id: v?.id ?? null, base, edit: { ...base, seats: { ...base.seats } }, used: {}, why: null, errors: {}, clash: null })
  }
  /** A seat with someone in it, or someone planned, cannot go. */
  const taken = async () => {
    const { id } = V
    if (!id) return
    try {
      const { rows } = await call('board', { vessel: id, rank: null })
      if (V.id !== id) return
      for (const r of rows) if (r.stint || r.next) V.used[r.rank] = Math.max(V.used[r.rank] ?? 0, r.seat)
      for (const r of S.ranks) byId('less-' + r.id)?.classList.toggle('shut', floor(r.id))
    } catch (e) { sayError(e) }
  }
  const inUse = () => !!S.vessels.find((v) => v.id === V.id)?.used
  const floor = (rank) => V.edit.seats[rank] <= (V.used[rank] ?? 0)
  const open = async (id) => {
    if (changed() && !await leave()) return
    start(id)
    win.draw()
    if (!V.id) byId('vessel-name')?.focus()
    taken()
  }
  const step = (rank, by) => {
    V.why = by < 0 && floor(rank) && V.edit.seats[rank] > 0 ? rank : null
    delete V.errors[rank]
    if (by > 0 ? V.edit.seats[rank] < 20 : !floor(rank)) V.edit.seats[rank] += by
    win.draw()
  }
  const save = async () => {
    if (V.busy || !(changed() || !V.id)) return
    const { id, edit } = V
    const sent = sendChange(V, 'vessel.save', id ? { id, rev: V.base.rev, ...(edit.name !== V.base.name && { name: edit.name }), ...(moved().length && { seats: edit.seats }) } : { name: edit.name, seats: edit.seats })
    win.draw()
    const r = await sent
    if (!r) return showWrong(win)
    savedLine(t('vessels.saved'), r.undo)
    await refresh()
    if (win.closed) return
    start(r.id ?? id ?? S.vessels.at(-1)?.id)
    win.draw()
    taken()
  }
  const remove = async () => {
    if (!await confirmAsk(t('vessels.delete_ask', { name: V.base.name }), t('vessels.delete_body'), t('common.delete'), true)) return
    const r = await sendChange(V, 'vessel.delete', { id: V.id, rev: V.base.rev })
    if (r) {
      savedLine(t('common.deleted'), r.undo)
      await refresh()
      start(S.vessels[0]?.id)
    }
    win.draw()
    taken()
  }
  const mineOnly = () => {
    const now = V.clash.now, mine = moved()
    const name = V.edit.name !== V.base.name ? V.edit.name : now.name ?? V.base.name
    V.base = { rev: now.rev, name: now.name ?? V.base.name, seats: seatsOf(now.seats ?? V.base.seats) }
    V.edit = { name, seats: { ...V.base.seats, ...Object.fromEntries(mine.map((k) => [k, V.edit.seats[k]])) } }
    save()
  }
  const seatsNow = (now) => S.ranks.filter((r) => (now.seats?.[r.id] ?? 0) !== V.base.seats[r.id]).map((r) => `${r.short} ${now.seats?.[r.id] ?? 0}`).join(', ')
  const seatRow = (r) => {
    const n = V.edit.seats[r.id], wrong = V.errors[r.id] ?? (V.why === r.id ? { key: 'bad.seat_used' } : null)
    return h('div', { class: 'seat' + (n ? '' : ' zero') }, h('span', { class: 'cut' }, rankFull(r.id), ' ', h('span', { class: 'hint' }, r.short)),
      h('span', { class: 'steps' }, h('button', { type: 'button', class: 'icon' + (floor(r.id) ? ' shut' : ''), id: 'less-' + r.id, 'data-less': r.id, disabled: !n, 'aria-label': t('vessels.less', { rank: rankFull(r.id) }), onclick: () => step(r.id, -1) }, '−'),
        h('b', { class: 'num' }, String(n)), h('button', { type: 'button', class: 'icon', id: 'more-' + r.id, 'data-more': r.id, disabled: n >= 20, 'aria-label': t('vessels.more', { rank: rankFull(r.id) }), onclick: () => step(r.id, 1) }, '＋')), errorLine(wrong))
  }
  start(first ?? S.vessels[0]?.id)
  const win = openWin({
    title: () => t('vessels.title'), w: 480, cls: 'fixed', flat: true, dirty: changed,
    make: () => ({
      body: h('div', { class: 'fleet' },
        h('div', { class: 'names' }, S.vessels.map((v) => h('button', { type: 'button', class: 'man pick' + (v.id === V.id ? ' on' : ''), id: 'vessel-' + v.id, 'data-vessel': v.id, 'aria-current': v.id === V.id ? 'true' : null, onclick: () => v.id !== V.id && open(v.id) }, h('span', { class: 'strong cut' }, v.name), h('span', { class: 'hint num' }, t('vessels.seats', { n: v.total })))),
          h('button', { type: 'button', class: 'man add' + (V.id ? '' : ' on'), id: 'vessel-new', onclick: () => V.id && open(null) }, h('span', {}, svg('plus', 14), ' ', t('vessels.add')))),
        h('div', { class: 'one', onkeydown: enterSaves(save) },
          V.clash && conflictBox(V.clash, (V.clash.fields ?? []).map((k) => (k === 'seats' ? [t('vessels.title'), seatsNow(V.clash.now ?? {})] : [t('vessels.name'), V.clash.now?.name])), { reopen: async () => { const { id } = V; await refresh(); start(id); win.draw(); taken() }, mine: mineOnly }),
          !S.vessels.length && h('p', { class: 'hint' }, t('vessels.none')),
          field(t('vessels.name'), h('input', { id: 'vessel-name', value: V.edit.name, maxlength: 60, autocomplete: 'off', oninput: (e) => { V.edit.name = e.target.value; byId('vessel-save').disabled = V.busy || !(changed() || !V.id) } }), V.errors.name),
          h('p', { class: 'total' }, t('vessels.seats', { n: Object.values(V.edit.seats).reduce((a, n) => a + n, 0) })), errorLine(V.errors.seats),
          S.ranks.map(seatRow))),
      foot: V.clash?.gone ? [h('span', { class: 'gap' }), btn(t('common.close'), () => win.close(true))]
        : [V.id && btn(t('common.delete'), remove, 'danger', { id: 'vessel-delete', disabled: V.busy || inUse() }), V.id && inUse() ? h('span', { class: 'hint wraps gap' }, t('vessels.used')) : h('span', { class: 'gap' }), btn(t('common.close'), () => win.close(), 'quiet'), btn([V.busy && spin(), t('common.save')], save, 'accent', { id: 'vessel-save', disabled: V.busy || !(changed() || !V.id) })],
    }),
  })
  if (!V.id) byId('vessel-name')?.focus()
  taken()
}
