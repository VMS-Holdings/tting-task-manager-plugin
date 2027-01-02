// Taking in a sheet or a pasted text: choose it, match its columns, look over the lines, save.
(() => {
  const PER_PAGE = 50
  const BIG = 5 * 1024 * 1024
  const FIELDS = {
    items: ['name', 'sku', 'barcode', 'buy', 'sell', 'safety', 'initial'],
    update: ['sku', 'name', 'barcode', 'buy', 'sell', 'safety'],
    qty: ['sku', 'barcode', 'name', 'qty'],
    safety: ['sku', 'barcode', 'safety'],
  }
  const NUMBERS = ['buy', 'sell', 'safety', 'initial', 'qty']
  const NEEDS = { items: ['name'], update: ['sku'], qty: ['qty'], safety: ['safety'] }
  const byKey = (target) => target === 'qty' || target === 'safety'
  const fieldsOf = (target) => [...FIELDS[target], ...(byKey(target) ? [] : S.attrs.filter((a) => a.kind !== 'file').map((a) => `attr:${a.id}`))]
  const labelOf = (field) => (field.startsWith('attr:') ? attrOf(Number(field.slice(5)))?.name ?? '' : t(`field.${field}`))
  const letter = (n) => (n >= 26 ? letter(Math.floor(n / 26) - 1) : '') + String.fromCharCode(65 + (n % 26))
  const codeOf = (text) => String(text ?? '').trim().toLowerCase()

  /**
   * The steps, drawn into `draw(body, foot)`. `done(result)` gets { n } or, for quantities, { lines }.
   * Used by the page (items, update) and by the window (qty, safety).
   */
  function importFlow({ target, kind = null, draw, done, onmode = null }) {
    let step = 'file', tab = 'file', text = '', error = null, reading = 0, ended = false
    let cols = [], raw = [], map = {}, first = 2, rows = [], hand = new Set(), guessed = new Set()
    let asking = null, askTurn = 0, note = null
    let onlyBad = false, page = 0, view = [], checking = 0, checkTurn = 0, saving = false
    let parts = {}

    const fields = () => fieldsOf(target)
    const mapped = () => fields().filter((f) => map[f] != null)
    const unmet = () => NEEDS[target].filter((f) => map[f] == null).concat(byKey(target) && map.sku == null && map.barcode == null ? ['sku'] : [])
    const isBad = (r) => Object.keys(r.errors).length > 0
    const badRows = () => rows.filter(isBad)
    const cellsOf = (r) => Object.fromEntries(mapped().map((f) => [f, r.cells[f] ?? '']))

    // ---------- step 1: a file or a pasted text ----------
    async function read(args) {
      if (reading) return
      const mine = reading = ++askTurn
      error = null
      drawFile()
      try {
        const got = await call('import.read', { target, ...args })
        if (reading !== mine) return
        reading = 0
        start(got, args.text)
      } catch (e) {
        if (reading !== mine) return
        reading = 0
        error = errorText(e)
        drawFile()
      }
    }
    async function useFile([file]) {
      if (!file || reading) return
      try {
        if (!/\.(xlsx|csv|tsv|txt)$/i.test(file.name)) throw new Error('error.file_kind')
        if (file.size > BIG) throw new Error('error.file_big')
        const { name, b64 } = await readFile(file)
        await read({ name, b64 })
      } catch (e) { error = errorText(e); drawFile() }
    }
    const useText = () => { if (text.trim()) read({ text }); else { error = t('error.nothing'); drawFile(); byId('import-text')?.focus() } }
    function onPaste(e) {
      if (step !== 'file' || tab !== 'file') return
      const files = [...(e.clipboardData?.files ?? [])], words = e.clipboardData?.getData('text/plain') ?? ''
      if (!files.length && !words.trim()) return
      e.preventDefault()
      if (words.trim()) { tab = 'paste'; text = words; error = null; drawFile(); byId('import-text').focus() } else useFile(files)
    }
    function drawFile() {
      const tabBtn = (name, id) => h('button', { type: 'button', role: 'tab', id, 'aria-selected': String(tab === name), onclick: () => { if (tab === name) return; tab = name; error = null; drawFile(); byId(name === 'paste' ? 'import-text' : 'import-file').focus() } }, t(`import.${name}`))
      let main
      if (tab === 'file') {
        const input = h('input', { type: 'file', accept: '.xlsx,.csv,.tsv,.txt', hidden: true, onchange: () => { const all = [...input.files]; input.value = ''; useFile(all) } })
        const zone = dropFiles(h('button', { class: 'dropzone', type: 'button', id: 'import-file', disabled: !!reading, onclick: () => input.click() }, reading ? spin() : svg('upload', 30, 1.500), h('span', {}, t('import.drop')), h('span', { class: 'sub' }, t('import.limit'))), useFile)
        main = [zone, input]
      } else {
        main = h('textarea', { id: 'import-text', rows: 11, value: text, placeholder: t('import.paste_hint'), 'aria-label': t('import.paste'), readOnly: !!reading, oninput: (e) => { text = e.target.value; const next = byId('import-next'); if (next) next.disabled = !text.trim() } })
      }
      const body = h('div', { class: 'imp', onpaste: onPaste },
        onmode && h('div', { class: 'seg', role: 'group' }, ['items', 'update'].map((m) => h('button', { type: 'button', 'aria-pressed': String(target === m), 'data-mode': m, onclick: () => { if (target !== m && !reading) { target = m; onmode(m); drawFile() } } }, t(`import.mode_${m}`)))),
        h('div', { class: 'imp-tabs' }, h('div', { class: 'imp-tab', role: 'tablist' }, tabBtn('file', 'import-tab-file'), tabBtn('paste', 'import-paste')),
          btn(t('import.template'), () => keepFile(() => call('import.template', { target })), { icon: 'download', cls: 'small', id: 'import-template' })),
        main, byKey(target) && h('p', { class: 'sub' }, t('import.key_hint')), error && h('p', { class: 'note low', role: 'alert' }, svg('risk', 17), error))
      draw(body, tab === 'paste' ? [btn(reading ? [spin(), t('act.next')] : t('act.next'), useText, { cls: 'main', id: 'import-next', disabled: !!reading || !text.trim() })] : null)
    }

    // ---------- step 2: columns and lines ----------
    function fillRows() {
      rows = raw.map((r, n) => ({ no: n + first, src: r, cells: Object.fromEntries(Object.entries(map).map(([f, c]) => [f, r[c] ?? ''])), errors: {}, item: null, isNew: false, v: 0 }))
    }
    function start(got, words) {
      step = 'check'
      cols = got.cols ?? []
      raw = got.rows ?? []
      map = Object.fromEntries(Object.entries(got.map ?? {}).filter(([f, c]) => c != null && fields().includes(f)))
      first = got.table ? 2 : 1
      hand = new Set(); guessed = new Set(); note = null; onlyBad = false; page = 0
      if (!got.table && target === 'items' && map.name == null && raw.length) map.name = 0
      fillRows()
      view = rows
      drawCheck()
      checkAll()
      if (!got.table) askText(words ?? raw.map((r) => r.join(' ')).join('\n'))
      else {
        const used = new Set(Object.values(map))
        // A column that means nothing here is common in a sheet of quantities, so there only a missing one is asked about.
        const left = cols.some((c, n) => String(c).trim() && !used.has(n)) && fields().some((f) => map[f] == null)
        if (byKey(target) ? unmet().length : left) askColumns()
      }
    }
    async function askModel(args, mode) {
      const mine = ++askTurn
      asking = mode
      drawNote()
      const got = await call('import.map', { target, ...args }).catch((e) => { console.error(e); return { by: 'rules', map: {} } })
      if (mine !== askTurn || step !== 'check' || ended) return null
      asking = null
      return got
    }
    async function askColumns() {
      const got = await askModel({ cols, rows: raw.slice(0, 20) }, 'asking')
      if (!got) return
      if (got.by !== 'model') { note = 'import.by_rules'; return drawNote() }
      const used = new Set(Object.values(map)), added = []
      for (const [f, c] of Object.entries(got.map ?? {})) {
        if (c == null || !fields().includes(f) || hand.has(f) || map[f] != null || used.has(c) || !(c in cols)) continue
        map[f] = c
        used.add(c)
        guessed.add(f)
        added.push(f)
        for (const r of rows) r.cells[f] = r.src[c] ?? ''
      }
      if (added.length) { drawCheck(); checkAll() } else drawNote()
    }
    async function askText(words) {
      const got = await askModel({ text: words }, 'asking_table')
      if (!got) return
      if (got.by === 'model' && got.rows?.length) {
        cols = got.cols ?? []
        raw = got.rows
        map = Object.fromEntries(Object.entries(got.map ?? {}).filter(([f, c]) => c != null && fields().includes(f)))
        guessed = new Set(Object.keys(map))
        fillRows()
        page = 0
        onlyBad = false
        view = rows
      } else note = target === 'items' ? 'import.by_lines' : 'import.by_rules'
      drawCheck()
      checkAll()
    }
    const stopAsking = () => { askTurn++; asking = null; drawCheck() }

    /** Has the lines looked at. Without `some` all of them. An answer about a line that was typed in meanwhile is dropped. */
    async function check(some) {
      if (unmet().length) { for (const r of rows) { r.errors = {}; r.item = null; r.isNew = false } ; return }
      const list = some ?? rows, turn = some ? checkTurn : ++checkTurn, was = list.map((r) => r.v)
      if (!list.length) return
      checking++
      drawFoot()
      try {
        const got = await call('import.check', { target, rows: list.map(cellsOf), ...(kind && { kind }) })
        if (turn !== checkTurn || ended) return
        list.forEach((r, n) => {
          const a = got.rows[n]
          if (r.v !== was[n] || !a) return
          r.errors = a.errors ?? {}
          r.item = a.item ?? null
          r.isNew = !!a.new
        })
      } catch (e) { if (turn === checkTurn && !ended) sayError(e) } finally { checking--; if (!ended && step === 'check') drawFoot() }
    }
    async function checkAll() { await check(); if (step === 'check' && !ended) drawTable() }
    /** The same SKU twice is a fault of both lines, so those that share it are looked at together. */
    const sharing = (...codes) => { const all = new Set(codes.map(codeOf).filter(Boolean)); return map.sku == null ? [] : rows.filter((r) => all.has(codeOf(r.cells.sku))) }
    async function checkSome(list) {
      await check(list)
      if (step !== 'check' || ended) return
      for (const r of list) repaint(r)
      drawTools()
    }
    function commit(r, field, before) {
      if (r.cells[field] === before) return
      checkSome([...new Set([r, ...(field === 'sku' && !byKey(target) ? sharing(before, r.cells.sku) : [])])])
    }
    function removeRow(r) {
      const at = parts.shown.indexOf(r)
      rows = rows.filter((x) => x !== r)
      view = view.filter((x) => x !== r)
      drawTable()
      const next = parts.shown[Math.min(at, parts.shown.length - 1)]
      if (next) parts.trs.get(next)?.querySelector('.icon')?.focus({ preventScroll: true })
      if (!byKey(target)) { const rest = sharing(r.cells.sku); if (rest.length) checkSome(rest) }
    }

    function drawRow(r) {
      const on = mapped()
      const loose = Object.keys(r.errors).filter((f) => !on.includes(f))
      const locked = asking === 'asking_table'
      const cell = (f) => {
        if (map[f] == null) return h('td', { class: 'imp-off' })
        const keys = [r.errors[f], ...(f === on[0] ? loose.map((x) => r.errors[x]) : [])].filter(Boolean)
        const key = `${r.no}:${f}`
        const input = h('input', { class: NUMBERS.includes(f) ? 'num' : '', value: r.cells[f] ?? '', size: 1, 'data-cell': key, readOnly: locked, autocomplete: 'off', 'aria-label': `${labelOf(f)} ${r.no}`, 'aria-invalid': String(keys.length > 0),
          onfocus: () => { input.before = r.cells[f] }, oninput: () => { r.cells[f] = input.value; r.v++ },
          onchange: () => { const before = input.before; input.before = r.cells[f]; commit(r, f, before) },
          onkeydown: (e) => { if (e.key !== 'Enter' || e.isComposing) return; e.preventDefault(); const next = parts.shown[parts.shown.indexOf(r) + 1]; const to = next && parts.trs.get(next)?.querySelector(`[data-cell="${next.no}:${f}"]`); if (to) { to.focus(); to.select() } else input.blur() } })
        // The wrong cell may be out of sight to the right, so the first one leads there.
        const away = f === on[0] ? on.slice(1).filter((x) => r.errors[x]) : []
        const lead = (x) => { const to = parts.trs.get(r)?.querySelector(`[data-cell="${r.no}:${x}"]`); to?.scrollIntoView({ block: 'nearest', inline: 'center' }); to?.focus({ preventScroll: true }) }
        return h('td', {}, input, keys.map((k) => h('span', { class: 'err' }, t(k))), away.length > 0 && h('span', { class: 'imp-away' }, away.map((x) => h('button', { class: 'link err', type: 'button', onclick: () => lead(x) }, labelOf(x), ' →'))))
      }
      const item = r.item != null && itemOf(r.item)
      const tr = h('tr', { class: isBad(r) ? 'bad' : '', 'data-id': r.no }, h('td', { class: 'imp-no' }, h('span', { class: 'sub num' }, r.no)), h('td', { class: 'imp-x' }, icoBtn('x', `${t('import.row_remove')} ${r.no}`, () => removeRow(r), { cls: 'round', size: 13, disabled: locked })),
        target !== 'items' && h('td', { class: 'imp-item' }, item ? h('span', { class: 'sum-item' }, thing(item, 32)) : r.isNew && h('span', { class: 'pill pri' }, t('import.new_row'))), fields().map(cell))
      parts.trs.set(r, tr)
      return tr
    }
    function keepFocus(change) {
      const at = document.activeElement, key = at?.dataset?.cell, before = at?.before, caret = key && [at.selectionStart, at.selectionEnd]
      change()
      if (!key || at.isConnected) return
      const to = parts.body?.querySelector(`[data-cell="${key}"]`)
      to?.focus({ preventScroll: true })
      if (to) { to.before = before; to.setSelectionRange(...caret) }
    }
    const repaint = (r) => { const old = parts.trs.get(r); if (old?.isConnected) keepFocus(() => old.replaceWith(drawRow(r))) }
    /** Lines put right stay in sight until the list is asked for again. */
    function setView(on) { onlyBad = on; page = 0; view = on ? badRows() : rows; drawTable() }

    function drawTable() {
      if (!parts.body) return
      const pages = Math.max(1, Math.ceil(view.length / PER_PAGE))
      page = Math.min(page, pages - 1)
      const from = page * PER_PAGE
      keepFocus(() => {
        parts.trs = new Map()
        parts.shown = view.slice(from, from + PER_PAGE)
        refill(parts.body, parts.shown.map(drawRow))
      })
      const turnTo = (n) => { page = n; drawTable(); parts.scroll.scrollTop = 0 }
      refill(parts.pages, view.length > PER_PAGE && [h('span', { class: 'sub num' }, t('table.range', { from: from + 1, to: Math.min(view.length, from + PER_PAGE), n: view.length })),
        icoBtn('left', t('table.previous'), () => turnTo(page - 1), { disabled: !page, id: 'page-previous' }), icoBtn('right', t('table.next'), () => turnTo(page + 1), { disabled: page >= pages - 1, id: 'page-next' })])
      drawTools()
    }
    function drawTools() {
      if (!parts.count) return
      const bad = badRows().length
      if (onlyBad && !bad && !checking) return setView(false)
      refill(parts.count, h('b', {}, t('import.rows', { n: rows.length })), bad > 0 && h('span', { class: 'pill low' }, t('import.bad_rows', { n: bad })))
      parts.only.hidden = !bad && !onlyBad
      parts.only.querySelector('input').checked = onlyBad
      drawFoot()
    }
    function drawNote() {
      if (!parts.note) return
      refill(parts.note, asking ? h('p', { class: 'note' }, h('span', { class: 'c-pri' }, spin()), h('span', { class: 'gap' }, t(`import.${asking}`)), link(t('act.stop'), stopAsking, { id: 'import-stop' }))
        : note && h('p', { class: 'note soon' }, svg('risk', 17), t(note)))
      drawFoot()
    }
    function drawFoot() {
      if (step !== 'check' || !parts.done) return
      parts.done.disabled = saving || checking > 0 || asking === 'asking_table' || !rows.length
      refill(parts.why, checking > 0 || saving ? h('span', { class: 'c-pri' }, spin()) : unmet().length ? h('span', { class: 'err' }, t('error.no_match')) : badRows().length > 0 && h('span', { class: 'err' }, t('error.bad_rows')))
    }
    function choose1(f, value) {
      hand.add(f)
      guessed.delete(f)
      if (value === '') delete map[f]
      else map[f] = Number(value)
      for (const r of rows) { r.v++; if (map[f] == null) delete r.cells[f]; else r.cells[f] = r.src[map[f]] ?? '' }
      drawCheck()
      parts.root.querySelector(`[data-map="${f}"]`)?.focus()
      checkAll()
    }
    function drawCheck() {
      const need = new Set([...NEEDS[target], ...unmet()])
      const width = Math.max(cols.length, ...raw.slice(0, 50).map((r) => r.length), 0)
      const names = Array.from({ length: width }, (_, n) => [String(n), String(cols[n] ?? '').trim() || [letter(n), raw.map((r) => String(r[n] ?? '').trim()).find(Boolean)?.slice(0, 24)].filter(Boolean).join(' · ')])
      const top = parts.scroll ? [parts.scroll.scrollLeft, parts.scroll.scrollTop] : [0, 0]
      parts = { trs: new Map(), shown: [], body: h('tbody'), note: h('div', { class: 'imp-note', role: 'status' }), count: h('span', { class: 'imp-count' }), pages: h('span', { class: 'imp-pages' }), why: h('span', { class: 'imp-why', role: 'status' }) }
      parts.only = checkbox(t('import.only_bad'), onlyBad, setView, { id: 'import-only-bad' })
      parts.done = btn(t('import.done'), finish, { cls: 'main', id: 'import-done' })
      parts.scroll = h('div', { class: 'scroll', id: 'import-scroll' }, h('table', { class: `imp-table${target === 'items' ? ' by-name' : ''}` }, h('thead', {}, h('tr', {}, h('th', { class: 'imp-no' }, '#'), h('th', { class: 'imp-x' }), target !== 'items' && h('th', { class: 'imp-item' }, h('span', { class: 'imp-name' }, t('field.item'))),
        fields().map((f) => h('th', { class: map[f] == null ? 'imp-off' : NUMBERS.includes(f) ? 'imp-num' : 'imp-text' }, h('span', { class: 'imp-name' }, h('span', { class: 'cut' }, labelOf(f)), need.has(f) && h('b', { class: 'c-low' }, '*'), guessed.has(f) && h('span', { class: 'c-pri' }, svg('spark', 14))),
          select(map[f] == null ? '' : String(map[f]), [['', t('import.skip')], ...names], (v) => choose1(f, v), { 'data-map': f, id: `map-${f}`, 'aria-label': labelOf(f), disabled: asking === 'asking_table', class: need.has(f) && map[f] == null ? 'imp-miss' : '' }))))), parts.body))
      parts.root = h('div', { class: 'imp imp-check' }, h('div', {}, h('b', {}, t('import.match')), h('p', { class: 'sub' }, t('import.match_lead'), byKey(target) && ` ${t('import.key_hint')}`)), parts.note,
        h('div', { class: 'imp-bar' }, parts.count, parts.only, h('span', { class: 'gap' }), parts.pages), parts.scroll)
      draw(parts.root, [btn(t('act.previous'), back, { id: 'import-back' }), parts.done, parts.why])
      drawTable()
      drawNote()
      parts.scroll.scrollLeft = top[0]
      parts.scroll.scrollTop = top[1]
    }
    function back() { askTurn++; checkTurn++; asking = null; step = 'file'; parts = {}; drawFile() }

    // ---------- step 3: save ----------
    async function finish() {
      if (saving || parts.done.disabled) return
      const missing = unmet()[0]
      if (missing) return parts.root.querySelector(`[data-map="${missing}"]`)?.focus()
      if (badRows().length) {
        setView(true)
        return parts.body.querySelector('[aria-invalid="true"]')?.focus()
      }
      saving = true
      askTurn++
      asking = null
      drawNote()
      let list = rows, make = false
      try {
        const fresh = target === 'qty' ? rows.filter((r) => r.isNew) : []
        if (fresh.length) {
          const n = new Set(fresh.map((r) => codeOf(r.cells.sku) || codeOf(r.cells.barcode))).size
          const answer = await choose({ title: t('import.new_title', { n }), body: t('import.new_body'), mark: 'ask', answers: [{ text: t('import.new_skip'), value: 'skip' }, { text: t('import.new_make'), value: 'make', cls: 'main' }] })
          if (!answer) return
          make = answer === 'make'
          if (!make) list = rows.filter((r) => !r.isNew)
          if (!list.length) throw new Error('bad.no_item')
        }
        const out = await call('import.apply', { target, rows: list.map(cellsOf), ...(kind && { kind }), ...(target === 'qty' && { make_new: make }) })
        ended = true
        await done(out, make)
      } catch (e) {
        sayError(e)
        if (/error\.bad_rows/.test(String(e?.message))) checkAll()
      } finally { saving = false; if (!ended) drawFoot() }
    }

    drawFile()
    return {
      dirty: () => !ended && (step === 'check' ? rows.length > 0 : text.trim() !== ''),
      end() { ended = true; askTurn++; reading = 0 },
      /** Items or attributes changed elsewhere: what was typed stays, the lines are looked at again. */
      sync() {
        if (step !== 'check' || saving) return
        for (const f of Object.keys(map)) if (!fields().includes(f)) delete map[f]
        drawCheck()
        checkAll()
      },
    }
  }
  const askLeave = () => confirmAsk(t('item.leave_title'), t('item.leave_body'), t('item.leave'), true)

  let flow = null
  PAGES.import = {
    fixed: true,
    draw(root, args) {
      flow?.end()
      const target = args.target === 'update' ? 'update' : 'items'
      const top = heading(t(`import.title_${target}`)), body = h('div', { class: 'imp-page' }), foot = h('div', { class: 'imp-foot' })
      refill(root, top, body, foot)
      flow = importFlow({ target, draw: (b, f) => { refill(body, b); refill(foot, f ?? []); foot.hidden = !f },
        onmode: (m) => { args.target = m; top.querySelector('h1').textContent = t(`import.title_${m}`) },
        done: async ({ n }) => {
          await load({ quiet: true })
          await go(args.target === 'update' ? 'table' : 'items', {}, { force: true })
          say(t(args.target === 'update' ? 'import.updated' : 'import.added', { n }))
        } })
    },
    refresh() { flow?.sync() },
    typed: () => !!flow?.dirty(),
    guard: () => !flow?.dirty() || askLeave(),
  }

  window.openImport = ({ target, kind = null }, done = () => {}) => {
    const body = h('div', { class: 'imp-page' })
    let inner = null
    const d = dialog({ title: t(`import.title_${target}`), cls: 'max imp-dlg', body, foot: [], keep: () => !inner?.dirty() || askLeave(), onclose: () => inner?.end() })
    inner = importFlow({ target, kind, draw: (b, f) => { refill(body, b); refill(d.foot, f ?? []); d.foot.hidden = !f },
      done: async (out, made) => {
        d.close()
        if (target === 'qty') { if (made) await load({ quiet: true }); return done(out.lines) }
        await load()
        say(t('import.safety_saved', { n: out.n }))
        done(out)
      } })
    d.box.querySelector('#import-file')?.focus({ preventScroll: true })
  }
})()
