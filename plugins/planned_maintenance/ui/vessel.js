// One ship: its jobs, its year, its history, its hour meters and its tree of parts.
const VESSEL_STATES = ['overdue', 'soon', 'moved', 'waiting', 'planned', 'none', 'defs']
const PART_SIDES = ['part', 'files', 'comments', 'changes']
Object.assign(ICONS, { grab: '<circle cx="9" cy="6" r="1"/><circle cx="15" cy="6" r="1"/><circle cx="9" cy="12" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="9" cy="18" r="1"/><circle cx="15" cy="18" r="1"/>' })
SCREENS.vessel = () => ({ jobs: vesselJobs, year: vesselYear, history: vesselHistory, hours: vesselHours, parts: vesselParts })[U.at.sub]()
SIDE.vessel = () => U.at.sub === 'parts' && PART_SIDES.map((k) => { const on = U.panel?.kind === 'part' && U.panel.show === k; return el('button', { class: 'side-btn', type: 'button', id: `side-${k}`, 'aria-pressed': String(on), disabled: !U.at.part, onclick: () => (on ? closePanel() : openPanel({ kind: 'part', id: U.at.part, show: k })) }, t(`part.side_${k}`)) })

// ---------- what the screens of this file, fleet.js, define.js and report.js share ----------
/** A number as it is typed in this language: null when empty, NaN when it is not one. */
function numOf(text) {
  const s = String(text ?? '').replace(/\s/g, '')
  if (!s) return null
  const dot = comma(1.5)[1], other = dot === ',' ? '\\.' : ','
  const n = s.replace(new RegExp(`${other}(?=\\d{3}(\\D|$))`, 'g'), '').replace(',', '.')
  return /^\d+(\.\d+)?$/.test(n) ? Number(n) : NaN
}
const numText = (n) => (n == null || Number.isNaN(n) ? '' : String(n))
const typedText = new WeakMap()
/** A field for `o[k]`. What is typed stays as it was typed, and `o` gets the number, or NaN when it is not one. */
const numInput = (o, k, done, extra = {}) => el('input', { inputmode: 'decimal', maxlength: 12, value: typedText.get(o)?.[k] ?? numText(o[k]), oninput: (e) => { typedText.set(o, { ...typedText.get(o), [k]: e.target.value }); o[k] = numOf(e.target.value); done() }, ...extra })
/** The name in a row of a table: two lines at most, all of it when pointed at. */
const nameBtn = (text, disabled) => el('button', { class: 'name', type: 'button', title: text, disabled }, el('span', { class: 'two-lines' }, text))
const moreRows = (r) => r.more && btn([r.waiting && spin(), t('act.more', { n: r.total - r.rows.length })], r.more, 'more', { disabled: r.waiting })
const saveBtn = (w, method, save, id, text = t('act.save')) => !w.gone && btn([U.busy.has(method) && spin(), text], () => save(), 'accent', { id, disabled: !w.dirty || U.busy.has(method) })
/** Follows the pointer from a press until it is let go. Escape gives up. The app takes over the browser's own dragging, so this is by hand. */
function follow(e, { slack = 5, start, move, end }) {
  if (e.button) return
  let on = false
  const moved = (m) => {
    if (!on && Math.hypot(m.clientX - e.clientX, m.clientY - e.clientY) < slack) return
    if (!on) { on = true; document.body.classList.add('dragging'); start?.() }
    move(m)
  }
  const stop = (ok) => {
    removeEventListener('pointermove', moved); removeEventListener('pointerup', up); removeEventListener('pointercancel', cancel); removeEventListener('keydown', escape, true)
    document.body.classList.remove('dragging')
    if (!on) return
    const swallow = (x) => { x.stopPropagation(); x.preventDefault() }
    addEventListener('click', swallow, { capture: true, once: true })
    setTimeout(() => removeEventListener('click', swallow, true))
    end?.(ok)
  }
  const up = () => stop(true), cancel = () => stop(false)
  const escape = (k) => { if (k.key === 'Escape' && on) { k.stopPropagation(); stop(false) } }
  addEventListener('pointermove', moved); addEventListener('pointerup', up); addEventListener('pointercancel', cancel); addEventListener('keydown', escape, true)
}
/** A small menu next to what was pressed. `items`: [icon, text, what it does, danger] */
function openMenu(at, items, back) {
  const b = at.getBoundingClientRect(), tall = items.length * 32 + 10
  U.menu = { items, back, x: Math.max(8, Math.min(b.left, innerWidth - 236)), y: b.bottom + tall > innerHeight ? Math.max(8, b.top - tall) : b.bottom + 2 }
  draw()
  requestAnimationFrame(() => document.querySelector('.menu button')?.focus())
}
function shutMenu(e) { const { back } = U.menu; U.menu = null; draw(); if (e?.type === 'keydown') back?.focus() }
const menuBox = () => U.menu && el('div', { class: 'menu', key: 'menu', role: 'menu', style: `left:${U.menu.x}px;top:${U.menu.y}px`, onkeydown: (e) => { const way = { ArrowDown: 'nextElementSibling', ArrowUp: 'previousElementSibling' }[e.key]; if (way) { e.preventDefault(); document.activeElement[way]?.focus() } else if (e.key === 'Tab') shutMenu(e) } },
  U.menu.items.map(([icon, text, act, danger]) => el('button', { type: 'button', role: 'menuitem', class: danger ? 'danger' : null, onclick: () => { shutMenu(); act() } }, svg(icon, 14), text)))
addEventListener('pointerdown', (e) => { if (U.menu && !e.target.closest?.('.menu')) shutMenu() }, true)
addEventListener('keydown', (e) => { if (U.menu && e.key === 'Escape') { e.stopPropagation(); shutMenu(e) } }, true)

