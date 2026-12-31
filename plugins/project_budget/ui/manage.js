// Projects, funds, currency and the sample.
const CURRENCIES = ['KRW', 'JPY', 'CNY', 'USD', 'EUR', 'BRL', 'GBP', 'TWD', 'HKD', 'SGD', 'AUD', 'CAD', 'CHF', 'MXN', 'INR', 'VND']

/** A window for one name; a project also has its first month. Gives the id, or null when it was closed. */
const openNaming = (kind, row = null) => new Promise((done) => {
  const project = kind === 'project'
  const v = { name: row?.name ?? '', start: row?.start ?? 1 }
  let made = null, busy = false
  const month = (n) => new Intl.DateTimeFormat(lang, { month: 'long', timeZone: 'UTC' }).format(new Date(Date.UTC(2026, n - 1, 1)))
  async function save() {
    if (busy) return
    if (!v.name.trim()) return say(t('error.name'), { error: true })
    busy = true
    const args = { ...(row && { id: row.id, rev: row.rev }), name: v.name.trim(), ...(project && { start: v.start }) }
    const r = await commit(`${kind}.save`, args, { said: t('said.saved'), versus: (now) => [[t(`manage.${kind}_name`), now.name, args.name], project && [t('manage.start'), month(now.start), month(args.start)]].filter(Boolean), onNow: () => w.close() })
    busy = false
    if (!r || r.stop) return
    made = r.ids?.[0] ?? row?.id ?? null
    w.close()
  }
  const title = () => (row ? row.name : t(project ? 'top.new_project' : 'manage.add_fund'))
  const still = row && (async () => (project ? S.projects : S.funds).some((x) => x.id === row.id))
  const w = openDialog({ title, width: 400, still, enter: save, closed: () => done(made), dirty: () => v.name !== (row?.name ?? '') || v.start !== (row?.start ?? 1), draw: (_, close) => ({
    body: h('div', { class: 'fields' },
      field(t(`manage.${kind}_name`), h('input', { class: 'in', id: 'name', maxlength: 60, value: v.name, 'data-focus': true, oninput: (e) => { v.name = e.target.value } }), 'w6'),
      project && field(t('manage.start'), select(v.start, Array.from({ length: 12 }, (_x, n) => [n + 1, month(n + 1)]), (n) => { v.start = Number(n) }, { class: 'in', id: 'start', disabled: row?.used > 0 }), 'w6'),
      project && row?.used > 0 && h('p', { class: 'hint w6' }, t('manage.start_locked'))),
    foot: [h('span', { class: 'gap' }), btn(t('do.cancel'), () => close(), 'quiet'), btn(t('do.save'), save, 'act', { id: 'name-save' })],
  }) })
})

function openManage() {
  return openSide({ place: 'manage', over: true, width: 420, draw: () => ({
    title: t('manage.title'),
    body: [
      manageHead(t('manage.projects'), t('manage.add_project'), () => openNaming('project'), 'project-add'),
      h('div', { class: 'names' }, S.projects.map((p, n) => nameRow('project', p, n, S.projects.length, p.start > 1 ? yearName(S.year, p.start) : null))),
      manageHead(t('manage.funds'), t('manage.add_fund'), () => openNaming('fund'), 'fund-add'),
      h('div', { class: 'names' }, S.funds.map((f, n) => nameRow('fund', f, n, S.funds.length))),
      h('h3', {}, t('manage.currency')),
      select(S.currency.code, [...new Set([S.currency.code, ...CURRENCIES])].map((c) => [c, `${c} · ${new Intl.DisplayNames(lang, { type: 'currency' }).of(c)}`]), async (code) => { TYPED.field = null; await commit('currency', { code }); drawSide() }, { class: 'in', id: 'currency', 'aria-label': t('manage.currency') }),
      h('p', { class: 'hint', style: 'margin-top:5px' }, t('manage.currency_note')),
      h('h3', {}, t('manage.sample')),
      h('div', { class: 'name-row still' }, h('span', { class: 'hint fill' }, t(S.sample ? 'manage.sample_on' : 'manage.sample_off')),
        S.sample ? btn(t('manage.sample_clear'), clearSample, 'small', { id: 'sample-clear' }) : btn(t('manage.sample_load'), loadSample, 'small', { id: 'sample-load' })),
    ],
  }) })
}
const manageHead = (text, add, onadd, id) => h('div', { class: 'head-row' }, h('h3', {}, text), h('span', { class: 'gap' }), btn([svg('plus', 13), add], onadd, 'small quiet', { id }))
const nameRow = (kind, row, n, all, note = null) => h('div', { class: 'name-row', 'data-id': `${kind}-${row.id}` },
  h('button', { class: 'name', type: 'button', title: t('do.rename'), onclick: () => openNaming(kind, row) }, one(row.name), note && h('span', { class: 'hint num' }, note), row.sample && tag(t('manage.sample'))),
  icoBtn('down', `${row.name} ${t('do.up')}`, () => commit('place', { kind, id: row.id, dir: -1 }), { class: 'icon tiny flip', disabled: n === 0 }),
  icoBtn('down', `${row.name} ${t('do.down')}`, () => commit('place', { kind, id: row.id, dir: 1 }), { class: 'icon tiny', disabled: n === all - 1 }),
  icoBtn('trash', `${row.name} ${t('do.delete')}`, () => removeName(kind, row), { class: 'icon tiny' }))
async function removeName(kind, row) {
  if (kind === 'project' && !await confirmAsk(t('manage.delete_project', { name: row.name }), t('manage.delete_project_body', { n: row.used }), t('do.delete'), true)) return
  await commit('delete', { kind, ids: [row.id] }, { said: t('said.deleted_name', { name: row.name }) })
}
async function loadSample() {
  const r = await commit('sample.load', {}, { said: t('manage.loaded') })
  if (r) await scope({ project: r.project, year: r.year })
}
async function clearSample() {
  if (!await confirmAsk(t('manage.clear_title'), t('manage.clear_body'), t('manage.sample_clear'), true)) return
  const said = t('manage.cleared')
  const r = await commit('sample.clear', { force: false }, { said })
  if (r?.stop === 'own' && await confirmAsk(t('manage.clear_title'), t('manage.clear_own', { n: r.n }), t('manage.sample_clear'), true)) await commit('sample.clear', { force: true }, { said })
}
