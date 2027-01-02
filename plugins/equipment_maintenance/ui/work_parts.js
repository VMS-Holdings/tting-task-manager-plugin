// The parts of a work: choosing them, their states, and what to do when more is reserved than there is.
const PART_STATES = ['assigned', 'reserved', 'kitted', 'staged', 'issued']
const PART_LOOK = { assigned: '', reserved: 'blue', kitted: 'violet', staged: 'sky', issued: 'green' }

function partsBox(w) {
  const shut = !ACTIVE.includes(w.status)
  const line = (p) => h('div', { 'data-id': 'part' + p.id }, art(p.art, 'soft'),
    h('span', { class: 'gap col tight' }, h('span', { class: 'who' }, p.gone ? h('span', { class: 'cut sub' }, t('work.gone_part', { name: p.name })) : h('button', { class: 'link cut', type: 'button', onclick: () => go('parts', p.part) }, p.name), p.clash && h('span', { class: 'ico ambertext', role: 'img', title: t('work.clash'), 'aria-label': t('work.clash') }, svg('warn', 14))),
      h('span', { class: 'tiny' }, qty(p.qty, p.unit), p.price != null && ` × ${money(p.price)}`, p.own_price != null && ` · ${t('work.own_price')}`, !p.ready && !p.gone && p.state !== 'issued' && h('span', { class: 'redtext' }, ' · ' + t('work.part_short')))),
    shut ? pill(t('part_state.' + p.state), PART_LOOK[p.state]) : h('button', { class: 'pill ' + PART_LOOK[p.state], type: 'button', 'aria-haspopup': 'listbox', 'aria-label': t('work.part_state_of', { name: p.name, state: t('part_state.' + p.state) }), onclick: (e) => stateMenu(e.currentTarget, w, [p.id], p.state) }, t('part_state.' + p.state), svg('down', 11)),
    h('b', { class: 'num' }, p.price == null ? '–' : money(p.amount)),
    !shut && moreBtn([!p.gone && p.state !== 'issued' && { text: t('common.edit'), icon: 'edit', act: () => partForm(w, p) }, { text: t('work.part_remove'), icon: 'trash', danger: true, act: async () => { if (await confirmAsk(t('work.part_remove_title', { name: p.name }), p.state === 'issued' ? t('work.part_remove_issued') : '', t('work.part_remove'), true)) await act(() => call('work.part_remove', { id: p.id })) } }], { class: 'icon small' }))
  return h('section', { class: 'inner' }, h('header', {}, h('h3', {}, t('work.parts')), readyPill(w), gap(),
    !shut && w.parts.length > 0 && h('button', { class: 'link', type: 'button', id: 'parts-state', 'aria-haspopup': 'listbox', onclick: (e) => stateMenu(e.currentTarget, w, null) }, t('work.all_state')),
    !shut && linkBtn(t('work.add_part'), () => pickParts({ asset: w.asset, taken: w.parts, take: (rows) => addParts(w, rows) }), { id: 'add-part' })),
  w.parts.length ? h('div', { class: 'lines' }, w.parts.map(line)) : h('p', { class: 'sub' }, t('work.parts_none')))
}
const stateMenu = (from, w, ids, now = null) => openMenu(from, PART_STATES.map((s) => ({ text: t('part_state.' + s), more: t('work.state_' + s), on: s === now, act: () => { if (s !== now) setPartState(w, ids, s) } })))
/** Runs `ask(extra)`. When it would reserve more than there is, shows who else holds the parts first. */
async function withOver(w, ask, extra = {}) {
  const out = await act(() => ask(extra))
  if (out?.over?.length) overWindow(w, out.over, (more) => withOver(w, ask, more))
  return out
}
/** Saves a line of a work. It has no `release` of its own: the lines chosen in the window are set back in their works first. */
const savePart = (w, row, extra = {}) => withOver(w, async ({ release = [], from = {}, ...more }) => {
  for (const id of release) await call('work.part_state', { work: from[id], ids: [id], state: 'assigned' })
  return call('work.part', { work: w.id, ...row, ...more })
}, extra)
const setPartState = (w, ids, state) => withOver(w, ({ from, ...extra }) => call('work.part_state', { work: w.id, ...(ids ? { ids } : {}), state, ...extra }))
async function addParts(w, rows) {
  for (const row of rows) { const out = await savePart(w, row); if (!out || out.over) return }
}
const partForm = (w, p) => openForm({
  title: p.name, kind: 'dialog', v: { id: p.id, part: p.part, qty: p.qty, price: p.own_price }, need: ['qty'],
  fields: (f) => [f.number('qty', p.unit ? t('work.qty_unit', { unit: p.unit }) : t('work.qty'), { min: 0, first: true }), f.number('price', t('work.price_here'), { min: 0, hint: t('work.price_hint', { price: money(partOf(p.part)?.price) }) })],
  save: (v) => { if (!(v.qty > 0)) throw new Error('bad.qty'); return call('work.part', { ...v, work: w.id }) },
  done: (out, v) => { if (out?.over?.length) overWindow(w, out.over, (more) => savePart(w, v, more)) },
})

