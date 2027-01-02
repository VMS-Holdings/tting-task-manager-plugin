// The state of the fleet now: seven cards side by side.
const card = (id, title, body, note) => el('section', { class: 'card', id, key: id }, el('h2', {}, title), note && el('p', { class: 'under' }, note), body)
const toVessel = (id, state) => go('vessel', { id, sub: 'jobs', state })

SCREENS.status = () => (U.at.sub === 'year' ? yearScreen() : nowScreen())
SIDE.status = () => U.at.sub === 'now' && el('button', { class: 'side-btn', type: 'button', id: 'open-order', onclick: () => openPanel({ kind: 'order' }) }, svg('spark', 15), t('order.title'))

function nowScreen() {
  const o = ask('overview')
  if (!o) return loading()
  return el('div', { class: 'cards', 'data-keep': 'cards', tabindex: '-1' },
    card('card-vessels', t('status.vessels'), [vesselTable(o), trendChart(o.trend)]),
    card('card-approvals', t('status.approvals'), byVessel(o.approvals, 'approvals', approvalCard)),
    card('card-moves', t('status.moves'), byVessel(o.moves, 'moves', moveCard)),
    card('card-vendors', t('status.vendors'), el('div', { class: 'rows' }, o.vendors.length ? o.vendors.map(vendorRow) : empty(t('status.no_vendors')))),
    card('card-comments', t('status.comments'), el('div', { class: 'rows' }, o.comments.length ? o.comments.map(commentRow) : empty(t('status.no_comments')))),
    card('card-conditions', t('status.conditions'), el('div', { class: 'rows' }, o.conditions.length ? o.conditions.map(conditionRow) : empty(t('status.no_conditions')))),
    card('card-teams', t('status.teams'), el('div', { class: 'teams' }, o.teams.length ? o.teams.map((x) => teamBar(x, Math.max(...o.teams.map((y) => y.rate)))) : empty(t('status.no_teams'))), t('status.teams_note')))
}

function vesselTable(o) {
  const cell = (v, k, i, to) => el('td', { class: 'c-n' }, el('span', { class: 'pair' }, square(v[k], k, () => toVessel(v.id, to), t(`tone.${k}`)), arrow(v.trend[i])))
  return el('div', { class: 'fill' }, el('table', { class: 'fleet' },
    el('thead', {}, el('tr', {}, el('th', {}, t('col.vessel')), ['moved', 'overdue', 'critical'].map((k) => el('th', { class: 'c-n' }, t(`tone.${k}`))))),
    el('tbody', {}, o.vessels.map((v) => {
      const s = vesselOf(v.id)
      return s && el('tr', { key: v.id }, el('td', {}, el('button', { class: 'who', type: 'button', onclick: () => go('vessel', { id: v.id }) }, shipPic(s), el('span', { title: vesselName(s) }, vesselName(s)))), cell(v, 'moved', 0, 'moved'), cell(v, 'overdue', 1, 'overdue'), cell(v, 'critical', 2, 'overdue'))
    }))))
}

function trendChart(list) {
  const known = list.filter((x) => x.moved != null)
  if (known.length < 2) return el('p', { class: 'chart-wait' }, t('status.trend_wait'))
  const W = 288, H = 140, L = 24, B = 20, top = Math.max(4, Math.ceil(Math.max(...known.flatMap((x) => [x.moved, x.overdue, x.critical])) / 4) * 4)
  const x = (i) => L + 8 + (i * (W - L - 16)) / (list.length - 1), y = (n) => 8 + (H - B - 8) * (1 - n / top)
  const lines = ['moved', 'overdue', 'critical'].map((k) => {
    // A day the app was closed leaves a gap.
    const runs = list.reduce((a, d, i) => { if (d[k] == null) a.push([]); else a.at(-1).push([x(i), y(d[k])]); return a }, [[]])
    return `<g class="l-${k}">${runs.map((r) => `<polyline fill="none" stroke-width="1.6" points="${r.map((p) => p.map((n) => n.toFixed(1)).join()).join(' ')}"/>${r.map(([a, b]) => `<circle cx="${a.toFixed(1)}" cy="${b.toFixed(1)}" r="2.5"/>`).join('')}`).join('')}</g>`
  }).join('')
  const grid = [0, 1, 2, 3, 4].map((i) => `<line x1="${L}" x2="${W}" y1="${y((top * i) / 4)}" y2="${y((top * i) / 4)}"/><text x="${L - 6}" y="${y((top * i) / 4) + 3}" text-anchor="end">${(top * i) / 4}</text>`).join('')
  const dates = list.map((d, i) => ((list.length - 1 - i) % 2 === 0 ? `<text x="${x(i)}" y="${H - 4}" text-anchor="middle">${dateFmt(d.on, { month: 'numeric', day: 'numeric' }).replace(/\.\s*$/, '').replace(/\.\s+/, '.')}</text>` : '')).join('')
  const pic = el('span', { class: 'ico', role: 'img', 'aria-label': t('status.trend') })
  pic.innerHTML = `<svg viewBox="0 0 ${W} ${H}" width="100%" preserveAspectRatio="xMidYMid meet"><g class="grid">${grid}</g><g class="grid">${dates}</g>${lines}</svg>`
  return el('div', { class: 'chart' }, pic, el('div', { class: 'hits' }, list.map((d, i) => el('div', { key: d.on, class: i < list.length / 2 ? 'hit' : 'hit after' }, d.moved != null && el('div', { class: 'tip' }, el('b', {}, date(d.on)), ['moved', 'overdue', 'critical'].map((k) => el('span', { class: `t-${k}` }, el('i'), t(`tone.${k}`), el('b', { class: 'num' }, comma(d[k])))))))))
}

