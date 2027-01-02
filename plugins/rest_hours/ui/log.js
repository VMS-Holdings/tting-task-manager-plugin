// Writing hours down in words: what a note, a message or a pasted table says becomes one line for each day, checked before it is saved.
/** What was written stays until it is saved, even when the window is closed. */
let logText = ''
function openLog(args = {}) {
  const MAX = 6000, LINES = 200
  let rows = args.rows ? args.rows.map((r) => ({ ...r, keep: true })) : null, by = args.by ?? null, newBad = args.new_bad ?? 0
  let date = args.date ?? BOOT.today
  let turn = 0, began = 0, ticking = 0, checking = false, saving = false, moved = false
  const text = h('textarea', { id: 'log-text', rows: 5, placeholder: t('log.hint'), 'aria-label': t('log.text'), value: logText, oninput: () => { logText = text.value; check() } })
  const tooLong = h('p', { class: 'bad', role: 'alert' })
  const reading = h('span', { class: 'num' })
  const file = h('input', { type: 'file', accept: '.csv,.txt,text/csv,text/plain', hidden: true, onchange: (e) => { const f = e.target.files[0]; e.target.value = ''; if (f) take(f) } })
  const layer = openDrawer({ id: 'log', wide: true, title: () => t('log.title'), body: [], again: () => { text.placeholder = t('log.hint'); text.setAttribute('aria-label', t('log.text')); if (busy()) tick(); check(); draw() }, leave: async () => {
    if (rows?.length && !await confirmAsk(t('log.discard_title'), t('log.discard_body'), t('log.discard_yes'), true)) return false
    stop()
    return true
  } })
  /** Someone it names was deleted meanwhile: the lines are counted again and say so. */
  layer.live = () => { if (!busy() && !saving && rows?.some((r) => r.keep && r.crew_id && !r.problem && !crewOf(r.crew_id))) return preview() }
  Saver.flush()

  // ---------- the words ----------
  const tooMuch = (x) => x.length > MAX || x.split('\n').length > LINES
  function check() { tooLong.textContent = tooMuch(text.value) ? t('error.too_long') : '' }
  async function take(f) {
    if (f.size > 200000) return say(t('log.too_big'), { error: true, ms: 6000 })
    try {
      const got = decode(new Uint8Array(await f.arrayBuffer())).replace(/\r\n?/g, '\n').trim()
      const all = [text.value.trim(), got].filter(Boolean).join('\n')
      if (tooMuch(all)) return say(t('log.too_big'), { error: true, ms: 6000 })
      text.value = logText = all
      check()
      text.focus()
    } catch (e) { sayError(e) }
  }
  /** Spreadsheets still save in the old encoding of their language. */
  function decode(bytes) {
    if (bytes[0] === 0xff && bytes[1] === 0xfe) return new TextDecoder('utf-16le').decode(bytes)
    try { return new TextDecoder('utf-8', { fatal: true }).decode(bytes) } catch {
      return new TextDecoder({ ko: 'euc-kr', ja: 'shift_jis', 'zh-Hans': 'gb18030' }[lang] ?? 'windows-1252').decode(bytes)
    }
  }

  // ---------- reading ----------
  const busy = () => began > 0
  const tick = () => { reading.textContent = t('log.reading', { n: Math.floor((Date.now() - began) / 1000) }) }
  function stop() { turn++; began = 0; checking = false; clearInterval(ticking) }
  async function read() {
    if (busy()) return
    if (!text.value.trim()) { say(t('error.nothing'), { error: true }); return text.focus() }
    check()
    if (tooMuch(text.value)) return text.focus()
    if (rows?.some((r) => r.mine) && !await confirmAsk(t('log.discard_title'), t('log.again_body'), t('log.again_yes'), true)) return
    stop()
    const mine = turn
    began = Date.now()
    ticking = setInterval(tick, 1000)
    tick()
    draw()
    try {
      const got = await call('log.read', { text: text.value, date })
      if (mine !== turn) return
      stop()
      rows = got.rows.map((r) => ({ ...r, keep: true }))
      by = got.by
      newBad = got.new_bad
      moved = false
    } catch (e) {
      if (mine !== turn) return
      stop()
      sayError(e)
    }
    draw()
  }

  // ---------- the lines ----------
  const good = (r) => r.keep && !r.problem
  const plain = ({ keep, mine, ...r }) => r
  /** The kept lines are counted again by the server after every change, since one line can change what another one breaks. */
  async function preview() {
    const mine = ++turn
    const sent = rows.filter((r) => r.keep)
    if (!sent.length) { newBad = 0; checking = false; return draw() }
    checking = true
    draw()
    try {
      const got = await call('log.preview', { rows: sent.map(plain) })
      if (mine !== turn) return
      merge(sent, got)
    } catch (e) { if (mine === turn) sayError(e) }
    if (mine !== turn) return
    checking = false
    draw()
  }
  function merge(sent, got) {
    newBad = got.new_bad
    // Two lines of one person and day come back as one.
    if (got.rows.length !== sent.length) rows = [...got.rows.map((r) => ({ ...r, keep: true, mine: true })), ...rows.filter((r) => !sent.includes(r))]
    else sent.forEach((r, i) => { rows[rows.indexOf(r)] = { ...got.rows[i], keep: r.keep, mine: r.mine } })
  }
  function change(r, patch) { Object.assign(r, patch, { mine: true, changed: false }); preview() }

  function line(r, n) {
    const mode = (id) => h('button', { type: 'button', 'aria-pressed': String((r.mode === 'add') === (id === 'add')), onclick: () => change(r, { mode: id }) }, t(`log.mode_${id}`))
    const shown = (spans, red) => strip({ spans: spans.map(([a, b]) => [a, Math.min(b, CELLS)]), watch: overlap(r.watch ?? [], spans), red: red ?? [], work: sum(spans), rest: CELLS - sum(spans) }, { scale: false })
    const was = (head, x, red) => [h('span', { class: 'hint' }, [head, t('log.before')].filter(Boolean).join(' ')), shown(x.before), h('span', { class: 'hint' }, [head, t('log.after')].filter(Boolean).join(' ')), shown(x.after, red)]
    return h('li', { class: `log-row${r.problem ? ' stop' : !r.keep ? ' skip' : r.checks.length ? ' look' : ''}`, 'data-row': n },
      h('div', { class: 'row' }, h('input', { type: 'checkbox', checked: good(r), disabled: !!r.problem, 'aria-label': t('log.include'), onchange: (e) => { r.keep = e.target.checked; preview() } }),
        select(r.crew_id ?? '', [['', r.who || t('sheet.choose')], ...BOOT.crew.map((c) => [c.id, `${c.name}, ${rankName(c.rank)}`])], (v) => change(r, { crew_id: v ? Number(v) : null }), { 'aria-label': t('log.who'), class: 'who-pick' }),
        h('input', { type: 'date', value: r.date ?? '', min: '1990-01-01', max: BOOT.far, 'aria-label': t('log.when'), onchange: (e) => change(r, { date: e.target.validity.badInput ? null : e.target.value || null }) }),
        h('div', { class: 'seg', role: 'group', 'aria-label': t('log.mode') }, mode('add'), mode('replace'))),
      spanList(r.spans, { onset: (spans) => change(r, { spans }) }),
      h('input', { value: r.task ?? '', maxlength: 200, placeholder: t('log.task'), 'aria-label': t('log.task'), onchange: (e) => { r.task = e.target.value; r.mine = true } }),
      r.crew_id && r.date && !['off', 'far'].includes(r.problem) && h('div', { class: 'was' }, was('', r, r.red), r.next && was(dayShort(r.next.date), r.next)),
      h('div', { class: 'row' }, r.changed && h('span', { class: 'pill amber' }, t('fill.changed_mark')), r.problem && h('span', { class: 'pill red' }, t(`log.p_${r.problem}`)), r.checks.map((c) => h('span', { class: 'pill amber' }, t(`log.c_${c}`))),
        r.new_bad && h('span', { class: 'pill red' }, t('log.makes_bad')), r.source && h('span', { class: 'hint source' }, r.source)))
  }
  const save = () => doing(async () => {
    if (saving || checking || busy()) return
    saving = true
    draw()
    const mine = ++turn
    const sent = rows.filter(good)
    try {
      const out = await call('log.save', { rows: sent.map(plain) })
      saving = false
      if (out.changed) { if (mine === turn) merge(sent, out); moved = true; return draw() }
      logText = ''
      layer.drop()
      sayUndo([t('log.saved', { n: out.n }), out.new_bad > 0 && t('log.new_bad', { n: out.new_bad })].filter(Boolean).join(', '), out.batch)
      await reload()
    } catch (e) { saving = false; draw(); sayError(e) }
  })

  // ---------- drawing ----------
  function draw() {
    if (!layer.open) return
    const n = new Set(rows?.filter(good).map((r) => `${r.crew_id}:${r.date}`)).size
    layer.body(text, tooLong, file, h('div', { class: 'row' }, btn([svg('file', 14), t('log.file')], () => file.click(), 'small', { id: 'log-file' }), h('span', { class: 'hint' }, t('log.file_kinds')), h('span', { class: 'gap' }),
      h('label', { class: 'row base' }, h('span', { class: 'hint' }, t('log.base')), h('input', { type: 'date', id: 'log-date', value: date, min: '1990-01-01', max: BOOT.far, onchange: (e) => { if (e.target.value && e.target.validity.valid) date = e.target.value; else e.target.value = date } }))),
    h('div', { class: 'row' }, h('span', { class: 'hint sent' }, t('common.sent_to_ai')), h('span', { class: 'gap' }), busy() && [spin(), reading], busy() ? btn(t('log.stop'), () => { stop(); draw() }, '', { id: 'log-stop' }) : btn(t('log.read'), read, rows ? '' : 'accent', { id: 'log-read', disabled: saving })),
    !rows ? h('p', { class: 'hint' }, t('log.rules_shape'))
      : [by === 'rules' && h('div', { class: 'banner warn', role: 'status' }, t('log.by_rules')), moved && h('div', { class: 'banner stop', role: 'alert' }, t('log.changed')),
        rows.length ? [h('h3', { role: 'status' }, t('log.found', { n: rows.length })), h('ul', { class: 'log-rows' }, rows.map(line))] : h('p', { role: 'status' }, t('log.nothing'))])
    if (!rows?.length) return layer.box.querySelector(':scope > footer')?.remove()
    layer.foot(newBad > 0 && h('span', { class: 't-bad', role: 'status' }, t('log.new_bad', { n: newBad })), h('span', { class: 'gap' }), checking && spin(), btn(saving ? spin() : t('log.save', { n }), save, 'accent', { id: 'log-save', disabled: !n || saving || checking }))
  }
  check()
  draw()
  text.focus()
}