// ---------- the jobs, by state ----------
const stateTabs = (counts) => {
  U.counts = counts ?? U.counts
  return tabs('states', VESSEL_STATES.map((k) => [k, t(`state.${k}`), U.counts?.[k] ?? 0]), U.at.state ?? 'overdue', (k) => { U.at.state = k; U.picked.clear(); draw(); keepView() })
}
const addJob = (part, id) => btn([svg('plus', 14), t('part.add_job')], () => openWindow({ kind: 'def', component: part?.id }), 'small', { id })
/** The jobs of the ship, or of one part and what is below it. The last state shows the definitions instead. */
function jobsPane(part, narrow) {
  const at = U.at, state = at.state ?? 'overdue', defs = state === 'defs', q = at.q?.trim()
  const about = { vessel: at.id, ...(part && { component: part.id }), ...(q && { q }) }, args = defs ? about : { ...about, state }
  const r = askPages('pane', defs ? 'defs.list' : 'jobs.list', args)
  const none = q ? empty(t('jobs.no_match'), btn(t('filter.clear'), () => { at.q = ''; draw() }))
    : !vesselOf(at.id)?.parts ? empty(t('vessel.no_parts'), btn(t('vessel.first_part'), () => openWindow({ kind: 'part', vessel: at.id, parent: null }), 'accent', { id: 'first-part' }), btn(t('welcome.sheet'), () => openWindow({ kind: 'sheet', to: at.id }), '', { id: 'sheet-here' }))
      : empty(t(defs ? 'defs.none' : 'jobs.none'), addJob(part))
  return {
    tabs: stateTabs(defs ? ask('jobs.list', { ...about, state: 'overdue', limit: 1 })?.counts : r?.counts),
    tools: [searchBox(at.q, (v) => { at.q = v; draw() }, t(defs ? 'defs.search' : 'jobs.search'), 'v-q'), !defs && icoBtn('download', t('act.excel'), () => exportFile('jobs', args), { id: 'v-excel', disabled: !r?.rows.length })],
    body: [!r ? loading() : r.rows.length ? el('div', { class: 'fill', key: `${part?.id}-${state}` }, defs ? defTable(r.rows, { narrow }) : jobTable(r.rows, { one: true, narrow }), moreRows(r)) : none, !defs && pickedBar(r?.rows ?? [])],
  }
}
function vesselJobs() {
  const p = jobsPane()
  return el('div', { class: 'page' }, el('div', { class: 'card wide jobs-card' }, el('div', { class: 'bar states-bar' }, p.tabs, el('span', { class: 'gap' }), p.tools), p.body))
}

// ---------- the tree of parts ----------
const ROW = { part: 36, fleet: 44 }
/** Rows of a tree in the order they are drawn, with how deep they are. What is folded is left out. */
function treeRows(rows, open, q) {
  const kidsOf = new Map(), low = q?.trim().toLowerCase(), out = [], hits = new Map()
  for (const r of rows) kidsOf.has(r.parent) ? kidsOf.get(r.parent).push(r) : kidsOf.set(r.parent, [r])
  const hit = (r) => { if (!hits.has(r.id)) hits.set(r.id, (kidsOf.get(r.id) ?? []).map(hit).includes(true) || r.name.toLowerCase().includes(low)); return hits.get(r.id) }
  const walk = (parent, depth) => {
    for (const r of (kidsOf.get(parent) ?? []).filter((x) => !low || hit(x)).sort((a, b) => a.ord - b.ord || a.id - b.id)) {
      const more = (kidsOf.get(r.id) ?? []).some((x) => !low || hit(x)), shown = more && (!!low || open.has(r.id))
      out.push({ ...r, depth, more, open: shown })
      if (shown) walk(r.id, depth + 1)
    }
  }
  walk(null, 0)
  return out
}
const parentsOf = (rows, id) => { const by = new Map(rows.map((r) => [r.id, r])), out = []; for (let r = by.get(by.get(id)?.parent); r; r = by.get(r.parent)) out.push(r); return out }
/** The part and all that is below it. */
function below(rows, id) {
  const all = new Set([id]), left = [id], kidsOf = new Map()
  for (const r of rows) kidsOf.has(r.parent) ? kidsOf.get(r.parent).push(r.id) : kidsOf.set(r.parent, [r.id])
  while (left.length) for (const k of kidsOf.get(left.pop()) ?? []) { all.add(k); left.push(k) }
  return all
}
/** Which parts are unfolded, for each tree. A part seen for the first time is open, in a big tree only at the top. One that is gone is forgotten: its id comes back. */
function openOf(key, rows) {
  const tree = ((U.trees ??= {})[key] ??= { known: new Set(), open: new Set() })
  if (tree.rows === rows) return tree.open
  const here = new Set(rows.map((r) => r.id))
  for (const id of tree.known) if (!here.has(id)) { tree.known.delete(id); tree.open.delete(id) }
  for (const r of rows) if (!tree.known.has(r.id)) { tree.known.add(r.id); if (rows.length < 200 || r.parent == null) tree.open.add(r.id) }
  tree.rows = rows
  return tree.open
}
/** After ships or the sample went: what was folded there says nothing about what comes with the same ids. */
function forgetFolds(was, now) {
  const here = new Set(now.vessels.map((v) => v.id)), gone = was.vessels.filter((v) => !here.has(v.id))
  for (const v of gone) { delete U.trees?.[v.id]; for (const k of U.shut ?? []) if (k.endsWith(`-${v.id}`)) U.shut.delete(k) }
  if (was.sample && !now.sample) { delete U.trees?.fleet; U.folds = {} }
}
/**
 * A tree of parts with folding, keys and dragging. `o`: key, rows, on (the chosen one), find, pick(id), menu(row, at), start(row) before the name,
 * end(row) after it, tall.
 */
