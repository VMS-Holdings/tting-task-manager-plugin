// Permits to work: the list, a request, and everything that happens to one until it is closed.
const permitKept = () => kept('permits', { tile: '', type: '', zone: '', sort: 'new', archived: false })
const permitShow = (set) => { Object.assign(permitKept(), set); keep('permits'); WS_PAGES.permits = 1; load() }
const permitQuery = () => { const { sort, ...f } = permitKept(); return { f, sort, q: WS_Q.permits ?? '' } }
const permitPicked = new Set()
const permitPart = (p) => Math.min(1, Math.max(0, (Date.now() - p.start) / (p.end - p.start)))
const permitHot = (p) => p.status === 'expired' ? 'risk' : p.status === 'working' && p.end - Date.now() <= S.prefs.soon * 60000 ? 'warn' : ''
const permitLive = (p) => ['working', 'paused'].includes(p.status)
/** What is left of it, kept right while the page is open. */
const permitLeft = (p) => permitLive(p) ? h('span', { class: 'timecell' }, wsTick(h('span', { class: 'num nowrap' }), (el) => { el.textContent = p.start > Date.now() ? t('permit.starts', { at: wsWhen(p.start) }) : t('common.left', { time: span(p.end - Date.now()) }) }), wsTick(h('span', { class: 'track', 'aria-hidden': 'true' }, h('i')), (el) => { el.className = `track ${permitHot(p)}`; el.firstChild.style.width = `${permitPart(p) * 100}%` }), wsTurn(p.end), wsTurn(p.end - S.prefs.soon * 60000))
  : h('span', { class: 'sub num nowrap' }, p.status === 'asked' ? t('permit.starts', { at: wsWhen(p.start) }) : p.status === 'expired' ? t('permit.ended', { at: wsWhen(p.end) }) : `${wsWhen(p.start)}–${clock(p.end)}`)

// ---------- pictures of the six kinds ----------
const permitArt = (inside) => { const s = h('span', { class: 'art', 'aria-hidden': 'true' }); s.innerHTML = `<svg width="112" height="72" viewBox="0 0 112 72" fill="none" stroke-linecap="round" stroke-linejoin="round"><ellipse cx="56" cy="65" rx="46" ry="4" fill="var(--muted)"/>${inside}</svg>`; return s }
const PERMIT_ART = {
  isolation: '<rect x="26" y="8" width="42" height="54" rx="5" fill="var(--teal)"/><rect x="32" y="15" width="30" height="16" rx="3" fill="var(--panel)"/><path d="M38 23h18" stroke="var(--good)" stroke-width="3"/><circle cx="47" cy="45" r="8" fill="var(--panel)"/><path d="M47 45v-7" stroke="var(--risk)" stroke-width="4"/><path d="M68 40v-5a8 8 0 0 1 16 0v5" stroke="var(--ink2)" stroke-width="3.5"/><rect x="63" y="39" width="26" height="21" rx="4" fill="var(--hat)"/><path d="M76 47v5" stroke="var(--tape)" stroke-width="3.5"/>',
  confined: '<path d="M20 22c0-7 16-12 36-12s36 5 36 12v30c0 7-16 11-36 11s-36-4-36-11Z" fill="var(--teal)"/><ellipse cx="56" cy="22" rx="36" ry="12" fill="var(--teal-hover)"/><ellipse cx="56" cy="22" rx="17" ry="6" fill="var(--tape)"/><path d="M51 6v46M63 6v46M51 13h12M51 31h12M51 39h12M51 47h12" stroke="var(--hat)" stroke-width="3"/><path d="M20 22c0 7 16 12 36 12" stroke="var(--on-teal)" stroke-opacity=".25" stroke-width="2"/>',
  hot: '<path d="M18 52h58v9H18z" fill="var(--ink3)"/><path d="M84 12 62 34" stroke="var(--teal)" stroke-width="9"/><path d="m62 34-8 9" stroke="var(--ink2)" stroke-width="5"/><path d="M84 12c8-6 14 2 10 12s2 20 8 22" stroke="var(--ink2)" stroke-width="3"/><path d="M51 38c1 5 5 6 5 10a6 6 0 0 1-12 0c0-3 2-4 3-6 1 1 2 1 2 0 0-2 1-3 2-4Z" fill="var(--hat)"/><path d="m38 44-9-7M36 50l-13-2M42 38l-4-10M63 47l9-5" stroke="var(--lv3)" stroke-width="2.5"/>',
  high: '<path d="M66 63V16h30v47" stroke="var(--ink2)" stroke-width="3.5"/><path d="M61 34h40M61 16h40" stroke="var(--teal)" stroke-width="5"/><path d="m66 63 30-29M96 63 66 34" stroke="var(--line)" stroke-width="2.5"/><path d="M22 63 38 12M36 63 52 12M26 51h14M29 41h14M32 31h14M35 21h14" stroke="var(--hat-deep)" stroke-width="3.5"/><path d="M73 14c0-8 4-11 9-11s9 3 9 11Z" fill="var(--hat)"/><path d="M70 14h24" stroke="var(--hat-deep)" stroke-width="3"/>',
  dig: '<path d="M8 28h26v28h40V28h30v35H8Z" fill="var(--hat-deep)" opacity=".45"/><path d="M8 28h26M74 28h30" stroke="var(--good)" stroke-width="3.5"/><path d="M36 28v27M72 28v27M36 34h36" stroke="var(--ink2)" stroke-width="3.5"/><circle cx="46" cy="51" r="4.5" fill="var(--teal)"/><path d="M80 5 59 31" stroke="var(--hat-deep)" stroke-width="4"/><path d="M63 24c-8 1-12 7-13 17 9-1 15-5 18-12Z" fill="var(--ink2)"/><path d="m76 3 8 6" stroke="var(--hat-deep)" stroke-width="4"/>',
  live: '<rect x="28" y="7" width="56" height="55" rx="5" fill="var(--panel)" stroke="var(--ink2)" stroke-width="3"/><path d="M37 17h9M37 25h9M37 33h9M67 45h9M67 53h9" stroke="var(--line)" stroke-width="3.5"/><path d="m56 14 17 31H39Z" fill="var(--hat)" stroke="var(--hat)" stroke-width="5"/><path d="m58 20-7 12h9l-6 11" stroke="var(--tape)" stroke-width="3"/><path d="M12 62V44M100 62V44M9 48h20M83 48h20" stroke="var(--risk)" stroke-width="3"/>',
}

