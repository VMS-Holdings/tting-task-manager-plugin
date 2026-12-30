// The first look: the figures of a day or a period, the bank against the register, two charts, and what waits.
const H = { from: '', by: 'month', draft: null, base: null, bar: null }

const shiftDay = (day, n) => { const [y, m, d] = day.split('-').map(Number); return new Date(Date.UTC(y, m - 1, d + n)).toISOString().slice(0, 10) }
/** The day after the same day a year before, so that the period holds twelve months. */
function yearBefore(day) {
  const [y, m, d] = day.split('-').map(Number)
  const last = new Date(Date.UTC(y - 1, m, 0)).getUTCDate()
  return shiftDay(dayOf(y - 1, m, Math.min(d, last)), 1)
}
const homeTo = () => U.at || today()

SCREENS.home = {
  load() {
    if (H.base !== homeTo()) { H.base = homeTo(); H.draft = null }
    return call('home', { from: H.from, to: homeTo(), by: H.by })
  },
  draw(d) {
    return [
      titleLine(t('home.title'), t('home.lead')),
      !(d.steps.members && d.steps.deposits) && steps(d.steps),
      periodBar(),
      h('div', { class: 'sum-of' }, h('b', {}, H.from ? t('home.sum_range', { from: d.from || H.from, to: d.to }) : t('home.sum_all')), h('span', { class: 'hint' }, t(H.from ? 'home.sum_range_hint' : 'home.sum_all_hint', { to: d.to }))),
      h('div', { class: 'three' },
        figure(t('home.members'), [comma(d.members), t('common.person', { n: d.members })], t('home.joined_left', { joined: comma(d.joined), left: comma(d.left) })),
        figure(t('home.shares'), [comma(d.shares), t('common.shares', { n: d.shares })], t('home.up_down', { up: signedCount(d.shares_up), down: signedCount(-d.shares_down) })),
        figure(t('home.amount'), moneyParts(d.amount), t('home.up_down', { up: signed(d.amount_up), down: signed(-d.amount_down) }))),
      checkCard(d),
      h('div', { class: 'two' },
        chartCard('joins', t('home.joins'), t(H.by === 'year' ? 'home.years' : 'home.months'), d.joins.map((p) => ({ at: p.at, v: p.n, says: t('home.joins_at', { at: p.at, n: p.n }) })), { least: 2, unit: 1, write: comma },
          seg(H.by, [['month', t('home.by_month')], ['year', t('home.by_year')]], (v) => { H.by = v; load() }, { cls: 'mini', label: t('home.joins'), id: 'joins-by' })),
        chartCard('net', t('home.net'), t('home.net_sub'), d.net.map((p) => ({ at: p.at, v: p.amount, says: t('home.net_at', { at: p.at, money: signed(p.amount, money) }) })), { least: S.setup.unit, unit: 1, write: shortMoney })),
      waiting5(d),
    ]
  },
}

const figure = (label, [big, unit], small) => h('div', { class: 'card big' }, h('div', { class: 'hint' }, label), h('b', { class: big.length > 13 ? 'long' : null }, big), unit && h('span', {}, unit), h('p', {}, small))

function steps(done) {
  const all = [['members', t('home.step1'), t('home.step1_hint'), () => go('bring', { what: 'members' })], ['deposits', t('home.step2'), t('home.step2_hint'), () => go('bring', { what: 'deposits' })], ['held', t('home.step3'), t('home.step3_hint'), () => go('deposits', { state: 'held' })]]
  const next = all.find(([k]) => !done[k])?.[0]
  return h('ol', { class: 'stepcards', 'aria-label': t('home.step') }, all.map(([k, title, hint, act], i) => h('li', { class: 'card' },
    done[k] ? h('span', { class: 'chip ok' }, svg('check', 13), t('home.step_done')) : h('span', { class: 'chip' }, comma(i + 1)),
    h('h2', {}, title), h('p', { class: 'hint' }, hint), h('span', { class: 'gap' }), !done[k] && btn(title, act, `small ${k === next ? 'go' : ''}`, { id: `step-${k}`, disabled: k === 'held' && !done.deposits }))))
}

