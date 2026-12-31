// Everyone there is a contract with.
const Parties = { q: '' }
SCREENS.parties = {
  load: () => call('parties', { q: Parties.q }),
  draw(d) {
    const search = h('input', { id: 'party-q', value: Parties.q, placeholder: t('parties.find'), 'aria-label': t('parties.find'), maxlength: 120, oninput: (e) => { Parties.q = e.target.value; clearTimeout(Parties.timer); Parties.timer = setTimeout(() => { if (R.name === 'parties') reread() }, 250) } })
    const none = !d.rows.length
    return [topBar(t('menu.parties'), none && !Parties.q ? null : t('parties.count', { n: d.rows.length })),
      h('div', { class: 'body' }, (!none || Parties.q) && h('div', { class: 'row', style: 'margin-bottom:10px' }, h('div', { style: 'width:240px;max-width:100%' }, search)),
        none ? empty(Parties.q ? t('parties.not_found') : t('parties.empty'), Parties.q ? null : t('parties.empty_text'), Parties.q ? btn(t('parties.clear'), () => { Parties.q = ''; reread() }) : btn(t('menu.new'), () => go('intake'), 'main', { icon: 'plus' }))
          : h('div', { class: 'gridbox' }, h('table', { class: 'grid parties' },
            h('thead', {}, h('tr', {}, h('th', {}, t('parties.name')), h('th', { class: 'r' }, t('parties.all')), h('th', { class: 'r' }, t('parties.on')), h('th', { class: 'r' }, t('parties.sum')), h('th', {}, t('parties.next')))),
            h('tbody', {}, d.rows.map((p) => h('tr', { 'data-id': partyMark(p.key) },
              h('td', {}, h('span', { class: 'name' }, h('button', { type: 'button', class: 'clip', title: p.name || t('parties.nobody'), onclick: () => go('list', { party: p.key, party_name: p.name || t('parties.nobody') }) }, p.name || t('parties.nobody')))),
              h('td', { class: 'r' }, comma(p.count)), h('td', { class: 'r' }, comma(p.on)),
              h('td', { class: 'r' }, p.sums.length ? p.sums.map((s) => h('div', {}, money(s.sum, s.cur))) : h('span', { class: 'none' }, t('common.none'))),
              h('td', {}, p.ends ? h('span', { class: 'row', style: 'flex-wrap:nowrap' }, p.ends, dday(p.dleft)) : h('span', { class: 'none' }, t('common.no_end'))))))))),
    ]
  },
}
