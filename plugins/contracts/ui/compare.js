// Versions of a review: the line of them, one to read, and two side by side.
function rvVersions() {
  const { id } = RV
  const w = drawer(t('review.versions'), (close, redraw) => {
    const all = RV.r.versions
    const one = (v, i) => {
      const down = btn(t('review.download'), () => menu(down, ['docx', 'txt'].map((as) => ({ text: t('review.as_' + as), run: () => rvExport(as, v.n) }))), 's')
      return h('li', { class: 'ver', 'data-id': v.n }, h('div', { class: 'card' },
        h('div', { class: 'row' }, h('b', {}, t('review.version', { n: v.n })), v.who && pill(t('review.who_' + v.who), v.who === 'us' ? 'navy' : 'mid'), i === all.length - 1 && pill(t('review.latest'), 'good'), h('span', { class: 'gap' }),
          icoBtn('pen', t('review.rename'), async () => { const name = await askName(t('review.rename'), v.name, { max: 80 }); if (name && (await act(() => call('reviews.rename', { id, n: v.n, name }).then(() => true)))) { v.name = name; redraw() } }, 's')),
        h('p', { class: 'words' }, v.name), v.memo && h('p', { class: 'sub words' }, v.memo), v.found > 0 && h('p', { class: 'tiny' }, t('review.saved_sum', { found: v.found, applied: v.applied })), h('p', { class: 'tiny' }, when(v.at)),
        h('div', { class: 'row' }, all.length > 1 && btn(t('review.compare_do'), async () => { await close(); go('compare', { id, a: i ? all[i - 1].n : v.n, b: i ? v.n : all[1].n }) }, 's', { 'data-compare': v.n }), btn(t('review.open'), () => rvRead(id, v), 's'), down)))
    }
    return [h('p', { class: 'sub' }, t('review.versions_text')),
      h('div', { class: 'row' }, btn(t('review.save_version'), async () => { await close(); rvForm() }, 'main', { icon: 'plus', id: 'v-save' }), btn(t('review.incoming'), () => rvIncoming(), '', { icon: 'in', id: 'v-in' })), h('ol', { class: 'vers' }, all.map(one).reverse())]
  })
  return w
}
async function rvRead(id, v) {
  const got = await act(() => call('reviews.version', { id, n: v.n }))
  if (got) dialog(`${t('review.version', { n: v.n })} · ${v.name}`, () => [h('p', { class: 'tiny' }, t('review.read_only')), h('div', { class: 'preview' }, paper(got.doc))], { width: 820 })
}

let cmpOnly = false
/** What is compared, with the versions the person picked. */
let cmpArgs = null
/** A table comes as words with a tab between cells and a line end between rows. */
function cmpTable(diff) {
  const rows = [[[]]]
  for (const d of diff) d.x.split(/(\t|\n)/).forEach((x) => { if (x === '\n') rows.push([[]]); else if (x === '\t') rows.at(-1).push([]); else if (x) rows.at(-1).at(-1).push(...diffView([{ op: d.op, x }])) })
  return h('table', {}, rows.map((r) => h('tr', {}, r.map((c) => h('td', {}, c)))))
}