function periodBar() {
  const draft = H.draft ?? { from: H.from, to: homeTo() }
  const wrong = draft.from && draft.to && draft.from > draft.to
  const edit = (key) => (v) => { H.draft = { ...(H.draft ?? { from: H.from, to: homeTo() }), [key]: v }; redraw() }
  const look = (from, to) => { H.from = from; H.draft = null; U.at = !to || to >= today() ? '' : to; H.base = null; load() }
  const y = Number(today().slice(0, 4))
  const quick = [['this_year', `${y}-01-01`, today()], ['last_year', `${y - 1}-01-01`, `${y - 1}-12-31`], ['year', yearBefore(today()), today()]]
  return [
    h('div', { class: 'bar period' },
      h('div', { class: 'range' }, dateBox(draft.from, edit('from'), { id: 'from', label: t('common.from'), blank: t('common.blank_from') }), h('span', { class: 'hint', 'aria-hidden': 'true' }, '~'), dateBox(draft.to, edit('to'), { id: 'to', label: t('common.to'), blank: t('common.today') })),
      btn(t('common.search'), () => look(draft.from, draft.to), H.draft && !wrong ? 'line' : '', { id: 'search', disabled: !!wrong }),
      btn(t('home.all'), () => look('', ''), '', { id: 'all' }),
      h('span', { class: 'gap' }),
      h('div', { class: 'quick' }, quick.map(([k, from, to]) => btn(t(`home.${k}`), () => look(from, to), 'quiet', { id: `quick-${k}`, 'aria-pressed': H.from === from && homeTo() === to ? 'true' : 'false' })))),
    wrong && h('p', { class: 'wrong', role: 'alert' }, t('moves.order')),
  ]
}

function checkCard(d) {
  const c = d.check
  const parts = [['ok', 's-ok'], ['held', 's-hold'], ['out', 's-out']]
  const was = H.bar ?? parts.map(([k]) => c[k].amount)
  H.bar = parts.map(([k]) => c[k].amount)
  const slices = parts.map(([, cls], i) => h('i', { class: cls, style: `flex-grow:${was[i]}` }))
  // The bar moves from what it showed before to what is true now.
  afterDraw(() => { if (!slices[0].isConnected) return; void slices[0].offsetWidth; slices.forEach((s, i) => { s.style.flexGrow = H.bar[i]; s.classList.toggle('none', !H.bar[i]) }) })
  const people = d.gaps.gap
  return h('section', { class: 'card check', id: 'check' },
    c.count ? h('div', {},
      h('div', { class: 'headline' }, h('h2', {}, t('home.deposits', { money: money(c.total) })), h('span', { class: 'hint' }, t('common.count_n', { n: c.count }))),
      h('div', { class: 'stack', 'aria-hidden': 'true' }, slices),
      h('div', { class: 'parts' }, parts.map(([k, cls]) => h('button', { type: 'button', id: `check-${k}`, onclick: () => go('deposits', { state: k }) }, h('i', { class: cls }), h('span', {}, `${t(`home.${k}`)} ${t('common.count_n', { n: c[k].n })}`), h('b', {}, money(c[k].amount))))),
      h('p', { class: 'proof' }, t(c.stake ? 'home.proof_stake' : 'home.proof', { confirmed: signedPlain(c.confirmed), held: plain(c.held.amount), out: plain(c.out.amount), total: plain(c.total), paid: plain(c.paid), stake: signedPlain(c.stake) })))
      : h('div', { class: 'nothing' }, h('p', {}, t('home.no_deposits'))),
    h('button', { type: 'button', class: `side ${people ? '' : 'ok'}`, id: 'check-gaps', onclick: () => go('gaps') }, h('span', { class: 'hint' }, t('home.gaps')), h('b', {}, t('common.people_n', { n: people })), h('span', { class: 'hint' }, t('home.gaps_sub', { pending: comma(d.gaps.pending), paying: comma(d.gaps.paying) }))))
}

