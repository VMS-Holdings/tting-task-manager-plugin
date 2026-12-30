// The finished report: on the screen, and as a picture to hand over.
const { openPaper, drawPaper, paperImages } = (() => {
  const PARTS = [['present', 'here'], ['early', 'early'], ['absent', 'absent']]
  const LISTED = 5
  /** Colors of the light theme in style.css. The picture has them whatever theme the app is in. */
  const INK = {
    page: '#eceff5', card: '#ffffff', soft: '#f4f6fa', edge: '#dfe3eb', edge2: '#eceff4', text: '#1f242c', text2: '#4a5260', text3: '#667080',
    brand: '#0f7b6c', 'brand-ink': '#0b6a5d', average: '#aeb6c2', 'average-ink': '#667080',
    here: '#2e9e6b', 'here-ink': '#1c734b', 'here-soft': '#e2f4ea', early: '#4c7de0', 'early-ink': '#2f60c4', 'early-soft': '#e6edfc', absent: '#e0603f', 'absent-ink': '#b33d1d', 'absent-soft': '#fce9e3',
    'late-ink': '#8a5704', 'makeup-ink': '#6448b5', k1: '#4452c4', k2: '#0b6a5d', k3: '#8a5704', k4: '#a33a72', k5: '#5a6472',
  }
  const periodText = (p) => `${dots(p.start)} ~ ${dots(p.end)}`
  const tableDay = (day) => `${dots(day)} (${weekday(day)})`
  const allMarks = (marks) => PARTS.reduce((sum, [state]) => sum + marks[state], 0)
  const barsOf = (scores) => scores.exams.filter((e) => e.graded && e.score != null).map((e) => {
    const average = scores.average ? e.average : null
    return { day: dots(e.day).slice(5), score: e.score, average, full: e.full, scoreText: score(e.score), averageText: average == null ? '' : score(average) }
  })
  const lateText = (marks) => marks.late + marks.makeup > 0 && t('paper.late_makeup', { late: marks.late, makeup: marks.makeup })
  /** What is saved keeps no character a file name cannot have. */
  const pictureName = (paper) => [paper.name, paper.student].filter(Boolean).join('_').replace(/[\\/:*?"<>|\x00-\x1f]/g, '_')

  // ---------- on the screen ----------
  function paperCard(title, body, { legend = null, act = null, onact, actId } = {}) {
    return h('section', { class: 'card part' }, h('header', {}, h('h2', {}, title), legend, h('span', { class: 'gap' }), act && link(act, onact, { id: actId })), body)
  }
  const legendOf = (color, name, value) => h('span', { class: 'legend' }, h('i', { style: `background:var(--${color})` }), h('span', { class: 'cut' }, name), value != null && h('b', { class: 'num' }, comma(value)))

  function drawRing(marks) {
    const ring = h('div')
    ring.innerHTML = ringSvg(PARTS.map(([state, color]) => [marks[state], `var(--${color})`]), { size: 140, label: t('paper.ring', marks) })
    return [ring, h('div', { class: 'totals' }, PARTS.map(([state, color]) => legendOf(color, t(`mark.${state}`), marks[state])))]
  }
  function drawDays(marks) {
    const cell = (d, state, color) => h('td', {}, d.state !== state ? null : d.tag
      ? h('span', { class: `t-${LOOK[d.tag]}` }, t(`mark.${d.tag}`))
      : h('span', { class: `dot ${color}`, role: 'img', 'aria-label': t(`mark.${state}`) }))
    return [
      h('div', { class: 'three' }, PARTS.map(([state, color]) => h('div', { class: `stat ${color}` }, t(`mark.${state}`), h('b', { class: 'num' }, comma(marks[state])), state === 'present' && lateText(marks) && h('span', {}, lateText(marks))))),
      h('table', { class: 'days' }, h('thead', {}, h('tr', {}, h('th', {}, t('paper.day')), PARTS.map(([state]) => h('th', {}, t(`mark.${state}`))))),
        h('tbody', {}, marks.days.map((d) => h('tr', {}, h('td', { class: 'num' }, tableDay(d.day)), PARTS.map(([state, color]) => cell(d, state, color)))))),
    ]
  }
  function drawMarks(paper, view, again) {
    const { marks } = paper
    if (!allMarks(marks)) return paperCard(t('paper.marks'), h('p', { class: 'hint' }, t('paper.no_marks')))
    const list = view.marks === 'list'
    return paperCard(t('paper.marks'), list ? drawDays(marks) : drawRing(marks), {
      act: t(list ? 'paper.to_graph' : 'paper.to_list'), actId: 'paper-marks', onact: () => { view.marks = list ? 'graph' : 'list'; again() },
    })
  }
  function examLine(e, average) {
    return h('div', { class: 'exam' }, h('span', { class: `kind k-${e.kind}` }, t(`kind.short.${e.kind}`)),
      h('div', { class: 'gap' }, h('div', { class: 'cut' }, e.name), h('div', { class: 'hint num' }, dots(e.day))),
      e.graded && e.score != null && h('div', { class: 'mark num' }, h('div', {}, h('b', {}, score(e.score)), ' ', h('span', { class: 'hint' }, t('paper.out_of', { full: inUnit(e.full, e.unit) }))),
        average && e.average != null && h('div', { class: 'hint' }, t('paper.average_is', { n: inUnit(e.average, e.unit) }))))
  }
  function drawScores(paper, view, again) {
    const { scores } = paper, title = t('paper.scores')
    if (!scores.exams.length) return paperCard(title, h('p', { class: 'hint' }, t('paper.no_scores')))
    const bars = barsOf(scores), list = view.scores === 'list' || !bars.length
    const shown = view.all ? scores.exams : scores.exams.slice(0, view.shown ?? LISTED)
    let body
    if (list) body = h('div', {}, shown.map((e) => examLine(e, scores.average)), shown.length < scores.exams.length && h('div', { class: 'more' }, btn(t('paper.more'), () => { view.shown = shown.length + LISTED; again() }, 'small', { id: 'paper-more' })))
    else {
      body = h('div', { class: 'bars', tabindex: '0', role: 'group', 'aria-label': title })
      body.innerHTML = barsSvg(bars)
      body.firstChild.setAttribute('aria-label', bars.map((b) => [b.day, b.scoreText, b.averageText && t('paper.average_is', { n: b.averageText })].filter(Boolean).join(' ')).join(t('common.comma')))
    }
    return paperCard(title, body, {
      legend: list ? null : [legendOf('here', paper.student), scores.average && legendOf('average', t('paper.average'))],
      act: bars.length ? t(list ? 'paper.to_graph' : 'paper.to_list') : null, actId: 'paper-scores', onact: () => { view.scores = list ? 'graph' : 'list'; view.shown = LISTED; again() },
    })
  }
  const saveAttached = once(async (file) => {
    await saveFile((await call('file.out', { id: file.id })).file)
  })
  /** `view` remembers which cards are lists: { marks, scores, shown }. */
  function drawPaper(paper, { light = false, view = {} } = {}) {
    /** A card that takes its own place again when it is switched. */
    const live = (draw) => {
      let node
      const again = () => {
        const had = document.activeElement?.id
        const next = draw(paper, view, again)
        node?.replaceWith(next)
        node = next
        if (had) (byId(had) ?? node.querySelector('button'))?.focus({ preventScroll: true })
      }
      again()
      return node
    }
    const words = (text) => h('p', { class: 'said-text' }, text)
    const sheet = h('div', { class: 'paper' },
      h('div', { class: 'title' }, h('span', { class: 'hint' }, t('paper.of', { student: paper.student, class: paper.class })), paper.name && h('h2', {}, paper.name), h('span', { class: 'hint num' }, periodText(paper))),
      paper.marks && live(drawMarks), paper.scores && live(drawScores),
      paperCard(t('paper.review'), [paper.opinion.trim() && words(paper.opinion), signLine(paper)]),
      paper.summary.trim() && paperCard(t('paper.summary'), words(paper.summary)),
      paper.files.length > 0 && paperCard(t('paper.files'), h('div', {}, paper.files.map((f) =>
        h('button', { class: 'attached', type: 'button', onclick: () => saveAttached(f) }, svg('clip'), h('span', { class: 'cut' }, f.name), h('span', { class: 'gap' }), h('span', { class: 'hint num' }, size(f.size)), svg('down'))))))
    if (light) {
      for (const [name, color] of Object.entries(INK)) sheet.style.setProperty(`--${name}`, color)
      sheet.style.color = INK.text
    }
    return sheet
  }
  function signLine(paper) {
    const face = h('span', { class: 'ico', 'aria-hidden': 'true' })
    face.innerHTML = faceSvg(paper.phrase, 24)
    return h('div', { class: 'sign' }, face, h('b', {}, t(`phrase.${paper.phrase}`)), h('span', { class: 'gap' }), h('span', { class: 'hint num' }, dots(paper.day)), paper.writer && h('span', { class: 'hint cut' }, paper.writer))
  }

  /** `getPaper` gives the Paper. `save` puts the button for the picture in; an example has none. */
  async function openPaper(getPaper, { save = false, saveName } = {}) {
    const view = {}
    let paper = null
    const saving = once(async () => {
      const words = keep.lastChild
      keep.disabled = true
      words.textContent = t('paper.saving')
      try {
        const name = saveName ?? pictureName(paper), blobs = await paperImages(paper, view)
        for (const [i, blob] of blobs.entries()) {
          const own = `${name}${blobs.length > 1 ? `_${i + 1}` : ''}.png`
          const { file } = await call('out.image', { id: (await upload(blob, own)).id, name: own })
          await saveFile(file)
        }
      } finally {
        keep.disabled = false
        words.textContent = t('paper.save')
        if (document.activeElement === document.body) keep.focus({ preventScroll: true })
      }
    })
    const keep = btn(t('paper.save'), saving, '', { id: 'paper-save', icon: 'down', disabled: true })
    const name = h('b', { class: 'cut' })
    const body = h('div', { class: 'scroll' }, h('div', { class: 'blank' }, spin(), t('common.loading')))
    const sheet = h('div', { class: 'sheet', id: 'paper', role: 'dialog', 'aria-modal': 'true', 'aria-label': t(save ? 'report.preview' : 'paper.example') },
      h('header', {}, icoBtn('x', t('common.close'), () => shut(), { id: 'paper-close' }), name, h('span', { class: 'gap' }), save && keep), body)
    const shut = cover(sheet, () => shut())
    try { paper = await getPaper() } catch (e) {
      shut()
      return sayError(e)
    }
    name.textContent = save ? paper.student : t('paper.example')
    if (save) sheet.setAttribute('aria-label', t('report.preview_of', { name: paper.student }))
    body.replaceChildren(drawPaper(paper, { view }))
    keep.disabled = false
  }

  // ---------- as a picture ----------
  const PIC = { wide: 420, scale: 2, tall: 4000, side: 16, pad: 16, gap: 16, bars: 5 }
  const INNER = PIC.wide - 2 * (PIC.side + PIC.pad)
  const LEFT = PIC.side + PIC.pad
  const RIGHT = PIC.wide - LEFT
  let pen = null

  function roundBox(x, y, w, tall, r, fill, line) {
    pen.beginPath()
    pen.moveTo(x + r, y)
    pen.arcTo(x + w, y, x + w, y + tall, r)
    pen.arcTo(x + w, y + tall, x, y + tall, r)
    pen.arcTo(x, y + tall, x, y, r)
    pen.arcTo(x, y, x + w, y, r)
    pen.closePath()
    if (fill) { pen.fillStyle = fill; pen.fill() }
    if (line) { pen.strokeStyle = line; pen.lineWidth = 1; pen.stroke() }
  }
  const setFont = (px, weight = 400) => { pen.font = `${weight} ${px}px ${getComputedStyle(document.body).fontFamily}` }
  const wideOf = (text) => pen.measureText(text).width
  function cutText(text, room) {
    if (wideOf(text) <= room) return text
    const letters = [...text]
    while (letters.length && wideOf(`${letters.join('')}…`) > room) letters.pop()
    return `${letters.join('').trimEnd()}…`
  }
  /** One line of text whose middle is at `y`. Gives how wide it came out. */
  function write(text, x, y, { px = 14, weight = 400, color = INK.text, align = 'left', room = Infinity } = {}) {
    setFont(px, weight)
    const shown = room === Infinity ? text : cutText(text, room)
    pen.fillStyle = color
    pen.textAlign = align
    pen.textBaseline = 'alphabetic'
    pen.fillText(shown, x, y + px * .355)
    return wideOf(shown)
  }
  // Chinese and Japanese may break after any letter, but a line does not begin with a closing mark.
  const PIECES = /\s+|[\u2e80-\u9fff\uf900-\ufaff\uff00-\uffef][、。，．！？」』）】〉》・ー…,.!?)\]]*|[^\s\u2e80-\u9fff\uf900-\ufaff\uff00-\uffef]+/gu
  function wrapText(text, room, px, weight = 400) {
    setFont(px, weight)
    const lines = []
    for (const piece of text.replace(/\r\n?/g, '\n').split('\n')) {
      let line = ''
      for (const word of piece.match(PIECES) ?? []) {
        if (wideOf(line + word.trimEnd()) <= room) { line += word; continue }
        if (line.trim()) lines.push(line.trimEnd())
        line = ''
        if (!word.trim()) continue
        if (wideOf(word) <= room) { line = word; continue }
        for (const letter of word) {
          if (line && wideOf(line + letter) > room) { lines.push(line); line = '' }
          line += letter
        }
      }
      lines.push(line.trimEnd())
    }
    return lines
  }
  const loadPicture = (source) => new Promise((resolve) => {
    const img = new Image()
    img.onload = () => resolve(img)
    img.onerror = () => resolve(null)
    img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(source)}`
  })

  /** A row is { h, draw(y) }, and `glue` keeps it on the same picture as the next one. A space between rows is a row too. */
  const space = (h) => ({ h, draw() {} })
  const lined = (text, px, high, look = {}) => wrapText(text, INNER, px, look.weight).map((line) => ({ h: high, draw: (y) => write(line, LEFT, y + high / 2, { px, ...look }) }))
  const headRow = (title, legend = []) => ({ h: 24, glue: true, draw(y) {
    let x = LEFT + write(title, LEFT, y + 12, { px: 16, weight: 700 }) + 10
    for (const [color, name] of legend) {
      roundBox(x, y + 6, 12, 12, 4, INK[color])
      x += 18 + write(name, x + 18, y + 12, { px: 12, color: INK.text2, room: 150 }) + 10
    }
  } })
  const rule = (y) => { pen.fillStyle = INK.edge2; pen.fillRect(LEFT, y, INNER, 1) }

  function ringRows(marks) {
    const sum = allMarks(marks), mid = PIC.wide / 2, third = INNER / 3
    return [{ h: 140, glue: true, draw(y) {
      let at = 0
      for (const [state, color] of PARTS) {
        if (!marks[state]) continue
        const next = at + (marks[state] / sum) * 2 * Math.PI
        pen.beginPath()
        pen.arc(mid, y + 70, 52.5, at, next)
        pen.lineWidth = 26.25
        pen.strokeStyle = INK[color]
        pen.stroke()
        at = next
      }
      write(comma(sum), mid, y + 70, { px: 17, weight: 700, align: 'center' })
    } }, { ...space(12), glue: true }, { h: 48, draw(y) {
      roundBox(LEFT, y, INNER, 48, 12, INK.soft)
      PARTS.forEach(([state, color], i) => {
        setFont(16, 700)
        const n = comma(marks[state]), nWide = wideOf(n)
        setFont(12)
        const name = cutText(t(`mark.${state}`), third - nWide - 40), x = LEFT + third * i + (third - (24 + wideOf(name) + nWide)) / 2
        if (i) { pen.fillStyle = INK.edge; pen.fillRect(LEFT + third * i, y + 12, 1, 24) }
        roundBox(x, y + 18, 12, 12, 4, INK[color])
        write(n, x + 24 + write(name, x + 18, y + 24, { px: 12, color: INK.text2 }), y + 24, { px: 16, weight: 700 })
      })
    } }]
  }
  function dayRows(marks) {
    const box = (INNER - 16) / 3, col = [LEFT + 10, ...PARTS.map((_, i) => LEFT + 150 + ((INNER - 150) / 3) * (i + .5))]
    const small = lateText(marks)
    return [{ h: 75, glue: true, draw(y) {
      PARTS.forEach(([state, color], i) => {
        const x = LEFT + (box + 8) * i, mid = x + box / 2, ink = INK[`${color}-ink`], up = state === 'present' && small ? 9 : 0
        roundBox(x, y, box, 75, 8, INK[`${color}-soft`])
        write(t(`mark.${state}`), mid, y + 27 - up, { px: 12, color: ink, align: 'center', room: box - 12 })
        write(comma(marks[state]), mid, y + 48 - up, { px: 16, weight: 700, color: ink, align: 'center' })
        if (up) write(small, mid, y + 60, { px: 11, color: ink, align: 'center', room: box - 8 })
      })
    } }, { ...space(12), glue: true }, { h: 28, glue: true, draw(y) {
      pen.fillStyle = INK.soft
      pen.fillRect(LEFT, y, INNER, 28)
      const names = [t('paper.day'), ...PARTS.map(([state]) => t(`mark.${state}`))]
      names.forEach((name, i) => write(name, col[i], y + 14, { px: 12, weight: 600, color: INK.text3, align: i ? 'center' : 'left' }))
    } }, ...marks.days.map((d) => ({ h: 34, draw(y) {
      const i = PARTS.findIndex(([state]) => state === d.state)
      write(tableDay(d.day), col[0], y + 17)
      if (d.tag) write(t(`mark.${d.tag}`), col[i + 1], y + 17, { color: INK[`${LOOK[d.tag]}-ink`], align: 'center' })
      else roundBox(col[i + 1] - 4.5, y + 12.5, 9, 9, 4.5, INK[PARTS[i][1]])
      rule(y + 33)
    } }))]
  }
  function barRows(bars) {
    const rows = []
    for (let at = 0; at < bars.length; at += PIC.bars) {
      const some = barLayout(bars.slice(at, at + PIC.bars))
      if (at) rows.push(space(10))
      rows.push({ h: BAR.box + 24, draw(y) {
        roundBox(LEFT, y, INNER, BAR.box, 12, INK.soft)
        const left = LEFT + (INNER - some.length * BAR.step) / 2 - BAR.side
        const bar = ({ x, h: tall, top, at: mid, say: high }, text, color, ink) => {
          const r = Math.min(4, tall)
          if (tall >= 1) {
            pen.beginPath()
            pen.moveTo(left + x, y + BAR.box)
            pen.arcTo(left + x, y + top, left + x + BAR.thick, y + top, r)
            pen.arcTo(left + x + BAR.thick, y + top, left + x + BAR.thick, y + BAR.box, r)
            pen.lineTo(left + x + BAR.thick, y + BAR.box)
            pen.closePath()
            pen.fillStyle = color
            pen.fill()
          }
          write(text, left + mid, y + high - 4, { px: 12, weight: 700, color: ink, align: 'center' })
        }
        for (const b of some) {
          if (b.avg) bar(b.avg, b.averageText, INK.average, INK['average-ink'])
          bar(b.own, b.scoreText, INK.here, INK.text)
          write(b.day, left + b.mid, y + BAR.box + 14, { px: 12, color: INK.text3, align: 'center' })
        }
      } })
    }
    return rows
  }
  const examRows = (scores) => scores.exams.map((e, i) => ({ h: 48, draw(y) {
    const ink = INK[`k${KINDS.indexOf(e.kind) + 1}`]
    pen.globalAlpha = .14
    roundBox(LEFT, y + 8, 32, 32, 16, ink)
    pen.globalAlpha = 1
    write(t(`kind.short.${e.kind}`), LEFT + 16, y + 24, { px: 11, weight: 700, color: ink, align: 'center', room: 30 })
    let used = 0
    if (e.graded && e.score != null) {
      const average = scores.average && e.average != null, high = average ? y + 16 : y + 24
      const full = write(t('paper.out_of', { full: inUnit(e.full, e.unit) }), RIGHT, high, { px: 12, color: INK.text3, align: 'right' }) + 4
      used = full + write(score(e.score), RIGHT - full, high, { px: 15, weight: 700, color: INK['brand-ink'], align: 'right' })
      if (average) used = Math.max(used, write(t('paper.average_is', { n: inUnit(e.average, e.unit) }), RIGHT, y + 34, { px: 12, color: INK.text3, align: 'right' }))
    }
    write(e.name, LEFT + 42, y + 15, { room: INNER - 42 - used - 10 })
    write(dots(e.day), LEFT + 42, y + 34, { px: 12, color: INK.text3 })
    if (i < scores.exams.length - 1) rule(y + 47)
  } }))
  const signRow = (paper, face, ruled) => ({ h: ruled ? 37 : 24, draw(top) {
    if (ruled) rule(top)
    const y = top + (ruled ? 13 : 0)
    if (face) pen.drawImage(face, LEFT, y, 24, 24)
    let x = RIGHT
    if (paper.writer) x -= write(paper.writer, x, y + 12, { px: 12, color: INK.text3, align: 'right', room: 110 }) + 8
    x -= write(dots(paper.day), x, y + 12, { px: 12, color: INK.text3, align: 'right' }) + 8
    write(t(`phrase.${paper.phrase}`), LEFT + 32, y + 12, { px: 12, weight: 700, color: INK['brand-ink'], room: x - LEFT - 32 })
  } })
  const fileRows = (files) => files.map((f, i) => ({ h: 36, draw(y) {
    const used = write(size(f.size), RIGHT, y + 18, { px: 12, color: INK.text3, align: 'right' })
    write(f.name, LEFT, y + 18, { room: INNER - used - 12 })
    if (i < files.length - 1) rule(y + 35)
  } }))

  /** Every card as its rows, the way `view` shows it, except that lists are whole. */
  function cardsOf(paper, view, face) {
    const { marks, scores } = paper, cards = []
    const card = (head, rows) => cards.push([head, { ...space(12), glue: true }, ...rows])
    const none = (key) => lined(t(key), 12, 18, { color: INK.text3 })
    if (marks) card(headRow(t('paper.marks')), !allMarks(marks) ? none('paper.no_marks') : view.marks === 'list' ? dayRows(marks) : ringRows(marks))
    if (scores) {
      const bars = barsOf(scores), list = view.scores === 'list' || !bars.length
      const legend = list ? [] : [['here', paper.student], ...(scores.average ? [['average', t('paper.average')]] : [])]
      card(headRow(t('paper.scores'), legend), !scores.exams.length ? none('paper.no_scores') : list ? examRows(scores) : barRows(bars))
    }
    const words = (text) => lined(text, 14, 22.4, { color: INK.text2 })
    const opinion = paper.opinion.trim() ? [...words(paper.opinion), space(12)] : []
    card(headRow(t('paper.review')), [...opinion, signRow(paper, face, opinion.length > 0)])
    if (paper.summary.trim()) card(headRow(t('paper.summary')), words(paper.summary))
    if (paper.files.length) card(headRow(t('paper.files')), fileRows(paper.files))
    return cards
  }
  function titleRows(paper) {
    const small = (text) => ({ h: 18, draw: (y) => write(text, PIC.side, y + 9, { px: 12, color: INK.text3, room: PIC.wide - 2 * PIC.side }) })
    const name = paper.name ? wrapText(paper.name, PIC.wide - 2 * PIC.side, 18, 700).map((line) => ({ h: 25, draw: (y) => write(line, PIC.side, y + 12.5, { px: 18, weight: 700 }) })) : []
    return [space(18), small(t('paper.of', { student: paper.student, class: paper.class })), space(3), ...name, space(3), small(periodText(paper)), space(16)]
  }
  const tallOf = (rows) => rows.reduce((sum, r) => sum + r.h, 0)
  /** Puts the cards on as many pictures as they need: between cards when it can, between rows when one card is too tall. */
  function pagesOf(title, cards) {
    const pages = [{ cards: [], end: tallOf(title) }]
    const fresh = () => pages.push({ cards: [], end: 0 })
    for (const rows of cards) {
      const whole = tallOf(rows) + 2 * PIC.pad + 2 * PIC.gap
      if (pages.at(-1).end + whole > PIC.tall && whole <= PIC.tall) fresh()
      let part = null
      for (let at = 0; at < rows.length;) {
        let to = at + 1
        while (rows[to - 1].glue && to < rows.length) to++
        const group = rows.slice(at, to), need = tallOf(group)
        if (!part || pages.at(-1).end + need + PIC.pad + PIC.gap > PIC.tall) {
          if (part || pages.at(-1).end + need + 2 * PIC.pad + 2 * PIC.gap > PIC.tall) fresh()
          const page = pages.at(-1)
          part = { top: page.end + PIC.gap, rows: [] }
          page.cards.push(part)
          page.end = part.top + 2 * PIC.pad
        }
        part.rows.push(...group)
        pages.at(-1).end += need
        at = to
      }
    }
    return pages
  }
  /** The report as PNG blobs. The canvas draws it by itself because WebKit does not let a page be painted into one. */
  async function paperImages(paper, view = {}) {
    await document.fonts?.ready
    const face = await loadPicture(faceSvg(paper.phrase, 96))
    pen = document.createElement('canvas').getContext('2d')
    const title = titleRows(paper), pages = pagesOf(title, cardsOf(paper, view, face))
    const canvases = pages.map((page, i) => {
      const tall = Math.ceil(page.end + PIC.gap), canvas = h('canvas', { width: PIC.wide * PIC.scale, height: tall * PIC.scale })
      pen = canvas.getContext('2d')
      pen.scale(PIC.scale, PIC.scale)
      pen.fillStyle = INK.page
      pen.fillRect(0, 0, PIC.wide, tall)
      const run = (rows, top) => rows.reduce((y, row) => { row.draw(y); return y + row.h }, top)
      if (!i) {
        const high = tallOf(title)
        pen.fillStyle = INK.card
        pen.fillRect(0, 0, PIC.wide, high)
        pen.fillStyle = INK.edge2
        pen.fillRect(0, high - 1, PIC.wide, 1)
        run(title, 0)
      }
      for (const card of page.cards) {
        roundBox(PIC.side + .5, card.top + .5, PIC.wide - 2 * PIC.side - 1, tallOf(card.rows) + 2 * PIC.pad - 1, 12, INK.card, INK.edge2)
        run(card.rows, card.top + PIC.pad)
      }
      return canvas
    })
    return Promise.all(canvases.map((canvas) => new Promise((resolve, reject) => canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error('error.failed'))), 'image/png'))))
  }

  return { openPaper, drawPaper, paperImages }
})()