function partTree(o) {
  const open = openOf(o.key, o.rows), tall = ROW[o.tall ? 'fleet' : 'part'], flip = U.flip?.key === o.key ? U.flip : null
  if (o.on && U.shown !== `${o.key} ${o.on}`) {
    U.shown = `${o.key} ${o.on}`
    parentsOf(o.rows, o.on).forEach((r) => open.add(r.id))
    requestAnimationFrame(() => showNode(o.on))
  }
  const rows = treeRows(o.rows, open, o.find), box = byId('tree')
  if (!rows.length) return empty(t('part.no_match'), btn(t('filter.clear'), o.clear))
  // Rows have one height, so of a long tree only what is near the view is drawn.
  const first = rows.length < 200 ? 0 : Math.max(0, Math.min(Math.floor((box?.scrollTop ?? 0) / tall) - 15, rows.length - 40)), last = rows.length < 200 ? rows.length : first + Math.ceil((box?.clientHeight ?? 600) / tall) + 30
  let depth = null
  const moving = (r) => { if (r.id === flip?.id) { depth = r.depth; return '' } if (depth != null && r.depth <= depth) depth = null; return depth == null ? '' : flip.shut ? ' out' : ' in' }
  const fold = (r, shut) => {
    if (o.find?.trim()) return
    const n = treeRows(o.rows, open).length, few = shut && rows.findIndex((x) => x.id === r.id)
    if (!shut) open.add(r.id)
    const change = shut ? rows.slice(few + 1).findIndex((x) => x.depth <= r.depth) : treeRows(o.rows, open).length - n
    if (change > 60 || rows.length >= 200) { if (shut) open.delete(r.id); return draw() }
    const mine = (U.flip = { key: o.key, id: r.id, shut })
    setTimeout(() => { if (shut) open.delete(r.id); if (U.flip === mine) U.flip = null; draw() }, 120)
    draw()
  }
  const step = (to) => { if (!to) return; o.pick(to.id, true); showNode(to.id, true) }
  const keys = (e) => {
    if (!e.target.classList.contains('node')) return
    const i = rows.findIndex((r) => r.id === Number(e.target.dataset.part)), r = rows[i]
    if (e.altKey && ['ArrowUp', 'ArrowDown'].includes(e.key)) { e.preventDefault(); return moveBy(o.rows, r, e.key === 'ArrowUp' ? -1 : 1) }
    const act = { ArrowDown: () => step(rows[i + 1]), ArrowUp: () => step(rows[i - 1]), Home: () => step(rows[0]), End: () => step(rows.at(-1)), ArrowRight: () => (r.more && !r.open ? fold(r, false) : r.more && step(rows[i + 1])), ArrowLeft: () => (r.open ? fold(r, true) : step(rows.find((x) => x.id === r.parent))), Enter: () => o.pick(r.id), ' ': () => o.pick(r.id), ContextMenu: () => o.menu(r, e.target), F10: () => e.shiftKey && o.menu(r, e.target) }[e.key]
    if (act) { e.preventDefault(); act() }
  }
  const drag = U.drag?.key === o.key ? U.drag : null, tab = rows.some((r) => r.id === o.on) ? o.on : rows[0].id
  return el('div', { class: `fill nodes${drag?.over === null && drag.ok ? ' at-end' : ''}${o.tall ? ' tall' : ''}`, id: 'tree', key: o.key, role: 'tree', 'aria-label': o.label, onkeydown: keys, onscroll: () => { if (rows.length >= 200) draw() } },
    first > 0 && el('div', { key: 'above', role: 'presentation', style: `height:${first * tall}px` }),
    rows.map((r, i) => {
      const slide = moving(r), over = drag?.over === r.id ? ` drop-${drag.ok ? drag.way : 'no'}` : ''
      return i >= first && i < last && el('div', { class: `node${r.id === o.on ? ' on' : ''}${slide}${over}${drag?.id === r.id ? ' dragged' : ''}`, key: r.id, role: 'treeitem', tabindex: r.id === tab ? '0' : '-1', 'data-part': r.id, 'aria-level': String(r.depth + 1), 'aria-expanded': r.more ? String(r.open && !(flip?.shut && flip.id === r.id)) : null, 'aria-selected': String(r.id === o.on), style: `--d:${r.depth}`, title: r.name,
        onclick: () => o.pick(r.id), oncontextmenu: (e) => { e.preventDefault(); o.menu(r, e.currentTarget) }, onpointerdown: (e) => { if (!o.find?.trim() && !e.target.closest('button, .tri:not(.none)')) dragPart(e, o, rows, r) } },
      el('span', { class: `tri${r.more ? '' : ' none'}`, onclick: r.more ? (e) => { e.stopPropagation(); fold(r, r.open) } : null }), o.start?.(r), el('span', { class: 'line' }, r.name), o.mid?.(r), el('span', { class: 'gap' }),
      el('span', { class: 'node-acts' }, icoBtn('plus', t('part.add_under', { name: r.name }), (e) => { e.stopPropagation(); openWindow({ kind: 'part', vessel: o.vessel, parent: r.id }) }, { size: 14, tabindex: '-1' }), icoBtn('more', `${r.name}: ${t('act.menu')}`, (e) => { e.stopPropagation(); o.menu(r, e.currentTarget) }, { size: 14, tabindex: '-1' })), o.end(r))
    }),
    last < rows.length && el('div', { key: 'under', role: 'presentation', style: `height:${(rows.length - last) * tall}px` }),
    drag && el('div', { class: 'ghost', key: 'ghost', id: 'ghost', style: `left:${drag.x}px;top:${drag.y}px` }, drag.name))
}
/** Brings a row of the tree into view, also one that is not drawn yet. */
function showNode(id, focus) {
  const box = byId('tree')
  if (!box) return
  const look = () => box.querySelector(`[data-part="${id}"]`)
  if (!look()) {
    const o = U.tree, rows = treeRows(o.rows, openOf(o.key, o.rows), o.find), i = rows.findIndex((r) => r.id === id)
    if (i >= 0) { box.scrollTop = i * ROW[o.tall ? 'fleet' : 'part'] - box.clientHeight / 2; draw() }
  }
  requestAnimationFrame(() => { look()?.scrollIntoView({ block: 'nearest' }); if (focus) look()?.focus({ preventScroll: true }) })
}
/** Up or down among the parts of the same parent. */
async function moveBy(all, r, way) {
  const same = all.filter((x) => x.parent === r.parent).sort((a, b) => a.ord - b.ord || a.id - b.id), i = same.findIndex((x) => x.id === r.id)
  if (!same[i + way]) return
  await commit('part.move', { id: r.id, parent: r.parent, ...(way < 0 ? { before: same[i - 1].id } : same[i + 2] && { before: same[i + 2].id }) })
  showNode(r.id, true)
}
function dragPart(e, o, rows, r) {
  const mine = below(o.rows, r.id), deep = (id) => parentsOf(o.rows, id).length, height = Math.max(...[...mine].map(deep)) - deep(r.id)
  const box = byId('tree')
  let y = e.clientY
  const roll = () => { if (!U.drag) return; const b = box.getBoundingClientRect(); box.scrollTop += y < b.top + 26 ? -7 : y > b.bottom - 26 ? 7 : 0; requestAnimationFrame(roll) }
  const place = (m) => {
    const node = document.elementFromPoint(m.clientX, m.clientY)?.closest('#tree .node')
    if (!node) return box.contains(document.elementFromPoint(m.clientX, m.clientY)) ? { over: null, way: 'end', parent: null } : { over: undefined }
    const to = rows.find((x) => x.id === Number(node.dataset.part)), b = node.getBoundingClientRect(), part = (m.clientY - b.top) / b.height
    if (part < 0.28) return { over: to.id, way: 'before', parent: to.parent, before: to.id }
    if (part < 0.72) return { over: to.id, way: 'inside', parent: to.id }
    if (to.open) return { over: to.id, way: 'after', parent: to.id, before: rows[rows.indexOf(to) + 1].id }
    const same = rows.filter((x) => x.parent === to.parent)
    return { over: to.id, way: 'after', parent: to.parent, before: same[same.indexOf(to) + 1]?.id }
  }
  follow(e, {
    start: () => { U.drag = { key: o.key, id: r.id, name: r.name, x: e.clientX, y }; requestAnimationFrame(roll) },
    move: (m) => {
      y = m.clientY
      const p = place(m), was = `${U.drag.over} ${U.drag.way}`
      const wrong = p.over === undefined ? '' : mine.has(p.parent) ? 'inside_itself' : p.parent != null && deep(p.parent) + 2 + height > 8 ? 'too_deep' : null
      Object.assign(U.drag, p, { before: p.before, wrong, ok: wrong === null, x: m.clientX, y })
      if (`${p.over} ${p.way}` !== was) draw()
      else byId('ghost')?.setAttribute('style', `left:${m.clientX}px;top:${y}px`)
    },
    end: (ok) => {
      const d = U.drag
      U.drag = null
      draw()
      if (!ok || d.over === undefined || d.before === d.id) return
      if (!d.ok) return d.over !== d.id && say(t(`error.${d.wrong}`), { error: true })
      if (d.way === 'inside') openOf(o.key, o.rows).add(d.parent)
      commit('part.move', { id: d.id, parent: d.parent, ...(d.before && { before: d.before }) })
    },
  })
}
/** The border between the tree and the rest: 200 to 480 wide, kept for the next time. */
const treeWidth = () => Math.min(480, Math.max(200, U.filters.tree ?? Math.max(260, Math.round(innerWidth * 0.27))))
const grip = () => el('div', { class: 'grip', role: 'separator', tabindex: '0', 'aria-orientation': 'vertical', 'aria-label': t('part.width'), title: t('part.width'), 'aria-valuemin': '200', 'aria-valuemax': '480', 'aria-valuenow': String(treeWidth()),
  onkeydown: (e) => { const by = { ArrowLeft: -16, ArrowRight: 16 }[e.key]; if (by) { e.preventDefault(); U.filters.tree = treeWidth() + by; U.filters.tree = treeWidth(); draw(); keepView() } },
  onpointerdown: (e) => { e.preventDefault(); const was = treeWidth(); follow(e, { slack: 0, move: (m) => { U.filters.tree = was + m.clientX - e.clientX; U.filters.tree = treeWidth(); draw() }, end: (ok) => { if (!ok) U.filters.tree = was; draw(); keepView() } }) } })