SCREENS.compare = {
  full: true,
  load: async (args) => {
    const r = await call('reviews.get', { id: args.id })
    const last = r.versions.at(-1).n
    args.b ??= last
    args.a ??= r.versions.at(-2)?.n ?? last
    cmpArgs = args
    return { r, d: await call('reviews.compare', { id: args.id, a: args.a, b: args.b }) }
  },
  draw({ r, d }, args) {
    let at = 0
    const pick = (side) => select(String(args[side]), r.versions.map((v) => [String(v.n), t('review.version', { n: v.n })]), (n) => { args[side] = Number(n); reread() }, { 'aria-label': t(side === 'a' ? 'review.before' : 'review.after'), id: 'cmp-' + side })
    const head = (side) => { const v = r.versions.find((x) => x.n === args[side]); return h('div', { class: 'cmphead' }, pick(side), h('span', { class: 'clip', title: v?.name }, v?.name), pill(t(side === 'a' ? 'review.before' : 'review.after'), side === 'a' ? '' : 'good')) }
    const cell = (c, place) => { const tag = { h1: 'h1', h2: 'h2' }[c?.t] ?? 'p'; return h('div', { class: 'cell' + (c ? '' : ' nil') }, place && h('p', { class: 'tiny place' }, place), c && (c.t === 'hr' ? h('hr') : c.t === 'table' ? cmpTable(c.diff) : h(tag, {}, diffView(c.diff)))) }
    const kind = (x) => (!x.left ? 'add' : !x.right ? 'cut' : 'mix')
    // Two changes in one place share a number: the first row of each is where the buttons go.
    const rows = d.rows.map((x) => h('div', { class: 'cmprow' + (x.n ? ' diff ' + kind(x) : ''), 'data-n': x.n, 'data-place': x.place || null }, cell(x.left, x.place), h('i'), cell(x.right, x.place)))
    const box = h('div', { class: 'cmp sheet' + (cmpOnly ? ' only' : ''), id: 'cmp' }, rows), desk = h('div', { class: 'desk cmpdesk', id: 'cmp-desk' }, box)
    const text = h('b', { class: 'num', 'aria-live': 'polite' }, d.count ? t('review.places', { n: d.count }) : t('review.places_none'))
    const show = (n) => {
      if (!d.count) return
      at = ((n - 1 + d.count) % d.count) + 1
      const hit = rows.filter((e) => e.dataset.n === String(at))
      rows.forEach((e) => e.classList.toggle('now', hit.includes(e)))
      showIn(desk, hit[0])
      text.textContent = `${t('review.places', { n: d.count })} · ${comma(at)}/${comma(d.count)}`
    }
    const bar = h('div', { class: 'cmpbar', id: 'cmp-bar' })
    const lay = () => {
      const tall = desk.scrollHeight || 1
      putIn(bar, rows.filter((e) => e.dataset.n).map((e) => h('button', { type: 'button', class: e.className.replace('cmprow diff', ''), style: `top:${(e.offsetTop / tall) * 100}%;height:${Math.max(1.2, (e.offsetHeight / tall) * 100)}%`, 'aria-label': t('review.place_go', { n: Number(e.dataset.n), place: e.dataset.place ?? '' }), title: e.dataset.place, onclick: () => show(Number(e.dataset.n)) })))
    }
    this.lay = lay
    this.first = () => show(1)
    const only = h('label', { class: 'row tight' }, h('input', { type: 'checkbox', id: 'cmp-only', checked: cmpOnly, onchange: (e) => { cmpOnly = e.target.checked; box.classList.toggle('only', cmpOnly); lay() } }), t('review.only'))
    return [h('header', { class: 'top' }, icoBtn('left', t('common.back'), () => back('review', { id: r.id })), h('b', { class: 'clip', title: r.name }, r.name), h('span', { class: 'tiny' }, t('review.compare'))),
      h('div', { class: 'tools' }, text, h('span', { class: 'gap' }), only, h('div', { class: 'row cmpgo' }, btn(t('review.prev_place'), () => show(at ? at - 1 : d.count), 's', { icon: 'up', disabled: !d.count, id: 'cmp-prev' }), btn(t('review.next_place'), () => show(at + 1), 's', { icon: 'down', disabled: !d.count, id: 'cmp-next' }))),
      args.a === args.b && h('p', { class: 'cmpnote bad' }, t('review.same_two')), h('div', { class: 'cmpheads' }, head('a'), h('i'), head('b')), h('div', { class: 'cmpwrap' }, desk, bar)]
  },
  shown() { this.lay(); this.first(); if (this.eye) this.eye.disconnect(); this.eye = new ResizeObserver(() => this.lay()); this.eye.observe(byId('cmp-desk')) },
  leave: async function () { SCREENS.compare.eye?.disconnect(); return true },
}
