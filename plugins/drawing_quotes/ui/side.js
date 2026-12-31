// The panel at the right: the facts of the part, what was found on the drawing, the reviews, and the window that adds a finding.

// ---------- a finding in words ----------
const GROUPS = {
  setup: ['number', 'revision', 'name', 'unit'],
  needs: ['material', 'finish', 'spec', 'general_tolerance', 'note'],
  features: ['hole', 'thread', 'countersink', 'counterbore', 'chamfer', 'surface', 'gdt', 'datum', 'weld', 'bend'],
  dims: ['length_tol', 'length', 'diameter_tol', 'diameter', 'radius_tol', 'radius', 'angle_tol', 'angle'],
  areas: ['title_block', 'notes', 'detail', 'section', 'view'],
}
const kindOfFinding = (f) => (f.kind === 'dimension' ? f.value.form ?? 'length' : f.kind)
const rowOf = (f) => (f.kind === 'dimension' ? `${f.value.form ?? 'length'}${f.value.tol ? '_tol' : ''}` : f.kind)
const kindName = (f) => t(`kind.${kindOfFinding(f)}`)
const unsure = (f) => f.by !== 'person' && (f.proof === 'check' || f.proof === 'image')
const unitOf = (f) => f.value.unit ?? (f.inch ? 'in' : 'mm')
const plain = (n) => num(n, 5)
function tolText(tol) {
  if (!tol) return ''
  if (tol.type === 'pm') return `±${plain(tol.up)}`
  if (tol.type === 'sep') return `+${plain(tol.up)} −${plain(tol.down)}`
  if (tol.type === 'limit') return `${plain(tol.down)}~${plain(tol.up)}`
  if (tol.type === 'fit') return tol.fit
  return ''
}
/** One whole sentence for each kind: a clause that is not there is left out by the sentence itself, so every language orders it its own way. */
function meaning(f) {
  const { tol } = f.value
  // The value itself is the limit.
  if (tol?.type === 'max' || tol?.type === 'min') return t(`value.at_${tol.type}`, { what: meaning({ ...f, value: { ...f.value, tol: null } }) })
  const v = f.value, u = unitOf(f), long = (n) => (n == null ? '' : `${plain(n)} ${u}`), deg = (n) => (n == null ? '' : `${plain(n)}°`)
  const tail = { n: v.count || 1, t: v.tol ? 1 : 0, tol: tolText(v.tol), go: v.through ? 2 : v.depth != null ? 1 : 0, depth: long(v.depth) }
  switch (f.kind) {
    case 'dimension': return t(`value.${v.form ?? 'length'}`, { ...tail, v: v.form === 'angle' ? deg(v.value) : long(v.value), r: v.role === 'basic' ? 1 : v.role === 'critical' ? 2 : v.role === 'reference' ? 3 : 0, m: v.mark === 'typ' ? 1 : v.mark === 'stock' ? 2 : 0 })
    case 'hole': return t('value.hole', { ...tail, d: long(v.d) })
    case 'thread': return t('value.thread', { ...tail, grade: v.grade ?? '', p: v.pitch != null ? 1 : 0, pitch: long(v.pitch), left: v.hand === 'left' ? 1 : 0 })
    case 'countersink': return t('value.countersink', { ...tail, d: long(v.d), a: v.angle != null ? 1 : 0, angle: deg(v.angle) })
    case 'counterbore': return t('value.counterbore', { ...tail, d: long(v.d) })
    case 'chamfer': return t('value.chamfer', { ...tail, a: long(v.a), two: v.b != null && v.b !== v.a ? 1 : 0, b: long(v.b), w: v.angle != null ? 1 : 0, angle: deg(v.angle) })
    case 'surface': return t('value.surface', { grade: v.grade ?? '', cut: v.removal == null ? 0 : v.removal ? 1 : 2 })
    case 'gdt': return (v.rows ?? []).map((r) => t('value.gdt', { name: t(`gdt.${r.symbol}`), tol: long(r.tol), dia: r.dia ? 1 : 0, k: (r.datums ?? []).length, datums: (r.datums ?? []).join(', ') })).join(' ')
    case 'datum': return t('value.datum', { letter: v.letter ?? f.text })
    case 'bend': return t('value.bend', { up: v.way === 'up' ? 1 : v.way === 'down' ? 2 : 0, a: v.angle != null ? 1 : 0, angle: deg(v.angle), k: v.r != null ? 1 : 0, r: long(v.r) })
    case 'finish': return v.word ? t('value.finish', { word: t(`word.${v.word}`) }) : ''
    case 'unit': return v.unit ? t(`value.unit_${v.unit}`) : ''
    default: return ''
  }
}
// Drawn here, since the fonts of Windows lack half of them.
const SIGNS = {
  position: '<circle cx="8" cy="8" r="4"/><path d="M8 1v14M1 8h14"/>', flatness: '<path d="M5 4h10l-4 8H1z"/>', straightness: '<path d="M1 8h14"/>', circularity: '<circle cx="8" cy="8" r="5"/>', cylindricity: '<circle cx="8" cy="8" r="3.500"/><path d="M2 13 6.500 3M9.500 13 14 3"/>',
  profile_line: '<path d="M2 11a6 6 0 0 1 12 0"/>', profile_surface: '<path d="M2 11a6 6 0 0 1 12 0z"/>', perpendicularity: '<path d="M8 2v11M2 13h12"/>', parallelism: '<path d="M4 13 7.500 3M8.500 13 12 3"/>', angularity: '<path d="M14 13H2L12 4"/>',
  runout: '<path d="M3 13 12 4M7 4h5v5"/>', total_runout: '<path d="M1 13 7 5M3.500 5H7v3.500M7 13l6-8M9.500 5H13v3.500M1 13h6"/>', concentricity: '<circle cx="8" cy="8" r="6"/><circle cx="8" cy="8" r="3"/>', symmetry: '<path d="M4 5h8M1 8h14M4 11h8"/>',
}
function sign(name) {
  const s = h('span', { class: 'sign', 'aria-hidden': 'true' })
  s.innerHTML = `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.400" stroke-linejoin="round">${SIGNS[name] ?? ''}</svg>`
  return s
}
/** As it is drawn: a feature control frame has its cells, everything else is the text of the drawing. */
function calloutOf(f) {
  if (f.kind !== 'gdt' || !f.value.rows?.length) return f.text
  return h('span', { class: 'frame', role: 'img', 'aria-label': f.text }, f.value.rows.map((r) => h('span', {}, h('i', {}, sign(r.symbol)), h('i', {}, `${r.dia ? 'Ø' : ''}${plain(r.tol)}${(r.mods ?? []).map((m) => ({ M: 'Ⓜ', L: 'Ⓛ' })[m] ?? ` ${m}`).join('')}`), (r.datums ?? []).map((d) => h('i', {}, d)))))
}
/** What a new rule starts from: the signal this finding would give. */
function ruleFrom(f) {
  const v = f.value, unit = unitOf(f), one = (c) => ({ name: '', about: '', cases: [{ all: [{ value2: null, unit: null, count: null, ...c }] }], answers: [], assignee: '', on: true })
  const small = (tol) => (tol.type === 'limit' ? Math.round(((tol.up - tol.down) / 2) * 1e6) / 1e6 : tol.up && tol.down ? Math.min(tol.up, tol.down) : tol.up || tol.down || 0)
  if (f.kind === 'dimension' || f.kind === 'hole') {
    const form = f.kind === 'hole' ? 'diameter' : v.form ?? 'length'
    if (v.tol?.type === 'fit') return one({ see: 'fit', op: 'has', value: null })
    if (v.tol && !['max', 'min'].includes(v.tol.type)) return one({ see: `tol_${form}`, op: 'le', value: small(v.tol), unit: form === 'angle' ? 'deg' : unit })
    return one({ see: f.kind === 'hole' ? 'hole' : form, op: 'ge', value: f.kind === 'hole' ? v.d : v.value, unit: form === 'angle' ? 'deg' : unit })
  }
  if (f.kind === 'gdt') return one({ see: 'tol_gdt', op: 'le', value: Math.min(...v.rows.map((r) => r.tol)), unit })
  if (GROUPS.features.includes(f.kind)) return one({ see: f.kind, op: 'has', value: null })
  if (f.kind === 'finish' && v.word && v.word !== 'other') return one({ see: 'finish', op: 'has', value: v.word })
  return f.group === 'areas' || f.group === 'setup' ? null : one({ see: 'text', op: 'has', value: f.text.slice(0, 80) })
}