function overWindow(w, over, again) {
  const release = new Set()
  const others = (o) => o.others.map((x) => h('label', { class: 'who', 'data-id': 'held' + x.id }, h('input', { type: 'checkbox', checked: release.has(x.id), onchange: (e) => { e.target.checked ? release.add(x.id) : release.delete(x.id); win.draw() } }), h('span', { class: 'cut gap' }, `#${x.number} ${x.title}`), h('span', { class: 'num sub' }, qty(x.qty, partOf(o.part)?.unit))))
  const win = openWindow({
    title: t('work.over_title'), kind: 'dialog', size: 'middle',
    body: () => [h('p', { class: 'sub' }, t('work.over_text')),
      h('div', { class: 'overtable' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('work.part')), ['stock', 'committed', 'over', 'ordered'].map((k) => h('th', { class: 'right' }, t('work.over_' + k))))),
        h('tbody', {}, over.map((o) => h('tr', {}, h('td', {}, h('span', { class: 'cut' }, o.name)), h('td', { class: 'right' }, num(o.stock)), h('td', { class: 'right' }, num(o.committed)), h('td', { class: 'right redtext strong' }, num(o.over)), h('td', { class: 'right' }, num(o.ordered))))))),
      over.some((o) => o.others.length) && h('div', { class: 'field' }, h('div', { class: 'lab' }, t('work.over_others')), h('div', { class: 'lines' }, over.flatMap(others)))],
    foot: () => [btn(t('work.over_order'), async () => { await win.close(true); FORMS.order({ items: over.map((o) => ({ part: o.part, qty: Math.max(o.over - o.ordered, 0) || o.over })) }) }, 'tall', { id: 'over-order' }), gap(),
      btn(t('work.over_force'), async () => { await win.close(true); again({ force: true }) }, 'tall', { id: 'over-force' }), over.some((o) => o.others.length) && btn(t('work.over_release'), async () => { await win.close(true); again({ release: [...release], from: Object.fromEntries(over.flatMap((o) => o.others).map((x) => [x.id, x.work])) }) }, 'main tall', { disabled: !release.size, id: 'over-release' })],
  })
}

/** The machine and everything it is a part of. */
function assetsAbove(id) {
  const out = []
  for (let a = assetOf(id); a && !out.includes(a.id); a = assetOf(a.parent)) out.push(a.id)
  return out
}
/** Chooses parts and quantities. The parts of the machine come first. take([{ part, qty, price }]) gets them. */
function pickParts({ asset, taken = [], take }) {
  const chosen = new Map(), above = assetsAbove(asset), have = new Set(taken.map((x) => x.part))
  let words = ''
  const row = (p) => {
    const now = chosen.get(p.id), set = (n) => { n > 0 ? chosen.set(p.id, { price: null, ...now, qty: Math.round(n * 100) / 100 }) : chosen.delete(p.id); win.draw() }
    return h('div', { class: 'part-row' + (now ? ' on' : ''), 'data-id': 'pick' + p.id }, picture(p, 'soft'),
      h('div', { class: 'mid' }, h('div', { class: 'who' }, h('span', { class: 'cut strong' }, p.name), have.has(p.id) && pill(t('work.already'), 'blue')), h('div', { class: 'sub cut' }, [nameOf('locations', p.location), p.bin].filter(Boolean).join(' · ')),
        h('div', { class: 'tiny' + (p.available <= 0 ? ' redtext' : '') }, t('work.can_use', { n: qty(p.available, p.unit), stock: qty(p.stock, p.unit) })),
        now && h('label', { class: 'who tiny' }, t('work.price_here'), h('input', { class: 'input price', type: 'number', min: 0, step: 'any', placeholder: p.price == null ? '' : num(p.price), value: now.price ?? '', oninput: (e) => { now.price = e.target.value === '' ? null : Number(e.target.value) } }))),
      now ? h('div', { class: 'who count-field' }, icoBtn('minus', t('work.less', { name: p.name }), () => set(now.qty - 1), { class: 'icon small' }), h('input', { class: 'input', type: 'number', min: 0, step: 'any', 'aria-label': t('work.qty_of', { name: p.name }), value: now.qty, onchange: (e) => set(Number(e.target.value)) }), icoBtn('plus', t('work.more', { name: p.name }), () => set(now.qty + 1), { class: 'icon small' }))
        : btn(t('common.add'), () => set(1), 'small', { 'aria-label': t('work.add_named', { name: p.name }) }))
  }
  const win = openWindow({
    title: t('work.pick_parts'), dirty: () => chosen.size > 0,
    body: () => {
      const all = S.parts.filter((p) => !words.trim() || has(words, p.name, p.code, p.vendor_code, p.bin, nameOf('locations', p.location)))
      const near = all.filter((p) => p.assets.some((id) => above.includes(id))), rest = all.filter((p) => !near.includes(p))
      const part = (id, list) => list.length > 0 && [h('div', { class: 'cap' }, t('work.' + id)), h('div', { class: 'part-list' }, list.slice(0, 60).map(row)), list.length > 60 && h('p', { class: 'tiny' }, t('work.parts_more', { n: list.length - 60 }))]
      return [h('label', { class: 'search full' }, svg('search'), h('input', { id: 'find-part', type: 'text', 'aria-label': t('common.search'), placeholder: t('work.find_part'), value: words, oninput: (e) => { words = e.target.value; win.draw() } })),
        !S.parts.length ? h('div', { class: 'empty' }, h('p', {}, t('work.no_parts')), btn(t('work.new_part'), () => FORMS.part({}), 'main')) : !all.length ? h('p', { class: 'sub' }, t('common.nothing_found')) : [part('parts_near', near), part(near.length ? 'parts_rest' : 'parts_all', rest)]]
    },
    foot: () => [h('span', { class: 'sub gap' }, chosen.size > 0 && t('common.picked', { n: chosen.size })), btn(t('common.cancel'), () => win.close(), 'tall'), btn(chosen.size ? t('work.add_n', { n: chosen.size }) : t('common.add'), async () => { const rows = [...chosen].map(([part2, x]) => ({ part: part2, ...x })); await win.close(true); take(rows) }, 'main tall', { disabled: !chosen.size, id: 'take-parts' })],
  })
}