const waiting5 = (d) => h('section', { class: 'card waits' }, h('header', {}, h('h2', {}, t('home.held_title')), h('span', { class: 'gap' }), h('span', { class: 'hint' }, t('home.held_wait', { n: d.check.held.n }))),
  d.held.length ? h('div', { class: 'scroll' }, h('table', {},
    h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('deposits.date')), h('th', { scope: 'col' }, t('deposits.payer')), h('th', { scope: 'col', class: 'n' }, t('deposits.amount')), h('th', { scope: 'col' }, t('deposits.reason')))),
    h('tbody', {}, d.held.map((x) => h('tr', { class: 'press', 'data-id': x.id, onclick: () => go('deposits', { state: 'held', open: x.id }) },
      h('td', { class: 'd' }, x.date), h('td', {}, h('button', { type: 'button', class: 'plainlink', id: `wait-${x.id}` }, x.name || t('deposits.no_name'))), h('td', { class: 'n' }, money(x.amount)), h('td', {}, h('div', { class: 'chips' }, x.reasons.map((r) => chip(t(`reason.${r}`), 'hold')))))))))
    : h('p', { class: 'quiet' }, t('home.held_none')))

// ---------- charts ----------
/** `15만`, `$1.2K`: what fits beside a line of the chart. */
const shortMoney = (n) => (n < 0 ? MINUS : '') + new Intl.NumberFormat(lang, { notation: 'compact', maximumFractionDigits: 2 }).format(Math.abs(n) / 10 ** digits())
/** Round steps of 1, 2 or 5, from below the lowest value to above the highest, always through zero. */
function ticks(values, least, unit) {
  const low = Math.min(0, ...values), high = Math.max(low < 0 ? 0 : least, ...values)
  const rough = Math.max((high - low) / 4, unit), ten = 10 ** Math.floor(Math.log10(rough))
  const step = [1, 2, 5, 10].map((k) => k * ten).find((s) => s >= rough * 0.999)
  const out = []
  for (let k = Math.floor(low / step); k <= Math.ceil(high / step); k++) out.push(k * step)
  return out
}
/** Where everything of a chart goes. The page and the picture file are both drawn from this. */
function layout(points, { least, unit, write }, W, H, measure) {
  const marks = ticks(points.map((p) => p.v), least, unit)
  const labels = marks.map(write)
  const L = Math.ceil(Math.max(...labels.map(measure))) + 10, R = 10, T = 12, B = 26
  const top = marks.at(-1), low = marks[0]
  const y = (v) => T + ((top - v) / (top - low)) * (H - T - B)
  const gapX = (W - L - R - 24) / Math.max(1, points.length - 1)
  const x = (i) => L + 12 + i * gapX
  const every = Math.max(1, Math.ceil((Math.max(...points.map((p) => measure(p.at))) + 6) / gapX))
  return { L, R, lines: marks.map((v, i) => ({ y: y(v), zero: v === 0, label: labels[i] })), dots: points.map((p, i) => ({ x: x(i), y: y(p.v), says: p.says, label: i % every ? null : p.at })), gapX }
}

function chartCard(id, title, sub, points, options, extra = null) {
  const plot = h('div', { class: `plot ${id}` })
  const watch = new ResizeObserver(() => { if (plot.clientWidth) drawChart(plot, points, options, title) })
  afterDraw(() => watch.observe(plot))
  return h('section', { class: 'card chart', id }, h('header', {}, h('h2', {}, title, h('span', {}, sub)), h('span', { class: 'gap' }), extra, icoBtn('save', t('home.save_chart', { name: title }), () => savePicture(plot, points, options, `${title} (${sub})`), { id: `${id}-save` })), plot)
}