// ---------- the list ----------
SCREENS.permits = {
  nav: 'permits',
  async load() {
    const list = await wsList('permit', permitQuery(), WS_PAGES.permits)
    // With every permit put away the page is empty, but not because there never was one.
    const away = list.counts.all ? 0 : (await call('list', { kind: 'permit', f: { archived: true }, limit: 1 })).total
    return { ...list, away }
  },
  left: () => permitPicked.clear(),
  draw(list, args) {
    wsDo(args, { add: () => permitAsk(null, args.set ?? {}) })
    const k = permitKept()
    const { counts } = list
    for (const id of permitPicked) if (!list.rows.some((r) => r.id === id)) permitPicked.delete(id)
    const picked = list.rows.filter((r) => permitPicked.has(r.id))
    const filtered = WS_Q.permits || k.tile || k.type || k.zone || k.archived
    const tile = (key, icon, tone) => wsTile(icon, tone, counts[key], t(`permit.tile_${key}`), k.tile === key, () => permitShow({ tile: k.tile === key ? '' : key }))
    const pick = (on, ids) => { ids.forEach((id) => on ? permitPicked.add(id) : permitPicked.delete(id)); drawAround(drawPage) }
    if (!counts.all && !filtered) return h('div', { class: 'wrap' }, h('div', { class: 'top' }, h('h1', {}, t('nav.permits'))), permitEmpty(list.away))
    return h('div', { class: 'wrap' }, h('div', { class: 'top' }, h('h1', {}, t('nav.permits')), gap(), btn(t('common.csv'), () => saveFile({ what: 'list', kind: 'permit', ...permitQuery(), as: 'csv' }), '', { icon: 'download' }), btn(t('permit.add'), () => permitAsk(), 'go', { icon: 'plus', id: 'permit-add' }), moreBtn(() => [[t(k.archived ? 'permit.archived_hide' : 'permit.archived_show'), () => permitShow({ archived: !k.archived, tile: '' }), { icon: 'archive' }]])),
      h('div', { class: 'tiles' }, tile('working', 'play', 'run'), tile('asked', 'clock', 'warn'), tile('soon', 'timer', 'warn'), tile('close', 'flag', 'risk')),
      h('div', { class: 'filters' }, wsSearch('permits', t('permit.search'), 'permit-search'), filter(t('permit.type'), k.type, WS_KINDS.map((v) => [v, t(`hazard.${v}`)]), (type) => permitShow({ type })), list.options?.zones?.length > 0 && filter(t('field.zone'), k.zone, list.options.zones.map((v) => [v, v]), (zone) => permitShow({ zone })),
        k.archived && btn(t('common.archive'), () => permitShow({ archived: false }), 'small filter on', { icon: 'x' }), filtered && link(t('common.clear_filters'), () => { WS_Q.permits = ''; permitShow({ tile: '', type: '', zone: '', archived: false }) }), gap(), select(k.sort, [['new', t('permit.sort_new')], ['soon', t('permit.sort_soon')], ['type', t('permit.type')]], (sort) => permitShow({ sort }), { class: 'filter', 'aria-label': t('common.sort') })),
      list.rows.length ? h('div', { class: 'tablebox dense' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, h('input', { type: 'checkbox', 'aria-label': t('common.select_all'), checked: picked.length === list.rows.length, onchange: (e) => pick(e.target.checked, list.rows.map((r) => r.id)) })), [t('kind.permit'), t('permit.type'), t('permit.where'), t('field.status'), t('permit.time'), t('field.holder'), t('permit.overlap')].map((x) => h('th', {}, x)))),
        h('tbody', {}, list.rows.map((r) => h('tr', { 'data-id': `permit-${r.id}`, 'aria-selected': permitPicked.has(r.id) }, h('td', {}, h('input', { type: 'checkbox', checked: permitPicked.has(r.id), 'aria-label': t('common.select', { title: r.title }), onchange: (e) => pick(e.target.checked, [r.id]) })), h('td', { class: 'main' }, h('span', { class: 'two' }, link(r.title, () => go('permit', { id: r.id }))), h('span', { class: 'bar sub', style: 'gap:6px' }, r.no, wsSample(r))),
          h('td', {}, h('span', { class: 'kindcell' }, svg(WS_ICON[r.type]), t(`hazard.${r.type}`))), h('td', {}, r.zone, r.place && r.place !== r.zone && wsSub(r.place)), h('td', {}, h('span', { class: 'bar', style: 'gap:4px' }, statusPill('permit', r.status), r.reading_late && pill(t('permit.reading_late'), 'risk', 'timer'))), h('td', {}, permitLeft(r)), h('td', {}, r.holder?.name), h('td', {}, r.overlaps ? pill(t('permit.n_overlaps', { n: r.overlaps }), 'warn') : '–'))))))
        : h('div', { class: 'tablebox empty' }, h('p', {}, t('common.no_match'))),
      wsMore('permits', list),
      picked.length > 0 && h('div', { class: 'many', role: 'region', 'aria-label': t('common.selected', { n: picked.length }) }, h('span', { class: 'gap' }, t('common.selected', { n: picked.length })), picked.some((r) => r.status === 'working') && btn(t('permit.pause'), () => permitPause(picked.map((r) => r.id), picked), 'small danger', { icon: 'octagon-pause' }), btn(t('common.csv'), () => saveFile({ what: 'list', kind: 'permit', f: { ids: picked.map((r) => r.id) }, as: 'csv' }), 'small', { icon: 'download' }),
        picked.every((r) => ['closed', 'cancelled'].includes(r.status)) && btn(t(k.archived ? 'common.restore' : 'common.archive'), () => permitArchive(picked.map((r) => r.id), !k.archived), 'small', { icon: 'archive' }), icoBtn('x', t('common.close'), () => pick(false, [...permitPicked]), { style: 'color:inherit' })))
  },
}
/** Which ones it did not happen to: those in another state by their number, those that are gone only by how many. */
function permitFailed(r, key) {
  const gone = (r.failed ?? []).filter((f) => f.gone); const nos = (r.failed ?? []).filter((f) => !f.gone).map((f) => f.no)
  return [nos.length > 0 && t(key, { nos: nos.join(', ') }), gone.length > 0 && t('permit.gone_n', { n: gone.length })].filter(Boolean).join(' · ')
}
async function permitArchive(ids, on) {
  const r = await change('permit.archive', { ids, on })
  if (!r) return
  const left = permitFailed(r, 'permit.archive_failed'); const did = ids.filter((id) => !r.failed?.some((f) => f.id === id))
  say([did.length > 0 && t(on ? 'common.archived' : 'common.restored'), left].filter(Boolean).join(' '), { error: !did.length, ms: left ? 9000 : 7000, act: did.length ? [t('common.undo'), () => change('permit.archive', { ids: did, on: !on })] : null })
}
const permitEmpty = (away) => h('div', { class: 'empty', style: 'padding-top:20px' }, h('h2', {}, t(away ? 'permit.none_open' : 'permit.none')), h('p', {}, t('permit.none_body')), h('div', { class: 'bar', style: 'margin-bottom:12px' }, btn(t('permit.add'), () => permitAsk(), 'go', { icon: 'plus', id: 'permit-add' }), away > 0 && btn(t('permit.archived_show'), () => permitShow({ archived: true, tile: '' }), '', { icon: 'archive', id: 'permit-away' })),
  h('div', { class: 'picks three' }, WS_KINDS.map((k) => h('button', { type: 'button', class: 'pick', onclick: () => permitAsk(null, { type: k }) }, permitArt(PERMIT_ART[k]), h('span', { class: 'strong' }, t(`hazard.${k}`)), sub(t(`permit.for_${k}`))))))
