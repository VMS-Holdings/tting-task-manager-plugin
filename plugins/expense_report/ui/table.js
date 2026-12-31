// A sheet to type, paste or load many lines into: what is wrong is red, and nothing is saved until all of it is right.
const { openTable } = (() => {
  const BLANK = 14
  const MOST = 500
  const ROW = 32
  const MUST = { cards: ['shop', 'date', 'currency', 'amount'], expenses: ['shop', 'date', 'currency', 'amount', 'method'] }
  const USUAL = {
    cards: ['shop', 'date', 'time', 'currency', 'amount', 'vat', 'last4', 'approval_no', 'biz_no', 'kind', 'card_kind', 'person'],
    expenses: ['shop', 'date', 'currency', 'amount', 'vat', 'method', 'memo', 'refund'],
  }
  const KNOWN = {
    cards: [...USUAL.cards, 'issuer', 'supply', 'service', 'address', 'deductible', 'remark'],
    expenses: [...USUAL.expenses, 'time', 'last4', 'approval_no', 'biz_no', 'kind', 'address', 'person'],
  }
  const WIDTH = { shop: 190, date: 112, time: 88, currency: 84, amount: 118, vat: 100, method: 150, memo: 190, refund: 84, last4: 158, approval_no: 142, biz_no: 168, kind: 160, card_kind: 150, person: 110, address: 200, '': 96 }
  const RIGHT = new Set(['amount', 'vat', 'supply', 'service'])
  const CHOICES = {
    currency: () => S.settings.currencies.map((c) => c.code),
    method: () => Object.keys(CARD_COLORS).map((m) => t(`method.${m}`)),
    card_kind: () => ['personal_corp', 'corp'].map((m) => t(`method.${m}`)),
    refund: () => [t('sheet.yes'), t('sheet.no')],
    deductible: () => [t('sheet.deductible'), t('sheet.not_deducted')],
    person: () => S.people.filter((p) => !p.hidden).map((p) => p.name),
  }

  /** Clipboard text of a spreadsheet as cells. A quoted cell may hold tabs and new lines. */
  function cellsOf(text) {
    const rows = [[]]
    let cell = '', quoted = false
    const src = text.replace(/\r\n?/g, '\n').replace(/\n$/, '')
    for (let i = 0; i < src.length; i++) {
      const c = src[i]
      if (quoted) { if (c !== '"') cell += c; else if (src[i + 1] === '"') { cell += '"'; i++ } else quoted = false }
      else if (c === '"' && !cell) quoted = true
      else if (c === '\t' || c === '\n') { rows.at(-1).push(cell); cell = ''; if (c === '\n') rows.push([]) }
      else cell += c
    }
    rows.at(-1).push(cell)
    return rows
  }
  const hasHeads = (rows) => rows.length > 1 && rows.slice(0, 10).some((r) => r.filter((c) => c.trim()).length > 2 && !r.some((c) => /\d{3}|\d[./:-]\d/.test(c)))

  function openTable({ to = 'cards', file } = {}) {
    let seq = 0
    let cols = []
    let rows = []
    let source = null
    let wrong = new Map()
    let result = null
    let step = 1
    let busy = ''
    let only = false
    let view = []
    let turn = 0
    let timer
    let saving = false
    const picked = new Set()
    const drawn = new Map()
    const parts = {}

    const colFor = (name) => ({ key: name, name, title: null })
    const newRow = (v = {}) => ({ id: ++seq, v })
    const filled = (r) => cols.some((c) => String(r.v[c.key] ?? '').trim())
    const lines = () => rows.filter(filled)
    const errorCount = () => [...wrong.values()].reduce((n, e) => n + Object.keys(e).length, 0)
    const colOf = (name) => cols.find((c) => c.name === name)

    function clear() {
      cols = USUAL[to].map(colFor)
      rows = Array.from({ length: BLANK }, () => newRow())
      source = null
      wrong = new Map()
      result = null
      only = false
      picked.clear()
    }
    /** The columns of a file, then those it has not but should, so they can be filled here. */
    function setMap(map) {
      const used = new Set()
      const own = source.titles.map((title, n) => {
        const name = KNOWN[to].includes(map[n]) && !used.has(map[n]) ? map[n] : ''
        if (name) used.add(name)
        return { key: `f${n}`, name, title }
      })
      cols = [...own, ...MUST[to].filter((n) => !used.has(n)).map(colFor)]
      fillCurrency(rows)
    }
    function fillCurrency(which) {
      const c = colOf('currency')
      if (c && c.title === null) for (const r of which) if (!r.v[c.key] && filled(r)) r.v[c.key] = baseCurrency()
    }

    // ---------- reading ----------
    async function work(text, act) {
      const mine = ++turn
      busy = text
      bar()
      try { return await act(() => mine === turn) } catch (e) { if (mine === turn) sayError(e) } finally { if (mine === turn) { busy = ''; if (windows.includes(w)) bar() } }
    }
    function take(read, name, item) {
      source = { name, item, titles: read.titles, sheets: read.sheets ?? [], sheet: read.sheet, by: read.by }
      wrong = new Map()
      result = null
      only = false
      picked.clear()
      rows = read.rows.map((r) => newRow(Object.fromEntries(r.map((text, n) => [`f${n}`, text]))))
      setMap(read.map)
      step = 1
      w.draw()
      check(0)
    }
    async function loadFile(item, sheet) {
      if (lines().length && !(await confirmAsk(t('table.replace_ask'), t('table.replace_body'), t('table.replace')))) return bar()
      await work(t('table.reading'), async (fresh) => {
        const read = await call('table.read', { name: item.name, ...(item.path ? { path: item.path } : { b64: item.b64 }), ...(sheet && { sheet }) })
        if (!fresh()) return
        const map = read.map.every((n) => !n || KNOWN[to].includes(n)) ? read : { ...read, ...(await call('table.columns', { to, titles: read.titles, rows: read.rows.slice(0, 5) })) }
        if (fresh()) take(map, item.name, item)
      })
    }
    async function turnTo(next) {
      if (next === to) return
      to = next
      wrong = new Map()
      if (!source) {
        // What has no column on the other side stays in the row, and is back when the person turns back.
        cols = USUAL[to].map(colFor)
        const [from, into] = to === 'cards' ? ['method', 'card_kind'] : ['card_kind', 'method']
        for (const r of rows) if (CHOICES[into]().includes(r.v[from])) r.v[into] ||= r.v[from]
        fillCurrency(rows)
        w.draw()
        return check(0)
      }
      await work(t('table.matching'), async (fresh) => {
        const { map, by } = await call('table.columns', { to, titles: source.titles, rows: rows.slice(0, 5).map((r) => source.titles.map((_, n) => r.v[`f${n}`] ?? '')) })
        if (!fresh()) return
        source.by = by
        setMap(map)
        w.draw()
        check(0)
      })
      bar()
    }

    // ---------- checking ----------
    let checking = 0
    let pending = null
    function check(wait = 350) {
      clearTimeout(timer)
      const mine = ++checking
      result = null
      bar()
      pending = new Promise((done) => {
        timer = setTimeout(async () => {
          const sent = lines()
          if (!sent.length) { wrong = new Map(); if (mine === checking) paint(); return done() }
          try {
            const names = cols.filter((c) => c.name)
            const got = await call('table.check', { to, rows: sent.map((r) => Object.fromEntries(names.map((c) => [c.name, r.v[c.key] ?? '']))) })
            if (mine === checking) {
              wrong = new Map()
              for (const e of got.errors) {
                const r = sent[e.row]
                if (r) wrong.set(r.id, { ...wrong.get(r.id), [colOf(e.field)?.key ?? cols[0].key]: e.key })
              }
              result = { ...got, sent }
              paint()
            }
          } catch (e) { if (mine === checking) sayError(e) }
          done()
        }, wait)
      })
      return pending
    }
    function changed(r) {
      if (!r.touched) { r.touched = true; fillCurrency([r]) }
      if (r === rows.at(-1) && rows.length < MOST) { rows.push(newRow()); layout() }
      check()
    }

    // ---------- the grid: only the rows on the screen are in the page ----------
    const cellId = (r, c) => `cell-${r.id}-${c.key}`
    function layout() {
      if (!parts.sheet) return
      const at = document.activeElement?.dataset?.row
      view = only ? rows.filter((r) => wrong.has(r.id) || String(r.id) === at) : rows
      parts.sheet.style.height = `${view.length * ROW}px`
      parts.none.hidden = !only || view.length > 0
      paintRows()
    }
    function paintRows() {
      const box = parts.box
      const first = Math.max(0, Math.floor((box.scrollTop - 40) / ROW) - 4), last = Math.min(view.length, first + Math.ceil(box.clientHeight / ROW) + 10)
      const want = new Set()
      for (let n = first; n < last; n++) want.add(view[n].id)
      const at = document.activeElement?.dataset?.row
      const places = at ? new Map(view.map((r, n) => [r.id, n])) : null
      for (const [id, el] of drawn) if (!want.has(id) && !(String(id) === at && places.has(id))) { el.remove(); drawn.delete(id) }
      for (let n = first; n < last; n++) { const r = view[n]; if (!drawn.has(r.id)) { const el = rowNode(r); drawn.set(r.id, el); parts.sheet.append(el) } paintRow(r, n) }
    }
    function rowNode(r) {
      const n = rows.indexOf(r) + 1
      return h('div', { class: 'g-row', role: 'row', 'data-id': r.id },
        h('label', { class: 'g-no', role: 'rowheader' }, h('input', { type: 'checkbox', tabindex: -1, checked: picked.has(r.id), 'aria-label': t('table.pick_row', { n }), onchange: (e) => { e.target.checked ? picked.add(r.id) : picked.delete(r.id); bar(); paintRow(r) } }), h('span', { class: 'num' }, n), h('span', { class: 'g-count' })),
        cols.map((c) => h('div', { class: `g-cell${c.name ? '' : ' off'}${RIGHT.has(c.name) ? ' r' : ''}`, role: 'gridcell' },
          h('input', { id: cellId(r, c), type: 'text', autocomplete: 'off', spellcheck: 'false', maxlength: 500, 'data-row': r.id, 'data-col': c.key, value: r.v[c.key] ?? '', disabled: !c.name,
            'aria-label': c.name ? t('table.cell', { col: t(`col.${c.name}`), n }) : c.title || t('table.unused') }),
          CHOICES[c.name] && h('button', { class: 'g-pick', type: 'button', tabindex: -1, 'aria-label': t('table.choose', { col: t(`col.${c.name}`) }), onclick: () => choose(r, c) }, svg('down', 13)))))
    }
    function paintRow(r, n = view.indexOf(r)) {
      const el = drawn.get(r.id)
      if (!el) return
      const bad = wrong.get(r.id)
      el.style.transform = `translateY(${n * ROW}px)`
      el.classList.toggle('on', picked.has(r.id))
      el.firstChild.lastChild.textContent = bad ? comma(Object.keys(bad).length) : ''
      cols.forEach((c, k) => {
        const cell = el.children[k + 1], input = cell.firstChild, key = bad?.[c.key]
        cell.classList.toggle('bad', !!key)
        cell.title = key ? t(key) : ''
        key ? input.setAttribute('aria-invalid', 'true') : input.removeAttribute('aria-invalid')
        const v = r.v[c.key] ?? ''
        if (input.value !== v) input.value = v
      })
    }
    function paint() {
      if (step !== 1) return
      layout()
      bar()
      foot()
    }
    function set(r, c, text) { r.v[c.key] = text; paintRow(r) }
    function choose(r, c) {
      const anchor = byId(cellId(r, c))
      anchor.focus()
      menu(anchor, CHOICES[c.name]().map((text) => ({ text, act: () => { set(r, c, text); changed(r) } })))
    }
    /** Puts the focus into a cell, scrolling to it first when it is not in the page. */
    function go(r, c) {
      const n = view.indexOf(r), box = parts.box
      if (n < 0) return
      const top = n * ROW, room = box.clientHeight - parts.head.offsetHeight - 16
      if (top < box.scrollTop) box.scrollTop = top
      else if (top + ROW > box.scrollTop + room) box.scrollTop = top + ROW - room
      paintRows()
      const input = byId(cellId(r, c))
      if (!input) return
      input.focus({ preventScroll: true })
      const left = input.parentElement.offsetLeft, no = drawn.get(r.id).firstChild.offsetWidth
      if (left - no < box.scrollLeft) box.scrollLeft = left - no
      else if (left + input.offsetWidth > box.scrollLeft + box.clientWidth) box.scrollLeft = left + input.offsetWidth - box.clientWidth
    }
    const where = (input) => ({ r: rows.find((x) => String(x.id) === input.dataset.row), c: cols.find((x) => x.key === input.dataset.col) })
    let before = ''
    function onKey(e) {
      if (!e.target.dataset.row || e.isComposing || e.keyCode === 229) return
      const input = e.target, { r, c } = where(input), live = cols.filter((x) => x.name)
      const move = (down, side) => {
        const n = view.indexOf(r) + down, k = live.indexOf(c) + side
        if (n < 0 || k < 0 || k >= live.length) return
        if (n >= view.length && !only && rows.length < MOST) { rows.push(newRow()); layout() }
        if (view[n]) { e.preventDefault(); go(view[n], live[k]) }
      }
      const all = input.selectionStart === 0 && input.selectionEnd === input.value.length
      if (e.key === 'Escape') {
        e.stopPropagation()
        if (byId('over').firstChild) return put('over')
        if (input.value !== before) { set(r, c, before); input.select(); changed(r) } else w.shade.firstChild.focus()
      } else if (e.key === 'Enter') { e.preventDefault(); move(e.shiftKey ? -1 : 1, 0) }
      else if (e.key === 'ArrowDown' && e.altKey && CHOICES[c.name]) { e.preventDefault(); choose(r, c) }
      else if (e.altKey || e.metaKey || e.ctrlKey) return
      else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); move(e.key === 'ArrowDown' ? 1 : -1, 0) }
      else if (e.key === 'ArrowLeft' && !e.shiftKey && (all || (input.selectionStart === 0 && input.selectionEnd === 0))) move(0, -1)
      else if (e.key === 'ArrowRight' && !e.shiftKey && (all || input.selectionStart === input.value.length)) move(0, 1)
      else if (e.key === 'Tab') {
        const k = live.indexOf(c) + (e.shiftKey ? -1 : 1), n = view.indexOf(r) + (k < 0 ? -1 : k >= live.length ? 1 : 0)
        if (!view[n]) return
        e.preventDefault()
        e.stopPropagation()
        go(view[n], live[(k + live.length) % live.length])
      }
    }
    async function onPaste(e) {
      if (!e.target.dataset?.row) return
      const text = e.clipboardData.getData('text/plain')
      if (!/[\t\n]/.test(text.trim())) return
      e.preventDefault()
      const got = cellsOf(text), { r, c } = where(e.target)
      if (!lines().length && hasHeads(got)) {
        const read = await work(t('table.reading'), () => call('table.read', { text }))
        if (read?.map?.some((n) => MUST[to].includes(n))) return take(read, '', null)
      }
      const live = cols.filter((x) => x.name), n = rows.indexOf(r), k = live.indexOf(c)
      if (n + got.length > MOST) say(t('error.rows_many'), { error: true })
      const touched = got.slice(0, MOST - n).map((cells, down) => {
        const row = rows[n + down] ?? rows[rows.push(newRow()) - 1]
        cells.forEach((v, side) => { const col = live[k + side]; if (col) row.v[col.key] = v.trim() })
        row.touched = true
        return row
      })
      fillCurrency(touched)
      before = e.target.value
      if (rows.length < MOST && filled(rows.at(-1))) rows.push(newRow())
      layout()
      check(0)
      say(t('table.pasted', { n: touched.length }))
    }

    // ---------- what is over and under the grid ----------
    function bar() {
      if (step !== 1 || !parts.bar) return
      const count = lines().length, errors = errorCount(), focus = document.activeElement
      const at = parts.bar.contains(focus) && (focus.id ? `#${focus.id}` : `[data-value="${focus.dataset.value}"]`)
      parts.bar.classList.toggle('bad', errors > 0)
      const chosen = rows.filter((r) => picked.has(r.id))
      parts.bar.replaceChildren(...[
        h('div', { class: 't-info' },
          segment(to, [['cards', t('tab.lines')], ['expenses', t('tab.expenses')]], turnTo, t('table.to')),
          h('span', {}, t('table.rows'), ' ', h('b', { class: 'num', id: 'table-count' }, comma(count))),
          errors > 0 ? h('button', { class: 'link t-errors', type: 'button', id: 'next-error', title: t('table.next_error'), onclick: nextError }, t('table.errors'), ' ', h('b', { class: 'num' }, comma(errors))) : h('span', {}, t('table.errors'), ' ', h('b', { class: 'num' }, 0)),
          (errors > 0 || only) && h('span', { class: 't-only' }, toggle(only, t('table.only_errors'), (v) => { only = v; parts.box.scrollTop = 0; layout(); bar() }, { id: 'only-errors' }), h('span', { 'aria-hidden': 'true' }, t('table.only_errors'))),
          busy && h('span', { class: 't-busy', role: 'status' }, spin(), busy)),
        h('div', { class: 't-acts' },
          source?.sheets.length > 1 && select(source.sheet, source.sheets.map((s) => [s, s]), (s) => loadFile(source.item, s), { id: 'table-sheet', 'aria-label': t('table.sheet'), class: 't-sheet' }),
          fileButton(t('act.pick_file'), '.xlsx,.xls,.csv,.tsv,.txt', (files) => loadFile(files[0]), { cls: 'line', id: 'table-file' }),
          btn([svg('pen', 14), t('table.bulk')], () => fillMany(chosen.length ? chosen : lines()), '', { id: 'table-bulk', disabled: !count }),
          chosen.length > 0 && btn(t('table.drop_rows', { n: chosen.length }), () => { rows = rows.filter((r) => !picked.has(r.id)); while (rows.length < BLANK) rows.push(newRow()); picked.clear(); w.draw(); check(0) }, 'red', { id: 'table-drop' }),
          btn([svg('turn', 14), t('act.reset')], async () => { if (lines().length && !(await confirmAsk(t('table.reset_ask'), t('table.reset_body'), t('act.reset'), true))) return; turn++; busy = ''; clear(); w.draw(); check(0) }, 'bare', { id: 'table-reset', disabled: !count && !source })),
      ].filter(Boolean))
      const next = byId('table-next')
      if (next) next.disabled = !count || errors > 0 || !!busy || count > MOST
      if (at) parts.bar.querySelector(at)?.focus()
    }
    function foot() {
      if (!parts.foot) return
      const at = document.activeElement?.dataset, r = at?.row && rows.find((x) => String(x.id) === at.row), key = r && wrong.get(r.id)?.[at.col]
      const col = r && cols.find((c) => c.key === at.col)
      const count = lines().length
      parts.foot.replaceChildren(key ? h('span', { class: 'over', role: 'status' }, t('table.wrong_at', { n: rows.indexOf(r) + 1, col: col?.name ? t(`col.${col.name}`) : '', why: t(key) }))
        : count > MOST ? h('span', { class: 'over' }, t('error.rows_many'))
          : h('span', {}, source ? t(source.by === 'model' ? 'table.by_model' : 'table.by_rules', { name: source.name || t('table.clipboard') }) : t('table.hint')))
    }
    function nextError() {
      if (!wrong.size) return
      const all = view.flatMap((r) => cols.filter((c) => wrong.get(r.id)?.[c.key]).map((c) => [r, c]))
      const now = all.findIndex(([r, c]) => String(r.id) === last?.row && c.key === last?.col)
      const next = all[(now + 1) % all.length]
      if (next) go(...next)
    }
    let last = null
    function heads() {
      const taken = new Set(cols.map((c) => c.name).filter(Boolean))
      return h('div', { class: 'g-head', role: 'row' },
        h('div', { class: 'g-no', role: 'columnheader' }, h('input', { type: 'checkbox', id: 'table-all', 'aria-label': t('act.pick_all'), onchange: (e) => { picked.clear(); if (e.target.checked) for (const r of lines()) picked.add(r.id); for (const [id, el] of drawn) el.querySelector('input').checked = picked.has(id); paintRows(); bar() } }), t('table.no')),
        cols.map((c, n) => h('div', { role: 'columnheader', class: `${RIGHT.has(c.name) ? 'r' : ''}${c.name ? '' : ' off'}` }, c.title === null
          ? h('span', { class: 'cut' + (MUST[to].includes(c.name) ? ' need' : '') }, t(`col.${c.name}`))
          : [h('small', { class: 'cut', title: c.title }, c.title || t('table.column', { n: n + 1 })),
            select(c.name, [['', t('table.unused')], ...KNOWN[to].map((k) => [k, t(`col.${k}`) + (MUST[to].includes(k) ? ' *' : '') + (taken.has(k) && k !== c.name ? ` (${t('table.taken')})` : '')])], (name) => rename(c, name), { id: `head-${c.key}`, 'aria-label': t('table.what', { name: c.title || n + 1 }) })])))
    }
    /** A name belongs to one column: the one that had it before is not used any more. */
    function rename(col, name) {
      const map = source.titles.map((_, n) => { const c = cols.find((x) => x.key === `f${n}`); return c === col ? name : c.name === name ? '' : c.name })
      setMap(map)
      w.draw()
      check(0)
    }

    function fillMany(which) {
      const draft = {}
      const names = (to === 'cards' ? ['date', 'currency', 'last4', 'card_kind', 'person'] : ['date', 'currency', 'method', 'memo', 'refund'])
      const f = openWindow({ id: 'window-table-bulk', width: 440, draw: () => ({
        title: t('table.bulk'),
        body: [h('p', { class: 'hint', style: 'margin-bottom:10px' }, t('table.bulk_hint', { n: which.length })), h('div', { class: 'fields' }, names.map((n) => field(t(`col.${n}`), CHOICES[n]
          ? select(draft[n] ?? '', [['', t('table.keep')], ...CHOICES[n]().map((x) => [x, x])], (v) => { draft[n] = v }, { id: `bulk-${n}` })
          : h('input', { type: 'text', id: `bulk-${n}`, placeholder: t('table.keep'), maxlength: n === 'last4' ? 4 : 200, value: draft[n] ?? '', oninput: (e) => { draft[n] = e.target.value } }))))],
        foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => f.close(), 'bare'), btn(t('act.apply'), () => {
          const chosen = names.filter((n) => draft[n]?.trim())
          for (const n of chosen) if (!colOf(n)) cols.push(colFor(n))
          for (const r of which) for (const n of chosen) r.v[colOf(n).key] = draft[n].trim()
          f.close()
          if (!chosen.length) return
          w.draw()
          check(0)
          say(t('table.bulk_done', { n: which.length }))
        }, 'fill', { id: 'bulk-apply' })],
      }) })
    }

    // ---------- the two steps ----------
    async function next() {
      if (!result) { byId('table-next').disabled = true; await pending }
      if (!windows.includes(w) || step !== 1) return
      if (!result || errorCount() || !result.count) return bar()
      step = 2
      w.draw()
      byId('table-save')?.focus()
    }
    function again() {
      if (saving) return
      step = 1
      w.draw()
      check(0)
    }
    async function save() {
      if (saving) return
      saving = true
      w.draw()
      const names = cols.filter((c) => c.name)
      let done
      try { done = await call('table.save', { to, rows: result.sent.map((r) => Object.fromEntries(names.map((c) => [c.name, r.v[c.key] ?? '']))) }) } catch (e) { sayError(e) }
      saving = false
      if (!done) return w.draw()
      U.tab = to === 'cards' ? 'lines' : 'expenses'
      w.close()
      await load()
      say([t('table.added', { n: done.added }), done.known > 0 && t('table.skipped', { n: done.known }), done.changed > 0 && t('table.changed', { n: done.changed }), done.trashed > 0 && t('table.trashed', { n: done.trashed })].filter(Boolean).join(' '), { ms: 6000 })
    }

    const steps = () => h('ol', { class: 't-steps' }, [['table.step1', 1], ['table.step2', 2]].map(([key, n]) => h('li', { 'aria-current': step === n ? 'step' : null }, h('i', {}, n), h('span', {}, t(key)))))
    function first() {
      drawn.clear()
      const kept = [parts.box?.scrollTop ?? 0, parts.box?.scrollLeft ?? 0]
      const grid = `--cols:${cols.map((c) => `${WIDTH[c.name] ?? 120}px`).join(' ')}`
      const wide = cols.reduce((n, c) => n + (WIDTH[c.name] ?? 120), 84)
      parts.bar = h('div', { class: 't-bar' })
      parts.head = heads()
      parts.sheet = h('div', { class: 'g-sheet', role: 'rowgroup' })
      parts.none = h('p', { class: 'hint g-none', hidden: true }, t('table.no_errors'))
      parts.box = h('div', { class: 'grid', role: 'grid', 'aria-label': t('table.title'), 'aria-rowcount': rows.length, style: `${grid};--wide:${wide}px`, onscroll: () => { put('over'); paintRows() }, onkeydown: onKey, onpaste: onPaste,
        onfocusin: (e) => { if (!e.target.dataset.row) return; before = e.target.value; last = { ...e.target.dataset }; e.target.select(); foot() },
        onfocusout: () => setTimeout(foot),
        oninput: (e) => { if (!e.target.dataset.row) return; const { r, c } = where(e.target); r.v[c.key] = e.target.value; changed(r) } }, parts.head, parts.sheet, parts.none)
      parts.foot = h('div', { class: 'foot' })
      requestAnimationFrame(() => { if (step !== 1) return; layout(); [parts.box.scrollTop, parts.box.scrollLeft] = kept; paintRows(); bar(); foot() })
      return [parts.bar, parts.box, parts.foot]
    }
    function second() {
      const { count, known = 0, shown = [], sent } = result
      const at = (name) => colOf(name)?.key
      const read = new Map(shown.map((s, n) => [s.row ?? n, s]))
      const by = new Map([[baseCurrency(), 0]])
      for (const s of shown) if (!s.known) by.set(s.currency, (by.get(s.currency) ?? 0) + s.amount)
      if (by.size > 1 && !shown.some((s) => !s.known && s.currency === baseCurrency())) by.delete(baseCurrency())
      const sum = [...by].map(([currency, n]) => (currency === baseCurrency() ? money(n) : `${currency} ${money(n, currency)}`)).join(', ')
      const kept = to === 'cards' ? 'last4' : 'method'
      return h('div', { class: 't-check' },
        h('div', { class: 'tally' }, h('div', {}, t('table.sum_rows'), h('b', {}, comma(count))), h('div', {}, t('table.sum_total'), h('b', {}, sum)), h('div', {}, t('table.sum_known'), h('b', { class: known ? 'over' : '' }, comma(known)))),
        known > 0 && h('p', { class: 'hint' }, t('table.known_hint', { n: known })),
        h('div', { class: 't-list' }, h('table', {},
          h('thead', {}, h('tr', {}, h('th', { style: 'width:52px' }, t('table.no')), h('th', { style: 'width:150px' }, t('col.date')), h('th', {}, t('col.shop')), h('th', { class: 'less', style: 'width:150px' }, t(`col.${kept}`)), h('th', { class: 'r', style: 'width:140px' }, t('col.amount')))),
          h('tbody', {}, sent.map((r, n) => { const s = read.get(n), currency = s?.currency || baseCurrency(); return h('tr', { class: s?.known ? 'dim' : null },
            h('td', { class: 'num hint' }, rows.indexOf(r) + 1), h('td', { class: 'num' }, s ? `${day(s.date)} ${s.time ?? ''}` : r.v[at('date')]), h('td', { title: r.v[at('shop')] }, r.v[at('shop')], s?.known && [' ', tag(t('table.known'))]), h('td', { class: 'less' }, r.v[at(kept)] ?? ''),
            h('td', { class: `r money${s?.amount < 0 ? ' over' : ''}` }, s ? `${currency === baseCurrency() ? '' : `${currency} `}${money(s.amount, currency)}` : r.v[at('amount')])) })))))
    }

    clear()
    U.sheet = { to, at: () => `import/${to}${step === 2 ? '/2' : ''}`, go: (n) => (n === '2' ? step === 1 && next() : step === 2 && again()) }
    const w = openWindow({
      id: 'window-table', full: true,
      leave: async () => saving ? false : !lines().length || confirmAsk(t('table.leave_ask'), t('table.leave_body'), t('table.leave'), true),
      closed: () => { clearTimeout(timer); turn++; checking++; U.sheet = null; markHere() },
      draw: () => (markHere(), {
        title: t('table.title'),
        side: [steps(), step === 1 ? btn([t('table.next'), svg('right', 15)], next, 'fill', { id: 'table-next', disabled: true })
          : h('div', { class: 't-end' }, btn([svg('left', 15), t('table.back')], again, '', { id: 'table-back', disabled: saving }), btn([saving && spin(), t(result.count > (result.known ?? 0) ? 'table.save_n' : 'table.save', { n: result.count - (result.known ?? 0) })], save, 'fill', { id: 'table-save', disabled: saving }))],
        body: step === 1 ? first() : second(),
      }),
    })
    w.files = (items) => { if (step === 1) loadFile(items[0]) }
    if (file) loadFile(file)
    else requestAnimationFrame(() => go(rows[0], cols[0]))
    addEventListener('resize', function fit() { if (!windows.includes(w)) return removeEventListener('resize', fit); if (step === 1) paintRows() })
    return w
  }
  return { openTable }
})()
