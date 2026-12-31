// The year: how many jobs each week holds, what they cost, and when the ship is in dock or at a berth.
SCREENS.vessels = () => el('div', { class: 'page' }, el('div', { class: 'card wide' }, el('div', { class: 'bar' }, el('h2', {}, t('nav.vessels')), el('span', { class: 'gap' }), btn([svg('plus', 14), t('vessel.add')], () => openWindow({ kind: 'vessel' }), 'accent', { id: 'add-vessel' })),
  el('table', { class: 'fleet list' }, el('thead', {}, el('tr', {}, el('th', {}, t('col.vessel')), el('th', {}, t('vessel.kind')), el('th', {}, t('vessel.team')), el('th', { class: 'c-n' }, t('vessel.parts')), ['moved', 'overdue', 'critical'].map((k) => el('th', { class: 'c-n' }, t(`tone.${k}`))), el('th', {}, t('vessel.next_dock')), el('th', {}))),
    el('tbody', {}, S.vessels.map((v) => el('tr', { key: v.id, onclick: () => go('vessel', { id: v.id }) }, el('td', {}, el('button', { class: 'who', type: 'button' }, shipPic(v), el('span', { title: vesselName(v) }, vesselName(v)))), el('td', {}, t(`kind.${v.kind}`)), el('td', {}, v.team || '-'), el('td', { class: 'c-n num' }, comma(v.parts)), ['moved', 'overdue', 'critical'].map((k) => el('td', { class: 'c-n' }, square(v[k], k))), el('td', { class: 'num' }, date(v.next_dock) || '-'), el('td', { class: 'c-do', onclick: (e) => e.stopPropagation() }, icoBtn('pen', t('vessel.edit', { name: v.name }), () => openWindow({ kind: 'vessel', id: v.id })))))))))