function foldAll(key, rows) {
  const open = openOf(key, rows), parents = new Set(rows.map((r) => r.parent)), some = rows.some((r) => r.parent == null && parents.has(r.id) && open.has(r.id))
  return parents.size > 1 && link(t(some ? 'part.fold_all' : 'part.open_all'), () => { open.clear(); if (!some) rows.forEach((r) => open.add(r.id)); draw() }, { id: 'fold-all' })
}

function vesselParts() {
  const at = U.at, tree = ask('parts.tree', { vessel: at.id })
  if (!tree) return loading()
  openOf(at.id, tree.rows)
  if (!tree.rows.length) return noParts()
  const on = tree.rows.find((r) => r.id === at.part), p = jobsPane(on, true), state = at.state ?? 'overdue'
  U.tree = { key: at.id, vessel: at.id, rows: tree.rows, on: on?.id, find: at.find, label: t('sub.vessel_parts'), clear: () => { at.find = ''; draw() },
    pick: (id, stay) => { at.part = id === at.part && !stay ? null : id; if (U.panel?.kind === 'part') U.panel = at.part && { ...U.panel, id }; U.picked.clear(); draw(); keepView() },
    menu: partMenu, start: (r) => conditionDot(r.condition), mid: (r) => r.counter && el('span', { class: 'meter', title: t('part.has_counter') }, svg('clock', 12)),
    end: (r) => [['moved', r.moved], ['soon', r.soon], ['overdue', r.overdue], ['critical', r.critical_overdue]].map(([k, n]) => n > 0 && square(n, k, null, t(`tone.${k}`))) }
  return el('div', { class: 'split' },
    el('aside', { class: 'tree', style: `--w:${treeWidth()}px` }, el('div', { class: 'tree-bar' }, searchBox(at.find, (v) => { at.find = v; draw() }, t('part.search'), 'part-q')),
      el('div', { class: 'tree-head' }, el('h2', {}, t('sub.vessel_parts')), el('span', { class: 'gap' }), link(t('act.add'), () => openWindow({ kind: 'part', vessel: at.id, parent: on?.id ?? null }), { id: 'add-part' }), foldAll(at.id, tree.rows), icoBtn('copy', t('part.copy_from'), () => openWindow({ kind: 'copy', to: at.id }), { id: 'copy-parts' })),
      partTree(U.tree)),
    grip(),
    el('div', { class: 'beside' }, p.tabs, el('div', { class: 'card wide jobs-card' }, el('div', { class: 'bar' }, el('h2', { class: 'line', title: on?.name }, t('part.jobs_of', { part: on?.name ?? vesselOf(at.id).name, state: t(`state.${state}`) })), el('span', { class: 'gap' }), p.tools, addJob(on, 'add-def')), p.body)),
    menuBox())
}
const noParts = () => el('div', { class: 'welcome' }, shipPic(vesselOf(U.at.id), 72), el('h2', {}, t('vessel.no_parts')), el('div', { class: 'acts' }, btn(t('vessel.first_part'), () => openWindow({ kind: 'part', vessel: U.at.id, parent: null }), 'accent', { id: 'first-part' }),
  btn(t('part.copy_from'), () => openWindow({ kind: 'copy', to: U.at.id }), '', { id: 'copy-first', disabled: !S.vessels.some((v) => v.id !== U.at.id && v.parts > 0) }), btn(t('welcome.sheet'), () => openWindow({ kind: 'sheet', to: U.at.id }), '', { id: 'sheet-here' })))

function partMenu(r, at) {
  openMenu(at, [
    ['pen', t('act.edit'), () => openWindow({ kind: 'part', id: r.id })],
    ['wrench', t('part.add_job'), () => openWindow({ kind: 'def', component: r.id })],
    r.more && ['down_arrow', t('part.flags_below'), () => flagsBelow(r)],
    S.vessels.length > 1 && ['copy', t('part.copy_to'), () => openWindow({ kind: 'copy', ship: U.at.id, parts: r.id })],
    ['trash', t('act.delete'), () => dropPart(r), true],
  ].filter(Boolean), document.querySelector(`[data-part="${r.id}"]`))
}
const flagsBelow = (r) => run(async () => {
  const { n } = await call('flags.preview', { id: r.id })
  if (n > 0 && !(await confirmAsk(t('part.flags_below'), t('part.flags_body', { n }), t('part.flags_go')))) return
  say(t('part.flags_done', { n: (await call('part.flags', { id: r.id })).n }))
}, 'part')
const dropPart = (r) => run(async () => {
  const x = await call('delete.preview', { what: 'part', id: r.id })
  if (!(await confirmAsk(t(r.vessel === null || U.at.tab === 'fleet' ? 'fleet.delete_part' : 'part.delete'), `${r.name}\n${t('part.delete_body', { n: x.parts, jobs: x.jobs, history: x.history })}`, t('act.delete'), true))) return
  await send('part.delete', { id: r.id })
  if (U.at.part && below(U.tree?.rows ?? [], r.id).has(U.at.part)) U.at.part = null
  if (U.panel?.kind === 'part') U.panel = null
  say(t('act.deleted'))
}, 'part')