function permitPause(ids, rows) {
  const names = rows.filter((r) => r.status === 'working').map((r) => `${r.no} ${r.title}`)
  return riskSay(t('permit.pause'), t('permit.pause_why'), async (why) => {
    const r = await wsSend('permit.pause', { ids, why }, null)
    if (!r || r.blocked) return r
    permitPicked.clear(); drawAround(drawPage)
    const left = permitFailed(r, 'permit.pause_failed')
    say([(r.n > 0 || !left) && t('permit.paused_n', { n: r.n }), left].filter(Boolean).join(' '), { error: !r.n, ms: left ? 9000 : 6000 })
    return r
  }, { note: h('div', {}, names.map((n) => h('p', { class: 'strong' }, n)), wsNote(t('permit.pause_body'))) })
}

// ---------- a request ----------
const permitHours = (start, end) => { if (!start || !end) return null; const s = asDate(start); const e = asDate(`${start.slice(0, 10)}T${end}`); if (e <= s) e.setDate(e.getDate() + 1); return { ms: e - s, next: dayOf(e.getTime()) !== start.slice(0, 10), end: e.getTime() } }
const permitEnd = (start, type) => typedOf(asDate(start).getTime() + Math.min(4, S.types[type].max) * 36e5).slice(11)
const PERMIT_READ = ['type', 'title', 'zone', 'start', 'end', 'holder']
function permitAsk(r = null, given = {}) {
  const start = r ? typedOf(r.start) : typedOf(Date.now())
  const type = r?.type ?? given.type ?? 'isolation'
  const set = { type, title: '', description: '', zone: '', place: '', equipment: '', start, end: r ? clock(r.end) : permitEnd(start, type), holder: null, crew: [], points: [], extra: {}, notes: '', job: null, risks: [], ...given }
  if (r) for (const k of ['title', 'description', 'zone', 'place', 'equipment', 'holder', 'extra', 'notes', 'job']) set[k] = r[k] ?? set[k]
  if (r) Object.assign(set, { crew: r.crew.map(({ id, name }) => ({ id, name })), points: r.points.map(({ id, name, place, energy }) => ({ id, name, place, energy })), risks: r.risks.map(({ id, title }) => ({ id, title })), extra: { ...r.extra } })
  const it = { text: '' }
  let ownEnd = !!(r || given.end); let marks = {}
  // What stands in the form without the person having touched it. Only that may be emptied or written over by an answer.
  let auto = structuredClone(set)
  const own = (key) => JSON.stringify(set[key]) !== JSON.stringify(auto[key])
  const wait = h('div', { 'aria-live': 'polite' }); const form = h('div')
  const inputs = {}
  const mark = (key) => marks[key] ? { hint: null, error: marks[key] === 'over' ? t('block.too_long', { hours: S.types[set.type].max }) : t(`permit.${marks[key]}`) } : {}
  const seen = (key) => { if (marks[key]) { delete marks[key]; inputs[key]?.closest('.field')?.querySelector('.badline')?.remove() } }
  const autoEnd = () => { if (!ownEnd && set.start) auto.end = set.end = permitEnd(set.start, set.type) }
  const draw = () => {
    const kind = r && r.type === set.type ? r.form : S.types[set.type]
    const length = h('p', { class: 'hint' })
    const measure = () => { const x = permitHours(set.start, set.end); length.className = x && x.ms > kind.max * 36e5 ? 'badline' : 'hint'; length.textContent = !x ? '' : x.ms > kind.max * 36e5 ? t('block.too_long', { hours: kind.max }) : t(x.next ? 'permit.length_next' : 'permit.length', { time: span(x.ms), max: kind.max }) }
    const points = h('div', { class: 'stack', style: 'gap:6px' })
    const drawPoints = () => points.replaceChildren(...set.points.map((p, n) => h('div', { class: 'pointrow' }, wsText(p, 'name', { placeholder: t('permit.point_name'), 'aria-label': t('permit.point_name') }), wsText(p, 'place', { placeholder: t('permit.point_place'), 'aria-label': t('permit.point_place') }), select(p.energy, ['electric', 'valve', 'stored', 'machine'].map((v) => [v, t(`energy.${v}`)]), (v) => { p.energy = v }, { 'aria-label': t('permit.energy') }), icoBtn('x', `${t('common.remove')}: ${p.name}`, () => { set.points.splice(n, 1); drawPoints() }))), h('div', {}, btn(t('permit.point_add'), () => { set.points.push({ name: '', place: '', energy: 'electric' }); drawPoints(); points.querySelector('.pointrow:last-of-type input')?.focus() }, 'soft small', { icon: 'plus' })))
    drawPoints()
    inputs.type = h('div', { class: 'kinds', role: 'group', 'aria-label': t('permit.type') }, WS_KINDS.map((k) => h('button', { type: 'button', 'aria-pressed': set.type === k, onclick: () => { set.type = k; delete marks.type; autoEnd(); draw() } }, svg(WS_ICON[k], 18), t(`hazard.${k}`))))
    inputs.title = wsText(set, 'title', { onchange: () => seen('title') })
    inputs.zone = textBox(set.zone, S.zones, (v) => { set.zone = v; seen('zone') }, { label: t('field.zone') })
    inputs.start = h('input', { type: 'datetime-local', value: set.start, onchange: (e) => { set.start = e.target.value; seen('start'); autoEnd(); inputs.end.value = set.end; measure() } })
    inputs.end = h('input', { type: 'time', value: set.end, onchange: (e) => { set.end = e.target.value; ownEnd = true; seen('end'); measure() } })
    inputs.holder = personBox(set.holder, (v) => { set.holder = v; seen('holder') }, { label: t('field.holder') })
    const extra = kind.extra.map((x) => { const input = x.options ? select(set.extra[x.key] ?? '', [['', t('permit.choose')], ...x.options.map((o) => [o, o])], (v) => { set.extra[x.key] = v }) : wsText(set.extra, x.key); inputs[`extra.${x.key}`] = input; return field(x.label, input, { must: x.must }) })
    measure()
    form.replaceChildren(h('div', { class: 'fields' }, field(t('permit.type'), inputs.type, { all: true, ...mark('type') }), field(t('permit.title'), inputs.title, { must: true, all: true, ...mark('title') }), field(t('field.zone'), inputs.zone, mark('zone')), field(t('permit.place'), inputs.place = textBox(set.place, S.places, (v) => { set.place = v }, { label: t('permit.place') })), field(t('field.equipment'), inputs.equipment = textBox(set.equipment, S.equipment, (v) => { set.equipment = v }, { label: t('field.equipment') })),
      field(t('field.start'), inputs.start, { must: true, ...mark('start') }), h('div', {}, field(t('field.end'), inputs.end, { must: true, ...mark('end') }), length), field(t('field.holder'), inputs.holder, { must: true, ...mark('holder') }), field(t('field.crew'), inputs.crew = crewBox(set.crew, () => {}, { label: t('job.crew_add') }), { all: true }), extra.length > 0 && h('div', { class: 'all ratebox' }, h('p', { class: 'strong', style: 'margin-bottom:8px' }, t('permit.extra', { type: t(`hazard.${set.type}`) })), h('div', { class: 'fields' }, extra)),
      field(t('field.points'), points, { all: true, must: kind.point === 'must', hint: t(kind.point === 'must' ? 'permit.points_must' : 'permit.points_may') }), field(t('field.description'), inputs.description = wsText(set, 'description', { area: true, rows: 2 }), { all: true }), field(t('permit.risks'), wsRiskPicks(set.risks), { all: true }), field(t('permit.job'), permitJob(set), { all: true }), field(t('common.note'), inputs.notes = wsText(set, 'notes', { area: true, rows: 2 }), { all: true })))
  }
  const words = wsText(it, 'text', { id: 'words-text', maxlength: 1000, placeholder: t('permit.words_hint'), 'aria-label': t('permit.words'), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); read() } } })
  const read = () => {
    if (!it.text.trim()) return words.focus()
    wsAsk(wait, 'ai.permit', { text: it.text }, t('permit.words_wait'), async (a) => {
      await TYPED.composing
      // A field hands over what was typed when it is left, and what the person wrote stays.
      const at = document.activeElement; const back = Object.keys(inputs).find((k) => inputs[k].contains(at))
      if (back) at.blur()
      const got = a.set ?? {}; const { extra = {}, ...rest } = got
      const mine = Object.fromEntries(Object.keys(set).map((k) => [k, own(k)]))
      for (const [k, v] of Object.entries(rest)) if (k in set && !['risks', 'job'].includes(k) && !mine[k] && v != null && v !== '') set[k] = v
      for (const [k, v] of Object.entries(extra)) if (!set.extra[k]?.trim() || set.extra[k] === auto.extra[k]) set.extra[k] = v
      marks = {}
      for (const k of PERMIT_READ) {
        const read_ = got[k] != null && got[k] !== ''
        if (mine[k]) continue
        if (k === 'end' && a.over) { set.end = ''; marks.end = 'over' } else if (read_) { if (a.unsure?.includes(k)) marks[k] = 'unsure' }
        else if (k === 'start' || k === 'end') { set[k] = ''; marks[k] = 'unread' }
        else if (!given[k]) marks[k] = k === 'type' || !set[k] ? 'unread' : 'unsure'
      }
      // An end that was not read is for the person to write: a later start must not fill it with a guess.
      ownEnd = mine.end || !!got.end || !!marks.end
      auto = structuredClone({ ...set, ...Object.fromEntries(Object.keys(mine).filter((k) => mine[k]).map((k) => [k, auto[k]])) })
      wait.replaceChildren(strip(Object.keys(marks).length ? '' : 'good', a.by === 'model' ? 'sparkles' : 'circle-check', t(Object.keys(marks).length ? 'permit.words_some' : 'permit.words_done')))
      draw()
      if (back) (inputs[back]?.matches('input, textarea, select') ? inputs[back] : inputs[back]?.querySelector('input, textarea, button'))?.focus({ preventScroll: true })
    })
  }
  draw()
  const m = wsWindow({ title: t(r ? 'permit.edit' : 'permit.add'), size: 'wide', set, go: t(r ? 'common.save' : 'permit.send'), body: h('div', { class: 'stack' }, !r && h('div', { class: 'wordsbox' }, h('label', { for: 'words-text', class: 'strong' }, t('permit.words')), h('div', { class: 'bar', style: 'flex-wrap:nowrap' }, words, btn(t('permit.words_go'), read, 'soft', { icon: 'sparkles', id: 'words-read' })), wsNote(t('common.sent_to_ai')), wait), form),
    async send() {
      const kind = r && r.type === set.type ? r.form : S.types[set.type]
      for (const k of ['title', 'start', 'end', 'holder']) if (!set[k] || !(set[k].trim?.() ?? true)) return wsNeed(inputs[k], t('error.required'))
      const missing = kind.extra.find((x) => x.must && !set.extra[x.key]?.trim())
      if (missing) return wsNeed(inputs[`extra.${missing.key}`], t('block.extra', { label: missing.label }))
      const points = set.points.filter((p) => p.name.trim())
      if (kind.point === 'must' && !points.length) return t('block.point_need')
      if (permitHours(set.start, set.end).ms > kind.max * 36e5) return t('block.too_long', { hours: kind.max })
      const extra = Object.fromEntries(kind.extra.filter((x) => set.extra[x.key]).map((x) => [x.key, set.extra[x.key]]))
      const done = await wsSend('permit.save', { ...(r && { id: r.id, rev: r.rev }), set: { ...set, points, extra, job: set.job?.id ?? null, risks: set.risks.map((x) => x.id) } }, t(r ? 'common.saved' : 'permit.sent'), { reload: !!r, base: r, mine: set, take: (latest) => { if (latest.can.includes('edit')) permitAsk(latest) } })
      if (done?.record && !r) { m.close(true); go('permit', { id: done.record.id }) }
      return done
    } })
}
/** One job, as a chip or a field that finds one. */
function permitJob(set) {
  const chosen = set.job ? [set.job] : []
  const box = h('div')
  const draw = () => box.replaceChildren(chosen.length ? h('span', { class: 'pill chip' }, chosen[0].title, h('button', { type: 'button', class: 'link', 'aria-label': `${t('common.remove')}: ${chosen[0].title}`, onclick: () => { chosen.length = 0; set.job = null; draw() } }, svg('x', 12))) : suggestBox({ label: t('permit.job'), placeholder: t('permit.job_pick'), find: async (q) => (await wsFind('job')(q)).filter((j) => !['done', 'cancelled'].includes(j.status)).slice(0, 8).map((j) => ({ words: j.title, sub: day(j.day), value: { id: j.id, title: j.title } })), onpick: (j) => { chosen.push(j); set.job = j; draw() } }))
  draw()
  return box
}