const yearOf = () => { const now = Number(S.today.slice(0, 4)), y = Number(U.filters.year?.year); return Math.abs(y - now) <= 5 ? y : now }
function yearFilters(own) {
  const now = Number(S.today.slice(0, 4)), f = (U.filters.year ??= {})
  const set = (k) => (v) => { f[k] = v; draw(); keepView() }
  return [!own && select(f.team, [['', t('filter.team')], ...S.teams.map((x) => [x, x])], set('team'), { id: 'year-team', 'aria-label': t('vessel.team') }), select(f.rank, [['', t('filter.rank')], ...S.ranks.map((r) => [r.id, r.name])], set('rank'), { id: 'year-rank', 'aria-label': t('col.rank') }), select(f.flag, [['', t('filter.flag')], ...FLAG_KEYS.map((k) => [k, t(`flag.${k}`)])], set('flag'), { id: 'year-flag', 'aria-label': t('col.flags') }),
    select(yearOf(), Array.from({ length: 11 }, (_, i) => [now - 5 + i, String(now - 5 + i)]), set('year'), { id: 'year', 'aria-label': t('year.year') }),
    btn([svg('plus', 14), t('stay.add')], () => openWindow({ kind: 'stay', vessel: own ? U.at.id : S.vessels[0].id }), 'small', { id: 'add-stay' })]
}
const yearArgs = (vessel) => { const f = U.filters.year ?? {}; return { year: yearOf(), ...(vessel ? { vessel } : f.team && { team: f.team }), ...(f.rank && { rank: Number(f.rank) }), ...(f.flag && { flag: f.flag }) } }
function yearScreen() {
  const y = askSoft('year', 'plan.year', yearArgs())
  return el('div', { class: 'page' }, el('div', { class: 'card wide' }, el('div', { class: 'bar year-bar' }, el('h2', {}, t('sub.status_year')), el('span', { class: 'gap' }), yearFilters()),
    !y ? loading() : y.rows.length ? yearTable(y.rows, 36) : empty(t('report.none'), btn(t('filter.clear'), () => { U.filters.year = {}; draw(); keepView() }))))
}
/** `tall`: the height of the tallest bar. */
function yearTable(rows, tall) {
  return el('div', { class: 'year', 'data-keep': 'year' }, el('div', { class: 'y-head' }, el('span', { class: 'y-ship' }, t('col.vessel')), Array.from({ length: 12 }, (_, m) => el('span', { class: S.today.startsWith(`${yearOf()}-${String(m + 1).padStart(2, '0')}`) ? 'now' : '' }, monthName(m)))),
    rows.map((r) => {
      const v = vesselOf(r.id), most = Math.max(1, ...r.months.flatMap((m) => m.weeks.map((w) => w.n)))
      return v && el('div', { class: `y-row ${r.band ?? ''}`, key: r.id },
        el('div', { class: 'y-ship' }, shipPic(v, 32), el('div', { class: 'main' }, el('button', { class: 'name', type: 'button', title: vesselName(v), onclick: () => go('vessel', { id: r.id, sub: 'year' }) }, vesselName(v)), el('p', { class: 'note' }, t(`kind.${v.kind}`)), el('dl', {}, el('div', {}, el('dd', { class: r.band === 'red' ? 'crit' : '' }, comma(r.n)), el('dt', {}, t('year.jobs'))), el('div', {}, el('dd', { class: r.over ? 'crit' : '', title: money(r.cost) }, money(r.cost, true)), el('dt', {}, t('year.cost')))))),
        r.months.map((m, i) => el('button', { class: `month${U.panel?.kind === 'month' && U.panel.vessel === r.id && U.panel.month === i + 1 ? ' on' : ''}`, type: 'button', 'aria-label': `${v.name} ${monthName(i, 'long')} ${t('year.n_jobs', { n: m.n })} ${money(m.cost)}`, 'aria-pressed': String(U.panel?.kind === 'month' && U.panel.vessel === r.id && U.panel.month === i + 1), title: [monthName(i, 'long'), t('year.n_jobs', { n: m.n }), money(m.cost), m.over && t('year.budget', { cost: money(v.budget) })].filter(Boolean).join('\n'), onclick: () => openPanel({ kind: 'month', vessel: r.id, month: i + 1 }) },
          r.stays.some((s) => s.kind === 'dock' && s.start_on.startsWith(`${yearOf()}-${String(i + 1).padStart(2, '0')}`)) && el('span', { class: 'dock' }, svg('anchor', 11)),
          el('span', { class: 'weeks', style: `height:${tall}px` }, m.weeks.map((w) => el('i', { class: w.color, style: `height:${w.n ? Math.max(3, (w.n / most) * tall) : 0}px` }))), el('b', {}, comma(m.n)), el('span', { class: m.over ? 'crit' : '' }, m.cost > 0 ? money(m.cost, true) : '-'))),
        strip(r))
    }))
}
function strip(r) {
  const y = yearOf(), first = `${y}-01-01`, all = days(`${y + 1}-01-01`, first), at = (d) => (Math.min(Math.max(days(d, first), 0), all) / all) * 100, wide = (x) => at(x.end_on) + 100 / all - at(x.start_on)
  const lanes = []
  const bars = [...r.stays].filter((s) => s.end_on >= first && s.start_on <= `${y}-12-31`).sort((a, b) => (a.start_on < b.start_on ? -1 : 1)).map((s) => { let n = lanes.findIndex((end) => end < s.start_on); if (n < 0) n = lanes.push('') - 1; lanes[n] = s.end_on; return [s, n] })
  return el('div', { class: 'strip', title: t('stay.add_here'), style: `--lanes:${Math.max(1, lanes.length)}`, onclick: (e) => { const b = e.currentTarget.getBoundingClientRect(); const d = day(first); d.setDate(d.getDate() + Math.floor(((e.clientX - b.left) / b.width) * all)); openWindow({ kind: 'stay', vessel: r.id, on: isoOf(d) }) } },
    bars.map(([s, n]) => el('button', { class: `stay ${s.kind}${U.stay === s.id ? ' on' : ''}`, key: s.id, type: 'button', style: `left:min(${at(s.start_on)}%,100% - 6px);width:max(6px,${wide(s)}%);top:${n * 12 + 5}px`, 'aria-label': `${t(`stay.${s.kind}`)} ${s.place} ${date(s.start_on)} ~ ${date(s.end_on)}`, 'aria-expanded': String(U.stay === s.id), onclick: (e) => { e.stopPropagation(); U.stay = U.stay === s.id ? null : s.id; draw() } })),
    bars.filter(([s]) => U.stay === s.id).map(([s]) => el('div', { class: 'bubble', key: 'bubble', style: `left:clamp(143px,${(at(s.start_on) + at(s.end_on)) / 2}%,calc(100% - 143px))`, onclick: (e) => e.stopPropagation() }, el('b', {}, t(`stay.${s.kind}`)), s.place && el('span', { class: 'note' }, s.place), el('dl', {}, el('div', {}, el('dt', {}, t('stay.start')), el('dd', {}, date(s.start_on))), el('div', {}, el('dt', {}, t('stay.end')), el('dd', {}, date(s.end_on)))), link(t('act.edit'), () => { U.stay = null; openWindow({ kind: 'stay', vessel: r.id, id: s.id }) }))))
}
const isoOf = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
PANELS.month = (p) => {
  const v = vesselOf(p.vessel), r = ask('plan.month', { ...yearArgs(p.vessel), month: p.month })
  return panel({ id: 'panel-month', title: monthName(p.month - 1, 'long'), width: 360, head: el('div', {}, el('h2', {}, dateFmt(`${yearOf()}-${String(p.month).padStart(2, '0')}-01`, { year: 'numeric', month: 'long' })), el('p', { class: 'note' }, vesselName(v))) },
    !r ? loading() : !r.rows.length ? empty(t('year.no_jobs')) : el('div', { class: 'rows' }, r.rows.map((x, i) => el('button', { class: 'row', type: 'button', key: i, disabled: !x.job, onclick: () => openPanel({ kind: 'job', id: x.job, back: p }) }, rankDot(x.rank), el('div', { class: 'main' }, el('span', { class: 'name' }, x.name), el('p', { class: 'note' }, x.component_name)), el('div', { class: 'end' }, el('span', { class: 'num' }, date(x.on)), el('span', { class: 'note' }, x.cost > 0 && money(x.cost, true)), x.done && el('span', { class: 'done' }, t('year.done')))))))
}