// ---------- one part: at the side, its window, copying from another ship ----------
PANELS.part = (p) => {
  const x = askSide('part.get', { id: p.id })
  if (!x) return panel({ id: 'panel-part', title: '' }, x === null ? goneNow() : loading())
  const show = p.show ?? 'part', n = { files: x.files_list.length, comments: x.comment_list.length, changes: x.change_list.length }
  const rows = [['col.condition', el('span', { class: 'with-dot' }, conditionDot(x.condition), t(`condition.${x.condition || 'unknown'}`), x.condition_on && x.condition && el('span', { class: 'note' }, date(x.condition_on)))],
    ['hours.now', x.hours != null && el('span', { class: 'num' }, hours(x.hours), x.per_day != null && el('span', { class: 'note' }, ` · ${t('unit.per_day', { n: x.per_day })}`))],
    ['part.location', x.location], ['part.maker', x.maker], ['part.serial', x.serial], ['part.class_code', x.class_code], ['part.fleet', x.fleet_id && (ask('parts.tree', { fleet: true })?.rows.find((r) => r.id === x.fleet_id)?.name)], ['col.flags', (x.critical || x.class) && flagRow(x)], ['col.jobs', comma(x.jobs)]]
  return panel({ id: 'panel-part', title: x.name, head: el('div', {}, el('h2', {}, x.name), el('p', { class: 'note' }, [vesselOf(x.vessel)?.name, ...x.path].filter(Boolean).join(' › '))) },
    tabs('part-tabs', PART_SIDES.map((k) => [k, t(`part.side_${k}`), n[k] || null]), show, (k) => { p.show = k; draw() }),
    show === 'part' && [el('dl', { class: 'about' }, rows.map(([k, v]) => v && el('div', { key: k }, el('dt', {}, t(k)), el('dd', {}, v)))), el('div', { class: 'acts' }, btn([svg('pen', 14), t('act.edit')], () => openWindow({ kind: 'part', id: x.id }), 'accent', { id: 'part-edit' }), btn([svg('plus', 14), t('part.add_job')], () => openWindow({ kind: 'def', component: x.id })), el('span', { class: 'gap' }), icoBtn('trash', t('part.delete'), () => dropPart(x)))],
    show === 'files' && fileList('component', x.id, x.files_list),
    show === 'comments' && (x.comment_list.length ? el('div', { class: 'rows' }, x.comment_list.map(commentRow)) : empty(t('part.no_comments'))),
    show === 'changes' && (x.change_list.length ? el('ul', { class: 'changed' }, x.change_list.map((c) => el('li', { key: c.id }, el('div', { class: 'two' }, el('b', {}, changeName(c)), el('span', { class: 'note' }, moment(c.at))), el('p', {}, wasNow(c)), el('p', { class: 'note' }, whoText(c))))) : empty(t('part.no_changes'))))
}
/** Choices of a tree, set in by depth. */
const partChoices = (rows, skip) => treeRows(rows, new Set(rows.map((r) => r.id))).filter((r) => !skip?.has(r.id)).map((r) => [r.id, `${'\u00a0'.repeat(r.depth * 3)}${r.name}`])
const PART_TEXTS = ['location', 'maker', 'serial', 'class_code']
WINDOWS.part = (w) => {
  const got = w.id ? (w.got = ask('part.get', { id: w.id }) ?? w.got) : null
  if (w.id && !got) return dialog({ id: 'part', title: t('part.edit'), width: 560 }, loading())
  const vessel = got ? got.vessel : w.vessel ?? null, shared = vessel == null
  const rows = ask('parts.tree', shared ? { fleet: true } : { vessel })?.rows ?? [], fleet = (!shared && ask('parts.tree', { fleet: true })?.rows) || []
  const d = openDraft(w, got ?? { name: '', parent: w.parent ?? null, ...(!shared && { fleet_id: null, location: '', maker: '', serial: '', class_code: '', condition: '', condition_on: null, counter: false, critical: false, class: false }) })
  const set = (k, v) => { d[k] = v; w.bad = null; w.dirty = Object.keys(changesOf(w)).length > 0; draw() }
  const text = (k, max, extra) => el('input', { id: `part-${k}`, value: d[k], maxlength: max, oninput: (e) => set(k, e.target.value), ...extra })
  const tick = (k, label, pic) => el('label', {}, el('input', { type: 'checkbox', id: `part-${k}`, checked: d[k], onchange: (e) => set(k, e.target.checked) }), pic, el('span', { 'aria-hidden': pic ? 'true' : null }, label))
  const bad = (k) => (k === 'name' && w.show && !d.name.trim() ? t('window.required') : badOf(w, k))
  const save = async (force) => {
    if (!d.name.trim()) { w.show = true; draw(); return byId('part-name')?.focus() }
    const r = await saveDraft(w, 'part.save', w.id ? { id: w.id, set: changesOf(w) } : { set: { ...d, vessel } }, force)
    if (!r) return
    if (!w.id) { if (d.parent) openOf(vessel ?? 'fleet', rows).add(d.parent); if (['vessel', 'fleet'].includes(U.at.tab)) U.at.part = r.id }
    closeWindow(w)
    say(t('act.saved'))
  }
  return dialog({ id: 'part', title: t(shared ? (w.id ? 'fleet.edit_part' : 'fleet.add_part') : w.id ? 'part.edit' : 'part.add'), width: 560, foot: [
    w.id && btn(t('act.delete'), () => dropPart({ ...got, vessel }), 'danger', { id: 'part-delete' }), el('span', { class: 'gap' }), btn(t('act.cancel'), closeTop), saveBtn(w, 'part.save', save, 'part-save')] },
    trouble(w, { read: () => call('part.get', { id: w.id }), save, fields: ['name', 'parent', 'condition_on'] }), el('div', { class: 'grid2' },
      field(t('part.name'), text('name', 120, { autofocus: true }), { need: true, wide: 'w2', bad: bad('name') }),
      field(t('part.under'), select(d.parent, [['', t('part.top')], ...partChoices(rows, w.id && below(rows, w.id))], (v) => set('parent', v ? Number(v) : null), { id: 'part-parent' }), { wide: shared ? 'w2' : '', bad: bad('parent') }),
      !shared && [field(t('part.fleet'), select(d.fleet_id, [['', t('part.no_fleet')], ...partChoices(fleet)], (v) => { if (v && !d.name.trim()) d.name = fleet.find((r) => r.id === Number(v)).name; set('fleet_id', v ? Number(v) : null) }, { id: 'part-fleet' })),
        PART_TEXTS.map((k) => field(t(`part.${k}`), text(k, k === 'location' || k === 'maker' ? 120 : 60))),
        field(t('part.condition'), select(d.condition, [['', t('condition.unknown')], ...['good', 'fair', 'bad'].map((k) => [k, t(`condition.${k}`)])], (v) => { if (v !== d.condition) d.condition_on = v ? S.today : null; set('condition', v) }, { id: 'part-condition' })),
        field(t('part.condition_on'), el('input', { type: 'date', id: 'part-condition-on', max: S.today, disabled: !d.condition, value: d.condition_on ?? '', oninput: (e) => set('condition_on', e.target.value || null) }), { bad: bad('condition_on') }),
        el('div', { class: 'w2 toggles' }, tick('critical', t('flag.critical'), flagPic('critical')), tick('class', t('flag.class'), flagPic('class')), tick('counter', t('part.counter')))]))
}
WINDOWS.copy = (w) => {
  // Opened from the ship that receives (`to`) or from a part that is given (`ship`, `parts`); `from` holds the focus.
  w.to ??= w.vessel
  const gives = (w.gives ??= !!w.ship), ships = S.vessels.filter((v) => (gives ? v.id !== w.ship : v.id !== w.to && v.parts > 0))
  w.ship ??= ships[0]?.id; w.to ??= ships[0]?.id
  const tree = w.ship && ask('parts.tree', { vessel: w.ship })
  if (tree && !w.open) { w.open = new Set(tree.rows.filter((r) => tree.rows.length < 60 || r.parent == null).map((r) => r.id)); w.picked = new Set(w.parts ? below(tree.rows, w.parts) : []); if (w.parts) parentsOf(tree.rows, w.parts).forEach((r) => w.open.add(r.id)) }
  const parts = tree ? tree.rows.filter((r) => w.picked.has(r.id)).map((r) => r.id) : [], all = tree?.rows.length ?? 0
  const n = parts.length > 0 && ask('copy.preview', { from: w.ship, to: w.to, parts }), busy = U.busy.has('copy.parts')
  const pick = (id, on) => { for (const x of below(tree.rows, id)) on ? w.picked.add(x) : w.picked.delete(x); w.dirty = true; draw() }
  const go = async () => { const r = await saveDraft(w, 'copy.parts', { from: w.ship, to: w.to, parts, ...(w.start && { start_on: w.start }) }); if (!r) return; closeWindow(w); say(t('copy.done', { n: r.parts, jobs: r.jobs })) }
  return dialog({ id: 'copy', title: t(gives ? 'part.copy_to' : 'copy.title'), width: 560, foot: [el('div', { class: 'result note' }, n && `${t('card.also_parts', { n: n.parts })} · ${t('card.also_jobs', { n: n.jobs })}`), btn(t('act.cancel'), closeTop), btn([busy && spin(), t('copy.go', { n: parts.length })], go, 'accent', { id: 'copy-save', disabled: !parts.length || busy })] },
    ships.length ? [trouble(w, {}), el('div', { class: 'grid2' }, field(t(gives ? 'copy.to' : 'copy.from'), select(gives ? w.to : w.ship, ships.map((v) => [v.id, vesselName(v)]), (v) => { if (gives) w.to = Number(v); else { w.ship = Number(v); w.open = null } draw() }, { id: 'copy-ship' })),
      field(t('copy.start'), el('input', { type: 'date', id: 'copy-start', value: w.start ?? '', oninput: (e) => { w.start = e.target.value; draw() } }))),
    el('div', { class: 'bar' }, el('label', { class: 'tick' }, el('input', { type: 'checkbox', id: 'copy-all', checked: all > 0 && parts.length === all, indeterminate: parts.length > 0 && parts.length < all, onchange: (e) => { w.picked = new Set(e.target.checked ? tree.rows.map((r) => r.id) : []); w.dirty = true; draw() } }), t('copy.all')), el('span', { class: 'gap' }), searchBox(w.find, (v) => { w.find = v; draw() }, t('part.search'), 'copy-q')),
    !tree ? loading() : el('div', { class: 'choices', role: 'group', 'aria-label': t('copy.parts') }, treeRows(tree.rows, w.open, w.find).map((r) => {
      const mine = below(tree.rows, r.id), some = [...mine].filter((x) => w.picked.has(x)).length
      return el('div', { class: 'choice', key: r.id, style: `--d:${r.depth}` }, el('button', { class: `tri${r.more ? '' : ' none'}`, type: 'button', disabled: !r.more, 'aria-expanded': String(r.open), 'aria-label': r.name, onclick: () => { r.open ? w.open.delete(r.id) : w.open.add(r.id); draw() } }), el('label', { class: 'tick' }, el('input', { type: 'checkbox', checked: w.picked.has(r.id), indeterminate: some > 0 && some < mine.size, onchange: (e) => pick(r.id, e.target.checked) }), el('span', { class: 'line', title: r.name }, r.name)), el('span', { class: 'note' }, r.jobs > 0 && t('fleet.n_jobs', { n: r.jobs })))
    })), el('p', { class: 'hint' }, t('copy.note'))] : empty(t('copy.none')))
}

