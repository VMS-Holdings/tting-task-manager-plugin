// Filling a report from a text, a picture or a PDF. The reading belongs to the report (`REP.reading`) and goes on while its window is closed.
// { stage: 'write' | 'work' | 'check', text, file, job, failed } and from the server { by, photo, source, rows }.
let readWindow = null

function openRead() {
  const s = REP
  holdRows(s)
  s.reading ??= { stage: 'write', text: '', file: null }
  readWindow = openDialog(() => {
    const m = s.reading
    return { title: t('read.title'), ...(m.stage === 'write' ? askText(s) : m.stage === 'work' ? working(s) : results(s)) }
  }, { cls: 'read', onclose: () => { readWindow = null; if (s.reading?.stage === 'write') s.reading = null; paint() } })
}
const readAgain = () => { readWindow?.again(); paint() }

// ---------- what to read ----------
function takeFile(s, file) {
  if (!file) return
  if (!isFile(file)) return sayError(new Error('error.file_kind'))
  Object.assign(s.reading, { file, failed: null })
  readAgain()
}
function askText(s) {
  const m = s.reading
  const pick = h('input', { type: 'file', hidden: true, accept: FILE_TYPES, 'aria-label': t('read.choose'), onchange: (e) => takeFile(s, e.target.files[0]) })
  const ready = m.file || m.text.trim()
  const over = (on) => (e) => { if (hasFiles(e)) { e.preventDefault(); e.currentTarget.classList.toggle('over', on) } }
  return {
    body: h('div', { class: 'ask', ondragover: over(true), ondragleave: over(false), ondrop: (e) => { over(false)(e); if (hasFiles(e)) takeFile(s, e.dataTransfer.files[0]) } },
      m.file ? h('div', { class: 'file picked' }, h('span', { class: 'open' }, svg('file'), h('span', {}, m.file.name), h('small', {}, sizeText(m.file.size))), icoBtn('x', t('report.remove_file', { name: m.file.name }), () => { m.file = null; readAgain(); byId('read-text')?.focus() }))
        : h('textarea', { id: 'read-text', class: 'f', rows: 12, 'aria-label': t('read.paste'), placeholder: t('read.paste'), value: m.text, spellcheck: 'false',
          oninput: (e) => { m.text = e.target.value; m.failed = null; byId('read-go').disabled = !m.text.trim() },
          onpaste: (e) => { const f = [...e.clipboardData.files][0]; if (f) { e.preventDefault(); takeFile(s, f) } },
          onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && m.text.trim()) { e.preventDefault(); readNow(s) } } }),
      m.failed && h('div', { class: 'why stop', role: 'alert' }, h('p', {}, m.failed), m.file && btn(t('read.by_hand'), () => byHand(s), { cls: 'small', id: 'read-by-hand' })),
      h('div', { class: 'row' }, pick, btn(t('read.choose'), () => pick.click(), { icon: 'file' }), !m.file && s.r.ship.sample !== false && NOW.state.sample && btn(t('read.example'), async () => { try { m.text = (await call('sample.text', { ship: s.args.ship })).text; m.failed = null; readAgain() } catch (e) { sayError(e) } }, { cls: 'bare', id: 'read-example' }))),
    foot: [h('small', { class: 'left' }, t('read.sent_to_ai')), btn(t('read.go'), () => readNow(s), { cls: 'main', id: 'read-go', disabled: !ready })],
  }
}
/** The picture stays beside the fields, and the person types. */
function byHand(s) {
  const { file } = s.reading
  s.reading = null
  readWindow?.close()
  openPane({ name: file.name, mime: file.type, url: URL.createObjectURL(file) })
}