// ---------- the panel ----------
const asksToRead = (part) => !!part && !locked(part) && !S.defaults.asked && part.files.some((f) => f.state === 'unread')
const openReviews = (part) => part.reviews.filter((r) => r.state === 'open')
/** How the panel of a part begins. */
const freshSide = (id, side) => ({ sideOf: id, side, look: false, past: null, rv: { state: 'open', who: '', kind: '' }, cand: {} })
function sideOf(part) {
  if (U.sideOf !== part.id) {
    const main = fileOf(part)
    Object.assign(U, freshSide(part.id, !main ? 'info' : main.state === 'read' && openReviews(part).length ? 'review' : 'found'))
  }
  return U.side
}
function sidePane(part) {
  const on = sideOf(part), left = openReviews(part).length, file = fileOf(part)
  const tab = (name, extra) => h('button', { type: 'button', role: 'tab', id: `side-${name}`, 'aria-selected': on === name, 'aria-controls': 'side-pane', onclick: () => { U.side = name; draw(); byId('side-pane').scrollTop = 0 } }, t(`info.tab.${name}`), extra)
  return h('aside', { class: 'side', 'aria-label': t('info.side') },
    h('div', { role: 'tablist' }, tab('info'), tab('found', part.findings.length > 0 && h('span', { class: 'count' }, num(part.findings.length))), tab('review', left > 0 && h('span', { class: 'count hot' }, num(left)))),
    h('div', { class: file?.state === 'reading' ? 'busy' : 'still' }),
    h('div', { class: 'pane', id: 'side-pane', role: 'tabpanel', 'aria-labelledby': `side-${on}`, 'data-part': part.id },
      locked(part) && h('div', { class: 'note lock' }, h('span', {}, svg('lock', 14), t('info.locked')), btn(t('part.reopen'), () => send('price.reopen', { part: part.id }), '', { id: 'reopen-side' })),
      on === 'info' ? infoPane(part) : on === 'found' ? foundPane(part) : reviewPane(part)))
}

