// How shares grew and shrank over a period, member by member.

// `from` stays null until a person picks one: then it is the first day of the closing day's year.
const MOVES = { from: null, unit: 'shares', open: new Set() }
const movesTo = () => U.at || today()
const movesFrom = () => MOVES.from ?? `${movesTo().slice(0, 4)}-01-01`

SCREENS.moves = {
  load: async () => (movesFrom() > movesTo() ? { late: true } : call('moves', { from: movesFrom(), to: movesTo() })),
  draw({ late, rows, total, unit }) {
    const v = MOVES
    const show = (n) => (v.unit === 'amount' ? money(n * unit) : count(n))
    const cells = (r) => [h('td', { class: 'n' }, show(r.open)), h('td', { class: 'n' }, r.up ? `+${show(r.up)}` : show(0)), h('td', { class: 'n' }, r.down ? MINUS + show(r.down) : show(0)), h('td', { class: 'n' }, h('b', {}, show(r.close)))]
    const row = (r) => {
      const id = r.member.id, open = v.open.has(id) && r.lines.length > 0
      const flip = () => { v.open.has(id) ? v.open.delete(id) : v.open.add(id); redraw() }
      // Both buttons open the same lines.
      const moved = (key, sign) => h('td', { class: 'n' }, r[key] ? h('button', { type: 'button', class: 'moved', id: `${key}-${id}`, 'aria-expanded': String(open), 'aria-label': `${t(`moves.${key}`)} ${sign}${show(r[key])}. ${t('moves.lines', { name: r.member.name })}`, onclick: flip }, svg('down', 13), sign + show(r[key])) : h('span', { class: 'cut' }, show(0)))
      return [
        h('tr', { 'data-id': id, class: open ? 'opened' : null }, h('td', { class: 'stick' }, nameButton(r.member)), h('td', { class: 'n' }, show(r.open)), moved('up', '+'), moved('down', MINUS), h('td', { class: 'n' }, h('b', {}, show(r.close)))),
        open && r.lines.map((l, i) => h('tr', { class: `line${i === r.lines.length - 1 ? ' last' : ''}` }, h('td', { class: 'stick' }, h('span', { class: 'num' }, l.date), ` ${t(`change.${l.kind}`)}`), h('td'), h('td', { class: 'n' }, l.delta > 0 && `+${show(l.delta)}`), h('td', { class: 'n' }, l.delta < 0 && MINUS + show(-l.delta)), h('td'))),
      ]
    }
    return [
      titleLine(t('moves.title'), t('moves.lead'), [btn(t('common.download'), () => download(movesFrom()), '', { id: 'download', disabled: late })]),
      h('div', { class: 'bar' },
        readBy(movesFrom(), (d) => { v.from = d; load() }, { id: 'from', label: t('common.from'), blank: t('common.blank_from') }), h('span', { class: 'hint' }, '~'),
        readBy(movesTo(), setDay, { id: 'to', label: t('common.to') }), !isToday() && btn(t('common.today'), () => setDay(''), 'small', { id: 'to-today' }),
        h('span', { class: 'gap' }), seg(v.unit, [['shares', t('moves.shares')], ['amount', t('moves.amount')]], (u) => { v.unit = u; redraw() }, { label: `${t('moves.shares')} / ${t('moves.amount')}`, id: 'unit-of' })),
      late ? h('p', { class: 'wrong order', role: 'alert' }, t('moves.order'))
        : !rows.length ? empty(artDone(), t('moves.empty'), null)
          : h('div', { class: 'scroll list statement' }, h('table', { class: 'tall moves' },
            h('thead', {}, h('tr', {}, h('th', { class: 'stick' }, t('moves.member')), ['open', 'up', 'down', 'close'].map((k) => h('th', { class: 'n' }, t(`moves.${k}`)))), h('tr', { class: 'sum' }, h('td', { class: 'stick' }, t('moves.total')), cells(total))),
            h('tbody', {}, rows.map(row)))),
    ]
  },
}