// ---------- reading ----------
const stopReading = (s) => { call('job.cancel', { job: s.reading.job }).catch(() => {}); Object.assign(s.reading, { stage: 'write', job: null }) }
const working = (s) => ({
  body: h('div', { class: 'working' }, wait(t(s.reading.file ? 'read.reading_photo' : 'read.reading'), () => { stopReading(s); readAgain() })),
})
async function readNow(s) {
  const m = s.reading
  const job = newJob()
  Object.assign(m, { stage: 'work', job, failed: null })
  readAgain()
  const mine = () => s.reading === m && m.job === job
  try {
    for (const key of [...s.typed.keys()]) settle(key)
    await flush(s)
    const from = m.file ? { token: await upload(m.file, 10 * 1024 * 1024, 'error.too_big') } : { text: m.text }
    if (!mine()) return
    const out = await call('text.read', { id: s.r.id, ship: s.args.ship, kind: s.kind, ...from, job })
    if (!mine()) return
    if (out.rows.length) { Object.assign(m, out, { stage: 'check', job: null }); holdRows(s) }
    else Object.assign(m, { stage: 'write', job: null, failed: t('read.nothing') })
  } catch (e) {
    if (!mine()) return
    Object.assign(m, { stage: 'write', job: null, failed: errorText(e) })
  }
  if (REP !== s) return
  if (m.failed && !readWindow) openRead()
  readAgain()
}
/** Holds the rows against the report as it stands now. A value that has come since is not taken away without a tick. True: there was one. */
function holdRows(s) {
  let moved = false
  if (REP !== s || s.reading?.stage !== 'check') return moved
  for (const r of s.reading.rows) {
    const now = known(r.key)
    const free = isEmpty(now) || isAuto(r.key)
    const other = isEmpty(now) || isEmpty(r.now) ? isEmpty(now) !== isEmpty(r.now) : !same(r.key, now, r.now)
    r.now = now
    if (!other || free || !r.on) continue
    r.on = false
    moved = true
  }
  return moved
}
/** The line over the report while its text is read, or waits to be looked at. */
function readingLine() {
  const m = REP.reading
  if (!m || readWindow || m.stage === 'write') return null
  if (m.stage === 'work') return h('div', { class: 'strip-line' }, wait(t(m.file ? 'read.reading_photo' : 'read.reading'), () => { stopReading(REP); REP.reading = null; paint() }))
  return h('div', { class: 'strip-line' }, svg('text'), h('span', {}, t('read.ready')), btn(t('read.save', { n: chosen(m).length }), openRead, { cls: 'mini' }), icoBtn('x', t('c.close'), () => { REP.reading = null; paint() }))
}

