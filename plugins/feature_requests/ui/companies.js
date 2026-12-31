// Companies and what they pay in a month.
function addCompany() {
  const st = { name: '', revenue: '' }
  const save = async () => {
    if (!st.name.trim()) { toast(t('error.need_name'), 'info'); return focusOn('co-name') }
    if (await send('companies.save', st)) closePop()
  }
  const enter = { onkeydown: (e) => e.key === 'Enter' && !e.isComposing && save() }
  popup(t('company.add'), () => [field(t('company.name'), input('co-name', st.name, (v) => { st.name = v }, { maxlength: 80, ...enter })), field(t('company.revenue', { currency: S.meta.currency }), input('co-revenue', st.revenue, (v) => { st.revenue = v }, { inputmode: 'decimal', ...enter }))],
    { w: 420, foot: () => [btn(t('common.cancel'), closePop), workBtn('companies.save', t('common.save'), save, 'primary')] })
}
function pasteCompanies() {
  const st = { text: '', look: null, turn: 0 }
  const told = h('div', { class: 'told', role: 'status' })
  const go = workBtn('companies.paste', t('common.save'), async () => { if (await send('companies.paste', { text: st.text })) closePop() }, 'primary', { disabled: true })
  const look = async () => {
    const mine = ++st.turn
    const v = await call('companies.look', { text: st.text }).catch(() => null)
    if (!v || mine !== st.turn) return
    go.disabled = !(v.new + v.changed)
    told.replaceChildren(...(st.text.trim() ? [h('p', {}, t('paste.look', { new: v.new, changed: v.changed })), ...v.bad.slice(0, 5).map((b) => h('p', { class: 'bad' }, t('paste.bad_' + b.why, { line: b.line }))), v.bad.length > 5 ? h('p', { class: 'bad' }, t('paste.more_bad', { n: v.bad.length - 5 })) : ''] : []))
  }
  popup(t('paste.title'), () => [h('p', { class: 'soft' }, t('paste.hint')), area('paste', st.text, (v) => { st.text = v; look() }, { rows: 8, placeholder: t('paste.example'), 'aria-label': t('paste.title') }), told],
    { foot: () => [btn(t('common.cancel'), closePop), go] })
}
async function removeCompany(c) { if (await confirmAsk(t('company.remove_ask', { name: c.name }), t('company.remove_text'), t('common.remove'), true)) await sendAway('companies.remove', { id: c.id }, () => { if (S.open.company === c.id) S.open.company = null }) }
async function openCompany(id) { S.open.company = S.open.company === id ? null : id; S.data.company = null; await load(true) }
function viewCompany(c) {
  const d = S.data.company
  return h('tr', { class: 'inside', 'data-id': 'inside' + c.id }, h('td', { colspan: 5 }, h('div', { class: 'line' }, field(t('company.name'), keep('name' + c.id, c.name, (name) => send('companies.save', { id: c.id, name }, 'name'), { maxlength: 80 })), h('span', { class: 'grow' }), c.requests ? null : btn([svg('trash', 15), t('common.remove')], () => removeCompany(c), 'small')),
    !d ? h('p', { class: 'soft' }, t('common.loading')) : d.requests.length ? h('ul', { class: 'plain' }, d.requests.map((r) => h('li', { 'data-id': 'asked' + r.id }, link(r.title, () => openRequest(r.id)), h('span', { class: 'soft' }, votes(r.votes)), statusBadge(r.status)))) : h('p', { class: 'soft' }, t('company.no_requests'))))
}
SCREENS.companies = {
  load: async () => {
    const [companies, company] = await Promise.all([call('companies.list'), S.open.company == null ? null : call('companies.get', { id: S.open.company }).catch((e) => { toast(errorText(e), 'info'); return null })])
    if (!company) S.open.company = null
    return { companies, company }
  },
  view() {
    const rows = S.data.companies
    if (!rows) return null
    const add = (cls) => btn([svg('plus', 15), t('company.add')], addCompany, cls, { 'data-k': 'co-add' }), paste = () => btn(t('paste.open'), pasteCompanies, '', { 'data-k': 'co-paste' })
    if (!rows.length) return empty(t('company.first'), '', add('primary'), paste())
    return [
      h('div', { class: 'line bar' }, h('span', { class: 'soft grow' }, t('company.hint')), paste(), add('primary')),
      h('table', { class: 'list' }, h('thead', {}, h('tr', {}, h('th', {}, t('company.name')), h('th', { class: 'num' }, t('company.revenue', { currency: S.meta.currency })), h('th', { class: 'num' }, t('company.requests')), h('th', { class: 'wide' }, t('company.top')), h('th', {}))),
        h('tbody', {}, rows.flatMap((c) => [h('tr', { 'data-id': 'company' + c.id, onclick: (e) => { if (!e.target.closest('input, button')) openCompany(c.id) } },
          h('td', { class: 'name' }, h('button', { type: 'button', class: 'link', 'aria-expanded': String(S.open.company === c.id), 'data-k': 'co' + c.id, onclick: () => openCompany(c.id) }, svg(S.open.company === c.id ? 'down' : 'right', 14), c.name)),
          h('td', { class: 'num' }, keep('rev' + c.id, c.revenue == null ? '' : money(c.revenue), (revenue) => send('companies.save', { id: c.id, revenue }, 'rev' + c.id), { class: 'money', inputmode: 'decimal', placeholder: t('company.unknown'), 'aria-label': t('company.revenue_of', { name: c.name }), onfocus: (e) => { if (!DRAFT.has('rev' + c.id)) { e.target.value = typedMoney(c.revenue); e.target.select() } } })),
          h('td', { class: 'num' }, comma(c.requests)), h('td', { class: 'wide' }, h('div', { class: 'words long' }, c.top ? link(c.top.title, () => openRequest(c.top.id)) : '-')),
          h('td', { class: 'end' }, c.requests ? null : icoBtn('trash', t('common.remove'), () => removeCompany(c)))), S.open.company === c.id ? viewCompany(c) : null].filter(Boolean)))),
    ]
  },
}