// ---------- the year ----------
function vesselYear() {
  const at = U.at, y = ask('plan.year', yearArgs(at.id)), row = y?.rows.filter((r) => r.id === at.id)
  // The table opens a month at the side. On this screen its jobs stand below it.
  if (U.panel?.kind === 'month') { at.month = U.panel.month; U.panel = null }
  const m = (at.month ??= yearOf() === Number(S.today.slice(0, 4)) ? Number(S.today.slice(5, 7)) : 1), table = row && yearTable(row, 80)
  table?.querySelectorAll('.month')[m - 1]?.classList.add('on')
  const r = askSoft(`month${at.id}`, 'plan.month', { ...yearArgs(at.id), month: m })
  return el('div', { class: 'page stack' }, el('div', { class: 'card wide one-year' }, el('div', { class: 'bar' }, el('h2', {}, t('sub.vessel_year')), el('span', { class: 'gap' }), yearFilters(true)), table ?? loading()),
    el('div', { class: 'card wide' }, el('div', { class: 'bar' }, el('h2', {}, t('year.jobs_of', { month: dateFmt(`${yearOf()}-${String(m).padStart(2, '0')}-01`, { year: 'numeric', month: 'long' }) })), r && el('span', { class: 'note' }, t('year.n_jobs', { n: r.rows.length }))),
      !r ? loading() : !r.rows.length ? empty(t('year.no_jobs')) : el('div', { class: 'fill' }, el('table', { class: 'rows-table' }, el('thead', {}, el('tr', {}, ['when', 'rank', 'job', 'part', 'flags', 'cost'].map((k) => el('th', { class: k === 'cost' ? 'r' : null }, t(`col.${k}`))))),
        el('tbody', {}, r.rows.map((x, i) => el('tr', { key: `${x.job}-${x.on}-${i}`, class: x.job ? '' : 'still', onclick: () => x.job && openJob(x.job) }, el('td', { class: 'num nowrap' }, date(x.on), x.done && el('span', { class: 'done' }, ` ${t('year.done')}`)), el('td', {}, rankDot(x.rank, 'low')), el('td', {}, nameBtn(x.name, !x.job)), el('td', {}, x.component_name), el('td', {}, flagRow(x.flags)), el('td', { class: 'num r nowrap' }, x.cost > 0 ? money(x.cost) : '-'))))))))
}

