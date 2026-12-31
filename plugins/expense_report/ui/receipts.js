// Receipts: giving pictures to be read, the ones that need an answer, looking at one closely, and the drawn ones of the sample.
const receiptOk = (f) => /\.(jpe?g|png|webp|pdf)$/i.test(f.name)
/** The person is told once that the pictures go to the AI. */
async function mayRead() {
  if (S.ai_notice) return true
  if (!(await confirmAsk(t('read.notice'), t('read.notice_body'), t('read.notice_do')))) return false
  await call('ai_notice.seen').catch(console.error)
  S.ai_notice = true
  return true
}
async function readReceipts(files) {
  const good = files.filter(receiptOk)
  if (!good.length) return say(t('error.file_type'), { error: true })
  if (good.length > 20) return say(t('error.file_many'), { error: true })
  if (good.some((f) => f.size > 10 * 1024 * 1024)) return say(t('error.file_big'), { error: true })
  if (!(await mayRead())) return
  const out = await run(() => call('receipt.add', { files: good.map(({ name, b64, path }) => (path ? { name, path } : { name, b64 })) }))
  if (out && good.length < files.length) say(t('read.left_out', { n: files.length - good.length }), { error: true })
}
const jobName = (j) => (j.name === 'sample' ? t('read.sample_file') : j.name)
const jobShop = (j) => [j.shop, j.amount ? money(j.amount, j.currency || baseCurrency()) : ''].filter(Boolean).join(' ')
function writeJob(id) {
  const job = S.jobs.find((j) => j.id === id)
  if (job) openExpense(null, [], { job })
}

function openReceipts(files) {
  const up = windows.find((w) => w.id === 'window-receipts')
  if (up) { if (files?.length) readReceipts(files); return }
  const drop = (job) => run(() => call('receipt.drop', { job }))
  const row = (j) => {
    const sub = j.state === 'reading' ? t('read.wait') : j.state === 'failed' ? t(j.error || 'error.ai') : jobShop(j)
    const acts = {
      reading: [h('span', { class: 'job-wait' }, spin(), t('read.reading')), link(t('act.cancel'), () => drop(j.id))],
      matched: [tag(t('read.matched'), 'good'), j.expense != null && link(t('act.open'), () => openExpense(j.expense))],
      made: [tag(t('read.made'), 'ai'), j.expense != null && link(t('act.open'), () => openExpense(j.expense))],
      ask: [tag(t('read.ask'), 'odd'), btn(t('read.look'), () => openAsk(j.id), 'small line')],
      failed: [tag(t('read.failed'), 'bad'), link(t('read.again'), () => run(() => call('receipt.again', { job: j.id }))), link(t('read.write'), () => writeJob(j.id))],
    }[j.state]
    return h('div', { class: 'job', 'data-job': j.id, 'data-id': `job-${j.id}` }, h('button', { type: 'button', class: 'thumb-button', 'aria-label': t('viewer.open'), onclick: () => openViewer([j.file], 0) }, receiptThumb(j.file)), h('span', { class: 'shop' }, h('b', { title: jobName(j) }, jobName(j)), h('small', {}, h('span', { class: 'cut', title: sub }, sub))), h('span', { class: 'job-acts' }, acts, j.state !== 'reading' && icoBtn('x', t('read.drop'), () => drop(j.id))))
  }
  const w = openWindow({ id: 'window-receipts', width: 520, draw: () => ({
    title: t('read.title'),
    body: [h('div', { class: 'drop low' }, svg('scan', 26), h('span', {}, t('read.drop_here')), h('div', { class: 'row' }, fileButton(t('act.pick_file'), RECEIPT_TYPES, readReceipts, { many: true, id: 'pick-receipts' }), S.sample && btn([svg('spark', 14), t('read.sample')], async () => { if (await mayRead()) run(() => call('receipt.sample', drawnSample())) }, 'ai', { id: 'try-receipt' })), h('span', { class: 'hint' }, t('read.kinds'))),
      S.jobs.length > 0 && h('div', { class: 'jobs', 'aria-live': 'polite' }, S.jobs.map(row)),
      S.jobs.some((j) => j.state === 'reading') && h('p', { class: 'hint', style: 'margin-top:10px' }, t('read.goes_on'))],
  }) })
  w.saved = w.draw
  w.files = readReceipts
  if (files?.length) readReceipts(files)
}