// ---------- what was read ----------
/** The box over a list of boxes: half ticked when some of them are. */
function tickAll(n, of, props) {
  const box = h('input', { type: 'checkbox', checked: of > 0 && n === of, ...props })
  box.indeterminate = n > 0 && n < of
  return box
}
const chosen = (m) => m.rows.filter((r) => r.on)
/** The text with the words a value was read from in a mark. A press on one goes to its row. */
function withMarks(m) {
  const spots = []
  m.rows.forEach((r, i) => {
    if (!r.quote) return
    let at = m.source.indexOf(r.quote)
    // Two values can stand in the same words, such as 「ME 27.1 GE 2.4」 twice in a log.
    while (at >= 0 && spots.some((x) => at < x.end && at + r.quote.length > x.at && x.quote !== r.quote)) at = m.source.indexOf(r.quote, at + 1)
    if (at >= 0 && !spots.some((x) => at < x.end && at + r.quote.length > x.at)) spots.push({ at, end: at + r.quote.length, quote: r.quote, i })
  })
  spots.sort((a, b) => a.at - b.at)
  const out = []
  let at = 0
  for (const x of spots) {
    out.push(m.source.slice(at, x.at), h('mark', { 'data-row': x.i }, m.source.slice(x.at, x.end)))
    at = x.end
  }
  return [...out, m.source.slice(at)]
}
/** The words of the row the person is at stand out, and come into view. */
function pointTo(m, i) {
  const { quote } = m.rows[i]
  for (const el of byId('read-source')?.querySelectorAll('mark') ?? []) {
    const on = !!quote && m.rows[el.dataset.row].quote === quote
    el.classList.toggle('on', on)
    if (on) { const pane = byId('read-source'); pane.scrollTop = el.offsetTop - pane.offsetTop - pane.clientHeight / 2 }
  }
}
function foundInput(r) {
  const f = fieldOf(r.key)
  const props = { 'aria-label': `${r.label} ${t('read.found')}`, 'aria-invalid': r.bad ? true : null }
  const set = (to) => { r.to = to; r.on = true; r.bad = null }
  const tick = (e) => { const box = e.target.closest('tr').querySelector('[type=checkbox]'); box.checked = true; byId('read-save').textContent = t('read.save', { n: chosen(REP.reading).length }); byId('read-save').disabled = false }
  if (f?.type === 'anchorages') return h('span', { class: 'plain' }, showValue(r.key, r.to, []))
  if (f?.type === 'pick' || f?.type === 'yes') return h('select', { class: 'f', ...props, onchange: (e) => { set(e.target.value); tick(e) } }, (f.type === 'yes' ? ['yes', ''] : f.options).map((v) => h('option', { value: v, selected: v === r.to }, v ? optionText(v) : t('c.none'))))
  const text = r.typed ?? (f?.type === 'num' ? bare(r.key, r.to) : f?.type === 'port' ? portText(r.to) : r.to)
  return h('input', { class: `f ${f?.type === 'num' ? 'right' : ''}`.trim(), type: 'text', ...props, value: text, oninput: (e) => {
    const v = e.target.value
    if (v === (r.typed ?? text)) return
    r.typed = v
    set(f?.type === 'num' ? plainNum(v) : f?.type === 'port' ? (v.trim() ? { code: null, name: v.trim() } : null) : v.trim())
    tick(e)
  } })
}
function results(s) {
  const m = s.reading
  const n = chosen(m).length
  const picture = m.photo && m.file && (m.url ??= URL.createObjectURL(m.file))
  const list = h('table', { class: 'found-rows' },
    h('thead', {}, h('tr', {}, h('td', {}, tickAll(n, m.rows.length, { 'aria-label': t('c.all'), onchange: (e) => { for (const r of m.rows) r.on = e.target.checked; readAgain() } })), ['field', 'now', 'found'].map((k) => h('th', { scope: 'col' }, t(`read.${k}`))))),
    h('tbody', {}, m.rows.map((r, i) => {
      const now = pretty(r.key, r.now)
      return h('tr', { 'data-id': r.key, class: r.on ? 'on' : '', onfocusin: () => pointTo(m, i), onmouseenter: () => pointTo(m, i) },
        h('td', {}, h('input', { type: 'checkbox', id: `read-on-${i}`, checked: r.on, onchange: (e) => { r.on = e.target.checked; readAgain() } })),
        h('th', { scope: 'row' }, h('label', { for: `read-on-${i}` }, r.label ?? labelOf(r.key)), r.note && h('small', { class: 'look' }, svg('look', 12), t(`read.${r.note}`))),
        h('td', { class: 'was' }, now || t('c.none'), now && REP?.r.auto.includes(r.key) && h('small', {}, t('c.auto'))),
        h('td', {}, foundInput(r)))
    })))
  return {
    body: [
      m.by === 'rules' && h('div', { class: 'lookline' }, t('read.by_rules')),
      h('div', { class: 'check-both' },
        picture ? h('div', { class: 'origin photo', id: 'read-source', tabindex: '0', 'aria-label': t('read.source') }, m.file.type === 'application/pdf' ? h('iframe', { src: picture, title: m.file.name }) : h('img', { src: picture, alt: m.file.name }))
          : h('div', { class: 'origin', id: 'read-source', tabindex: '0', role: 'region', 'aria-label': t('read.source'), onclick: (e) => { const i = e.target.dataset?.row; if (i != null) byId(`read-on-${i}`)?.focus() } }, withMarks(m)),
        h('div', { class: 'found-box' }, list)),
    ],
    foot: [btn(t('c.back'), () => { m.stage = 'write'; readAgain() }, { cls: 'bare left', icon: 'back' }), btn(t('read.save', { n }), () => putIn(s), { cls: 'main', id: 'read-save', disabled: !n })],
  }
}
async function putIn(s) {
  const m = s.reading
  if (holdRows(s)) return readAgain()
  const rows = chosen(m).map(({ key, to }) => ({ key, to: to ?? (fieldOf(key).type === 'port' ? null : '') }))
  s.reading = null
  if (m.url) URL.revokeObjectURL(m.url)
  // Back to the report, not to the button that opened this.
  readWindow?.close()
  await fill(rows)
  const stop = REP?.r.checks.find((c) => c.level === 'stop' && c.key)
  if (stop) goTo(stop.key, stop.group)
}
