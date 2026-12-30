// The first screen: what to look after now, what changes this week, and what happened.
const smooth = () => matchMedia('(prefers-reduced-motion:reduce)').matches ? 'auto' : 'smooth'

screen('home', {
  nav: 'home',
  load: async () => null,
  draw() {
    const { home, counts } = S
    if (!counts.items && !counts.changes) return put('main', welcome())
    const groups = [
      { id: 'home-lots', key: 'lots', rows: home.lots, icon: 'lot', tone: 'red', else: () => go('lots'), draw: lotTodo },
      { id: 'home-pairs', key: 'pairs', rows: home.pairs, icon: 'eye', tone: 'amber', else: () => go('suppliers'), draw: pairTodo },
      { id: 'home-approvals', key: 'approvals', rows: home.approvals, icon: 'change', tone: 'teal', else: () => go('changes'), draw: approvalTodo },
      { id: 'home-ready', key: 'ready', rows: home.ready, icon: 'mail', tone: 'teal', else: () => go('suppliers', { view: 'deliveries' }), draw: readyTodo },
    ]
    const full = groups.filter((g) => g.rows.length)
    put('main', h('div', { class: 'page' },
      h('div', { class: 'head' }, h('h1', {}, t('nav.home')), h('span', { class: 'gap' }), btn(t('items.new'), () => newItem(), { icon: 'plus', id: 'new-item' })),
      h('div', { class: 'stats' }, groups.map((g) => h('button', { type: 'button', class: `stat ${g.rows.length ? g.tone : 'zero'}`, onclick: () => g.rows.length ? byId(g.id).scrollIntoView({ block: 'start', behavior: smooth() }) : g.else() },
        h('b', {}, comma(g.rows.length)), svg(g.icon, 20), h('span', {}, t(`home.${g.key}`))))),
      h('div', { class: 'split' },
        h('div', {}, full.map((g) => h('section', { class: 'group', id: g.id }, h('h2', {}, t(`home.${g.key}`)), h('div', { class: 'box' }, g.rows.map(g.draw)))),
          !full.length && h('div', { class: 'box' }, empty(t('home.calm'), t('home.calm_body'), btn(t('home.see_items'), () => go('items'))))),
        h('aside', { class: 'side' }, soonPanel(home.soon), recentPanel(home.recent)))))
  },
})

const welcome = () => {
  const art = h('div', { class: 'sheet welcome', 'aria-hidden': 'true' })
  art.innerHTML = WELCOME
  return h('div', { class: 'page' }, h('div', { class: 'empty' }, art, h('h2', {}, t('home.empty')), h('p', {}, t('home.empty_body')),
    h('div', { class: 'acts' }, btn(t('sample.load'), loadSample, { cls: 'main', id: 'sample-load' }), btn(t('home.first'), () => newItem(), { icon: 'plus', id: 'new-item' }), btn(t('items.import'), () => openSheet({}), { icon: 'up', id: 'bom-import' }))))
}
const todo = (id, tone, top, under, ...acts) => h('div', { class: `todo ${tone}`, 'data-id': id }, h('div', { class: 'what' }, h('div', {}, top), h('div', { class: 'small dim' }, under.filter(Boolean).join(' · '))), acts)
const warnText = (w) => w.why === 'old' ? t('home.warn_old') : w.level === 'red' ? t('home.warn_red', { rev: w.rev }) : t('home.warn_due', { rev: w.rev })
const warnFrom = (w) => w.from && w.why !== 'old' && t('home.from', { from: /^LOT/.test(w.from) ? w.from : day(w.from), rev: w.rev })

const lotTodo = (r) => todo(r.id, r.warn.level, [link(r.number, () => go('lot', { id: r.id })), ' ', r.item.name, ' ', h('b', {}, revText(r.rev)), ' ', h('span', { class: `pill fill ${r.warn.level}` }, svg('warn', 12), warnText(r.warn)), ' ', example(r.sample)],
  [r.warn.item && `${r.warn.item.number} ${r.warn.item.name}`, warnFrom(r.warn), t('home.made', { n: r.qty }), t('home.due', { day: day(r.due) })], btn(t('common.open'), () => go('lot', { id: r.id }), { cls: 'small' }))