/** A receipt that may belong to one of several: the picture beside what it could be. */
function openAsk(id) {
  const job = () => S.jobs.find((j) => j.id === id)
  let at = 0
  const answer = async (args) => {
    const out = await run(() => call('receipt.answer', { job: id, ...args }))
    if (!out) return
    w.close()
    say(t(args.make ? 'read.made_done' : 'read.matched_done'), { act: out.expense != null && [t('act.open'), () => openExpense(out.expense)] })
  }
  const w = openWindow({ id: 'window-ask', width: 760, draw: () => {
    const j = job()
    if (!j) return { title: t('read.ask_title'), body: h('p', {}, t('error.gone')) }
    const row = (c, n) => {
      const x = c.line != null ? lineOf(c.line) : expenseOf(c.expense)
      if (!x) return null
      const sum = x.left_total ?? x.amount
      return h('label', { class: 'candidate' + (n === at ? ' on' : '') }, h('input', { type: 'radio', name: 'candidate', id: `candidate-${n}`, checked: n === at, onclick: () => { at = n; w.draw() } }), h('span', { class: 'shop' }, h('small', {}, t(c.line != null ? 'read.from_card' : 'read.from_expense'), ' ', x.last4), h('b', {}, x.shop), h('small', { class: 'why-line' }, c.why)), h('span', { class: 'r' }, h('span', { class: 'money' }, money(sum, x.currency)), h('small', { class: 'hint num' }, `${shortDay(x.date)} ${x.time}`)))
    }
    const c = j.candidates[at]
    return {
      title: t('read.ask_title'),
      body: h('div', { class: 'askpair' }, h('div', { class: 'photo-box' }, bigPicture(j.file, () => openViewer([j.file], 0))), h('div', { class: 'candidates' }, h('p', {}, h('span', { class: 'hint' }, t('read.on_receipt')), h('br'), h('b', {}, jobShop(j)), ' ', h('span', { class: 'hint num' }, shortDay(j.date))), j.candidates.map(row))),
      foot: [h('span', { class: 'gap' }), btn(t('read.as_new'), () => answer({ make: true }), '', { id: 'ask-new' }), btn(t('read.this_one'), () => answer(c.line != null ? { line: c.line } : { expense: c.expense }), 'fill', { id: 'ask-this', disabled: !c })],
    }
  } })
  w.saved = () => (job()?.state === 'ask' ? w.draw() : w.close())
}

