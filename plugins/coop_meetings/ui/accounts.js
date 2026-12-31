// The accounts before and after their approval, and what differs.
const ACC = { same: false }
const won = (n) => (n === null || n === undefined ? '–' : t('account.won', { n }))
const signed = (n) => (n === null ? '–' : `${n > 0 ? '+' : n < 0 ? '−' : ''}${comma(Math.abs(n))}`)
const accountFields = () => [{ key: 'section', label: t('account.section') }, { key: 'item', label: t('account.item') }, { key: 'amount', label: t('account.amount'), type: 'number' }]
const editAccount = (row) => editRow({ what: 'account', row, title: t(row.id ? 'act.edit' : 'account.add'), fields: accountFields() })
STEPS.accounts = {
  async load(meeting) { const [d, a] = await Promise.all([call('accounts.list', { meeting }), call('agenda.list', { meeting })]); return { ...d, items: a.items } },
  draw(d) {
    const can = !locked()
    const side = (which, rows) => h('section', { class: 'card' }, h('header', {}, h('h2', {}, t(`account.${which}`)), can && [rows.length > 0 && btn(t('account.add'), () => editAccount({ side: which }), 's', { id: `add-${which}` }), btn(t(rows.length ? 'bring.again' : 'account.paste'), () => openBring({ what: 'account', side: which }), rows.length ? 's' : 's main', { id: `import-${which}` })]),
      rows.length ? table([t('account.section'), t('account.item'), [t('account.amount'), 'r'], ''], rows.map((a) => h('tr', { 'data-id': `account-${a.id}` }, h('td', { class: 'dim' }, a.section), h('td', {}, a.item), h('td', { class: 'num r nowrap' }, comma(a.amount)), h('td', { class: 'r' }, can && icoBtn('pen', `${t('act.edit')}: ${a.item}`, () => editAccount(a)))))) : empty(t('account.empty')))
    const both = d.before.length > 0 && d.after.length > 0
    return [!d.before.length && !d.after.length && note('calm', t('account.skip')), h('div', { class: 'two spaced' }, side('before', d.before), side('after', d.after)),
      both ? diffCard(d) : (d.before.length > 0 || d.after.length > 0) && note('calm', t('account.one'))]
  },
}
function diffCard(d) {
  const can = !locked()
  const same = d.diff.filter((x) => x.code === 'same')
  const other = d.diff.filter((x) => x.code !== 'same')
  const gone = d.diff.filter((x) => x.code === 'gone')
  const added = d.diff.some((x) => x.code === 'added')
  const pair = (after, before) => change(() => call('accounts.pair', { meeting: U.id, after, before }), { said: t('said.saved') })
  const me = job('pairs') ?? {}
  const row = (x) => h('tr', { 'data-id': `diff-${x.after_id ?? `b${x.before_id}`}` }, h('td', {}, chip(t(`account.${x.code}`), { changed: 'wait', added: 'ok', gone: 'stop' }[x.code])), h('td', { class: 'dim' }, x.section), h('td', {}, x.item, x.was_item && h('span', { class: 'dim small block' }, t('account.was', { name: x.was_item }), can && [' ', link(t('account.unpair'), () => pair(x.after_id, null))]),
    can && x.code === 'added' && gone.length > 0 && h('div', {}, select('', [['', t('account.pair_with')], ...gone.map((g) => [g.before_id, `${g.item} ${comma(g.before)}`])], { class: 'fit', id: `pair-${x.after_id}`, 'aria-label': `${t('account.pair_with')}: ${x.item}`, onchange: (e) => { if (e.target.value) pair(x.after_id, Number(e.target.value)) } }))),
    h('td', { class: 'num r nowrap' }, x.before === null ? '–' : comma(x.before)), h('td', { class: 'num r nowrap' }, x.after === null ? '–' : comma(x.after)), h('td', { class: 'num r nowrap' }, signed(x.change)))
  const votes = d.items.filter((i) => !i.attach.some((a) => a.kind === 'accounts'))
  const drop = (p) => { me.out.pairs = me.out.pairs.filter((x) => x !== p); redraw() }
  return h('section', { class: 'card below', id: 'diff' }, h('header', {}, h('h2', {}, t('account.diff')), can && gone.length > 0 && added && !me.busy && btn([svg('spark', 14), t('account.pairs')], () => askModel('pairs', () => call('ai.pairs', { meeting: M.meeting.id })), 's', { id: 'pairs' }),
    can && votes.length > 0 && select('', [['', t('account.attach')], ...votes.map((i) => [i.id, `${i.no}. ${i.title}`])], { class: 'fit', id: 'attach-to', 'aria-label': t('account.attach'), onchange: (e) => { const i = votes.find((y) => String(y.id) === e.target.value); if (i) change(() => call('row.save', { what: 'item', meeting: U.id, id: i.id, row: { attach: [...i.attach, { kind: 'accounts' }] } }), { said: t('said.saved') }) } })),
    can && gone.length > 0 && added && h('p', { class: 'dim small' }, t('account.pairs_sent')), me.busy && busyNote(t('account.pairs_busy'), 'pairs'), me.error && note('stop', me.error),
    me.out && (me.out.by === 'rules' ? note('stop', t('account.pairs_failed')) : !me.out.pairs.length ? !me.out.used && note('calm', t('account.pairs_none')) : h('ul', { class: 'quotes', id: 'pairs-found' }, me.out.pairs.map((p) => h('li', { 'data-id': `ask-${p.after_id}` }, h('div', { class: 'line' }, h('span', { class: 'grow' }, `${t('account.pair_ask')} `, h('b', {}, `${p.before} → ${p.after}`)), btn(t('account.pair_no'), () => { me.out.used = true; drop(p) }, 's'), btn(t('account.pair_yes'), async () => { me.out.used = true; if (await pair(p.after_id, p.before_id)) drop(p) }, 's')))))),
    d.doubled && note('wait', t('account.doubled')),
    other.length || ACC.same ? table(['', t('account.section'), t('account.item'), [t('account.before'), 'r'], [t('account.after'), 'r'], [t('account.change'), 'r']], [...other, ...(ACC.same ? same : [])].map(row)) : h('p', {}, t('account.no_diff')),
    same.length > 0 && btn(ACC.same ? t('account.hide_same') : t('account.show_same', { n: same.length }), () => { ACC.same = !ACC.same; redraw() }, 's quiet', { id: 'same', 'aria-expanded': ACC.same }))
}
