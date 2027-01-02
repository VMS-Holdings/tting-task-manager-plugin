// The settings, the owners, the sample and the trash.
const TRASH_PAGE = 50
let trashShown = TRASH_PAGE
const CURRENCIES = Object.keys(DECIMALS)
PAGES.settings = {
  async load() {
    const [trash, numbers] = await Promise.all([call('trash'), call('numbers', { q: '', filter: { quick: [], any: [] } })])
    return { trash: trash.rows, priced: numbers.all.n > 0 }
  },
  draw(g, { trash, priced }) {
    const part = (key, ...body) => h('section', { class: 'panel', 'aria-label': t(`settings.${key}`) }, h('header', {}, h('h2', { class: 'gap' }, t(`settings.${key}`))), body)
    return [h('div', { class: 'pad narrow-page' }, h('div', { class: 'page-head' }, icoBtn('left', t('do.back'), back), h('h1', { class: 'gap' }, t('nav.settings'))),
      part('basics', settingMe(), settingCurrency(priced), settingClose(), settingLink(), h('div', { class: 'setting' }, settingName('settings.model', 'settings.model_where'))),
      part('owners', settingOwners()),
      part('sample', h('div', { class: 'setting' }, h('p', { class: 'gap hint' }, t(S.sample ? 'settings.sample_on' : 'settings.sample_off')), S.sample ? btn(t('sample.clear'), clearSample) : btn(t('settings.sample_load'), async () => { if (await run(() => call('sample.load'))) say(t('settings.sample_done'), { acts: [[t('do.open'), () => go('deal')]] }) }))),
      part('trash', settingTrash(trash)))]
  },
}
async function saveSetting(set) {
  const answer = await run(() => call('settings.save', set))
  if (answer && answerOk(answer)) say(t('say.saved'))
  return answer
}
const settingName = (title, body, id) => h('div', { class: 'gap' }, h(id ? 'label' : 'div', { class: 'setting-name', for: id }, t(title)), h('div', { class: 'hint' }, t(body)))
function settingMe() {
  const node = ownerSelect(S.settings.me, { id: 'f-me', 'aria-label': t('settings.me') })
  node.addEventListener('change', () => { if (node.value !== NEW_OWNER && (node.value || null) !== (S.settings.me || null)) saveSetting({ me: node.value || null }) })
  return h('div', { class: 'setting' }, settingName('settings.me', 'settings.me_body', 'f-me'), node)
}
function settingCurrency(priced) {
  const node = h('select', { id: 'f-currency' }, CURRENCIES.map((c) => h('option', { value: c }, t('settings.currency_name', { name: t(`opt.currency.${c}`), code: c }))))
  node.value = S.settings.currency
  node.addEventListener('change', async () => {
    const [from, to] = [S.settings.currency, node.value]
    const rounds = DECIMALS[from] > DECIMALS[to]
    if (priced && !await confirmAsk(t('settings.currency_title', { name: t(`opt.currency.${to}`) }), t(rounds ? 'settings.currency_round' : 'settings.currency_keep'), t('settings.currency_yes'))) { node.value = from; return }
    await saveSetting({ currency: to })
  })
  return h('div', { class: 'setting' }, settingName('settings.currency', 'settings.currency_body', 'f-currency'), node)
}
/** How many days were set when the person began to write another number. */
const CLOSE_DAYS = { from: null }
function settingClose() {
  const { how, days } = S.settings.close_rule
  const node = h('select', { id: 'f-close-rule' }, ['month_end', 'next_month_end', 'days', 'none'].map((x) => h('option', { value: x }, t(`settings.close_${x}`))))
  node.value = how
  const n = h('input', { id: 'f-close-days', type: 'text', inputmode: 'numeric', value: days ?? 30, maxlength: 4, 'aria-label': t('settings.close_days_n') })
  const bad = h('span', { class: 'bad', role: 'alert' })
  const save = () => {
    const count = Number(n.value.trim())
    if (node.value === 'days' && (!/^\d+$/.test(n.value.trim()) || count > 3650)) { bad.textContent = t('settings.close_days_bad'); n.setAttribute('aria-invalid', 'true'); return }
    saveSetting({ close_rule: { how: node.value, days: node.value === 'days' ? count : days ?? 30 } })
  }
  /** Not `change`: a field that was drawn anew under the person does not send it. */
  const leave = () => {
    if (!n.isConnected || CLOSE_DAYS.from == null) return
    const from = CLOSE_DAYS.from
    CLOSE_DAYS.from = null
    if (n.value.trim() === String(days)) return
    if (from === days) return save()
    say(t('clash.title', { value: t('days', { n: days }) }), { error: true, ms: 30_000, acts: [[t('clash.mine'), save], [t('clash.theirs'), reload]] })
  }
  node.addEventListener('change', save)
  n.addEventListener('input', () => { CLOSE_DAYS.from ??= days })
  // Drawing the page anew takes the field away and sends `blur` too, while the field still stands there.
  n.addEventListener('blur', () => setTimeout(leave))
  n.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); n.blur() } })
  const day = closeDefault()
  return h('div', { class: 'setting' }, h('div', { class: 'gap' }, h('label', { class: 'setting-name', for: 'f-close-rule' }, t('settings.close')), h('div', { class: 'hint' }, day ? t('settings.close_now', { day: dayText(day, { near: false }) }) : t('settings.close_empty'))),
    h('div', { class: 'setting-stack' }, node, how === 'days' && h('label', { class: 'check' }, n, h('span', { class: 'hint' }, t('settings.close_days_after'))), bad))
}
function settingLink() {
  const node = h('input', { type: 'checkbox', id: 'f-auto-link', role: 'switch', checked: S.settings.auto_link, onchange: () => saveSetting({ auto_link: node.checked }) })
  return h('div', { class: 'setting' }, settingName('settings.link', 'settings.link_body', 'f-auto-link'), node)
}
function settingOwners() {
  const input = h('input', { id: 'f-owner-new', 'aria-label': t('owner.new'), placeholder: t('owner.new'), maxlength: 80, autocomplete: 'off' })
  const add = async () => {
    const name = input.value.trim()
    if (!name) return input.focus()
    if (S.owners.some((o) => o.name === name)) return say(t('settings.owner_there', { name }), { error: true })
    const answer = await run(() => call('owner.add', { name }))
    if (answer && answerOk(answer)) { const now = byId('f-owner-new'); if (now) { now.value = ''; now.focus() } }
  }
  input.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); add() } })
  return [h('p', { class: 'hint' }, t('settings.owners_body')),
    h('ul', { class: 'owners' }, S.owners.map((o) => h('li', { 'data-id': o.name }, h('span', { class: 'cut' }, o.name), o.name === S.settings.me && pill(t('settings.owner_me'), 'brand'), o.plugin && h('span', { class: 'hint' }, t(`from.${o.plugin}`)), h('span', { class: 'gap' }),
      icoBtn('x', t('settings.owner_remove', { name: o.name }), async () => { const answer = await run(() => call('owner.remove', { name: o.name })); if (answer) say(t('settings.owner_removed'), { acts: [[t('do.undo'), () => run(() => call('owner.add', { name: o.name }))]] }) }, { class: 'small' })))),
    h('div', { class: 'owner-new' }, input, btn(t('do.add'), add))]
}
function settingTrash(rows) {
  if (!rows.length) return h('p', { class: 'hint' }, t('settings.trash_empty'))
  const base = { record: 'rec', activity: 'act', file: 'file' }
  const restore = async (x) => {
    const answer = await run(() => call(`${base[x.what]}.restore`, { ids: [x.id] }))
    if (answer && answerOk(answer)) say(t('settings.restored'), { acts: x.what === 'record' ? [[t('do.open'), () => openRecord(x.id)]] : [] })
  }
  const purge = async (x) => {
    if (!await confirmAsk(t('settings.purge_title', { name: x.name }), t(x.what === 'record' ? 'settings.purge_record' : 'settings.purge_body'), t('settings.purge'), true)) return
    if (await run(() => call(`${base[x.what]}.purge`, { ids: [x.id] }))) say(t('settings.purged'))
  }
  return [h('p', { class: 'hint' }, t('settings.trash_body')), h('div', { class: 'grid-wrap' }, h('table', { class: 'grid trash' }, h('thead', {}, h('tr', {}, ['kind', 'name', 'day', 'left'].map((k) => h('th', { scope: 'col' }, t(`settings.trash_${k}`))), h('th', {}, h('span', { class: 'sr' }, t('do.choose'))))),
    h('tbody', {}, rows.slice(0, trashShown).map((x) => h('tr', { 'data-id': `${x.what}-${x.id}` }, h('td', {}, x.what === 'file' ? t('settings.file') : t(`kind.${x.kind}`)), h('td', { class: 'name' }, x.name || t('none')), h('td', { class: 'num' }, dayText(isoDay(x.at))), h('td', { class: 'num' }, t('days', { n: x.left_days })),
      h('td', { class: 'acts' }, btn(t('do.restore'), () => restore(x), 'small'), btn(t('settings.purge'), () => purge(x), 'quiet small danger'))))))), rows.length > trashShown && btn(t('do.more'), () => { trashShown += TRASH_PAGE; reload() })]
}