// ---------- one permit ----------
const PERMIT = { id: null, tab: 'permit', open: {} }
SCREENS.permit = {
  nav: 'permits',
  load: ({ id }) => call('get', { kind: 'permit', id }),
  draw(p, args) {
    if (PERMIT.id !== p.id) Object.assign(PERMIT, { id: p.id, tab: 'permit', open: { 'permit-points': true, 'permit-crew': true, 'permit-readings': true, 'permit-overlaps': p.status === 'asked', 'permit-about': p.status === 'asked' } })
    const can = (what) => p.can.includes(what)
    wsDo(args, { read: () => can('read') && permitRead(p), issue: () => can('issue') && permitIssue(p), resume: () => can('resume') && permitResume(p), extend: () => can('extend') && permitExtend(p), return: () => can('return') && permitReturn(p), close: () => can('close') && permitClose(p) })
    return h('div', { class: 'wrap' }, h('div', { class: 'top' }, wsBack('permits'), h('h1', { class: 'clip', title: p.title }, p.title), h('span', { class: 'sub num nowrap' }, p.no), statusPill('permit', p.status), wsSample(p), gap(), btn(t('permit.tag'), () => saveFile({ what: 'tag', id: p.id, as: 'pdf' }), '', { icon: 'qr-code', id: 'permit-tag' }),
      can('pause') && btn(t('permit.pause'), () => permitPause([p.id], [p]), 'danger', { icon: 'octagon-pause', id: 'permit-pause' }), can('edit') && btn(t('common.edit'), () => permitAsk(p), '', { icon: 'pencil' }), can('resume') && btn(t('permit.resume'), () => permitResume(p), 'go', { id: 'permit-resume' }), can('return') && btn(t('permit.return'), () => permitReturn(p), p.status === 'paused' ? '' : 'go', { id: 'permit-return' }), can('issue') && btn(t('permit.issue'), () => permitIssue(p), 'go', { id: 'permit-issue' }), can('close') && btn(t('permit.close'), () => permitClose(p), 'go', { id: 'permit-close' }),
      moreBtn(() => [can('extend') && [t('permit.extend'), () => permitExtend(p), { icon: 'timer' }], can('again') && [t('permit.again'), () => permitAgain(p), { icon: 'copy' }], [t('common.pdf'), () => saveFile({ what: 'permit', id: p.id, as: 'pdf' }), { icon: 'file-down' }], ['closed', 'cancelled'].includes(p.status) && [t(p.archived ? 'common.restore' : 'common.archive'), () => permitArchive([p.id], !p.archived), { icon: 'archive' }],
        can('cancel') && [t('permit.cancel'), () => riskSay(t('permit.cancel'), t('permit.cancel_why'), (why) => wsSend('permit.cancel', { id: p.id, rev: p.rev, why }, t('did.cancelled'))), { icon: 'ban', danger: true }]])),
    h('ol', { class: 'steps', 'aria-label': t('permit.steps') }, p.steps.map((s) => { const left = s.key === 'work' && s.state === 'now' && permitLive(p); const note = (el) => { el.textContent = wsStage(s.note, s.vars, { ms: Math.max(0, p.end - Date.now()), left: span(p.end - Date.now()), time: span(p.end - Date.now()) }) || t(`job.state_${s.state === 'now' ? 'next' : s.state}`) }; const words = h('span', { class: 'sub' }); if (left) wsTick(words, note); else note(words); return h('li', { class: `step ${s.state === 'wait' ? '' : s.state}`, 'aria-current': s.state === 'now' ? 'step' : null }, h('b', {}, t(`permit.step_${s.key}`)), words) })),
    permitHead(p),
    tabs(PERMIT.tab, [['permit', t('kind.permit')], ['history', t('risk.activity')]], (v) => { PERMIT.tab = v; drawAround(drawPage) }),
    PERMIT.tab === 'history' ? h('section', { class: 'card' }, historyList('permit', p.id)) : h('div', { class: 'halves' }, h('div', { class: 'stack' }, permitPoints(p), permitCrew(p), permitAbout(p)), h('div', { class: 'stack' }, (p.form.reading || p.readings.length > 0) && permitReadings(p), permitOverlaps(p), permitLinked(p), p.tests.length > 0 && h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('permit.tests'))), p.tests.map((x) => h('div', { class: 'line' }, pill(t(x.ok ? 'permit.pass' : 'permit.fail'), x.ok ? 'good' : 'risk'), h('span', { class: 'what' }, x.note, wsSub([x.by?.name, wsWhen(x.at)].filter(Boolean).join(' · ')))))))))
  },
}
function permitHead(p) {
  const live = permitLive(p)
  const shown = live || p.status === 'expired'
  const why = { asked: ['issue', 'permit.before_issue'], paused: ['resume', 'permit.before_resume'], working: ['return', 'permit.before_return'], expired: ['return', 'permit.before_return'] }[p.status]
  const blocks = why ? p.blocks[why[0]] ?? [] : []
  const late = p.next_reading && p.status === 'working'
  return h('section', { class: 'card', style: 'margin-bottom:12px' }, h('div', { class: 'bar timeline' }, h('span', { class: 'strong num' }, wsWhen(p.start)), shown ? wsTick(h('span', { class: 'strong gap', style: 'text-align:center', id: 'permit-left' }), (el) => { el.textContent = p.status === 'expired' ? t('permit.over') : p.start > Date.now() ? t('permit.starts', { at: wsWhen(p.start) }) : t('common.left', { time: span(p.end - Date.now()) }) }) : h('span', { class: 'sub gap', style: 'text-align:center' }, t('permit.takes', { time: span(p.end - p.start) })), h('span', { class: 'strong num' }, dayOf(p.start) === dayOf(p.end) ? clock(p.end) : wsWhen(p.end))),
    wsTick(h('div', { class: 'track big', style: 'margin:8px 0' }, h('i')), (el) => { el.className = `track big ${permitHot(p)}`; el.firstChild.style.width = `${shown ? permitPart(p) * 100 : ['returned', 'closed'].includes(p.status) ? 100 : 0}%` }), live && [wsTurn(p.end), wsTurn(p.end - S.prefs.soon * 60000)], late && wsTurn(p.next_reading),
    p.extended > 0 && wsNote(t('permit.extended', { n: p.extended })),
    p.status === 'paused' && p.pause && strip('risk under', 'octagon-pause', h('span', {}, h('span', { class: 'strong' }, t('permit.paused')), wsSub([has(p.pause.why) ? t(p.pause.why) : p.pause.why, wsWhen(p.pause.at)].filter(Boolean).join(' · ')))),
    p.status === 'expired' && strip('risk under', 'timer', t('permit.expired_note'), btn(t('permit.again'), () => permitAgain(p), 'small')),
    p.status === 'returned' && strip('under', 'flag', h('span', {}, t('permit.returned_note', { test: p.form.test }), p.returned?.note && wsSub(p.returned.note))),
    late && p.form.reading && wsTick(h('div'), (el) => {
      const over = Math.floor((Date.now() - p.next_reading) / 60000)
      if (el.dataset.at === String(over > 0 ? over : 'wait')) return
      el.dataset.at = over > 0 ? over : 'wait'
      el.replaceChildren(strip(over > 0 ? 'risk under' : 'calm under', 'timer', over > 0 ? t('permit.late', { label: p.form.reading.label, time: span(over * 60000), every: span(p.form.reading.every * 60000) }) : t('permit.next_reading', { label: p.form.reading.label, at: wsWhen(p.next_reading) }), btn(t('permit.read'), () => permitRead(p), 'small', { id: 'permit-read' })))
    }),
    blocks.length > 0 && h('div', { style: 'margin-top:10px' }, wsNote(t(why[1])), h('ul', { id: 'permit-blocks' }, wsReasons(blocks))))
}
function permitPoints(p) {
  const left = p.points.filter((x) => !x.ok).length
  const open = p.status === 'asked'
  return wsFold('permit-points', PERMIT.open, t('field.points'), !p.points.length ? pill(t('job.state_skip')) : ['closed', 'cancelled'].includes(p.status) ? sub(t('permit.n_points', { n: p.points.length })) : pill(left ? t('permit.points_left', { n: left }) : t('permit.points_ok', { n: p.points.length }), left ? 'warn' : 'good'),
    p.points.length ? p.points.map((x) => h('div', { class: 'line', 'data-id': `point-${x.id}` }, h('span', { style: x.ok ? 'color:var(--good-ink)' : 'color:var(--ink2)' }, svg(x.ok ? 'lock' : 'lock-open', 17)), h('span', { class: 'what' }, h('span', { class: 'strong' }, x.name), wsSub([x.place, t(`energy.${x.energy}`), x.ok && [t(`method.${x.method}`), x.value].filter(Boolean).join(' '), x.ok && x.by?.name].filter(Boolean).join(' · ')), x.shared && wsSub(t(p.status === 'closed' ? 'permit.kept_locked' : 'permit.shared'))),
      x.ok && !['closed', 'cancelled'].includes(p.status) && pill(t('permit.locked_out'), 'good'), open && btn(t(x.ok ? 'permit.point_again' : 'permit.point_go'), () => permitPoint(p, x), x.ok ? 'small' : 'soft small'))) : wsNote(t('permit.no_points')))
}
function permitPoint(p, x) {
  const set = wsSet(`point:${p.id}:${x.id}`, { method: x.method ?? { electric: 'dead', valve: 'tag', stored: 'vent', machine: 'pin' }[x.energy], value: x.value ?? '', by: x.by ?? S.me }, ['value'])
  const by = personBox(set.by, (v) => { set.by = v }, { label: t('permit.point_by') })
  const value = wsText(set, 'value', { placeholder: t('permit.point_value_hint') })
  wsWindow({ title: t('permit.point_go'), set, go: t('permit.point_go'), body: h('div', { class: 'stack' }, h('p', {}, h('span', { class: 'strong' }, x.name), wsSub([x.place, t(`energy.${x.energy}`)].filter(Boolean).join(' · '))), field(t('permit.method'), select(set.method, ['dead', 'tag', 'pin', 'vent'].map((k) => [k, t(`method.${k}`)]), (v) => { set.method = v }), { must: true }), field(t('permit.point_value'), value), field(t('permit.point_by'), by, { must: true })),
    send: () => set.by ? wsSend('permit.point', { id: p.id, rev: p.rev, point: x.id, ...set }, t('did.checked')) : wsNeed(by, t('error.required')) })
}
function permitCrew(p) {
  const on = p.crew.filter((c) => c.on).length
  const open = permitLive(p)
  const lock = (c) => {
    const set = { lock: c.lock ?? '' }; const input = wsText(set, 'lock', { maxlength: 40 })
    wsWindow({ title: t('permit.lock_on'), set, go: t('permit.lock_on'), body: h('div', { class: 'stack' }, h('p', { class: 'strong' }, c.name), field(t('permit.lock_no'), input, { must: true })), send: () => set.lock.trim() ? wsSend('permit.lock', { id: p.id, who: c.id, on: true, lock: set.lock.trim() }, t('did.locked')) : wsNeed(input, t('error.required')) })
  }
  return wsFold('permit-crew', PERMIT.open, t('field.crew'), on ? pill(t('permit.locks_on', { n: on }), 'warn') : p.crew.length ? sub(t('permit.n_people', { n: p.crew.length })) : null,
    p.crew.length ? p.crew.map((c) => h('div', { class: 'line', 'data-id': `worker-${c.id}` }, avatar(c.name), h('span', { class: 'what strong' }, c.name), sub(c.on ? t('permit.lock_is_on', { no: c.lock }) : c.at ? t('permit.lock_is_off') : t('permit.lock_none')), (c.on ? p.status !== 'closed' : open) && btn(t(c.on ? 'permit.lock_off' : 'permit.lock_on'), () => c.on ? change('permit.lock', { id: p.id, who: c.id, on: false }, { said: t('did.unlocked') }) : lock(c), 'small', { icon: c.on ? 'lock-open' : 'lock' }))) : wsNote(t('permit.no_crew')), p.status === 'asked' && p.crew.length > 0 && wsNote(t('permit.lock_later')), p.can.includes('crew') && h('div', { style: 'margin-top:8px' }, btn(t('permit.crew_edit'), () => permitCrewEdit(p), 'quiet small', { icon: 'user-plus' })))
}
function permitCrewEdit(p) {
  const set = { crew: p.crew.map(({ id, name }) => ({ id, name })), notes: p.notes }
  wsWindow({ title: t('permit.crew_edit'), set, go: t('common.save'), body: h('div', { class: 'stack' }, field(t('field.crew'), crewBox(set.crew, () => {}, { label: t('job.crew_add') })), field(t('common.note'), wsText(set, 'notes', { area: true }))), send: () => wsSend('permit.save', { id: p.id, rev: p.rev, set }, t('common.saved'), { base: p, take: (latest) => { if (latest.can.includes('crew')) permitCrewEdit(latest) } }) })
}
const permitAbout = (p) => wsFold('permit-about', PERMIT.open, t('permit.about'), sub(t(`hazard.${p.type}`)), wsProps([[t('permit.type'), t(`hazard.${p.type}`)], [t('field.description'), p.description], [t('field.zone'), p.zone], [t('permit.place'), p.place], [t('field.equipment'), p.equipment], [t('field.holder'), personName(p.holder)], p.issuer && [t('permit.issuer'), [p.issuer.name, p.issued && wsWhen(p.issued)].filter(Boolean).join(' · ')], ...p.form.extra.map((x) => [x.label, p.extra?.[x.key]]), [t('common.note'), p.notes]]))
function permitReadings(p) {
  return wsFold('permit-readings', PERMIT.open, p.form.reading?.label ?? t('permit.readings'), p.reading_late ? pill(t('permit.reading_late'), 'risk') : p.readings.length ? sub(t('permit.n_readings', { n: p.readings.length })) : null,
    p.readings.length ? [...p.readings].sort((a, b) => b.at - a.at).map((x) => h('div', { class: 'line' }, h('span', { class: 'num nowrap' }, wsWhen(x.at)), h('span', { class: 'what' }, x.value, x.by?.name && h('span', { class: 'sub' }, ` · ${x.by.name}`)), pill(t(x.ok ? 'permit.pass' : 'permit.fail'), x.ok ? 'good' : 'risk'))) : wsNote(t('permit.no_readings')), p.can.includes('read') && h('div', { style: 'margin-top:8px' }, btn(t('permit.read'), () => permitRead(p), 'soft small', { icon: 'plus', ...(p.next_reading && p.status === 'working' ? {} : { id: 'permit-read' }) })))
}
const permitOverlaps = (p) => wsFold('permit-overlaps', PERMIT.open, t('permit.overlaps'), p.overlaps.length ? pill(t('permit.n_overlaps', { n: p.overlaps.length }), 'warn') : sub(t('common.none')), p.overlaps.length ? p.overlaps.map((o) => h('div', { class: 'line', 'data-id': `permit-${o.id}` }, h('span', { class: 'what' }, link(`${o.no} ${o.title}`, () => go('permit', { id: o.id })), wsSub(o.why === 'point' || o.points?.length ? t('permit.same_point', { points: o.points.join(', ') }) : t('permit.same_zone', { zone: o.zone }))))) : wsNote(t('permit.no_overlaps')))
const permitLinked = (p) => wsFold('permit-linked', PERMIT.open, t('permit.linked'), sub([p.job && t('permit.n_jobs', { n: 1 }), p.risks.length > 0 && t('risk.n_risks', { n: p.risks.length }), p.actions.length > 0 && t('risk.n_actions', { n: p.actions.length })].filter(Boolean).join(' · ') || t('common.none')),
  p.job && h('div', { class: 'line' }, svg('hard-hat', 17), h('span', { class: 'what' }, link(p.job.title, () => go('job', { id: p.job.id })))), p.risks.map((r) => h('div', { class: 'line', 'data-id': `risk-${r.id}` }, svg('triangle-alert', 17), h('span', { class: 'what' }, link(r.title, () => go('risk', { id: r.id }))), levelPill(r.left))), wsActions(p.actions), h('div', { style: 'margin-top:8px' }, btn(t('risk.action_add'), () => newAction({ title: '', type: 'corrective', priority: 'medium', place: p.zone, source: { kind: 'permit', id: p.id, title: p.title } }, () => load()), 'soft small', { icon: 'plus' })))