// ---------- the facts ----------
const NEXT = { number: 'revision', revision: 'name', name: 'material', material: 'process', process: 'x', x: 'y', y: 'z', z: 'volume', volume: 'removal', removal: 'area', area: 'finish', customer: 'quote_number', quote_number: 'assignee', assignee: 'note' }
const moveOn = (key) => { const at = byId(`f-${NEXT[key]}`); if (at?.disabled) moveOn(NEXT[key]); else at?.focus() }
/** What the field held when the person began to type. Changed by somebody since then, the server is asked with the `rev` of that time. */
let BASE = null
const begin = (key) => { if (BASE?.key !== key || BASE.part !== U.part.id) BASE = { key, part: U.part.id, was: JSON.stringify(U.part[key]), rev: U.part.rev } }
const end = (key) => { if (BASE?.key === key) BASE = null }
async function save(key, set, field) {
  const base = BASE?.key === key && BASE.part === U.part.id && BASE.was !== JSON.stringify(U.part[key]) ? BASE.rev : U.part.rev
  BASE = null
  const text = field?.value
  const answer = await change(set, base)
  if (answer && field) TYPED.saved(field, text)
  return answer
}
/** The value the drawing offers, first, and what else of the same kind stands on it. */
function offers(part, key) {
  const s = part.suggestions[key]
  if (!s || s.state !== 'open') return []
  return [...new Set([s.value, ...part.findings.filter((f) => f.kind === key).map((f) => f.text)])]
}
const settleOffer = (part, key, state, value) => send('part.suggestion', { id: part.id, field: key, state, ...(value == null ? {} : { value }) })
/** `shown` turns the stored value into what the field shows, `read` the other way: undefined when it cannot be. */
function factField(part, key, { max, shown = (v) => v ?? '', read = (s) => s.trim(), offerText = (v) => v, small = false, extra = {} } = {}) {
  const shut = locked(part), value = shown(part[key]), all = shut ? [] : offers(part, key), s = part.suggestions[key]
  const at = () => Math.min(U.cand[key] ?? 0, all.length - 1)
  const offered = all.length > 0 && offerText(all[at()]) !== value
  const accept = async (then) => { const chosen = all[at()]; if (then) U.focus = `#f-${NEXT[key]}`; delete U.cand[key]; await settleOffer(part, key, 'accepted', chosen) }
  const input = h('input', {
    class: `field${offered && !value ? ' offered' : ''}`, type: 'text', id: `f-${key}`, value, maxlength: max, autocomplete: 'off', spellcheck: 'false', readOnly: shut, 'aria-label': t(`info.${key}`), placeholder: offered && !value ? offerText(all[at()]) : '', title: offered && !value ? t('info.offer_keys') : null, ...extra,
    oninput: () => begin(key), onblur: () => end(key),
    onchange: async (e) => {
      const next = read(e.target.value)
      if (next === undefined) { e.target.setAttribute('aria-invalid', 'true'); return say(t('error.bad_number'), { error: true }) }
      if (JSON.stringify(next) !== JSON.stringify(part[key])) await save(key, { [key]: next }, e.target)
    },
    onkeydown: (e) => {
      if (e.isComposing) return
      const empty = !e.target.value
      if (offered && empty && (e.key === 'ArrowDown' || e.key === 'ArrowUp') && all.length > 1) { e.preventDefault(); U.cand[key] = (at() + (e.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length; e.target.placeholder = offerText(all[at()]) }
      if (offered && empty && e.key === 'Delete') { e.preventDefault(); settleOffer(part, key, 'rejected') }
      if (e.key === 'Enter') { e.preventDefault(); if (offered && empty) accept(true); else moveOn(key) }
    },
  })
  const buttons = (words) => [h('button', { class: 'icon s yes', type: 'button', tabindex: value ? null : '-1', 'aria-label': t('info.accept', { v: words }), title: t('info.accept', { v: words }), onclick: () => accept(false) }, svg('check', 14)), h('button', { class: 'icon s', type: 'button', tabindex: value ? null : '-1', 'aria-label': t('info.reject', { v: words }), title: t('info.reject', { v: words }), onclick: () => settleOffer(part, key, 'rejected') }, svg('x', 14))]
  return [
    h('div', { class: 'fact' + (offered && !value ? ' has-offer' : '') }, input, offered && !value && h('span', { class: 'yesno' }, buttons(offerText(all[at()])))),
    offered && value && !small && h('div', { class: 'offer' }, svg('spark', 13), h('span', { class: 'mono' }, offerText(all[at()])), h('span', { class: 'gap' }), buttons(offerText(all[at()]))),
    !shut && s?.state === 'rejected' && !small && h('button', { class: 'link', type: 'button', onclick: () => settleOffer(part, key, 'open') }, t('info.offer_again', { v: offerText(s.value) })),
  ]
}
const row = (key, field, extra) => h('div', { class: 'fact-row' }, h('label', { for: `f-${key}` }, t(`info.${key}`)), h('div', { class: 'value' }, field, extra))
const cube = { mm: 1, in: INCH ** 3 }, square = { mm: 1, in: INCH ** 2 }
const measure = (per) => ({ shown: (v) => (v == null ? '' : num(v / per, 4)), read: (s) => { if (!s.trim()) return null; const n = readNumber(s); return n == null ? undefined : n * per } })

function infoPane(part) {
  const shut = locked(part), u = part.unit
  const sizes = { shown: (v) => len(v, u), read: (s) => { if (!s.trim()) return null; const mm = toMm(s, u); return mm == null ? undefined : mm }, offerText: (v) => len(Number(v), u), small: true, extra: { inputmode: 'decimal' } }
  const rows = S.parts, after = rows[rows.findIndex((r) => r.id === part.id) + 1]
  return [
    h('div', { class: 'facts' },
      row('number', factField(part, 'number', { max: 80 }), part.twin && h('button', { class: 'link', type: 'button', id: 'twin', onclick: () => openPart(part.twin.id) }, t('info.twin'))),
      row('revision', factField(part, 'revision', { max: 20 })),
      row('name', factField(part, 'name', { max: 200 })),
      row('material', materialField(part)),
      row('process', h('select', { class: 'field', id: 'f-process', 'aria-label': t('info.process'), disabled: shut, onchange: (e) => setProcess(part, Number(e.target.value)) }, (!part.process_id || !namesFor(S.processes, part).some((p) => p.id === part.process_id)) && h('option', { value: '', selected: true, disabled: true }, part.process || t('info.choose')), namesFor(S.processes, part).map((p) => h('option', { value: p.id, selected: p.id === part.process_id }, p.name))))),
    h('section', { class: 'sect' },
      h('header', {}, h('h3', {}, t('info.size')), h('span', { class: 'gap' }), !shut && candidatesFor(part).length > 0 && btn(t('info.pick_sizes'), () => sizesDialog(part), 'quiet small', { id: 'pick-sizes' }),
        h('div', { class: 'seg small', role: 'group', 'aria-label': t('info.unit') }, ['mm', 'in'].map((x) => h('button', { type: 'button', id: `unit-${x}`, 'aria-pressed': u === x, disabled: shut, onclick: () => u !== x && change({ unit: x }) }, x)))),
      h('div', { class: 'xyz' }, ['x', 'y', 'z'].map((k) => h('div', { class: `axis a${k}` }, h('label', { for: `f-${k}` }, k.toUpperCase()), factField(part, k, sizes)))),
      !shut && ['x', 'y', 'z'].filter((k) => part.suggestions[k]?.state === 'rejected').map((k) => h('button', { class: 'link', type: 'button', onclick: () => settleOffer(part, k, 'open') }, t('info.offer_again', { v: `${k.toUpperCase()} ${sizes.offerText(part.suggestions[k].value)}` }))),
      row('volume', factField(part, 'volume', { ...measure(cube[u]), extra: { inputmode: 'decimal' } }), h('span', { class: 'unit' }, `${u}³`)),
      row('removal', removalField(part), h('span', { class: 'unit' }, '%')),
      row('area', factField(part, 'area', { ...measure(square[u]), extra: { inputmode: 'decimal' } }), h('span', { class: 'unit' }, `${u}²`))),
    h('div', { class: 'facts' },
      row('finish', finishField(part)),
      row('customer', customerField(part)),
      row('quote_number', factField(part, 'quote_number', { max: 60 })),
      row('assignee', peopleField(part.assignee, t('info.assignee'), (assignee) => save('assignee', { assignee }), { id: 'f-assignee', readOnly: shut }, 'assignee')),
      row('note', h('textarea', { class: 'field area', id: 'f-note', rows: 3, maxlength: 4000, value: part.note, readOnly: shut, 'aria-label': t('info.note'), oninput: () => begin('note'), onblur: () => end('note'), onchange: (e) => save('note', { note: e.target.value }, e.target) }))),
    filesBlock(part),
    after && btn([t('info.next'), svg('arrow', 14)], () => { Object.assign(U, freshSide(after.id, 'info'), { focus: '#f-number' }); openPart(after.id) }, 'wide', { id: 'next-part' }),
  ]
}
function removalField(part) {
  // It is a share of the outer size.
  const off = !locked(part) && [part.x, part.y, part.z].includes(null)
  return h('div', { class: 'fact' }, h('input', { class: 'field', type: 'text', inputmode: 'decimal', id: 'f-removal', readOnly: locked(part), disabled: off, placeholder: off ? t('info.removal_needs') : '', title: off ? t('info.removal_needs') : null, 'aria-label': t('info.removal'), value: part.removal_bp == null ? '' : num(part.removal_bp / 100, 2), oninput: () => begin('removal_bp'), onblur: () => end('removal_bp'),
    onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); moveOn('removal') } },
    onchange: (e) => { const s = e.target.value, bp = s.trim() ? toBp(s) : null; if (s.trim() && bp == null) return say(t('error.bad_number'), { error: true }); save('removal_bp', { removal_bp: bp }, e.target) } }))
}
/** The sample brings a material and a process of its own, under the same names as those of the person: only those of its own kind are offered. */
function namesFor(list, part) {
  const own = new Map()
  for (const x of list) if ((!x.sample || part.sample) && (!own.has(x.name) || x.sample === part.sample)) own.set(x.name, x)
  return [...own.values()]
}
function materialField(part) {
  const s = part.suggestions.material, shut = locked(part)
  const same = (a, b) => a.toLocaleLowerCase() === b.toLocaleLowerCase()
  const open = !shut && s?.state === 'open' && !same(s.value, part.material)
  const all = namesFor(S.materials, part), known = open && all.some((m) => same(m.name, s.value))
  const accept = () => settleOffer(part, 'material', 'accepted')
  const pickIt = (i) => { if (i.id === 'offer') return accept(); const m = all.find((x) => same(x.name, i.text)); return save('material', m ? { material_id: m.id } : { material_id: null, material: i.text }) }
  return [
    shut ? h('input', { class: 'field', id: 'f-material', readOnly: true, value: part.material, 'aria-label': t('info.material') })
      : suggestField({ label: t('info.material'), value: part.material, find: (q) => [open && !q && { text: s.value, id: 'offer', hint: t('info.from_drawing') }, ...holding(all.map((m) => m.name), q === part.material ? '' : q).map((text) => ({ text }))].filter(Boolean), onpick: pickIt, onbegin: () => begin('material'), onend: () => end('material'), extra: { id: 'f-material', maxlength: 120, placeholder: t('info.choose'), onkeydown: (e) => { if (e.key !== 'Enter') return; e.preventDefault(); if (open && !e.target.value) { U.focus = '#f-process'; accept() } else moveOn('material') } } }),
    open && h('div', { class: 'offer' }, svg('spark', 13), h('span', { class: 'mono' }, s.value), h('span', { class: 'gap' }), btn(t(known ? 'info.take' : 'info.take_new'), accept, 'quiet small', { id: 'take-material' }), icoBtn('x', t('info.reject', { v: s.value }), () => settleOffer(part, 'material', 'rejected'), {}, 's')),
    !shut && s?.state === 'rejected' && h('button', { class: 'link', type: 'button', onclick: () => settleOffer(part, 'material', 'open') }, t('info.offer_again', { v: s.value })),
  ]
}
/** The finishes with what is being saved: a second change begins where the first one ends, also before that is answered. */
let finishes = null
function editFinishes(part, edit) {
  const list = edit(finishes?.part === part.id ? finishes.list : U.part.finishes), mine = { part: part.id, list }
  finishes = mine
  return change({ finishes: list }).finally(() => { if (finishes === mine) finishes = null })
}
function finishField(part) {
  const shut = locked(part), words = ['anodize', 'plating', 'heat', 'paint', 'passivate', 'deburr'].map((w) => t(`word.${w}`))
  const have = part.finishes
  return h('div', { class: 'chips' }, have.map((f) => h('span', { class: 'tag' }, f, !shut && h('button', { type: 'button', class: 'chip-x', 'aria-label': t('info.remove_finish', { f }), onclick: () => editFinishes(part, (now) => now.filter((x) => x !== f)) }, svg('x', 12)))),
    !shut && suggestField({ label: t('info.finish'), value: '', find: (q) => holding(words.filter((w) => !have.includes(w)), q).map((text) => ({ text })), onpick: (i) => i.text && editFinishes(part, (now) => (now.includes(i.text) ? now : [...now, i.text])), extra: { id: 'f-finish', maxlength: 80, placeholder: t(have.length ? 'info.finish_more' : 'info.finish_none') } }))
}
function customerField(part) {
  if (locked(part)) return h('input', { class: 'field', id: 'f-customer', readOnly: true, value: part.customer, 'aria-label': t('info.customer') })
  return suggestField({ label: t('info.customer'), value: part.customer,
    find: async (q) => { const own = holding(S.known.customers, q).map((text) => ({ text })); const { items } = await call('others.customers', { q }).catch(() => ({ items: [] })); return [...items.map((i) => ({ text: i.name, id: i.id, hint: t('info.from_customers') })), ...own.filter((o) => !items.some((i) => i.name === o.text))] },
    onpick: (i) => save('customer', { customer: i.text, customer_ref: i.id ? { plugin: 'customer_management', id: i.id } : null }), onbegin: () => begin('customer'), onend: () => end('customer'), extra: { id: 'f-customer', maxlength: 120 } })
}
/** A person's name, with the names known here and those of the personnel records. */
function peopleField(value, label, onpick, extra = {}, key = null) {
  if (extra.readOnly) return h('input', { class: 'field', value, 'aria-label': label, ...extra })
  return suggestField({ label, value, find: async (q) => { const { items } = await call('others.people').catch(() => ({ items: [] })); return [...holding(items, q).map((text) => ({ text, hint: t('info.from_people') })), ...holding(S.known.people.filter((p) => !items.includes(p)), q).map((text) => ({ text }))] }, onpick: (i) => onpick(i.text), onbegin: () => key && begin(key), onend: () => end(key), extra: { maxlength: 80, ...extra } })
}
function setProcess(part, id) {
  const run = async (how) => { if (await send('part.process', { id: part.id, rev: U.part.rev, process: id, how }) && how === 'replace' && had) say(t('info.process_replaced'), { act: [t('app.undo'), () => send('cost.undo', { part: part.id })] }) }
  const had = part.cost.operations.length > 0
  if (!had) return run('replace')
  const name = S.processes.find((p) => p.id === id)?.name
  const it = dialog({ title: t('info.process_ask', { name }), width: 460, id: 'process-ask', onclose: () => draw(),
    body: () => h('p', {}, t('info.process_body')),
    foot: () => [btn(t('app.cancel'), () => it.close(), 'quiet'), h('span', { class: 'gap' }), btn(t('info.process_keep'), () => { it.close(); run('keep') }), btn(t('info.process_replace'), () => { it.close(); run('replace') }, 'main')] })
}
const candidatesFor = (part) => part.findings.filter((f) => f.kind === 'dimension' && ['length', 'diameter'].includes(f.value.form) && f.value.value > 0)
/** Taking X, Y and Z from what was found. A diameter fills X and Y, since a round part is as wide as it is deep. */
function sizesDialog(part) {
  const mm = (f) => (unitOf(f) === 'in' ? f.value.value * INCH : f.value.value)
  const seen = new Map()
  for (const f of candidatesFor(part)) { const k = `${f.value.form} ${mm(f)}`; if (!seen.has(k)) seen.set(k, f) }
  const all = [...seen.values()].sort((a, b) => mm(b) - mm(a)).slice(0, 80)
  const { rev } = part, was = { x: part.x, y: part.y, z: part.z }, now = { ...was }
  let axis = ['x', 'y', 'z'].find((k) => now[k] == null) ?? 'x'
  const it = dialog({ title: t('info.pick_sizes'), width: 440, id: 'sizes',
    body: () => [
      h('div', { class: 'xyz pickers', role: 'group' }, ['x', 'y', 'z'].map((k) => h('button', { type: 'button', class: `axis a${k}`, 'aria-pressed': axis === k, onclick: () => { axis = k; it.redraw() } }, h('b', {}, k.toUpperCase()), h('span', { class: 'mono' }, now[k] == null ? '—' : `${len(now[k], part.unit)} ${part.unit}`)))),
      h('p', { class: 'hint', style: 'margin:12px 0 8px' }, t('info.pick_into', { axis: axis.toUpperCase() })),
      h('div', { class: 'why-row p-dims' }, all.map((f) => h('button', { class: 'pill p-dims', type: 'button', 'data-id': f.id, onclick: () => { if (f.value.form === 'diameter') { now.x = now.y = mm(f); axis = 'z' } else { now[axis] = mm(f); axis = { x: 'y', y: 'z', z: 'x' }[axis] } it.redraw() } }, h('span', { class: 'mono' }, f.text))))],
    foot: () => [h('span', { class: 'gap' }), btn(t('app.cancel'), () => it.close(), 'quiet'), btn(t('info.put_sizes'), () => {
      it.close()
      const set = Object.fromEntries(Object.entries(now).filter(([k, v]) => v !== was[k]))
      if (Object.keys(set).length) change(set, Object.keys(set).some((k) => U.part[k] !== was[k]) ? rev : U.part.rev)
    }, 'main', { id: 'put-sizes' })] })
}
const sizeText = (n) => (n >= 1048576 ? `${num(n / 1048576, 1)} MB` : `${num(Math.max(1, Math.round(n / 1024)))} KB`)
function filesBlock(part) {
  const shown = fileOf(part)?.id
  return h('section', { class: 'sect' },
    h('header', {}, h('h3', {}, t('file.title')), h('span', { class: 'gap' }), !locked(part) && btn([svg('plus', 14), t('file.add')], () => pickFiles(part.id), 'quiet small', { id: 'file-add' })),
    !part.files.length && h('p', { class: 'hint' }, t('file.none')),
    h('div', { class: 'files', id: 'files' }, part.files.map((f) => h('div', { class: 'file', 'data-id': f.id },
      h('button', { type: 'button', class: 'open', 'aria-current': String(f.id === shown), onclick: () => { Object.assign(V, { file: f.id, n: 1, page: null, wait: null, pop: null, find: null }); draw() } }, svg('file', 16),
        h('span', { class: 'what' }, h('b', {}, f.name), h('small', {}, [f.is_main && part.files.length > 1 && t('file.main'), sizeText(f.size), t('file.pages', { n: f.pages }), t(`file.state.${f.state}`)].filter(Boolean).join(' · ')))),
      !locked(part) && icoBtn('more', t('file.more', { name: f.name }), (e) => menu(e.currentTarget, [
        !f.is_main && { icon: 'star', text: t('file.make_main'), act: () => send('file.main', { id: f.id }) },
        f.state !== 'reading' && { icon: 'spark', text: t(f.state === 'read' ? 'read.again' : f.state === 'paused' ? 'read.rest' : 'read.ai'), act: () => readFile(f, f.state === 'read') },
        { icon: 'bin', text: t('file.delete'), danger: true, act: () => deleteFile(f) }].filter(Boolean)), { 'aria-haspopup': 'menu' }, 's')))))
}
async function deleteFile(f) {
  if (!await confirmAsk(t('file.delete_ask', { name: f.name }), t('file.delete_body'), t('file.delete'), true)) return
  if (await send('file.delete', { id: f.id })) { for (const k of [...PAGE_CACHE.keys()]) if (k.startsWith(`${f.id}/`)) PAGE_CACHE.delete(k); V.file = null; draw() }
}