// ---------- a stay ----------
WINDOWS.stay = (w) => {
  const read = async () => (await call('stay.list', { vessel: w.vessel })).rows.find((s) => s.id === w.id)
  const title = t(w.id ? 'stay.edit' : 'stay.add')
  if (w.id && !w.draft) {
    const list = ask('stay.list', { vessel: w.vessel }), was = list?.rows.find((s) => s.id === w.id)
    if (!list) return dialog({ id: 'stay', title, width: 440 }, loading())
    if (!was) return dialog({ id: 'stay', title, width: 440 }, empty(t('window.gone')))
    openDraft(w, was)
  }
  const d = (w.draft ??= { vessel: w.vessel, kind: 'call', place: '', start_on: w.on ?? '', end_on: w.on ?? '' })
  const set = (k) => (v) => { d[k] = v; w.dirty = true; if (k === 'start_on' && (!d.end_on || d.end_on < v)) d.end_on = v; draw() }
  const wrong = d.start_on && d.end_on && d.end_on < d.start_on ? t('bad.stay_order') : null
  const save = async (force) => {
    const out = await saveDraft(w, 'stay.save', w.id ? { id: w.id, set: changesOf(w) } : { set: d }, force === true)
    if (out) { closeWindow(w); say(t('act.saved')) }
  }
  const drop = async () => {
    const out = await commit('stay.delete', { id: w.id })
    if (out) sayUndo(t('stay.deleted'), () => commit('stay.restore', { removed: out.removed }))
  }
  return dialog({ id: 'stay', title, width: 440, foot: [w.id && btn(t('act.delete'), drop, 'danger', { id: 'stay-delete', disabled: U.busy.has(`stay.delete${w.id}`) }), el('span', { class: 'gap' }), btn(t('act.cancel'), closeTop), !w.gone && btn([U.busy.has('stay.save') && spin(), t('act.save')], save, 'accent', { id: 'stay-save', disabled: U.busy.has('stay.save') || !d.start_on || !d.end_on || !!wrong || (w.id && !w.dirty) })] },
    trouble(w, { read, save, fields: ['start_on', 'end_on', 'place'] }),
    el('div', { class: 'grid2' },
      field(t('col.vessel'), select(d.vessel, S.vessels.map((v) => [v.id, vesselName(v)]), (v) => set('vessel')(Number(v)), { id: 'stay-vessel', disabled: !!w.id }), { wide: 'w2' }),
      field(t('stay.kind'), select(d.kind, ['call', 'dock'].map((k) => [k, t(`stay.${k}`)]), set('kind'), { id: 'stay-kind' })),
      field(t('stay.place'), el('input', { id: 'stay-place', maxlength: 60, value: d.place, oninput: (e) => set('place')(e.target.value) }), { bad: badOf(w, 'place') }),
      field(t('stay.start'), el('input', { type: 'date', id: 'stay-start', value: d.start_on, oninput: (e) => set('start_on')(e.target.value) }), { need: true, bad: badOf(w, 'start_on') }),
      field(t('stay.end'), el('input', { type: 'date', id: 'stay-end', min: d.start_on || null, value: d.end_on, oninput: (e) => set('end_on')(e.target.value) }), { need: true, bad: wrong ?? badOf(w, 'end_on') })))
}