// ---------- the history ----------
const vesselHistory = () => { const f = (U.filters.history ??= {}); return el('div', { class: 'page' }, historyCard(f, { vessel: U.at.id }, t('sub.vessel_history'))) }
const RANGES = ['due_hours', 'done_hours']
/** Two fields for a range. `type`: date or number */
const range = (f, k, label, type, set) => el('span', { class: 'range', role: 'group', 'aria-label': label }, el('span', { class: 'label' }, label), ['from', 'to'].map((e, i) => [i > 0 && el('span', { class: 'note' }, '~'), el('input', { id: `f-${k || 'on'}-${e}`, type: type === 'date' ? 'date' : 'text', inputmode: type === 'date' ? null : 'decimal', value: f[`${k}${e}`] ?? '', 'aria-label': `${label} ${t(`filter.${e}`)}`, oninput: (x) => set(`${k}${e}`, x.target.value) })]))
/** What was finished. `f` keeps the filters, `base` is what the screen has already decided, `all` adds the ship. */
function historyCard(f, base, title, all, before) {
  const set = (k, v) => { if (v) f[k] = v; else delete f[k]; draw(); keepView() }
  const hoursOn = RANGES.some((k) => f[`${k}_from`] || f[`${k}_to`]), wide = U.moreFilters || hoursOn
  const args = { ...base, ...(f.from && { from: f.from }), ...(f.to && { to: f.to }), ...(f.q?.trim() && { q: f.q.trim() }) }
  for (const k of RANGES.flatMap((x) => [`${x}_from`, `${x}_to`])) if (Number.isFinite(numOf(f[k] ?? '')) && f[k]) args[k] = numOf(f[k])
  const r = askPages('history', 'history.list', args), some = ['from', 'to', 'q'].some((k) => f[k]) || hoursOn
  return el('div', { class: 'card wide' }, el('div', { class: 'bar wrap' }, title && el('h2', {}, title), before, el('span', { class: 'gap' }), range(f, '', t('col.done_on'), 'date', set), searchBox(f.q, (v) => set('q', v), t('history.search'), 'history-q'),
    icoBtn('filter', t('history.filters'), () => { U.moreFilters = !wide; if (wide) RANGES.forEach((k) => { delete f[`${k}_from`]; delete f[`${k}_to`] }); draw(); keepView() }, { id: 'history-more', 'aria-expanded': String(!!wide) }), icoBtn('download', t('act.excel'), () => exportFile('history', args), { id: 'history-excel', disabled: !r?.rows.length }),
    btn([svg('spark', 14), t('history.summary')], () => openPanel({ kind: 'summary', args: { ...base, ...(f.from && { from: f.from }), ...(f.to && { to: f.to }) } }), 'small', { id: 'open-summary', disabled: !r?.rows.length })),
  wide && el('div', { class: 'bar wrap second' }, el('span', { class: 'gap' }), RANGES.map((k) => range(f, `${k}_`, t(`filter.${k}`), 'number', set))),
  !r ? loading() : r.rows.length ? el('div', { class: 'fill' }, historyTable(r.rows, all), moreRows(r)) : empty(t(some ? 'report.none' : 'history.none'), some && btn(t('filter.clear'), () => { for (const k of Object.keys(f)) if (k !== 'vessel') delete f[k]; draw(); keepView() })))
}
const historyTable = (rows, all) => el('table', { class: 'rows-table history' }, el('thead', {}, el('tr', {}, ['done_on', all && 'vessel', 'job', 'part', 'due', 'due_hours', 'done_hours', 'by', 'condition', 'memo'].filter(Boolean).map((k) => el('th', { class: `h-${k}` }, t(`col.${k}`))))),
  el('tbody', {}, rows.map((x) => el('tr', { key: x.id, 'data-completion': x.id, onclick: () => openWindow({ kind: 'completion', id: x.id }) }, el('td', { class: 'num nowrap' }, date(x.done_on), ['wait', 'back'].includes(x.approval) && el('span', { class: `note block${x.approval === 'back' ? ' late' : ''}` }, t(`completion.approval_${x.approval}`))), all && el('td', {}, el('span', { class: 'line block', title: x.vessel_name }, x.vessel_name)),
    el('td', {}, nameBtn(x.name)), el('td', {}, el('span', { class: 'line block', title: x.component_name }, x.component_name)), el('td', { class: 'num nowrap' }, date(x.due_on) || '-', x.late > 0 && el('span', { class: 'note late block' }, t('history.late', { n: x.late }))), el('td', { class: 'num r' }, x.due_hours != null && comma(x.due_hours)), el('td', { class: 'num r' }, x.done_hours != null && comma(x.done_hours)),
    el('td', {}, el('span', { class: 'line block', title: x.by }, x.by)), el('td', { class: 'nowrap' }, x.condition && el('span', { class: `worn ${x.condition}` }, t(`condition.${x.condition}`))), el('td', {}, el('span', { class: 'line block', title: x.memo }, x.memo))))))

// ---------- the hour meters ----------
/** What is wrong with the values, and which grow faster than the clock. */
const checkHours = (rows) => (rows.length && rows.every((r) => r.on && Number.isFinite(r.hours)) && ask('hours.check', { rows })) || { bad: [], fast: [] }
const hourNote = (text, bad, fast) => (Number.isNaN(numOf(text)) ? { bad: t('error.number') } : bad ? { bad: badText(bad) } : { hint: fast && el('span', { class: 'late' }, t('hours.fast')) })
function vesselHours() {
  const at = U.at, list = ask('hours.list', { vessel: at.id })
  if (!list) return loading()
  if (!list.rows.length) return el('div', { class: 'page' }, el('div', { class: 'card wide' }, empty([t('hours.none'), el('br'), t('hours.none_hint')], btn(t('sub.vessel_parts'), () => go('vessel', { id: at.id, sub: 'parts' })))))
  const on = list.rows.find((r) => r.component === at.meter) ?? list.rows[0], r = ask('hours.get', { component: on.component })
  return el('div', { class: 'split' }, el('aside', { class: 'tree meters', style: `--w:${treeWidth()}px` }, el('div', { class: 'tree-head' }, el('h2', {}, t('sub.vessel_hours'))),
    el('div', { class: 'fill' }, list.rows.map((x) => el('button', { class: `meter-row${x === on ? ' on' : ''}`, key: x.component, type: 'button', 'aria-current': x === on ? 'true' : null, 'data-meter': x.component, onclick: () => { at.meter = x.component; U.reading = null; draw(); keepView() } }, el('span', { class: 'main' }, el('span', { class: 'line block', title: x.name }, x.name), el('span', { class: 'note' }, x.on ? [x.per_day != null && `${t('unit.per_day', { n: x.per_day })} · `, date(x.on)] : t('hours.no_readings'))), el('b', { class: 'num' }, x.hours != null ? comma(x.hours) : '-')))),
    el('div', { class: 'tree-foot' }, btn([svg('gauge', 15), t('hours.add_all')], () => openWindow({ kind: 'hours', vessel: at.id }), 'accent', { id: 'hours-all' }))), grip(),
  el('div', { class: 'beside' }, el('div', { class: 'card wide' }, el('div', { class: 'bar' }, el('h2', { class: 'line', title: on.name }, on.name), el('span', { class: 'gap' }), el('span', { class: 'note' }, t('hours.now')), el('b', { class: 'big-n num' }, on.hours != null ? hours(on.hours) : '-')), !r ? loading() : [r.rows.length > 1 && flow(r.rows), readingForm(on), r.rows.length ? el('div', { class: 'fill' }, readingTable(on, r.rows)) : empty(t('hours.no_readings'))])))
}
/** One value of one day, also a past one. */
function readingForm(on) {
  const f = (U.reading ??= { on: S.today, text: '' }), row = { component: on.component, on: f.on, hours: numOf(f.text) }, c = f.text ? checkHours([row]) : { bad: [], fast: [] }, note = hourNote(f.text, c.bad[0], c.fast.length)
  const ready = f.on && Number.isFinite(row.hours) && !c.bad.length && !U.busy.has('hours')
  const save = async () => { if (!ready) return; const r = await commit('hours.save', { rows: [row] }, 'hours'); if (r) { U.reading = null; draw(); say(t('hours.saved')) } }
  return el('div', { class: 'reading' }, field(t('hours.date'), el('input', { type: 'date', id: 'reading-on', max: S.today, value: f.on, oninput: (e) => { f.on = e.target.value; draw() } })), field(t('hours.value'), el('input', { id: 'reading-hours', inputmode: 'decimal', value: f.text, placeholder: on.hours != null ? comma(on.hours) : '', onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) save() }, oninput: (e) => { f.text = e.target.value; draw() } })), btn([U.busy.has('hours') && spin(), t('act.add')], save, '', { id: 'reading-save', disabled: !ready }), el('p', { class: note.bad ? 'bad' : 'hint', role: 'status' }, note.bad ?? (note.hint || t('hours.note'))))
}
const readingTable = (on, rows) => el('table', { class: 'rows-table' }, el('thead', {}, el('tr', {}, el('th', {}, t('hours.date')), el('th', { class: 'r' }, t('hours.value')), el('th', { class: 'r' }, t('hours.more')), el('th', { class: 'r' }, t('col.per_day')), el('th', {}, t('col.who')), el('th', {}, el('span', { class: 'only-read' }, t('act.delete'))))),
  el('tbody', {}, rows.map((x) => el('tr', { key: x.id, class: 'still' }, el('td', { class: 'num nowrap' }, date(x.on)), el('td', { class: 'num r' }, comma(x.hours)), el('td', { class: 'num r' }, x.more != null ? `+${comma(x.more)}` : '-'), el('td', { class: `num r${x.per_day > 24 ? ' late' : ''}`, title: x.per_day > 24 ? t('hours.fast') : null }, x.per_day != null ? comma(x.per_day) : '-'), el('td', {}, x.by), el('td', { class: 'c-end' }, icoBtn('trash', t('hours.delete', { on: date(x.on) }), () => dropReading(on, x), { size: 14 }))))))