// ---------- reading the drawing ----------
const readFile = (file, again = false, at_once = false) => send('read.start', { file: file.id, ...(again ? { again: true } : {}), ...(at_once ? { at_once: true } : {}) })
function readingNote(part, file) {
  if (!file || locked(part)) return null
  if (file.state === 'unread') {
    if (S.defaults.asked) return h('div', { class: 'note' }, h('b', {}, t('read.unread')), h('div', { class: 'go' }, btn(t('read.ai'), (e) => pressed(e, () => readFile(file)), '', { id: 'read-ai' }), btn([svg('pen', 14), t('draw.pen')], () => { V.tool = 'pen'; draw() }, 'quiet')))
    return h('div', { class: 'note ask' }, h('b', {}, t('read.ask')), h('p', {}, t('read.ask_body')),
      h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'read-always', checked: !!U.always, onchange: (e) => { U.always = e.target.checked } }), t('read.always')),
      h('div', { class: 'go' }, btn(t('read.ai'), (e) => pressed(e, () => readFile(file, false, !!U.always)), 'main', { id: 'read-ai' }), btn(t('read.self'), async () => { if (await send('read.skip', { file: file.id })) { U.side = 'info'; U.focus = '#f-number'; draw() } }, '', { id: 'read-self' })))
  }
  if (file.state === 'reading') return h('div', { class: 'note ai', role: 'status' }, h('b', {}, spin(), t('read.now', { n: Math.min(file.read_pages + 1, file.to_read), all: file.to_read })), h('div', { class: 'go' }, btn(t('read.stop'), (e) => pressed(e, () => send('read.stop', { file: file.id })), '', { id: 'read-stop' })))
  if (file.state === 'paused') return h('div', { class: 'note' }, h('b', {}, t('read.paused', { n: file.read_pages, all: file.to_read })), h('div', { class: 'go' }, btn(t('read.rest'), (e) => pressed(e, () => readFile(file)), '', { id: 'read-rest' })))
  if (file.state === 'failed') return h('div', { class: 'note warn' }, h('b', {}, t('read.failed')), h('p', {}, t('read.failed_body')), h('div', { class: 'go' }, btn([svg('pen', 14), t('draw.pen')], () => { V.tool = 'pen'; draw() }, '', { id: 'read-pen' }), btn(t('read.again'), (e) => pressed(e, () => readFile(file, true)), 'quiet', { id: 'read-again' })))
  return h('div', { class: 'way' }, h('span', {}, file.way && t(`read.way.${file.way}`), file.pages > PAGES_MAX && h('small', {}, t('read.first_ten'))), btn(t('read.again'), (e) => pressed(e, () => readFile(file, true)), 'quiet small', { id: 'read-again' }))
}

