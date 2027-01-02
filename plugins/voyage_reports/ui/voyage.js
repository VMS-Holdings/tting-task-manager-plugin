// The abstract of a passage: the page the server makes, as it will be printed.
let sheetSize = null

SCREENS.voyage = {
  async load({ ship, first }) {
    const [page, { rows }] = await Promise.all([call('voyage', { ship, first }), call('voyages', { ship })])
    return { page, rows }
  },
  draw({ page, rows }, { ship, first }) {
    const v = page.voyage
    const ships = NOW.state.ships
    const name = (x) => [x.no, [x.from, x.to].filter(Boolean).join(' → ')].filter(Boolean).join(' · ')
    const step = (by) => { sheetSize = Math.min(2, Math.max(0.4, Math.round(((sheetSize ?? fitted()) + by) * 10) / 10)); fit() }
    return h('div', { class: 'rep voyage', id: 'voyage' },
      h('div', { class: 'bar' },
        icoBtn('back', t('c.back'), () => go(`ship/${ship}`), { id: 'back' }),
        h('h1', {}, t('voyage.title')),
        ships.length > 1 && h('select', { class: 'f', id: 'voyage-ship', 'aria-label': t('ship.name'), onchange: async (e) => { const to = +e.target.value; try { const all = (await call('voyages', { ship: to })).rows; go(all[0] ? `ship/${to}/voyage/${all[0].first}` : `ship/${to}`) } catch (x) { sayError(x) } } }, ships.map((s) => h('option', { value: s.id, selected: s.id === ship }, s.name))),
        h('select', { class: 'f', id: 'voyage-pick', 'aria-label': t('voyage.pick'), onchange: (e) => go(`ship/${ship}/voyage/${e.target.value}`) }, rows.map((x) => h('option', { value: x.first, selected: x.first === first }, name(x)))),
        h('span', { class: 'gap' }),
        h('div', { class: 'zoom', role: 'group' }, h('button', { type: 'button', class: 'icon', 'aria-label': t('voyage.zoom_out'), title: t('voyage.zoom_out'), onclick: () => step(-0.1) }, '−'), h('span', { id: 'zoom-now' }), h('button', { type: 'button', class: 'icon', 'aria-label': t('voyage.zoom_in'), title: t('voyage.zoom_in'), onclick: () => step(0.1) }, '+')),
        btn(t('report.export'), () => openExport({ what: 'voyage', ship, first, voyage: name(v) }), { icon: 'out', cls: 'main', id: 'export', disabled: !page.html })),
      page.unsent > 0 ? h('div', { class: 'strip-line look' }, svg('look'), t('voyage.unsent', { n: page.unsent })) : h('div'),
      page.html ? pages(page.html, ship) : h('div', { class: 'empty' }, h('p', {}, t('voyage.none'))))
  },
  keys(e, { ship }) { if (e.key === 'Escape') { e.preventDefault(); go(`ship/${ship}`) } },
}
/** The server has escaped what people wrote in it. */
function pages(html, ship) {
  const inside = h('div', { class: 'papers', id: 'papers' })
  inside.innerHTML = html
  for (const b of inside.querySelectorAll('button[data-report]')) Object.assign(b, { type: 'button', title: t('voyage.open') })
  inside.addEventListener('click', (e) => { const b = e.target.closest('button[data-report]'); if (b) go(`ship/${ship}/report/${b.dataset.report}`) })
  const desk = h('div', { class: 'desk', id: 'desk', tabindex: '0', role: 'region', 'aria-label': t('voyage.title') }, inside)
  new ResizeObserver(fit).observe(desk)
  return desk
}
const fitted = () => Math.min(1, Math.max(0.4, (byId('desk').clientWidth - 32) / 1123))
/** The whole width of the page at first. In a narrow window it stays readable and moves sideways in its own box. */
function fit() {
  if (!byId('papers')) return
  const size = sheetSize ?? Math.max(0.62, fitted())
  byId('papers').style.zoom = size
  byId('zoom-now').textContent = new Intl.NumberFormat(lang, { style: 'percent' }).format(size)
}