// ---------- what is done to it ----------
async function permitAgain(p) { try { const { set } = await call('permit.again', { id: p.id }); const { start, end, ...same } = set; permitAsk(null, { ...same, job: p.job, risks: p.risks.map(({ id, title }) => ({ id, title })) }) } catch (e) { sayError(e) } }
function permitRead(p) {
  const set = { ok: null, value: '', by: S.me }
  const by = personBox(set.by, (v) => { set.by = v }, { label: t('permit.read_by') })
  const warn = h('div'); const value = wsText(set, 'value', { placeholder: t('permit.value_hint') })
  wsWindow({ title: p.form.reading?.label ?? t('permit.read'), set, go: t('permit.read'), body: h('div', { class: 'stack' }, field(t('permit.value'), value), field(t('control.result'), wsOne(set, 'ok', [[true, t('permit.pass')], [false, t('permit.fail')]], t('control.result'), () => warn.replaceChildren(...(set.ok === false && p.status === 'working' ? [strip('risk', 'octagon-pause', t('permit.fail_note'))] : []))), { must: true }), warn, field(t('permit.read_by'), by, { must: true })),
    send: () => set.ok == null ? t('permit.result_pick') : !set.by ? wsNeed(by, t('error.required')) : wsSend('permit.read', { id: p.id, ...set, value: set.value.trim() }, (r) => t(r.record?.status === 'paused' && set.ok === false ? 'permit.fail_paused' : 'did.read')) })
}
function permitIssue(p) {
  const set = { by: S.me && S.me.id !== p.holder?.id ? S.me : null, checks: p.form.checks.map(() => false), overlap: false }
  const why = h('div', { 'aria-live': 'polite' }); const box = h('div', { class: 'stack' })
  let by
  const reasons = () => {
    const left = set.checks.filter((x) => !x).length
    const own = [p.points.some((x) => !x.ok) && { why: 'block.points', vars: { names: p.points.filter((x) => !x.ok).map((x) => x.name).join(', ') } }, left > 0 && { why: 'block.checks', vars: { n: left } }, p.overlaps.length > 0 && !set.overlap && { why: 'block.overlap', vars: { nos: p.overlaps.map((o) => o.no).join(', ') } }, set.by?.id && set.by.id === p.holder?.id && { why: 'block.same_person' }, p.end <= Date.now() && { why: 'block.ended' }].filter(Boolean)
    return [...own, ...(p.blocks.issue ?? []).filter((b) => !['block.points', 'block.checks', 'block.overlap', 'block.same_person', 'block.ended'].includes(b.why))]
  }
  const show = () => { const r = reasons(); why.replaceChildren(...(r.length ? [h('div', { class: 'whybox' }, wsNote(t('permit.before_issue')), h('ul', {}, wsReasons(r)))] : [])); m.main.disabled = r.length > 0 }
  const draw = () => {
    by = personBox(set.by, (v) => { set.by = v; show() }, { label: t('permit.issuer') })
    box.replaceChildren(h('p', {}, h('span', { class: 'strong' }, p.title), wsSub([p.no, t(`hazard.${p.type}`), p.zone, `${wsWhen(p.start)}–${clock(p.end)}`].filter(Boolean).join(' · '))), h('fieldset', { class: 'checks' }, h('legend', {}, t('permit.checks')), p.form.checks.map((c, n) => checkbox(c, set.checks[n], (v) => { set.checks[n] = v; show() }))),
      p.overlaps.length ? h('fieldset', { class: 'checks warn' }, h('legend', {}, t('permit.overlaps')), p.overlaps.map((o) => h('p', { class: 'sub' }, `${o.no} ${o.title} · `, o.points?.length ? t('permit.same_point', { points: o.points.join(', ') }) : t('permit.same_zone', { zone: o.zone }))), checkbox(t('permit.overlap_ok', { nos: p.overlaps.map((o) => o.no).join(', ') }), set.overlap, (v) => { set.overlap = v; show() })) : '',
      field(t('permit.issuer'), by, { must: true, hint: t('permit.issuer_hint', { name: personName(p.holder) }) }), why)
  }
  const m = wsWindow({ title: t('permit.issue_title'), size: 'mid', set, go: t('permit.issue'), body: box, async send() {
    if (!set.by) return wsNeed(by, t('error.required'))
    const r = await wsSend('permit.issue', { id: p.id, rev: p.rev, by: set.by, checks: set.checks, overlaps: p.overlaps.map((o) => o.id) }, t('did.issued'))
    if (r?.blocked) { // Another permit may have begun while this window was open.
      const now = await call('get', { kind: 'permit', id: p.id }).catch(() => null)
      if (now && JSON.stringify(now.overlaps.map((o) => o.id)) !== JSON.stringify(p.overlaps.map((o) => o.id))) set.overlap = false
      if (now && now.rev !== p.rev) { set.overlap = false; set.checks = now.form.checks.map(() => false) }
      if (now) { p = now; draw(); show(); load() }
    }
    return r
  } })
  draw(); show(); box.querySelector('input[type=checkbox]')?.focus()
}
/** The issuer looks again at every point: before going on and before more time. */
function permitAgainCheck(p, { title, note = null, by: first, extra = [], send }) {
  const set = { by: first && first.id !== p.holder?.id ? first : null, rechecked: false }
  const by = personBox(set.by, (v) => { set.by = v }, { label: t('permit.issuer') })
  wsWindow({ title, set, go: title, body: h('div', { class: 'stack' }, note, extra, p.points.length > 0 && checkbox(t('permit.rechecked', { n: p.points.length }), false, (v) => { set.rechecked = v }), p.points.length > 0 && h('p', { class: 'sub' }, p.points.map((x) => x.name).join(', ')), field(t('permit.issuer'), by, { must: true })),
    send: () => p.points.length && !set.rechecked ? t('block.recheck') : !set.by ? wsNeed(by, t('error.required')) : send({ by: set.by, rechecked: set.rechecked || !p.points.length }) })
}
const permitResume = (p) => permitAgainCheck(p, { title: t('permit.resume'), by: p.issuer, note: [p.pause && h('p', {}, t('permit.paused_for', { why: has(p.pause.why) ? t(p.pause.why) : p.pause.why })), p.blocks.resume?.filter((b) => b.why !== 'block.recheck').length > 0 && h('ul', {}, wsReasons(p.blocks.resume.filter((b) => b.why !== 'block.recheck')))], send: (x) => wsSend('permit.resume', { id: p.id, rev: p.rev, ...x }, t('did.resumed')) })
function permitExtend(p) {
  const top = Date.now() + p.form.max * 36e5
  let end = typedOf(Math.min(p.end + 36e5, top))
  const input = h('input', { type: 'datetime-local', min: typedOf(p.end), max: typedOf(top), value: end, onchange: (e) => { end = e.target.value } })
  permitAgainCheck(p, { title: t('permit.extend'), by: p.issuer, extra: field(t('permit.new_end'), input, { must: true, hint: t('permit.extend_hint', { from: wsWhen(p.end), to: wsWhen(top) }) }), send: (x) => !end || asDate(end).getTime() <= p.end ? wsNeed(input, t('block.later')) : asDate(end).getTime() > top ? wsNeed(input, t('block.too_long', { hours: p.form.max })) : wsSend('permit.extend', { id: p.id, rev: p.rev, ...x, end }, t('did.extended')) })
}
const permitReturn = (p) => riskSay(t('permit.return'), t('permit.return_note'), (note) => wsSend('permit.return', { id: p.id, rev: p.rev, note }, t('did.returned')), { must: false, danger: false, note: [p.blocks.return?.length > 0 && strip('risk', 'lock', p.blocks.return.map(whyText).join(' ')), h('p', {}, t('permit.return_body'))] })
function permitClose(p) {
  const set = wsSet(`close:${p.id}`, { ok: false, note: '', by: [p.issuer, S.me].find((x) => x && x.id !== p.holder?.id) ?? null }, ['note'])
  const by = personBox(set.by, (v) => { set.by = v }, { label: t('permit.issuer') }); const note = wsText(set, 'note', { area: true, placeholder: t('permit.close_hint') })
  const send = (ok) => !set.note.trim() ? wsNeed(note, t('error.required')) : !set.by ? wsNeed(by, t('error.required')) : wsSend('permit.close', { id: p.id, rev: p.rev, by: set.by, ok, note: set.note.trim() }, t(ok ? 'did.closed' : 'permit.test_failed'))
  const m = wsWindow({ title: t('permit.close'), set, go: t('permit.close'), body: h('div', { class: 'stack' }, h('fieldset', { class: 'checks' }, h('legend', {}, t('permit.test')), checkbox(p.form.test, false, (v) => { set.ok = v })), field(t('permit.close_note'), note, { must: true }), field(t('permit.issuer'), by, { must: true })), send: () => set.ok ? send(true) : t('permit.test_need'),
    before: [btn(t('permit.test_fail'), async () => { const r = await send(false); if (typeof r === 'string') m.line.textContent = r; else if (r?.blocked) m.line.textContent = r.blocked.map(whyText).join(' '); else if (r) { WORDS.delete(`close:${p.id}`); m.close(true) } }, 'quiet danger')] })
}
