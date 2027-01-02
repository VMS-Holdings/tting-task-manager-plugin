// Records that look like the same one, and putting two together.
const DUP_PAGE = 30
let dupsShown = DUP_PAGE
PAGES.dups = {
  async load(g) {
    const [{ pairs }, a, b] = await Promise.all([call('dups', { kind: g.kind ?? 'contact' }), ...(g.a && !g.opened ? [g.a, g.b].map((id) => call('record', { id })) : [])])
    return { pairs, two: a?.rec && b?.rec ? [a.rec, b.rec] : null }
  },
  draw(g, { pairs, two }) {
    if (two && !g.opened) {
      g.opened = true
      queueMicrotask(() => openMerge(...(fullness(two[1]) > fullness(two[0]) ? two.reverse() : two), g))
    }
    const kind = g.kind ?? 'contact'
    const tab = (k) => h('button', { type: 'button', 'aria-pressed': k === kind, onclick: () => { dupsShown = DUP_PAGE; go('dups', { kind: k }) } }, t(`kind.${k}`))
    return [h('div', { class: 'pad narrow-page' }, h('div', { class: 'page-head' }, icoBtn('left', t('do.back'), back), h('h1', { class: 'gap' }, t('dups.title')), h('div', { class: 'switch', role: 'group', 'aria-label': t('dups.kind') }, tab('contact'), tab('company'))),
      pairs.length ? [h('p', { class: 'lead' }, t(`dups.found_${kind}`, { n: pairs.length })), h('ul', { class: 'pairs' }, pairs.slice(0, dupsShown).map((x) => pairCard(x, g))), pairs.length > dupsShown && btn(t('do.more'), () => { dupsShown += DUP_PAGE; reload() })]
        : nothing(t('dups.none'), t(`dups.none_${kind}`), btn(t(`dups.to_${kind}`), () => go(kind)))),
    ].flat()
  },
}
const fullness = (rec) => Object.values(rec.v).filter((v) => v != null && v !== '').length
function pairCard({ a, b, why }, g) {
  const side = (rec) => h('div', { class: 'pair-side' }, face(rec.kind, rec.name), h('div', { class: 'what' }, h('button', { class: 'link', type: 'button', onclick: () => openRecord(rec.id) }, rec.name || t('none')),
    (rec.kind === 'contact' ? [rec.v.email, rec.v.phone, rec.primary?.name ?? rec.v.company_text] : [rec.v.domain, rec.v.phone, rec.v.city]).filter(Boolean).map((x) => h('div', { class: 'hint' }, x)),
    h('div', { class: 'hint' }, t('dups.activities', { n: rec.calc.activities_n }))))
  return h('li', { class: 'panel pair', 'data-id': `${a.id}-${b.id}` }, h('div', { class: 'whys' }, why.map((w) => pill(t(`dups.why_${w}`), 'brand'))), h('div', { class: 'pair-two' }, side(a), side(b)),
    h('div', { class: 'pair-foot' }, btn(t('dups.merge'), () => openMerge(a, b, g), 'accent small'), btn(t('dups.not_same'), async () => { if (await run(() => call('not_same', { a: a.id, b: b.id }))) say(t('dups.kept_apart')) }, 'small')))
}

// ---------- putting two together ----------
/** The first is the main one to begin with. What the person has not chosen follows the main one, or whichever is not empty. */
function openMerge(a, b, g = {}) {
  if (a.sample !== b.sample) return say(t('dups.mixed'), { error: true })
  if (a.id === b.id || a.kind !== b.kind) return
  const recs = [a, b]
  const picks = {}
  let main = 0
  const filled = (i, key) => recs[i].v[key] != null && recs[i].v[key] !== ''
  const keys = S.fields[a.kind].filter((f) => f.edit && (filled(0, f.key) || filled(1, f.key))).map((f) => f.key)
  const side = (key) => picks[key] ?? (filled(main, key) ? main : 1 - main)
  const merge = async () => {
    const [keep, drop] = [recs[main], recs[1 - main]]
    if (!await confirmAsk(t('dups.sure', { keep: keep.name, drop: drop.name }), t('dups.no_way_back'), t('dups.merge'), true)) return
    const take = Object.fromEntries(keys.map((k) => [k, side(k) === main ? 'keep' : 'drop']))
    const answer = await run(() => call('merge', { keep: keep.id, drop: drop.id, take }))
    if (!answer || !answerOk(answer)) return
    win.done()
    if (g.a) { await openRecord(answer.id); say(t('dups.merged')) } else say(t('dups.merged'), { acts: [[t('do.open'), () => openRecord(answer.id)]], ms: 10_000 })
  }
  const head = (i) => h('th', { scope: 'col' }, h('label', { class: 'merge-head' + (main === i ? ' main' : '') }, h('input', { type: 'radio', name: 'merge-main', id: `merge-main-${i}`, checked: main === i, onchange: () => { main = i; win.redraw() } }),
    h('span', { class: 'gap' }, h('b', {}, recs[i].name || t('none')), h('span', { class: 'hint' }, t('dups.made', { day: dayText(isoDay(recs[i].created_at)) }))), main === i && pill(t('dups.main'), 'brand')))
  const cell = (key, i) => {
    const value = h('span', { class: filled(i, key) ? '' : 'none' }, plain(a.kind, key, recs[i].v[key]))
    const same = recs[0].v[key] === recs[1].v[key]
    if (same || !filled(i, key)) return h('td', { class: same ? '' : 'lost' }, h('span', { class: 'merge-cell' }, value))
    return h('td', { class: side(key) === i ? 'won' : 'lost' }, h('label', { class: 'merge-cell' }, h('input', { type: 'radio', name: `merge-${key}`, id: `merge-${key}-${i}`, checked: side(key) === i, onchange: () => { picks[key] = i; win.redraw() } }), value))
  }
  const list = a.kind === 'contact' ? 'emails' : 'domains'
  const all = [...new Set([...recs[main][list], ...recs[1 - main][list]].map((x) => x.value))]
  const win = openWindow((w) => ({
    title: t(`dups.title_${a.kind}`),
    body: [h('p', { class: 'hint' }, t('dups.how')), h('table', { class: 'merge' }, h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, h('span', { class: 'sr' }, t('dups.field'))), head(0), head(1))),
      h('tbody', {}, keys.map((key) => h('tr', {}, h('th', { scope: 'row' }, t(`field.${key}`)), cell(key, 0), cell(key, 1))))),
    h('ul', { class: 'merge-notes hint' }, all.length > 1 && h('li', {}, t(`dups.keeps_${list}`, { list: all.join(', ') })), a.kind === 'contact' && recs[main].primary && h('li', {}, t('dups.keeps_company', { name: recs[main].primary.name })), h('li', {}, t('dups.keeps_all')))],
    foot: [btn(t('dups.merge'), merge, 'accent', { id: 'merge' }), btn(t('do.cancel'), () => w.close(), 'quiet'), h('span', { class: 'warn-line gap' }, svg('bang', 14), t('dups.no_way_back'))],
  }), { size: 'wide' })
}