function pairTodo(p) {
  const old = p.state === 'old'
  const words = old ? t(p.obsolete ? 'home.pair_obsolete' : 'home.pair_old', { rev: revText(p.sent_rev) }) : p.state === 'late' ? t('home.pair_late', { n: p.days_late }) : t(`pair.${p.state}`)
  return todo(`${p.supplier}-${p.item.id}`, p.state === 'late' ? 'red' : old ? 'amber' : '', [h('b', {}, p.supplier_name), ' ', itemLink(p.item, `${p.item.name} ${revText(p.rev)}`), ' ', h('span', { class: `pill ${p.state === 'late' ? 'red fill' : old ? 'amber fill' : 'blue'}` }, words), ' ', example(p.item.sample)],
    [p.sent_day && t('home.sent', { day: day(p.sent_day), rev: revText(p.sent_rev) }), old ? t('home.not_sent', { rev: revText(p.rev) }) : p.reply_due && t('home.reply', { day: day(p.reply_due) })],
    old ? btn(t('home.send', { rev: revText(p.rev) }), () => sendTo({ supplier: p.supplier, items: [p.item.id] }), { cls: 'small' }) : btn(t('home.ack'), () => ackDialog({ delivery: p.delivery, line: p.line }), { cls: 'small' }))
}
const effText = (e) => [e.by_date && e.start && t('home.start', { day: day(e.start) }), e.by_lot && e.lot && t('home.start', { day: lotName(e.lot) })].filter(Boolean).join(', ') || t('home.at_once')
const approvalTodo = (c) => todo(c.id, '', [link(c.number, () => openChange(c.id)), ' ', c.name, ' ', example(c.sample)], [t('home.items', { n: c.count }), effText(c.eff)], btn(t('home.review'), () => openChange(c.id), { cls: 'small main' }))
const readyTodo = (d) => todo(d.id, '', [h('b', {}, d.supplier.name), ' ', d.lines.map((l) => `${l.item.name} ${revText(l.rev)}`).slice(0, 2).join(', '), ' ', example(d.sample)],
  [d.change?.number, t('home.items', { n: d.lines.length }), t('home.reply', { day: day(d.reply_due) })], btn(t('home.go_send'), () => go('delivery', { id: d.id }), { cls: 'small main' }))

const feed = (on, top, under, onclick) => h(onclick ? 'button' : 'div', { class: 'feed', type: onclick ? 'button' : null, onclick }, h('span', { class: 'dot' + (on ? '' : ' pale') }), h('span', {}, h('span', { class: 'feed-top' }, top), h('span', { class: 'small dim' }, under)))
const soonPanel = (rows) => h('div', { class: 'panel' }, h('h2', {}, t('home.soon')), rows.length ? rows.map((r) => feed(true, [h('b', {}, day(r.day)), ' ', r.item.name, ' ', r.kind === 'end' ? t('home.last_day', { rev: revText(r.from_rev) }) : move(r.from_rev, r.rev)],
  r.kind === 'open' ? t('home.if_approved', { number: r.change?.number ?? '' }) : r.change?.number ?? r.item.number, () => go('item', { id: r.item.id }))) : h('p', { class: 'dim small' }, t('home.soon_none')))
const recentPanel = (rows) => rows.length > 0 && h('div', { class: 'panel' }, h('h2', {}, t('home.recent')), rows.map((r) => feed(false, t(`log.${r.what}`, { name: r.name, number: r.number }), `${when(r.at)}${r.by === 'ai' ? ` · ${t('common.ai')}` : ''}`,
  SCREENS[r.ref?.screen] ? () => go(r.ref.screen, { id: r.ref.id }) : null)))