const dropReading = (on, x) => run(async () => {
  const { readings } = await call('delete.preview', { what: 'hours', id: x.id })
  if (!(await confirmAsk(t('hours.delete', { on: date(x.on) }), t('hours.delete_body', { n: readings, on: date(x.on) }), t('act.delete'), true))) return
  await call('hours.delete', { id: x.id })
  say(t('act.deleted'))
}, 'hours')
/** The hours over time, drawn to whatever width there is. */
function flow(list) {
  const rows = [...list].reverse(), first = rows[0], last = rows.at(-1), span = Math.max(1, days(last.on, first.on)), rough = Math.max(1, (last.hours - first.hours) / 3), unit = 10 ** Math.floor(Math.log10(rough)), step = [1, 2, 5, 10].map((k) => k * unit).find((k) => k >= rough)
  const low = Math.floor(first.hours / step) * step, high = Math.max(low + step, Math.ceil(last.hours / step) * step), x = (r) => (days(r.on, first.on) / span) * 100, y = (n) => 100 - ((n - low) / (high - low)) * 100
  const ticks = Array.from({ length: Math.round((high - low) / step) + 1 }, (_, i) => low + i * step), pic = el('span', { class: 'ico' })
  pic.innerHTML = `<svg viewBox="0 0 100 100" preserveAspectRatio="none"><polyline fill="none" stroke="currentColor" stroke-width="2" vector-effect="non-scaling-stroke" points="${rows.map((r) => `${x(r)},${y(r.hours)}`).join(' ')}"/></svg>`
  // A label needs about a ninth of the width.
  let free = -100
  const labels = rows.map((r) => { const at = x(r), ok = at - free >= 11 && (r === last || 100 - at >= 11); if (ok) free = at; return ok && r })
  return el('div', { class: 'flow', role: 'img', 'aria-label': `${t('hours.chart')}: ${date(first.on)} ${hours(first.hours)}, ${date(last.on)} ${hours(last.hours)}` }, el('div', { class: 'plot' }, ticks.map((n) => el('span', { class: 'tick', style: `top:${y(n)}%` }, el('i', {}, comma(n)))), pic, rows.map((r) => el('span', { class: 'dot', style: `left:${x(r)}%;top:${y(r.hours)}%`, title: `${date(r.on)}\n${hours(r.hours)}` })), labels.map((r) => r && el('span', { class: 'day', style: `left:${x(r)}%` }, dateFmt(r.on, { month: 'numeric', day: 'numeric' })))))
}
/** Today's value of every meter at once. An empty field is left out. */
WINDOWS.hours = (w) => {
  const list = ask('hours.list', { vessel: w.vessel })?.rows
  w.on ??= S.today; w.texts ??= {}
  const typed = (list ?? []).filter((x) => w.texts[x.component]?.trim()), rows = typed.map((x) => ({ component: x.component, on: w.on, hours: numOf(w.texts[x.component]) })), c = w.on ? checkHours(rows) : { bad: [], fast: [] }, bad = w.bad ?? c.bad, busy = U.busy.has('hours.save')
  const wrong = (id) => bad.find((b) => b.id === id || rows[b.i]?.component === id)
  const save = async () => { const r = await saveDraft(w, 'hours.save', { rows }); if (!r) return; closeWindow(w); say(t('hours.saved')) }
  return dialog({ id: 'hours', title: t('hours.add_all'), width: 480, foot: [el('span', { class: 'gap' }), btn(t('act.cancel'), closeTop), btn([busy && spin(), t('hours.save', { n: rows.length })], save, 'accent', { id: 'hours-save', disabled: busy || !w.on || !rows.length || rows.some((r) => !Number.isFinite(r.hours)) || bad.length > 0 })] },
    field(t('hours.date'), el('input', { type: 'date', id: 'hours-on', max: S.today, value: w.on, oninput: (e) => { w.on = e.target.value; w.bad = null; draw() } })),
    !list ? loading() : el('div', { class: 'meter-list' }, list.map((x, i) => { const text = w.texts[x.component] ?? '', note = hourNote(text, wrong(x.component), c.fast.includes(x.component)); return el('label', { key: x.component }, el('span', { class: 'main' }, el('span', { class: 'line block', title: x.name }, x.name), el('span', { class: 'note' }, x.on ? `${date(x.on)} · ${hours(x.hours)}` : t('hours.no_readings'))), el('input', { inputmode: 'decimal', id: `meter-${x.component}`, autofocus: i === 0, 'aria-label': x.name, 'aria-invalid': note.bad ? 'true' : null, value: text, oninput: (e) => { w.texts[x.component] = e.target.value; w.bad = null; w.dirty = Object.values(w.texts).some((v) => v.trim()); draw() } }), (note.bad || note.hint) && el('span', { class: note.bad ? 'bad' : 'hint' }, note.bad ?? note.hint)) })),
    el('p', { class: 'hint' }, t('hours.note')))
}
