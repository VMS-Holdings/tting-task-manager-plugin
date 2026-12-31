// The port log: a text or a file goes in, times and records come out, and nothing is saved before the person has seen every line
// beside the words it was taken from.
const FILES = { pdf: 'application/pdf', png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg' }
const MB = 1024 * 1024
const base64 = (file) => new Promise((resolve, reject) => { const r = new FileReader(); r.onload = () => resolve(r.result.slice(r.result.indexOf(',') + 1)); r.onerror = () => reject(new Error('error.failed')); r.readAsDataURL(file) })

function importWin() {
  const W = { step: 'write', text: '', file: null, port: port()?.id ?? portsOf()[0].id, draft: null, mode: 'add', look: null, seen: null, error: null, note: null, turn: 0, busy: false }
  const all = () => S.view.calc.ports.map((p) => [p.id, portName(p.id)])
  const near = (id) => sumOf(id).start ?? S.view.calc.cp_date ?? undefined

  // ---------- the text or the file ----------
  async function takeFile(file) {
    if (!file) return
    const type = FILES[file.name.split('.').at(-1).toLowerCase()]
    W.error = null
    if (file.size > 10 * MB) W.error = 'error.limit_file'
    else if (type) W.file = { name: file.name, mime: type, data: await base64(file) }
    else if (/^text\//.test(file.type) || /\.(txt|csv|tsv|md|log)$/i.test(file.name)) { W.text = await file.text(); W.file = null } else W.error = 'error.file_type'
    drawWin()
  }
  async function read(ai) {
    if (!W.text.trim() && !W.file) { W.error = 'error.nothing'; drawWin(); return byId('import-text').focus() }
    const mine = ++W.turn
    Object.assign(W, { step: 'read', error: null })
    drawWin()
    try {
      const d = await call('import.read', { id: U.id, port: W.port, ...(W.file ? { file: W.file } : { text: W.text }), ...(ai && { ai: true }) })
      if (mine !== W.turn) return
      lay(d)
    } catch (e) {
      if (mine !== W.turn) return
      Object.assign(W, { step: 'write', error: keyOf(e) })
    }
    drawWin()
  }
  function lay(d) {
    W.draft = { ...d, ports: d.ports.map((p) => ({ name: p.name, port: p.port ?? (d.ports.length === 1 ? W.port : ''), times: p.times.map((x) => line(x)), records: p.records.map((x) => line(x)) })) }
    if (!W.draft.ports.length) W.draft.ports.push({ name: '', port: W.port, times: [], records: [] })
    W.step = 'check'
    W.look = null
    preview()
  }
  const inField = (s, end) => { if (!s) return ''; const x = end ? endOf(s) : { d: s.slice(0, 10), t: s.slice(11) }; return `${x.d} ${x.t}` }
  const line = (x) => ({ ...x, on: !!x.ok, texts: { at: inField(x.at), from: inField(x.from), to: inField(x.to, true) }, bad: false })

  // ---------- what would be saved ----------
  const whole = (r) => ('key' in r ? !!r.at : !!r.kind && !!r.from && !!r.to && r.to > r.from)
  const chosen = () => W.draft.ports.filter((p) => p.port).map((p) => ({ port: p.port, times: p.times.filter((r) => r.on && whole(r)).map(({ key, at: when }) => ({ key, at: when })), records: p.records.filter((r) => r.on && whole(r)).map(({ kind, from, to, pct, why, quote, src }) => ({ kind, from, to, ...(pct != null && { pct }), why: why ?? '', quote: quote ?? '', src: src ?? (quote ? (W.draft.by === 'ai' ? 'ai' : 'paste') : 'hand') })) })).filter((p) => p.times.length || p.records.length)
  const count = () => chosen().reduce((n, p) => n + p.times.length + p.records.length, 0)
  let timer = 0
  function preview() {
    clearTimeout(timer)
    const mine = ++W.turn
    if (!count()) { W.seen = null; return drawFoot() }
    timer = setTimeout(async () => {
      try {
        const r = await call('import.preview', { id: U.id, v: W.draft.v, mode: W.mode, parts: chosen() })
        if (mine !== W.turn) return
        W.seen = r
        if (r.stale) { W.draft.v = r.v; W.note = 'import.stale' }
      } catch (e) { if (mine !== W.turn) return; W.seen = null; W.error = keyOf(e) }
      r2()
    }, 350)
  }
  const r2 = () => { if (W.note || W.error) drawWin(); else drawFoot() }
  const drawFoot = () => WIN?.id === 'import-win' && keepPlace(() => put('win-foot', check1()))
  const saidSum = (s) => (s?.amount == null ? span(s?.used, 'dhm') : s.kind === 'even' ? t('sum.even') : `${t(`sum.${kindClass(s.kind)}`)} ${money(s.amount, digits())}`)
  async function apply() {
    if (W.busy) return
    const parts = chosen()
    if (W.mode === 'replace' && W.seen?.lost && !await confirmAsk(t('import.replace_ask'), t('import.lost', { n: W.seen.lost }), t('import.replace'), true)) return
    W.busy = true
    drawFoot()
    try {
      if (await change('import.apply', { v: W.draft.v, mode: W.mode, parts }, { quietly: true })) {
        const first = parts[0].port
        shutWin()
        if (!portsOf().some((p) => p.id === first)) choose(first)
        return say(t('import.applied'), { act: [t('do.undo'), () => step('undo')] })
      }
    } catch (e) {
      if (keyOf(e) === 'error.stale') { await reopen(); W.draft.v = S.view.calc.v; W.note = 'import.stale'; preview() } else W.error = keyOf(e)
    }
    W.busy = false
    drawWin()
  }

  // ---------- drawing ----------
  const area = () => { const n = h('textarea', { class: 'in log', id: 'import-text', 'data-first': true, 'aria-label': t('import.paste'), placeholder: t('import.placeholder'), oninput: () => { W.text = n.value } }); n.value = W.text; return n }
  function write() {
    const pick = h('input', { type: 'file', id: 'import-file', class: 'hide', tabindex: '-1', accept: '.txt,.csv,.pdf,.png,.jpg,.jpeg', 'aria-label': t('import.file'), onchange: () => takeFile(pick.files[0]) })
    const over = (on) => (e) => { e.preventDefault(); e.currentTarget.classList.toggle('over', on) }
    return h('div', { class: 'pad write' }, h('label', { class: 'set portpick' }, h('span', { class: 'unit' }, t('import.port')), h('select', { class: 'sel', id: 'import-port', onchange: (e) => { W.port = e.target.value } }, options(all(), W.port))),
      !W.file && area(),
      h('div', { class: 'drop', ondragover: over(true), ondragleave: over(false), ondrop: (e) => { over(false)(e); takeFile(e.dataTransfer.files[0]) } }, pick, ic('file', 18), W.file ? [h('b', { class: 'cut' }, W.file.name), icon('x', `${t('do.delete')} ${W.file.name}`, () => { W.file = null; drawWin() })] : [h('span', {}, t('import.drop')), btn(t('import.file'), () => pick.click(), 'small')]),
      W.error && h('p', { class: 'bad', role: 'alert' }, t(W.error)), h('p', { class: 'hint' }, t('import.sent')))
  }
  function source() {
    const text = W.draft?.text || W.text
    if (!text) return h('div', { class: 'src' }, W.file?.name)
    const quote = W.look?.quote, i = quote ? text.indexOf(quote) : -1
    return h('div', { class: 'src', tabindex: '0', 'aria-label': t('import.paste') }, i < 0 ? text : [text.slice(0, i), h('mark', {}, quote), text.slice(i + quote.length)])
  }
  function look(r) { if (W.look === r) return; W.look = r; const n = byId('win-body').querySelector('.src'); n?.replaceWith(source()); byId('win-body').querySelector('.src mark')?.scrollIntoView({ block: 'center', behavior: 'instant' }); for (const x of byId('win-body').querySelectorAll('.rec')) x.classList.toggle('on', x.line === r) }
  function lineBox(p, r, i, kind) {
    const id = `${W.draft.ports.indexOf(p)}-${kind}-${i}`
    const when = (k, label) => { const n = h('input', { class: `in num ${k}`, id: `im-${id}-${k}`, value: r.texts[k], placeholder: 'YYYY-MM-DD HH:MM', 'aria-label': label, autocomplete: 'off', 'aria-invalid': r.bad === k ? 'true' : null, oninput: () => { r.texts[k] = n.value },
      onkeydown: (e) => { if (e.key === 'Enter') { e.preventDefault(); n.blur() } },
      onblur: () => { if (drawing) return; const v = n.value.trim() ? readAt(n.value, r.from ?? near(p.port)) : null; r.bad = n.value.trim() && !v ? k : false; if (v === (r[k] ?? null) && !r.bad) return; r[k] = v; if (v) { r.texts[k] = inField(v, k === 'to'); r.on = whole(r) } if (!v) r.on = false; settled().then(drawWin); preview() } }); return n }
    const ready = whole(r)
    const box = h('div', { class: `rec ${kind} ${r.doubt ? 'doubt' : ''} ${W.look === r ? 'on' : ''}`, onfocusin: () => look(r) },
      h('input', { type: 'checkbox', id: `im-${id}`, checked: r.on && ready, disabled: !ready, 'aria-label': kind === 'time' ? t(`times.${r.key}`) : r.why || nameOfKind(r.kind ?? 'pick'), onchange: (e) => { r.on = e.target.checked; look(r); preview() } }),
      kind === 'time' ? [h('span', { class: 'cut' }, t(`times.${r.key}`)), when('at', t(`times.${r.key}`))]
        : [h('select', { class: 'sel', id: `im-${id}-kind`, 'aria-label': t('kind.title'), 'aria-invalid': r.kind ? null : 'true', onchange: (e) => { r.kind = e.target.value; if (whole(r)) r.on = true; drawWin(); preview() } }, !r.kind && h('option', { value: '', disabled: true, selected: true }, t('kind.pick')), options(['stop', 'delay', 'work'].map((k) => [k, t(`kind.${k}`)]), r.kind)), when('from', t('time.from')), when('to', t('time.to')),
          h('input', { class: 'in why', id: `im-${id}-why`, value: r.why ?? '', maxlength: 300, placeholder: t('time.why'), 'aria-label': t('time.why'), oninput: (e) => { r.why = e.target.value }, onchange: preview })],
      (r.doubt || r.bad) && h('em', {}, r.bad ? t('error.date') : t(`doubt.${r.doubt}`)))
    box.line = r
    return box
  }
  function check() {
    const d = W.draft, empty = !d.ports.some((p) => p.times.length || p.records.length)
    return h('div', { class: 'sides' }, source(), h('div', { class: 'found' },
      d.unreadable ? warnBox(t('import.unreadable')) : empty ? warnBox(t('import.nothing')) : (d.failed || (d.by === 'rules' && !d.hand)) && warnBox(t(d.failed ? 'import.by_rules' : 'import.rules_done')),
      W.note && warnBox(t(W.note)), W.error && h('p', { class: 'bad', role: 'alert' }, t(W.error)),
      d.ports.map((p, n) => h('section', { 'data-key': `part${n}` }, h('header', { class: 'set' }, d.ports.length > 1 && h('b', { class: 'cut' }, p.name || `${t('port.list')} ${n + 1}`), h('select', { class: 'sel', id: `im-port-${n}`, 'aria-label': t('import.port'), onchange: (e) => { p.port = e.target.value; preview() } }, options([...all(), ['', t('import.skip')]], p.port))),
        p.times.length > 0 && h('h3', {}, t('import.times')), p.times.map((r, i) => lineBox(p, r, i, 'time')),
        h('h3', {}, t('import.records', { n: p.records.length })), p.records.map((r, i) => lineBox(p, r, i, 'work')),
        link(t('import.row_add'), () => { p.records.push(line({ kind: 'stop', from: null, to: null, why: '', quote: '', ok: false, doubt: null, src: 'hand' })); drawWin(); byId(`im-${n}-work-${p.records.length - 1}-from`)?.focus() }, { id: `row-add-${n}`, class: 'link addline' })))))
  }
  const check1 = () => { const n = count(); return [seg(t('import.title'), [['add', t('import.add'), { 'data-key': 'add' }], ['replace', t('import.replace'), { 'data-key': 'replace' }]], W.mode, (v) => { W.mode = v; W.seen = null; drawFoot(); preview() }),
    h('span', { class: 'sub num after' }, W.seen && [h('span', {}, t('import.after', { before: saidSum(W.seen.before), after: saidSum(W.seen.after) })), W.seen.skipped > 0 && h('span', {}, t('import.skipped', { n: W.seen.skipped })), W.mode === 'replace' && W.seen.lost > 0 && h('b', { class: 'dem' }, t('import.lost', { n: W.seen.lost }))]), h('span', { class: 'gap' }),
    btn(t('import.again'), () => { W.turn++; W.step = 'write'; W.error = W.note = null; drawWin() }, 'quiet', { id: 'import-again' }), btn([W.busy && spin(), t('import.apply', { n })], apply, 'main', { id: 'import-apply', disabled: !n || W.busy })].flat() }
  openWin({ id: 'import-win', title: t('import.title'), wide: true, dirty: () => !!W.text.trim() || !!W.file || !!W.draft, gone: () => { W.turn++; clearTimeout(timer) },
    body: () => (W.step === 'write' ? write() : W.step === 'read' ? h('div', { class: 'sides' }, source(), waiting1(t('import.reading'), () => { W.turn++; W.step = 'write'; drawWin() }, t('import.sent'))) : check()),
    foot: () => (W.step === 'write' ? foot(btn(t('import.by_hand'), () => { W.turn++; lay({ v: S.view.calc.v, by: 'rules', failed: false, unreadable: false, hand: true, text: W.text, ports: [{ name: '', port: W.port, times: TIMES.map((key) => ({ key, at: null, ok: false, quote: '', doubt: null })), records: [] }] }); drawWin() }, 'quiet', { id: 'import-hand' }), !W.file && btn(t('import.read_rules'), () => read(false), '', { id: 'import-rules' }), btn(t('import.read'), () => read(true), 'main', { id: 'import-read' })) : W.step === 'check' ? check1() : null) })
}