/** Cards under the ship they belong to. */
function byVessel(list, key, draw1) {
  if (!list.length) return empty(t(`status.no_${key}`))
  const shut = (U.shut ??= new Set())
  return el('div', { class: 'groups' }, S.vessels.filter((v) => list.some((x) => x.vessel === v.id)).map((v) => {
    const mine = list.filter((x) => x.vessel === v.id), id = `${key}-${v.id}`, open = !shut.has(id)
    return el('div', { key: id }, el('button', { class: 'fold', type: 'button', 'aria-expanded': String(open), onclick: () => { open ? shut.add(id) : shut.delete(id); window.draw() } }, el('span', { class: 'tri' }), el('span', { class: 'line', title: vesselName(v) }, vesselName(v)), el('span', { class: 'sq zero' }, comma(mine.length))), open && mine.map((x) => draw1(x, v)))
  }))
}
const slip = (x, v, right, body, foot, on, pick) => el('article', { class: `slip ${x.band ?? ''}${on ? ' on' : ''}`, key: x.id, 'data-id': x.id, onclick: pick }, shipPic(v, 32),
  el('div', { class: 'main' }, el('div', { class: 'two' }, el('button', { class: 'name', type: 'button', 'aria-expanded': String(on) }, x.name), el('span', { class: 'part line', title: x.component_name }, x.component_name)), el('div', { class: 'two' }, el('span', { class: 'rk' }, rankOf(x.rank)?.name), right), body,
    (x.comments > 0 || x.files > 0 || x.checks?.[1] > 0) && el('div', { class: 'marks' }, x.checks?.[1] > 0 && el('span', { class: x.checks[0] < x.checks[1] ? 'late' : null, title: t('def.checklist'), 'aria-label': `${t('def.checklist')} ${x.checks.join('/')}` }, svg('list', 13), x.checks.map(comma).join('/')), x.comments > 0 && [svg('talk', 13), comma(x.comments)], x.files > 0 && [svg('clip', 13), comma(x.files)]), foot))
const choose = (key) => (e) => { if (e.target.closest('.slip-acts')) return; U.chosen = U.chosen === key ? null : key; U.reply = null; draw() }
/** Decides on a card, says so and folds it. */
async function decide(method, args, said) {
  if (!(await commit(method, args, 'decide'))) return
  Object.assign(U, { chosen: null, reply: null })
  say(said)
  draw()
}
/** The box that opens in a card for a reason or another date. Enter sends it. */
const replyBox = (props, k, send, ready) => el('input', { ...props, value: U.reply[k], autofocus: true, oninput: (e) => { U.reply[k] = e.target.value; draw() }, onkeydown: (e) => { if (e.key === 'Enter' && !typing(e) && ready) send() } })
const noReply = () => btn(t('act.cancel'), () => { U.reply = null; draw() }, 'small')