// ---------- what was found ----------
function foundPane(part) {
  const file = fileOf(part), many = part.findings.filter(unsure).length
  if (!many) U.look = false
  const groups = new Map(Object.keys(GROUPS).map((g) => [g, new Map()]))
  for (const f of part.findings) {
    if (U.look && !unsure(f)) continue
    const rows = groups.get(f.group), at = rowOf(f), same = `${f.text} ${f.inch}`
    if (!rows.has(at)) rows.set(at, new Map())
    const pills = rows.get(at)
    if (pills.has(same)) pills.get(same).push(f); else pills.set(same, [f])
  }
  const chosen = new Set(V.pop?.ids ?? [])
  return [
    readingNote(part, file),
    many > 0 && h('button', { class: 'btn look-only', type: 'button', id: 'only-unsure', 'aria-pressed': !!U.look, onclick: () => { U.look = !U.look; draw() } }, t('found.unsure', { n: many })),
    h('div', { id: 'found' }, [...groups].map(([g, rows]) => rows.size > 0 && h('section', { class: `group p-${g}` },
      h('header', {}, h('h3', {}, t(`found.group.${g}`)), h('span', { class: 'gap' }), h('span', { class: 'hint', 'aria-hidden': 'true' }, t('found.only')), toggle(t('found.only_of', { g: t(`found.group.${g}`) }), V.only.has(g), (on) => { V.only[on ? 'add' : 'delete'](g); V.pop = null; draw() }, { style: '--c:var(--l)', id: `only-${g}` })),
      h('dl', { class: 'kinds' }, GROUPS[g].filter((k) => rows.has(k)).map((k) => [h('dt', {}, t(`kind.${k}`)), h('dd', {}, [...rows.get(k).values()].map((list) => findingPill(list, chosen)))]))))),
    !part.findings.length && (!file || file.state === 'read') && h('div', { class: 'none' }, h('p', {}, t(file ? 'found.none' : 'found.no_drawing')), !locked(part) && btn([svg('pen', 14), t('draw.pen')], () => { if (file) { V.tool = 'pen'; draw() } else openForm({ box: null, page: null, file: null }) }, '', { id: 'add-finding' })),
  ]
}
function findingPill(list, chosen) {
  const f = list[0], ids = list.map((x) => x.id), from = `#found [data-ids="${ids.join(' ')}"]`
  return h('button', { class: `pill p-${f.group}${unsure(f) ? ' look' : ''}`, type: 'button', 'data-id': f.id, 'data-ids': ids.join(' '), 'aria-pressed': ids.some((id) => chosen.has(id)), onclick: () => openPill(ids, from) }, h('span', { class: 'mono' }, calloutOf(f)), list.length > 1 && h('span', { class: 'n' }, `×${num(list.length)}`))
}

// ---------- the reviews ----------
function reviewPane(part) {
  const f = U.rv, all = part.reviews, left = openReviews(part)
  const people = [...new Set(all.map((r) => r.assignee).filter(Boolean))]
  const list = all.filter((r) => (f.state === 'all' || r.state === 'open') && (!f.who || (f.who === '-' ? !r.assignee : r.assignee === f.who)) && (!f.kind || (f.kind === 'missing') === !!r.missing))
  const narrowed = !!(f.who || f.kind), set = (x) => { Object.assign(f, x); draw() }
  const rule = typeof ruleDialog === 'function' && btn([svg('plus', 14), t('review.new_rule')], () => ruleDialog(null, part), 'quiet', { id: 'rule-here' })
  if (!all.length) return [readingNote(part, fileOf(part)?.state === 'read' ? null : fileOf(part)), h('div', { class: 'none' }, h('p', {}, t('review.none'))), rule]
  return [
    h('div', { class: 'filters' }, pick(t('review.state'), [['open', t('review.open')], ['all', t('review.all')]], f.state, (state) => set({ state }), { id: 'rv-state' }), pick(t('review.who'), [['', t('review.anybody')], ['-', t('review.nobody')], ...people.map((p) => [p, p])], f.who, (who) => set({ who }), { id: 'rv-who' }), pick(t('review.kind'), [['', t('review.any_kind')], ['rule', t('review.rule')], ['missing', t('review.missing')]], f.kind, (kind) => set({ kind }), { id: 'rv-kind' })),
    !left.length && h('div', { class: 'note done', id: 'all-done' }, h('span', {}, svg('check'), t('review.done'))),
    h('div', { id: 'reviews' }, list.map((r) => reviewItem(part, r))),
    !list.length && (left.length > 0 || narrowed) && h('div', { class: 'none' }, h('p', {}, t('review.no_match')), btn(t('list.clear'), () => set({ who: '', kind: '' }), '', { id: 'rv-clear' })),
    rule,
  ]
}
const ANSWER_ICON = { no_quote: 'no', add_line: 'wrench', assign: 'user', process: 'refresh', named: 'check' }
function answerText(a) {
  if (a.kind === 'add_line') return t('review.answer.add_line', { name: a.text })
  if (a.kind === 'assign') return t('review.answer.assign', { name: a.text })
  if (a.kind === 'process') return t('review.answer.process', { name: S.processes.find((p) => p.id === a.process)?.name ?? a.text })
  return a.text || t('review.answer.no_quote')
}
function reviewItem(part, r) {
  const shut = locked(part), done = r.state !== 'open', past = U.past?.id === r.id
  return h('section', { class: 'review', 'data-id': r.id, 'aria-label': r.name },
    h('header', {}, h('h3', {}, r.name), r.fresh && h('span', { class: 'tag fresh' }, t('review.fresh')), h('span', { class: 'gap' }),
      h('button', { class: 'btn quiet small who', type: 'button', disabled: shut, 'aria-label': t('review.assignee_is', { name: r.assignee || t('review.nobody') }), title: t('review.assignee_is', { name: r.assignee || t('review.nobody') }), onclick: () => assignDialog(r) }, svg('user', 14), r.assignee),
      icoBtn('info', t('review.past'), () => showPast(r), { 'aria-expanded': past }, 's')),
    r.about && h('p', { class: 'hint' }, r.about),
    r.evidence.length > 0 && h('div', { class: 'why-row' }, r.evidence.map((e) => {
      const f = part.findings.find((x) => x.id === e.finding)
      return f ? h('button', { class: `pill p-${e.group}`, type: 'button', 'data-ev': e.key, 'aria-pressed': !!V.pop?.ids.includes(f.id), onclick: () => openPill([f.id], `#reviews [data-id="${r.id}"] [data-ev="${CSS.escape(e.key)}"]`) }, h('span', { class: 'mono' }, calloutOf(f))) : h('span', { class: `pill p-${e.group || 'setup'}` }, e.text)
    })),
    past && pastList(),
    r.state === 'filled' ? h('p', { class: 'filled' }, svg('check', 14), t('review.filled'))
      : h('div', { class: 'choices' }, r.answers.map((a) => { const on = done && r.answer?.key === a.key; return h('button', { type: 'button', 'data-key': a.key, class: `k-${a.kind}`, disabled: shut, 'aria-pressed': on, onclick: () => (on ? null : answer(r, a)) }, svg(ANSWER_ICON[a.kind] ?? 'check', 15), h('span', {}, answerText(a)), on && h('small', {}, when(r.answer.at))) })),
    r.state === 'resolved' && !shut && btn([svg('undo', 13), t('review.cancel')], () => send('review.cancel', { id: r.id }), 'quiet small', { 'data-do': 'cancel' }))
}
async function answer(r, a) {
  const next = U.rv.state === 'open' ? openReviews(U.part).find((x) => x.id !== r.id) : r
  U.focus = next ? `#reviews [data-id="${next.id}"] .choices button` : null
  if (await send('review.answer', { id: r.id, rev: r.rev, key: a.key })) say(t('review.answered', { name: r.name, answer: answerText(a) }), { act: [t('app.undo'), () => send('review.cancel', { id: r.id })] })
}
async function showPast(r) {
  if (U.past?.id === r.id) { U.past = null; return draw() }
  U.past = { id: r.id, items: null }
  draw()
  try { const { items } = await call('review.past', { id: r.id }); if (U.past?.id === r.id) U.past.items = items } catch (e) { U.past = null; sayError(e) }
  draw()
}
function pastList() {
  const { items } = U.past
  return h('div', { class: 'past' }, h('b', {}, t('review.past')), !items ? spin() : !items.length ? h('p', { class: 'hint' }, t('review.past_none')) : h('ul', {}, items.map((p) => h('li', {}, h('button', { class: 'link', type: 'button', onclick: () => openPart(p.id) }, nameOf(p)), h('span', {}, p.answer?.text ?? t('review.past_open')), p.at && h('small', {}, when(p.at))))))
}
function assignDialog(r) {
  let name = r.assignee
  const it = dialog({ title: t('review.assign'), width: 380, id: 'assign',
    body: () => peopleField(name, t('info.assignee'), (x) => { name = x }, { id: 'assign-name', placeholder: t('review.assign_hint') }),
    foot: () => [r.assignee && btn(t('review.unassign'), () => { it.close(); send('review.assign', { id: r.id, name: '' }) }, 'quiet'), h('span', { class: 'gap' }), btn(t('app.cancel'), () => it.close(), 'quiet'), btn(t('app.save'), () => { const typed = byId('assign-name').value.trim(); it.close(); send('review.assign', { id: r.id, name: typed }) }, 'main', { id: 'assign-save' })] })
}