// ---------- looking closely ----------
function openViewer(files, at = 0) {
  let zoom = 1, turned = 0, file = null
  const show = async () => {
    zoom = 1; turned = 0; file = null
    w?.draw()
    const mine = files[at]
    const got = await fileOf(mine).catch(() => ({ gone: true }))
    if (mine !== files[at]) return
    file = got
    w.draw()
  }
  const step = (n) => { if (files[at + n] != null) { at += n; show() } }
  const scale = (k) => { zoom = Math.min(6, Math.max(.5, zoom * k)); fit() }
  const turn = () => { turned = (turned + 90) % 360; fit() }
  /** The picture is laid out at its turned size, so that all of it can be scrolled to. */
  const fit = () => {
    const box = byId('viewer-box'), img = box?.querySelector('img')
    if (!img?.naturalWidth) return
    const side = turned % 180 !== 0, [iw, ih] = side ? [img.naturalHeight, img.naturalWidth] : [img.naturalWidth, img.naturalHeight]
    const k = Math.min((box.clientWidth - 24) / iw, (box.clientHeight - 24) / ih) * zoom
    img.style.width = `${img.naturalWidth * k}px`
    img.style.height = `${img.naturalHeight * k}px`
    img.style.transform = `translate(-50%, -50%) rotate(${turned}deg)`
    Object.assign(img.parentNode.style, { width: `${iw * k}px`, height: `${ih * k}px` })
    byId('viewer-zoom').textContent = `${comma(Math.round(zoom * 100))}%`
  }
  const isImage = () => file?.type?.startsWith('image/')
  const w = openWindow({ id: 'window-viewer', width: 1400, closed: () => removeEventListener('resize', fit), draw: () => ({
    label: t('viewer.title'),
    title: file?.name ?? t('viewer.title'),
    side: [h('span', { class: 'gap' }), files.length > 1 && [h('span', { class: 'num hint' }, `${at + 1} / ${files.length}`), icoBtn('left', t('act.previous'), () => step(-1), { id: 'viewer-prev', disabled: at === 0 }), icoBtn('right', t('act.next'), () => step(1), { id: 'viewer-next', disabled: at === files.length - 1 })],
      isImage() && [icoBtn('out', t('viewer.smaller'), () => scale(1 / 1.3), { id: 'viewer-out' }), h('span', { class: 'num hint', id: 'viewer-zoom' }, '100%'), icoBtn('zoom', t('viewer.bigger'), () => scale(1.3), { id: 'viewer-in' }), icoBtn('turn', t('viewer.turn'), turn, { id: 'viewer-turn' })],
      file && !file.gone && icoBtn('save', t('viewer.save'), async () => { try { await saveFile((await call('file.save', { id: files[at] })).file, file.name) } catch (e) { sayError(e) } }, { id: 'viewer-save' })].flat(),
    body: h('div', { id: 'viewer-box', tabindex: 0, 'aria-label': t('viewer.title'), onwheel: (e) => { if (e.ctrlKey || e.metaKey) { e.preventDefault(); scale(e.deltaY < 0 ? 1.1 : 1 / 1.1) } }, onkeydown: (e) => { const act = { '+': () => scale(1.3), '=': () => scale(1.3), '-': () => scale(1 / 1.3), r: turn, ArrowRight: () => step(1), ArrowLeft: () => step(-1) }[e.key]; if (act && !e.metaKey && !e.ctrlKey) act() } },
      !file ? spin() : file.gone ? h('p', {}, t('viewer.gone')) : isImage() ? h('div', { class: 'sheet' }, h('img', { alt: file.name, src: `data:${file.type};base64,${file.b64}`, onload: fit, ondblclick: () => scale(zoom > 1 ? 1 / zoom : 2) })) : h('div', { class: 'paperfile' }, svg('pdf', 56), h('b', {}, file.name), h('p', {}, t('viewer.pdf')))),
  }) })
  addEventListener('resize', fit)
  byId('viewer-box').focus()
  show()
}