// ---------- a ship ----------
/** The middle of a picture as a small data URL: only this is kept. */
async function smallPhoto(file) {
  const pic = await createImageBitmap(file).catch(() => { throw new Error('error.file') })
  const side = Math.min(pic.width, pic.height), c = Object.assign(document.createElement('canvas'), { width: 128, height: 128 })
  const on = c.getContext('2d')
  on.fillStyle = '#fff'
  on.fillRect(0, 0, 128, 128)
  on.imageSmoothingQuality = 'high'
  on.drawImage(pic, (pic.width - side) / 2, (pic.height - side) / 2, side, side, 0, 0, 128, 128)
  return c.toDataURL('image/jpeg', 0.86)
}
WINDOWS.vessel = (w) => {
  const v = w.id && vesselOf(w.id), title = t(w.id ? 'vessel.edit_title' : 'vessel.add')
  if (w.id && !w.draft && v) {
    openDraft(w, Object.fromEntries(['rev', 'name', 'no', 'kind', 'team', 'photo', 'budget'].map((k) => [k, v[k]])))
    Object.assign(w.draft, { no: String(v.no), budget: v.budget == null ? '' : String(v.budget) })
    w.was = structuredClone(w.draft)
  }
  if (w.id && !w.draft) return dialog({ id: 'vessel', title, width: 480 }, empty(t('window.gone')))
  const d = (w.draft ??= { name: '', no: String(Math.max(0, ...S.vessels.map((x) => x.no)) + 1), kind: 'container', team: '', photo: null, budget: '' })
  const set = (k) => (v) => { d[k] = v; w.dirty = true; draw() }, of = (k) => ({ value: d[k], oninput: (e) => set(k)(e.target.value) })
  const no = toNumber(d.no), budget = toNumber(d.budget), badNumber = (n) => Number.isNaN(n) || n < 0
  const save = async (force) => {
    w.tried = true
    if (!d.name.trim() || badNumber(no) || badNumber(budget)) return showBad(w)
    const { rev, ...all } = w.id ? changesOf(w) : d
    const out = await saveDraft(w, 'vessel.save', { ...(w.id && { id: w.id }), set: { ...all, ...('name' in all && { name: d.name.trim() }), ...('team' in all && { team: d.team.trim() }), ...('no' in all && { no }), ...('budget' in all && { budget }) } }, force === true)
    if (!out) return
    closeWindow(w)
    if (w.then === 'sheet') openWindow({ kind: 'sheet', to: out.id })
    else if (w.id) say(t('act.saved'))
    else go('vessel', { id: out.id, sub: 'parts' })
  }
  const drop = async () => {
    const n = await run(() => call('delete.preview', { what: 'vessel', id: w.id }), 'vessel.delete')
    if (!n || !(await confirmAsk(t('vessel.delete'), t('vessel.delete_body', { n: n.parts, jobs: n.jobs, history: n.history }), t('act.delete'), true))) return
    if (await commit('vessel.delete', { id: w.id })) say(t('act.deleted'))
  }
  const pick = () => pickFiles(async ([file]) => { try { set('photo')(await smallPhoto(file)) } catch (e) { sayError(e) } }, { accept: 'image/*', many: false })
  return dialog({ id: 'vessel', title, width: 480, foot: [w.id && !w.gone && btn(t('vessel.delete'), drop, 'danger', { id: 'vessel-delete', disabled: U.busy.has('vessel.delete') }), el('span', { class: 'gap' }), btn(t('act.cancel'), closeTop), !w.gone && btn([U.busy.has('vessel.save') && spin(), t('act.save')], save, 'accent', { id: 'vessel-save', disabled: U.busy.has('vessel.save') || !w.dirty })] },
    trouble(w, { read: async () => { const x = await call('vessel.get', { id: w.id }); return { ...x, no: String(x.no), budget: x.budget == null ? '' : String(x.budget) } }, save, fields: ['name', 'no', 'budget', 'team'] }),
    el('div', { class: 'photo' }, shipPic(d, 72), el('div', { class: 'acts' }, btn(t('vessel.photo_pick'), pick, 'small', { id: 'vessel-photo' }), d.photo && btn(t('vessel.photo_none'), () => set('photo')(null), 'small plain'))),
    el('div', { class: 'grid4' },
      field(t('vessel.name'), el('input', { id: 'vessel-name', autofocus: true, maxlength: 120, ...of('name') }), { need: true, wide: 'w3', bad: w.tried && !d.name.trim() ? t('window.required') : badOf(w, 'name') }),
      field(t('vessel.no'), el('input', { id: 'vessel-no', inputmode: 'numeric', maxlength: 4, ...of('no') }), { bad: badNumber(no) ? t('error.number') : badOf(w, 'no') }),
      field(t('vessel.kind'), select(d.kind, KINDS.map((k) => [k, t(`kind.${k}`)]), set('kind'), { id: 'vessel-kind' }), { wide: 'w2' }),
      field(t('vessel.team'), el('input', { id: 'vessel-team', list: 'teams', maxlength: 40, ...of('team') }), { wide: 'w2', bad: badOf(w, 'team') }),
      field(t('vessel.budget'), el('input', { id: 'vessel-budget', inputmode: 'decimal', maxlength: 15, ...of('budget') }), { wide: 'w2', bad: badNumber(budget) ? t('error.number') : badOf(w, 'budget'), hint: budget > 0 && money(budget) })),
    el('datalist', { id: 'teams' }, S.teams.map((x) => el('option', { value: x }))))
}
