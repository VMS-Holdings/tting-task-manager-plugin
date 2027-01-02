// One record drawn on A4 pages. The system's own fonts write every language, so the PDF only carries pictures.
async function paperPages(tx) {
  const W = 1240, HIGH = 1754, SIDE = 90, TOP = 90, BOTTOM = HIGH - 110, WIDE = W - SIDE * 2
  const FONT = '-apple-system, "Segoe UI", Roboto, "Apple SD Gothic Neo", "Malgun Gothic", "Hiragino Sans", "Yu Gothic", "PingFang SC", "Microsoft YaHei", "Noto Sans CJK KR", "Noto Sans CJK SC", "Noto Sans", sans-serif'
  // Paper is white whatever the theme of the app is.
  const probe = h('div', { 'data-theme': 'light', hidden: true })
  document.body.append(probe)
  const css = getComputedStyle(probe), hue = (name, or) => css.getPropertyValue(name).trim() || or
  const INK = hue('--ink', '#222'), INK2 = hue('--ink2', '#666'), LINE = hue('--line', '#ddd'), HEAD = hue('--head', '#f6f6f8'), TILE = hue('--photo', '#eee'), LOW = hue('--low', '#c00')
  const COLOR = tx.deleted_at ? INK2 : hue({ in: '--in', out: '--out', adjust: '--adj' }[tx.kind], INK)
  probe.remove()

  const canvas = h('canvas', { width: W, height: HIGH }), pen = canvas.getContext('2d')
  const font = (size, weight = 400) => { pen.font = `${weight} ${size}px ${FONT}` }
  function write(text, x, y, { size = 24, weight = 400, color = INK, right = false, strike = false } = {}) {
    font(size, weight)
    pen.fillStyle = color
    pen.textAlign = right ? 'right' : 'left'
    pen.fillText(text, x, y)
    if (strike) pen.fillRect(right ? x - pen.measureText(text).width : x, y - size * 0.34, pen.measureText(text).width, 2)
  }
  /** Breaks at spaces and between Chinese and Japanese letters; a word wider than the line breaks anywhere. */
  function wrap(text, width, size, weight = 400) {
    font(size, weight)
    const out = []
    for (const part of String(text).split('\n')) {
      let line = ''
      for (const word of part.match(/[\u3040-\u30ff\u3400-\u9fff\uff00-\uffef\u3000-\u303f]|\s+|[^\s\u3040-\u30ff\u3400-\u9fff\uff00-\uffef\u3000-\u303f]+/g) ?? []) {
        if (pen.measureText(line + word).width <= width) { line += word; continue }
        if (line.trim()) out.push(line.trimEnd())
        line = ''
        for (const c of word.trimStart()) { if (line && pen.measureText(line + c).width > width) { out.push(line); line = '' } line += c }
      }
      out.push(line.trimEnd())
    }
    return out
  }
  const rule = (y, color = LINE, thick = 1) => { pen.fillStyle = color; pen.fillRect(SIDE, y, WIDE, thick) }

  const pictures = new Map()
  async function picture(item) {
    const src = item.photo ?? ''
    if (pictures.has(src)) return
    pictures.set(src, null)
    const url = src.startsWith('art:') ? ART[src.slice(4)] && `data:image/svg+xml;charset=utf-8,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 48 48">${ART[src.slice(4)]}</svg>`)}` : src.startsWith('p:') ? await loadPhoto(src) : src.startsWith('data:image/') ? src : ''
    if (!url) return
    const img = new Image()
    await new Promise((done) => { img.onload = done; img.onerror = done; img.src = url })
    if (img.naturalWidth) pictures.set(src, img)
  }
  await Promise.all(tx.lines.map((l) => picture(l.item)))
  function drawPicture(item, x, y, side) {
    pen.save()
    pen.beginPath(); pen.roundRect(x, y, side, side, 9); pen.clip()
    pen.fillStyle = TILE; pen.fillRect(x, y, side, side)
    const img = pictures.get(item.photo ?? '')
    if (img) { const k = Math.max(side / img.naturalWidth, side / img.naturalHeight), w = img.naturalWidth * k, high = img.naturalHeight * k; pen.drawImage(img, x + (side - w) / 2, y + (side - high) / 2, w, high) } else {
      font(24, 600); pen.fillStyle = INK2; pen.textAlign = 'center'; pen.fillText([...item.name.trim()][0]?.toUpperCase() ?? '?', x + side / 2, y + side / 2 + 9)
    }
    pen.restore()
  }

  // ---------- pieces, top to bottom: { high, draw(y), row? } ----------
  const pieces = [], known = tx.lines.some((l) => l.after != null), total = kindSign(tx)
  const change = W - SIDE - 14, stock = W - SIDE - 210, nameX = SIDE + 78, nameWide = stock - 200 - nameX
  pieces.push({ high: 78, draw: (y) => { write(t(`history.detail_${tx.kind}`), SIDE, y + 42, { size: 42, weight: 600, color: COLOR }); if (tx.deleted_at) write(t('history.deleted'), W - SIDE, y + 40, { size: 26, weight: 600, color: LOW, right: true }); rule(y + 64, COLOR, 4) } })
  const LABEL = 210
  const fact = (name, value, strike = false) => {
    const names = wrap(name, LABEL - 20, 24), lines = wrap(value, WIDE - LABEL, 24)
    pieces.push({ high: Math.max(names.length, lines.length) * 34 + 6, draw: (y) => { names.forEach((s, i) => write(s, SIDE, y + 28 + i * 34, { color: INK2 })); lines.forEach((s, i) => write(s, SIDE + LABEL, y + 28 + i * 34, { strike })) } })
  }
  fact(t('field.date'), stamp(tx.at))
  if (tx.updated_at && tx.latest > 1 && !tx.deleted_at) fact(t('history.updated'), stamp(tx.updated_at))
  if (tx.partner) fact(t('field.partner'), tx.partner.name, tx.partner.gone)
  if (tx.deleted_at && tx.reason) fact(t('history.deleted'), tx.reason)
  pieces.push({ high: 26, draw: () => {} })
  const headLines = [wrap(t(known ? 'list.stock_label' : 'field.qty'), 190, 22), wrap(t('history.change'), 180, 22)]
  const headHigh = Math.max(headLines[0].length, headLines[1].length) * 28 + 24
  const header = { high: headHigh, draw: (y) => {
    pen.fillStyle = HEAD; pen.fillRect(SIDE, y, WIDE, headHigh)
    write(t('field.item'), SIDE + 14, y + 34, { size: 22, color: INK2 })
    headLines[0].forEach((s, i) => write(s, stock, y + 34 + i * 28, { size: 22, color: INK2, right: true }))
    headLines[1].forEach((s, i) => write(s, change, y + 34 + i * 28, { size: 22, color: INK2, right: true }))
    rule(y + headHigh - 1)
  } }
  pieces.push(header)
  const num = (n) => amount(n).replace('-', '−')
  for (const l of tx.lines) {
    const name = wrap(l.item.name, nameWide, 25, 500), line = l.item.line ? wrap(l.item.line, nameWide, 20) : []
    const text = name.length * 33 + line.length * 27, high = Math.max(56, text) + 24, delta = lineDelta(tx, l)
    pieces.push({ high, row: true, draw: (y) => {
      drawPicture(l.item, SIDE + 6, y + (high - 56) / 2, 56)
      let at = y + (high - text) / 2
      for (const s of name) { write(s, nameX, at + 25, { size: 25, weight: 500, strike: l.item.gone, color: l.item.gone ? INK2 : INK }); at += 33 }
      for (const s of line) { write(s, nameX, at + 20, { size: 20, color: INK2 }); at += 27 }
      write(l.after == null ? num(l.qty) : `${num(l.before)} → ${num(l.after)}`, stock, y + high / 2 + 9, { size: 25, right: true })
      if (delta != null) write(signed(delta), change, y + high / 2 + 9, { size: 26, weight: 700, color: COLOR, right: true })
      rule(y + high - 1)
    } })
  }
  pieces.push({ high: 70, draw: (y) => { write(t('sheet.items', { n: tx.lines.length }), SIDE + 14, y + 44, { size: 25, weight: 500 }); if (total != null) write(signed(total), change, y + 45, { size: 30, weight: 700, color: COLOR, right: true }) } })
  const words = (title, lines) => {
    pieces.push({ high: 58, tied: true, draw: (y) => { rule(y + 6); write(title, SIDE, y + 46, { size: 22, color: INK2 }) } })
    for (const s of lines) pieces.push({ high: 36, draw: (y) => write(s, SIDE, y + 28) })
  }
  if (tx.memo) words(t('field.memo'), wrap(tx.memo, WIDE, 24))
  if (tx.files.length) words(t('field.files'), tx.files.flatMap((f) => wrap(f.name, WIDE, 24)))

  // ---------- pages ----------
  const pages = [[]]
  let y = TOP
  pieces.forEach((p, i) => {
    const need = p === header || p.tied ? p.high + (pieces[i + 1]?.high ?? 0) : p.high
    if (y + need > BOTTOM) {
      pages.push([]); y = TOP
      if (p.row) { pages.at(-1).push([header, y]); y += header.high }
    }
    pages.at(-1).push([p, y])
    y += p.high
  })
  const out = []
  for (const [n, page] of pages.entries()) {
    pen.fillStyle = '#fff'
    pen.fillRect(0, 0, W, HIGH)
    for (const [p, at] of page) p.draw(at)
    font(20); pen.fillStyle = INK2; pen.textAlign = 'center'
    pen.fillText(t('history.page', { n: n + 1, all: pages.length }), W / 2, HIGH - 56)
    out.push(canvas.toDataURL('image/jpeg', 0.9).split(',')[1])
    await new Promise((r) => setTimeout(r))
  }
  return out
}