// ---------- drawn receipts ----------
/** A receipt on a canvas, as a JPEG. */
function drawReceipt({ shop, date, time, rows = [], total, vat }) {
  const W = 320, H = 310 + rows.length * 34, c = document.createElement('canvas')
  c.width = W * 2; c.height = H * 2
  const g = c.getContext('2d')
  const font = (size, weight = 400) => { g.font = `${weight} ${size}px -apple-system, "Apple SD Gothic Neo", "Hiragino Sans", "PingFang SC", sans-serif` }
  g.scale(2, 2)
  g.fillStyle = '#dfe2e7'; g.fillRect(0, 0, W, H)
  g.save()
  g.translate(12, 10)
  g.scale((W - 24) / 230, 1)
  g.shadowColor = 'rgb(0 0 0 / .2)'; g.shadowBlur = 10
  g.fillStyle = '#fdfdfb'; g.fill(new Path2D(paper(230, H - 20)))
  g.restore()
  g.fillStyle = '#26282d'
  const put2 = (a, b, y) => { g.textAlign = 'left'; g.fillText(a, 42, y, 140); g.textAlign = 'right'; g.fillText(b, W - 42, y, 110) }
  const rule = (y) => { g.strokeStyle = '#8e9199'; g.setLineDash([4, 4]); g.beginPath(); g.moveTo(42, y); g.lineTo(W - 42, y); g.stroke() }
  g.textAlign = 'center'
  font(14); g.fillText(t('sample.receipt'), W / 2, 52)
  font(25, 700); g.fillText(shop, W / 2, 86, W - 84)
  font(16); g.textAlign = 'left'; g.fillText([date && day(date), time].filter(Boolean).join('  '), 42, 124)
  rule(142)
  rows.forEach(([name, sum], n) => put2(name, sum, 172 + n * 34))
  const y = 172 + rows.length * 34
  rule(y - 14)
  font(21, 700); put2(t('sample.total'), total, y + 20)
  if (vat) { font(16); put2(t('sample.vat'), vat, y + 50) }
  return c.toDataURL('image/jpeg', .88).split(',')[1]
}
/** The receipt to try reading with, drawn from the card payment of the sample it belongs to. */
function drawnSample() {
  const l = S.lines.find((x) => x.sample && x.shop === t('sample.noodle'))
  if (!l) return {}
  const half = Math.round(l.total * 0.52)
  return { b64: drawReceipt({ shop: l.shop, date: l.date, time: l.time, rows: [[t('sample.item_a'), money(half, l.currency)], [t('sample.item_b'), money(l.total - half, l.currency)]], total: money(l.total, l.currency), vat: l.vat > 0 ? money(l.vat, l.currency) : '' }) }
}
const SAMPLE_RECEIPTS = [
  { key: 'cafe_b', day: 6, time: '14:20', amount: 35400, items: [['mark.coffee', 21000], ['mark.cake', 14400]] },
  { key: 'stationery', day: 16, time: '', amount: 23100, items: [['mark.pens', 23100]] },
  { key: 'lunch', day: 11, time: '12:31', amount: 14000, items: [['sample.item_a', 6500], ['sample.item_b', 7500]] },
]
/** Brings the sample in with drawn receipts. Only the server knows the public holidays its days are moved off and its amounts in other
 *  currencies, so when the expenses differ from what was drawn it is brought in once more with receipts drawn from them. */
async function loadSample() {
  const month = movedDay(S.today, 0, -1).slice(0, 7)
  const workday = (n) => { let date = `${month}-${String(n).padStart(2, '0')}`; while ([0, 6].includes(asDate(date).getUTCDay())) date = movedDay(date, 1, 0); return date }
  const guess = SAMPLE_RECEIPTS.map((r) => ({ date: workday(r.day), amount: r.amount, vat: Math.round(r.amount / 11) }))
  const draw3 = (values) => values.map((v, n) => {
    const r = SAMPLE_RECEIPTS[n]
    return { key: r.key, b64: drawReceipt({ shop: t(`sample.${r.key}`), date: v.date, time: r.time, rows: r.items.map(([k, sum]) => [t(k), money(Math.round((sum * v.amount) / r.amount))]), total: money(v.amount), vat: v.vat > 0 ? money(v.vat) : '' }) }
  })
  await run(async () => {
    await call('sample.load', { pictures: draw3(guess) })
    const { expenses } = await call('state')
    const real = SAMPLE_RECEIPTS.map((r) => expenses.find((e) => e.sample && e.receipts.length && e.shop === t(`sample.${r.key}`)))
    if (real.some((e) => !e) || real.every((e, n) => ['date', 'amount', 'vat'].every((k) => e[k] === guess[n][k]))) return
    await call('sample.clear')
    await call('sample.load', { pictures: draw3(real) })
  })
}