// ---------- adding what is missing, and changing what is there ----------
const FIELDS = {
  dimension: ['form', 'value', 'unit', 'tol', 'count', 'role', 'mark'], hole: ['d', 'depth', 'tol', 'count'], thread: ['grade', 'pitch', 'depth', 'hand', 'count'], countersink: ['d', 'angle', 'count'], counterbore: ['d', 'depth', 'count'],
  chamfer: ['a', 'b', 'angle', 'count'], surface: ['grade', 'removal'], gdt: ['rows'], datum: ['letter'], bend: ['way', 'angle', 'r'], finish: ['word', 'text'], unit: ['units'],
}
const NEED = { dimension: 'value', hole: 'd', thread: 'grade', countersink: 'd', counterbore: 'd', chamfer: 'a', surface: 'grade', datum: 'letter' }
const NUMBERS = ['value', 'd', 'depth', 'pitch', 'angle', 'a', 'b', 'r']
const CHOICES = { form: ['length', 'diameter', 'radius', 'angle'], unit: ['', 'mm', 'in'], hand: ['right', 'left'], role: ['', 'basic', 'critical', 'reference'], mark: ['', 'typ', 'stock'], way: ['up', 'down'], word: ['anodize', 'plating', 'heat', 'paint', 'passivate', 'deburr', 'other'], units: ['mm', 'in'] }
const TOL_KINDS = ['pm', 'sep', 'limit', 'max', 'min', 'fit']
const ADD_KINDS = { dims: ['dimension'], features: GROUPS.features, needs: GROUPS.needs, setup: GROUPS.setup, areas: GROUPS.areas }
const newRow = () => ({ symbol: 'position', tol: '', dia: false, datums: '', mods: '' })
/** What is in the window that adds: texts as they were typed. null when it is closed. */
let FORM = null
async function openForm({ finding: f = null, box = null, page = null, file = null }) {
  // Drawn also when the person stays: the tool that led here is put away.
  if (!await dropForm()) return draw()
  const text = (n) => (n == null ? '' : num(n, 6))
  if (f) {
    const v = f.value
    FORM = { id: f.id, rev: f.rev, part: U.part.id, group: f.group, kind: f.kind, text: f.text, box: f.box, page: f.page, file: f.file, v: { ...v, ...Object.fromEntries(NUMBERS.filter((k) => k in v).map((k) => [k, text(v[k])])), units: v.unit ?? 'mm' }, count: v.count > 1 ? String(v.count) : null, tol: v.tol ? { type: v.tol.type, up: text(v.tol.up), down: text(v.tol.down), fit: v.tol.fit ?? '' } : null,
      rows: v.rows?.map((r) => ({ symbol: r.symbol, tol: text(r.tol), dia: !!r.dia, datums: (r.datums ?? []).join(' '), mods: (r.mods ?? []).join(' ') })) ?? [newRow()] }
  } else FORM = { id: null, part: U.part.id, group: 'dims', kind: 'dimension', text: '', box, page, file, v: { form: 'length', units: 'mm', word: 'anodize' }, count: null, tol: null, rows: [newRow()], ...(box ? guess(textUnder(box)) : {}) }
  FORM.pos = null
  FORM.was = formText()
  V.pop = null
  U.focus = '#form [data-first]'
  draw()
  preview()
}
const formText = () => JSON.stringify([FORM.group, FORM.kind, FORM.text, FORM.v, FORM.count, FORM.tol, FORM.rows])
const formDirty = () => !!FORM && FORM.was !== formText()
let dropping = null
/** Closes the window that adds. What is written in it is asked for first. True when it is gone. */
function dropForm() {
  if (!formDirty()) { FORM = null; return Promise.resolve(true) }
  dropping ??= confirmAsk(t('cost.leave.title'), t('cost.leave.body'), t('cost.leave.yes'), true).then((ok) => { dropping = null; if (ok) FORM = null; return ok })
  return dropping
}
async function closeForm() {
  const id = FORM?.id
  if (!await dropForm()) return
  U.focus = id ? `#found [data-ids~="${id}"]` : '#pen'
  draw()
}
/** The texts whose middle lies in the box, as they are read. */
const textUnder = ([x, y, w, tall]) => (V.page?.texts ?? []).filter(({ box: b }) => b[0] + b[2] / 2 > x && b[0] + b[2] / 2 < x + w && b[1] + b[3] / 2 > y && b[1] + b[3] / 2 < y + tall).map((p) => p.s).join(' ').slice(0, 500)
/** A number as the drawing writes it, which has nothing to do with the language of the screen: `12,021` is 12.021 on a drawing with commas. */
function drawnNumber(x) {
  const last = Math.max(x.lastIndexOf('.'), x.lastIndexOf(',')), marks = x.replace(/\d/g, '')
  const whole = () => Number(x.replace(/[.,]/g, ''))
  if (last < 0) return Number(x)
  const point = () => Number(`${x.slice(0, last).replace(/[.,]/g, '') || 0}.${x.slice(last + 1)}`)
  if (new Set(marks).size > 1) return point()
  if (marks.length > 1) return whole()
  // `1,250`: thousands only where the other sign, and never this one, is seen to be the point of this drawing.
  const isPoint = (sign) => (V.page?.texts ?? []).some((p) => new RegExp(`(?:^|\\D)0?\\${sign}\\d|\\d\\${sign}\\d{1,2}(?!\\d)`).test(p.s))
  return /^[1-9]\d{0,2}[.,]\d{3}$/.test(x) && !isPoint(marks) && isPoint(marks === ',' ? '.' : ',') ? whole() : point()
}
/** A first guess from what stands there: the person sees it in the fields and corrects it. */
function guess(s) {
  const N = '(\\d+(?:[.,]\\d+)*|[.,]\\d+)', shown = (x) => num(drawnNumber(x), 6), out = { text: s, v: { form: 'length', units: 'mm', word: 'anodize' } }
  if (!s) return out
  const count = /^\s*(\d+)\s*[X×]\s/i.exec(s)
  if (count) out.count = count[1]
  const body = count ? s.slice(count[0].length) : s, pm = new RegExp(`±\\s*${N}`).exec(body)
  if (pm) out.tol = { type: 'pm', up: shown(pm[1]), down: shown(pm[1]), fit: '' }
  const unit = /\d\s*(mm|in|")(?![a-z])/i.exec(body)
  if (unit) out.v.unit = unit[1].toLowerCase() === 'mm' ? 'mm' : 'in'
  const get = (re) => new RegExp(re, 'i').exec(body)
  const deep = get(`(?:DEPTH|DP|↧|깊이)\\s*${N}`), depth = deep ? shown(deep[1]) : '', through = /THRU|관통/i.test(body)
  let m
  if ((m = get(`^(M${N}(?:\\s*[x×]\\s*${N})?)`))) return { ...out, group: 'features', kind: 'thread', tol: null, v: { ...out.v, grade: m[1], pitch: m[3] ? shown(m[3]) : '', depth, through, hand: 'right' } }
  if ((m = get(`^[Øø⌀Φ]\\s*${N}`))) return through || depth ? { ...out, group: 'features', kind: 'hole', v: { ...out.v, d: shown(m[1]), depth, through } } : { ...out, v: { ...out.v, form: 'diameter', value: shown(m[1]) } }
  if ((m = get(`^R\\s*${N}$`)) || (m = get(`^R\\s*${N}\\s*±`))) return { ...out, v: { ...out.v, form: 'radius', value: shown(m[1]) } }
  if ((m = get(`^C\\s*${N}`))) return { ...out, group: 'features', kind: 'chamfer', v: { ...out.v, a: shown(m[1]), b: shown(m[1]), angle: '45' } }
  if (/^(Ra|Rz|N\d)/.test(body)) return { ...out, group: 'features', kind: 'surface', v: { ...out.v, grade: body, removal: true } }
  if ((m = get(`^${N}\\s*°`))) return { ...out, v: { ...out.v, form: 'angle', value: shown(m[1]) } }
  if ((m = get(`^${N}\\s*(?:mm|in|"|±|$)`))) return { ...out, v: { ...out.v, value: shown(m[1]) } }
  if (/^[A-Z]$/.test(body)) return { ...out, group: 'features', kind: 'datum', v: { ...out.v, letter: body } }
  return /[A-Za-z가-힣]{3}/.test(body) ? { ...out, group: 'needs', kind: 'note' } : out
}
/** What is sent. `bad`: the field that is empty or no number. */
function formValue() {
  const f = FORM, v = {}, names = FIELDS[f.kind] ?? ['text']
  let bad = null
  const number = (k, s, must = false) => { const n = String(s ?? '').trim() ? readNumber(s) : null; if ((n == null && (must || String(s ?? '').trim())) || (n != null && n < 0)) bad ??= k; return n }
  for (const k of names) {
    if (NUMBERS.includes(k)) v[k] = k === 'depth' && f.v.through ? null : number(k, f.v[k], NEED[f.kind] === k)
    else if (k === 'count') { v.count = f.count == null ? 1 : number('count', f.count, true); if (v.count != null && (v.count < 1 || v.count % 1)) bad ??= 'count' }
    else if (k === 'tol') v.tol = !f.tol ? null : f.tol.type === 'fit' ? { type: 'fit', up: null, down: null, fit: f.tol.fit.trim() || (bad ??= 'fit', '') } : ['max', 'min'].includes(f.tol.type) ? { type: f.tol.type, up: null, down: null, fit: null } : (() => { const up = number('up', f.tol.up, true); return { type: f.tol.type, up, down: f.tol.type === 'pm' ? up : number('down', f.tol.down, true), fit: null } })()
    else if (k === 'rows') v.rows = f.rows.map((r, n) => ({ symbol: r.symbol, tol: number(`tol${n}`, r.tol, true), dia: r.dia, datums: r.datums.toUpperCase().split(/[\s,]+/).filter(Boolean), mods: r.mods.toUpperCase().split(/[\s,]+/).filter(Boolean) }))
    else if (k === 'units') v.unit = f.v.units
    else if (k === 'text') { if (!f.text.trim()) bad ??= 'text' }
    else if (k === 'removal') v.removal = !!f.v.removal
    else if (k in CHOICES) v[k] = f.v[k] || (['role', 'mark', 'unit'].includes(k) ? null : CHOICES[k][0])
    else { v[k] = (f.v[k] ?? '').trim(); if (!v[k] && NEED[f.kind] === k) bad ??= k }
  }
  if (names.includes('depth') && ['hole', 'thread'].includes(f.kind)) v.through = !!f.v.through
  if (v.tol?.type === 'limit' && v.tol.up < v.tol.down) [v.tol.up, v.tol.down] = [v.tol.down, v.tol.up]
  return { value: v, bad, text: names.includes('text') ? f.text.trim() : null }
}
let previewTimer, previewTurn = 0
/** The text as the server will write it, so that the window shows the same as the list will. */
function preview() {
  clearTimeout(previewTimer)
  previewTimer = setTimeout(async () => {
    if (!FORM) return
    const { value, bad, text } = formValue(), mine = ++previewTurn
    let words = text
    if (text == null) words = bad ? '' : await call('finding.text', { kind: FORM.kind, value }).then((r) => r.text).catch(() => '')
    const box = byId('form-preview')
    if (mine !== previewTurn || !FORM) return
    FORM.words = words
    if (box) box.textContent = words || '—'
  }, 150)
}
async function saveForm() {
  const f = FORM, { value, bad, text } = formValue()
  if (bad) { f.bad = bad; U.focus = `#form [data-k="${bad}"]`; return draw() }
  const same = { kind: f.kind, value, ...(text == null ? {} : { text }) }
  // Also after "save mine", and closed too when the person takes what is there now.
  const shut = (id) => {
    if (FORM !== f) return
    FORM = null
   U.focus = id ? `#found [data-ids~="${id}"]` : '#pen'
  }
  if (f.id) {
    return void await send('finding.change', { id: f.id, rev: f.rev, ...same }, { saved: () => { shut(f.id); say(t('add.changed')) }, kept: () => { shut(f.id); draw() } })
  }
  const done = await send('finding.add', { part: f.part, ...(f.file ? { file: f.file } : {}), ...(f.box ? { page: f.page, box: f.box.map((n) => Math.round(n * 1e5) / 1e5) } : {}), group: f.group, ...same })
  if (!done || FORM !== f) return
  U.side = 'found'
  shut(done.id)
  draw()
  say(t('add.done'), { act: done.id ? [t('app.undo'), () => send('finding.delete', { ids: [done.id] })] : null })
}
function formBox(part) {
  const f = FORM
  if (!f || f.part !== part.id) return null
  const names = FIELDS[f.kind] ?? ['text']
  const turn = (work) => { work(); f.bad = null; draw(); preview() }
  const input = (k, value, set, label, extra = {}) => h('input', { class: 'field', type: 'text', autocomplete: 'off', value: value ?? '', 'data-k': k, id: `form-${k}`, 'aria-label': label, 'aria-invalid': f.bad === k ? 'true' : null, oninput: (e) => { set(e.target.value); preview() }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); saveForm() } }, ...extra })
  const lab = (k) => t(`add.f.${k}`)
  const choose = (k, get, set, prefix) => labeled(lab(k), pick(lab(k), CHOICES[k].map((c) => [c, t(`${prefix ?? `add.${k}`}.${c || 'none'}`)]), get, (x) => turn(() => set(x)), { id: `form-${k}` }))
  const fields = names.map((k) => {
    if (k === 'text') return labeled(lab('text'), h('textarea', { class: 'field area', rows: 2, maxlength: 500, 'data-k': 'text', id: 'form-text', 'aria-label': lab('text'), 'aria-invalid': f.bad === 'text' ? 'true' : null, value: f.text, oninput: (e) => { f.text = e.target.value; preview() } }))
    if (k === 'tol') return h('div', { class: 'opt' }, h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'form-has-tol', checked: !!f.tol, onchange: (e) => turn(() => { f.tol = e.target.checked ? { type: 'pm', up: '', down: '', fit: '' } : null; if (f.tol) U.focus = '#form-up' }) }), lab('tol')),
      f.tol && h('div', { class: 'two' }, pick(lab('tol_kind'), TOL_KINDS.map((x) => [x, t(`add.tol.${x}`)]), f.tol.type, (x) => turn(() => { f.tol.type = x }), { id: 'form-tol-kind' }),
        !['max', 'min'].includes(f.tol.type) && (f.tol.type === 'fit' ? input('fit', f.tol.fit, (x) => { f.tol.fit = x }, lab('fit'), { placeholder: 'H7' }) : h('span', { class: 'pairs' }, input('up', f.tol.up, (x) => { f.tol.up = x }, t(`add.up.${f.tol.type}`), { inputmode: 'decimal', placeholder: { pm: '±', sep: '+', limit: t('add.up.limit') }[f.tol.type] ?? '' }), ['sep', 'limit'].includes(f.tol.type) && input('down', f.tol.down, (x) => { f.tol.down = x }, t(`add.down.${f.tol.type}`), { inputmode: 'decimal', placeholder: f.tol.type === 'sep' ? '−' : t('add.down.limit') })))))
    if (k === 'count') return h('div', { class: 'opt' }, h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'form-has-count', checked: f.count != null, onchange: (e) => turn(() => { f.count = e.target.checked ? '2' : null; if (f.count) U.focus = '#form-count' }) }), lab('count')), f.count != null && input('count', f.count, (x) => { f.count = x }, lab('count_n'), { inputmode: 'numeric' }))
    if (k === 'depth') return h('div', { class: 'opt depth' }, labeled(lab('depth'), input('depth', f.v.through ? '' : f.v.depth, (x) => { f.v.depth = x }, lab('depth'), { inputmode: 'decimal', disabled: !!f.v.through })), ['hole', 'thread'].includes(f.kind) && h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'form-through', checked: !!f.v.through, onchange: (e) => turn(() => { f.v.through = e.target.checked }) }), lab('through')))
    if (k === 'removal') return h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'form-removal', checked: !!f.v.removal, onchange: (e) => turn(() => { f.v.removal = e.target.checked }) }), lab('removal'))
    if (k === 'rows') return [f.rows.map((r, n) => h('div', { class: 'gdt-row', 'data-id': `row${n}` },
      labeled(lab('symbol'), pick(lab('symbol'), Object.keys(SIGNS).map((x) => [x, t(`gdt.${x}`)]), r.symbol, (x) => turn(() => { r.symbol = x }), { id: `form-symbol${n}` })),
      h('div', { class: 'two' }, labeled(lab('gdt_tol'), input(`tol${n}`, r.tol, (x) => { r.tol = x }, lab('gdt_tol'), { inputmode: 'decimal' })), labeled(lab('datums'), input(`datums${n}`, r.datums, (x) => { r.datums = x }, lab('datums'), { placeholder: 'A B C' }))),
      h('div', { class: 'opt' }, h('label', { class: 'check' }, h('input', { type: 'checkbox', id: `form-dia${n}`, checked: r.dia, onchange: (e) => turn(() => { r.dia = e.target.checked }) }), lab('dia')), pick(lab('mods'), [['', t('add.mod.none')], ['M', t('add.mod.M')], ['L', t('add.mod.L')]], r.mods, (x) => turn(() => { r.mods = x }), { id: `form-mods${n}` }), f.rows.length > 1 && icoBtn('x', t('add.drop_row'), () => turn(() => f.rows.splice(n, 1)), {}, 's')))),
    f.rows.length < 3 && btn([svg('plus', 14), t('add.row')], () => turn(() => f.rows.push(newRow())), 'quiet small')]
    if (k === 'word') return choose('word', f.v.word, (x) => { f.v.word = x }, 'word')
    if (k === 'form') return choose('form', f.v.form, (x) => { f.v.form = x }, 'kind')
    if (k in CHOICES) return choose(k, f.v[k] ?? '', (x) => { f.v[k] = x })
    return labeled(lab(k), input(k, f.v[k], (x) => { f.v[k] = x }, lab(k), NUMBERS.includes(k) ? { inputmode: 'decimal' } : { maxlength: 80 }))
  }).flat()
  const first = fields.map((x) => (x.matches?.('input, textarea') ? x : x.querySelector?.('input[type=text], textarea'))).find(Boolean)
  first?.setAttribute('data-first', '')
  const kinds = h('select', { class: 'field', id: 'form-kind', 'aria-label': t('add.kind'), disabled: false, onchange: (e) => turn(() => { const [group, kind] = e.target.value.split(' '); Object.assign(f, { group, kind }); U.focus = '#form-kind' }) },
    Object.entries(ADD_KINDS).filter(([g]) => !f.id || g === f.group).map(([g, list]) => h('optgroup', { label: t(`found.group.${g}`) }, list.map((k) => h('option', { value: `${g} ${k}`, selected: f.group === g && f.kind === k }, t(`kind.${k}`))))))
  return h('div', { class: 'adder', id: 'form', role: 'dialog', 'aria-label': t(f.id ? 'add.change' : 'add.title') },
    h('header', { onpointerdown: moveForm }, svg('grip', 14), h('h2', {}, t(f.id ? 'add.change' : 'add.title')), h('span', { class: 'gap' }), icoBtn('x', t('app.close'), closeForm, {}, 's')),
    h('div', { class: 'in' }, labeled(t('add.kind'), kinds), h('div', { class: `preview mono p-${f.group}`, id: 'form-preview', role: 'status', 'aria-label': t('add.preview') }, f.words || '—'), fields, f.bad && h('p', { class: 'bad', role: 'alert' }, t('add.need', { name: badName(f.bad) }))),
    h('footer', {}, h('span', { class: 'gap' }), btn(t('app.cancel'), closeForm, 'quiet'), btn(t(f.id ? 'app.save' : 'add.add'), (e) => pressed(e, saveForm), 'main', { id: 'form-save' })))
}
const badName = (k) => (k === 'up' || k === 'down' ? t('add.f.tol_value') : k === 'count' ? t('add.f.count_n') : /^tol\d/.test(k) ? t('add.f.gdt_tol') : t(`add.f.${k}`))
/** Beside the place it is about, and where the person has moved it. */
function placeForm() {
  const box = byId('form')
  if (!box || !FORM) return
  const { offsetWidth: w, offsetHeight: tall } = box, stage = EL.stage?.isConnected ? EL.stage.getBoundingClientRect() : { left: 8, right: innerWidth, top: 96 }
  if (!FORM.pos) {
    const at = FORM.box && EL.sheet?.querySelector('.pending, .band')?.isConnected ? (() => { const s = EL.sheet.getBoundingClientRect(); return { left: s.left + FORM.box[0] * s.width, right: s.left + (FORM.box[0] + FORM.box[2]) * s.width } })() : null
    const right = !at || at.left - stage.left < w + 16
    FORM.pos = [at && right && at.right + 12 + w < stage.right ? at.right + 12 : at && !right ? at.left - w - 12 : stage.right - w - 12, stage.top + 12]
  }
  box.style.left = `${Math.max(8, Math.min(FORM.pos[0], innerWidth - w - 8))}px`
  box.style.top = `${Math.max(8, Math.min(FORM.pos[1], innerHeight - tall - 8))}px`
}
function moveForm(e) {
  if (e.button !== 0 || e.target.closest('button')) return
  e.preventDefault()
  const box = byId('form').getBoundingClientRect(), dx = e.clientX - box.left, dy = e.clientY - box.top, over = new AbortController()
  addEventListener('pointermove', (m) => { if (!FORM) return over.abort(); FORM.pos = [m.clientX - dx, m.clientY - dy]; placeForm() }, { signal: over.signal })
  addEventListener('pointerup', () => over.abort(), { signal: over.signal })
}