const CHART_H = 196
const shape = (tag, props, ...inside) => { const e = document.createElementNS('http://www.w3.org/2000/svg', tag); for (const [k, v] of Object.entries(props)) if (v != null) e.setAttribute(k, v); e.append(...inside); return e }
function drawChart(plot, points, options, title) {
  const W = plot.clientWidth
  if (plot.dataset.w === String(W)) return
  plot.dataset.w = W
  const g = layout(points, options, W, CHART_H, measureWith(`11px ${getComputedStyle(plot).fontFamily}`))
  const tip = h('div', { class: 'tip', hidden: true })
  const dots = g.dots.map((d, i) => shape('circle', { cx: d.x, cy: d.y, r: 3.5, tabindex: i === g.dots.length - 1 ? 0 : -1, role: 'img', 'aria-label': d.says }))
  let at = -1
  const show = (i) => {
    dots[at]?.classList.remove('on')
    at = i
    tip.hidden = i < 0
    if (i < 0) return
    dots[i].classList.add('on')
    tip.textContent = g.dots[i].says
    const half = tip.offsetWidth / 2
    tip.style.left = `${Math.max(half, Math.min(W - half, g.dots[i].x))}px`
    tip.style.top = `${g.dots[i].y < 44 ? g.dots[i].y + 12 : g.dots[i].y - 38}px`
  }
  // One stop for the Tab key; the arrows go from month to month.
  dots.forEach((dot, i) => {
    dot.addEventListener('focus', () => show(i))
    dot.addEventListener('blur', () => show(-1))
    dot.addEventListener('keydown', (e) => {
      const to = { ArrowLeft: i - 1, ArrowRight: i + 1, Home: 0, End: dots.length - 1 }[e.key]
      if (!dots[to]) return
      e.preventDefault()
      dot.setAttribute('tabindex', -1); dots[to].setAttribute('tabindex', 0); dots[to].focus()
    })
  })
  const pic = shape('svg', { width: W, height: CHART_H, viewBox: `0 0 ${W} ${CHART_H}`, role: 'group', 'aria-label': title },
    ...g.lines.flatMap((l) => [shape('line', { class: l.zero ? 'zero' : 'grid', x1: g.L, x2: W - g.R, y1: l.y, y2: l.y }), shape('text', { x: g.L - 8, y: l.y + 4, 'text-anchor': 'end' }, l.label)]),
    ...g.dots.filter((d) => d.label).map((d) => shape('text', { x: d.x, y: CHART_H - 6, 'text-anchor': 'middle' }, d.label)),
    shape('polyline', { points: g.dots.map((d) => `${d.x},${d.y}`).join(' ') }), ...dots)
  pic.addEventListener('pointermove', (e) => { const x = e.clientX - pic.getBoundingClientRect().left; show(Math.max(0, Math.min(dots.length - 1, Math.round((x - g.dots[0].x) / g.gapX)))) })
  pic.addEventListener('pointerleave', () => show(dots.indexOf(document.activeElement)))
  plot.replaceChildren(pic, tip)
}

/** The chart as a picture file, with its name on it, in the colors on the screen. */
function savePicture(plot, points, options, title) {
  const W = 760, H = 400, head = 52, css = getComputedStyle(plot), color = (name) => css.getPropertyValue(name).trim()
  const canvas = h('canvas', { width: W * 2, height: H * 2 }), c = canvas.getContext('2d')
  c.scale(2, 2)
  const small = `13px ${css.fontFamily}`
  const g = layout(points, options, W - 40, H - head - 16, measureWith(small))
  const line = (path, stroke, width) => { c.beginPath(); path(); c.strokeStyle = stroke; c.lineWidth = width; c.stroke() }
  c.fillStyle = getComputedStyle(document.body).backgroundColor
  c.fillRect(0, 0, W, H)
  c.fillStyle = color('--ink'); c.font = `700 17px ${css.fontFamily}`; c.fillText(title, 24, 34)
  c.translate(20, head)
  c.font = small
  for (const l of g.lines) {
    line(() => { c.moveTo(g.L, l.y); c.lineTo(W - 40 - g.R, l.y) }, color(l.zero ? '--ring' : '--line'), 1)
    c.fillStyle = color('--ink2'); c.textAlign = 'right'; c.fillText(l.label, g.L - 8, l.y + 4)
  }
  c.textAlign = 'center'
  for (const d of g.dots) if (d.label) c.fillText(d.label, d.x, H - head - 22)
  c.lineJoin = 'round'
  line(() => g.dots.forEach((d, i) => (i ? c.lineTo(d.x, d.y) : c.moveTo(d.x, d.y))), color('--c'), 2)
  for (const d of g.dots) { c.beginPath(); c.arc(d.x, d.y, 4, 0, 7); c.fillStyle = getComputedStyle(document.body).backgroundColor; c.fill(); c.strokeStyle = color('--c'); c.lineWidth = 2; c.stroke() }
  canvas.toBlob((blob) => {
    if (!blob) return say(t('error.failed'), { error: true })
    const url = URL.createObjectURL(blob)
    const a = h('a', { href: url, download: `${title}_${homeTo()}.png` })
    document.body.append(a); a.click(); a.remove()
    setTimeout(() => URL.revokeObjectURL(url), 10000)
    say(t('common.downloaded'))
  }, 'image/png')
}