function approvalCard(x, v) {
  const key = `a${x.id}`, on = U.chosen === key, busy = U.busy.has('decide') || U.busy.has(`files-completion-${x.id}`)
  const add = (files) => addFiles('completion', x.id, files)
  if (on) onDrop(add)
  const back = () => decide('completion.back', { id: x.id, reason: U.reply.reason.trim() }, t('status.returned'))
  return slip(x, v, el('span', { class: 'done' }, t('status.done_on', { on: date(x.done_on) })), x.memo && el('p', { class: 'memo' }, x.memo), on && el('div', { class: 'slip-acts' },
    U.reply ? [replyBox({ maxlength: 500, placeholder: t('status.back_reason'), 'aria-label': t('status.back_reason') }, 'reason', back, U.reply.reason.trim()), noReply(), btn(t('status.back'), back, 'small danger', { disabled: busy || !U.reply.reason.trim() })]
      : [btn(t('status.approve'), () => decide('completion.approve', { ids: [x.id] }, t('status.approved')), 'small accent approve', { disabled: busy }), btn(t('status.back'), () => { U.reply = { reason: '' }; draw() }, 'small', { disabled: busy }), btn([busy ? spin() : svg('clip', 13), t('files.add')], () => pickFiles(add), 'small', { disabled: busy }), btn(t('completion.title'), () => openWindow({ kind: 'completion', id: x.id }), 'small plain')]), on, choose(key))
}
function moveCard(x, v) {
  const key = `m${x.id}`, on = U.chosen === key, busy = U.busy.has('decide'), byHours = x.to_hours != null
  const from = byHours ? hours(x.from_hours) : date(x.from_on), to = byHours ? hours(x.to_hours) : date(x.to_on)
  const other = U.reply && (byHours ? toNumber(U.reply.on) > 0 : U.reply.on)
  const set = () => decide('move.decide', { id: x.id, how: 'other', ...(byHours ? { hours: toNumber(U.reply.on) } : { on: U.reply.on }) }, t('move.moved'))
  return slip(x, v, el('span', { class: 'to' }, `${from} → ${to}`), [el('p', { class: 'memo' }, x.reason), el('p', { class: 'nth' }, x.max == null ? t('status.nth', { n: x.nth }) : t('move.nth_max', { n: x.nth, max: x.max }))], on && el('div', { class: 'slip-acts' },
    U.reply ? [replyBox(byHours ? { inputmode: 'decimal', 'aria-label': t('move.new_hours') } : { type: 'date', min: S.today, 'aria-label': t('move.new_date') }, 'on', set, other), noReply(), btn(t('move.set'), set, 'small accent', { disabled: busy || !other })]
      : [btn(t('status.approve'), () => decide('move.decide', { id: x.id, how: 'ok' }, t('status.approved')), 'small accent', { disabled: busy }), btn(t('move.refuse'), () => decide('move.decide', { id: x.id, how: 'no' }, t('status.refused')), 'small', { disabled: busy }), btn(t('move.other'), () => { U.reply = { on: byHours ? String(x.to_hours) : x.to_on }; draw() }, 'small', { disabled: busy })]), on, choose(key))
}
const letter = (text) => [...(text || '?')][0]
const vendorRow = (x) => el('div', { class: 'row', key: x.job }, el('span', { class: 'mono' }, letter(x.vendor || x.name)), el('div', { class: 'main' }, el('button', { class: 'name', type: 'button', onclick: () => openJob(x.job) }, x.name), x.vendor && el('p', { class: 'note' }, x.vendor), el('p', { class: 'note' }, vesselName(vesselOf(x.vessel))), el('p', { class: 'note' }, date(x.visit_on), x.visit_days > 0 && ` · ${t('unit.days', { n: x.visit_days })}`)),
  el('div', { class: 'end' }, el('span', { class: x.days < 0 ? 'late' : 'note' }, x.days < 0 ? t('due.over', { n: -x.days }) : x.days === 0 ? t('due.today') : t('status.in_days', { n: x.days })), x.ok ? el('span', { class: 'done' }, t('status.sure')) : el('button', { class: 'pill', type: 'button', title: t('status.make_sure'), disabled: U.busy.has(`visit-${x.job}`), onclick: () => makeSure(x.job) }, t('status.unsure'))))
const makeSure = (id) => run(async () => { const { rev } = await call('job.get', { id }); return call('job.save', { id, rev, set: { visit_ok: true } }) }, `visit-${id}`)
const commentRow = (x) => el('div', { class: 'row', key: x.id }, el('span', { class: 'face' }, letter(x.by)), el('div', { class: 'main' }, el('div', { class: 'two' }, el('b', {}, x.by), el('span', { class: 'note' }, moment(x.at))), el('button', { class: 'name small', type: 'button', onclick: () => openJob(x.job) }, x.job_name), el('p', { class: 'memo' }, x.text)))
const conditionRow = (x) => el('button', { class: 'row', type: 'button', key: x.component, onclick: () => go('vessel', { id: x.vessel, sub: 'parts', part: x.component }) }, shipPic(vesselOf(x.vessel), 32), el('div', { class: 'main' }, el('span', { class: 'name' }, x.name), el('p', { class: 'note' }, vesselOf(x.vessel)?.name)), el('div', { class: 'end' }, el('span', { class: `state ${x.condition}` }, t(`condition.${x.condition}`)), el('span', { class: 'note' }, date(x.on))))
function teamBar(x, most) {
  const part = most ? x.rate / most : 0, name = x.team || t('status.no_team'), inside = part > 0.4
  return el('div', { class: 'team', key: name }, el('div', { class: `bar ${x.color}`, style: `width:${Math.max(part * 100, 0)}%` }, inside && el('span', { class: 'line' }, name)), !inside && el('span', { class: `out line ${x.color}` }, name), el('span', { class: `rate ${x.color}` }, comma(x.rate)))
}
