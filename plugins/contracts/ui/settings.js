// Folders, types, fields, and the few things set once.
const Sets = { tab: 'folders' }
const SET_TABS = ['folders', 'types', 'fields', 'general']
SCREENS.settings = {
  nav: 'set',
  async load(args) {
    if (args.tab) { Sets.tab = args.tab; args.tab = null }
    if (Sets.tab === 'general') return call('settings.get')
    if (Sets.tab === 'fields') return {}
    return { guide: (await call('guides.get', { what: Sets.tab === 'types' ? 'type' : 'folder' })).text }
  },
  draw: (d) => [topBar(t('menu.set')), h('div', { class: 'body' },
    h('div', { class: 'tabs', role: 'tablist', style: 'margin-bottom:14px' }, SET_TABS.map((k) => h('button', { class: 'tab', type: 'button', role: 'tab', id: 'set-' + k, 'aria-selected': String(Sets.tab === k), onclick: () => { Sets.tab = k; reread() } }, t('set.' + k)))),
    h('div', { class: 'setbox' }, { folders: setFolders, types: setTypes, fields: setFields, general: setGeneral }[Sets.tab](d)))],
}
const setLine = (icon, name, note, more, extra = {}) => h('div', { class: 'setline', ...extra }, svg(icon), h('span', { class: 'gap' }, clip(name)), note && h('span', { class: 'tiny' }, note), more)
async function rename(what, x) { const name = await askName(t('set.rename'), x.name); if (name && name !== x.name) run(() => call(what + '.set', { id: x.id, name })) }

function setFolders(d) {
  const line = (f, child) => [setLine('box', f.name, t('common.count', { n: f.count }), icoBtn('more', t('set.more', { name: f.name }), (e) => menu(e.currentTarget, [
    { icon: 'pen', text: t('set.rename'), run: () => rename('folders', f) },
    !child && { icon: 'plus', text: t('set.child_add'), run: async () => { const name = await askName(t('set.child_add')); if (name) run(() => call('folders.add', { name, parent: f.id })) } },
    { icon: 'trash', text: t('common.delete'), danger: true, off: f.basic, run: async () => { if (await confirmAsk(t('set.folder_delete', { name: f.name }), [f.count > 0 && t('set.folder_delete_text', { n: f.count, to: S.folders.find((x) => x.basic).name }), t('common.no_undo')].filter(Boolean).join(' '), t('common.delete'), true)) run(() => call('folders.delete', { id: f.id })) } }], { right: true }), 's'), { class: 'setline' + (child ? ' child' : ''), 'data-id': f.id }), ...S.folders.filter((x) => x.parent === f.id).map((x) => line(x, true))]
  return [h('section', { class: 'card setcard' }, S.folders.filter((f) => !f.parent).map((f) => line(f)), h('button', { type: 'button', class: 'setadd', id: 'set-folder-add', disabled: S.folders.length >= 100, onclick: async () => { const name = await askName(t('menu.folder_add')); if (name) run(() => call('folders.add', { name })) } }, svg('plus', 15), t('menu.folder_add'))), guideCard('folder', d.guide)]
}
function setTypes(d) {
  const order = (ids) => run(() => call('types.order', { ids: ids.map(Number) }))
  const ids = S.types.map((x) => x.id)
  const swap = (i, by) => { const a = [...ids]; [a[i], a[i + by]] = [a[i + by], a[i]]; order(a) }
  const list = h('div', {}, S.types.map((x, i) => h('div', { class: 'setline', draggable: 'true', 'data-key': x.id, 'data-id': x.id }, h('span', { class: 'none' }, svg('drag')), h('span', { class: 'gap' }, pill(clip(x.name), 'k' + x.tone)), h('span', { class: 'tiny' }, t('common.count', { n: x.count })),
    icoBtn('up', t('set.up', { name: x.name }), () => swap(i, -1), 's', { disabled: i === 0 }), h('span', { class: 'flip' }, icoBtn('up', t('set.down', { name: x.name }), () => swap(i, 1), 's', { disabled: i === ids.length - 1 })),
    icoBtn('more', t('set.more', { name: x.name }), (e) => menu(e.currentTarget, [{ icon: 'pen', text: t('set.rename'), run: () => rename('types', x) }, { icon: 'trash', text: t('common.delete'), danger: true, off: x.basic, run: async () => { if (await confirmAsk(t('set.type_delete', { name: x.name }), [x.count > 0 && t('set.type_delete_text', { n: x.count, to: S.types.find((y) => y.basic).name }), t('common.no_undo')].filter(Boolean).join(' '), t('common.delete'), true)) run(() => call('types.delete', { id: x.id })) } }], { right: true }), 's'))))
  sortable(list, order)
  return [h('section', { class: 'card setcard' }, list, h('button', { type: 'button', class: 'setadd', id: 'set-type-add', disabled: S.types.length >= 50, onclick: async () => { const name = await askName(t('set.type_add')); if (name) run(() => call('types.add', { name })) } }, svg('plus', 15), t('set.type_add'))), guideCard('type', d.guide)]
}
const guideCard = (what, text) => h('section', { class: 'card panel guide' }, h('header', {}, h('h3', {}, svg('spark', 15), ' ', t('set.guide')), h('span', { class: 'gap' }), btn(t('common.edit'), () => openGuide(what, text), 's', { id: 'guide-edit' })), h('p', { class: 'sub' }, t(`set.guide_${what}_text`)), h('p', { class: 'guidetext' }, text || h('span', { class: 'none' }, t('set.guide_none'))))
async function openGuide(what, start) {
  const list = await act(() => call('contracts.list', { state: 'ok', sort: [{ key: 'created', dir: 'down' }], page: 1, size: 100 }))
  let text = start, was = start, contract = list?.rows[0]?.id ?? '', tried = null, trying = null, bad = ''
  const save = async () => {
    const out = await act(async () => { const r = await call('guides.set', { what, text: text.trim(), was }); return r?.conflict ? ((await clash(r.conflict.now, text)) ? call('guides.set', { what, text: text.trim(), was: r.conflict.now }) : { kept: true }) : { ok: true } })
    if (!out) return
    was = text
    await panel.close()
    await reread()
    if (!out.kept && S.folders.some((f) => f.count) && await confirmAsk(t('set.sort_ask'), t('set.sort_text'), t('set.sort_go'))) sortAll(what)
  }
  const tryIt = async () => {
    bad = ''; tried = null
    try { trying = (await call('guides.try', { what, text, contract: Number(contract) })).job; panel.redraw(); tried = (await job(trying)).result } catch (e) { bad = errorText(e) }
    trying = null
    if (panel.box.isConnected) panel.redraw()
  }
  const count = h('span', { class: 'tiny num' })
  const tell = () => { putIn(count, `${comma(text.length)} / ${comma(2000)}`); const b = byId('guide-save'); if (b) b.disabled = text === was }
  const panel = drawer(t('set.guide'), () => { setTimeout(tell); return [
    h('p', { class: 'sub' }, t(`set.guide_${what}_text`)),
    h('div', { class: 'field' }, h('textarea', { id: 'guide-text', autofocus: true, rows: 7, maxlength: 2000, value: text, placeholder: t('set.guide_hint'), 'aria-label': t('set.guide'), oninput: (e) => { text = e.target.value; tell() } }), count),
    h('div', { class: 'field' }, h('span', { class: 'lab' }, t('set.guide_names')), h('div', { class: 'row' }, (what === 'type' ? S.types : S.folders).map((x) => pill(x.name, x.tone ? 'k' + x.tone : 'navy')))),
    h('div', { class: 'sum trybox' }, field(t('set.try_with'), select(contract, (list?.rows ?? []).map((r) => [r.id, r.name]), (v) => { contract = v; tried = null })), h('div', { class: 'row' }, btn([trying && spin(), t('set.try')], tryIt, 's', { icon: trying ? null : 'spark', disabled: !contract || !!trying, id: 'guide-try' }), trying && link(t('common.stop'), () => act(() => call('jobs.stop', { id: trying }))), tried && h('span', {}, t('set.tried'), ' ', pill(tried.name, 'navy'))), bad && h('p', { class: 'bad' }, bad))] },
    { footer: (close) => [btn(t('common.cancel'), () => close(false)), btn(t('common.save'), save, 'main', { id: 'guide-save', disabled: text === was })], before: async () => text === was || confirmAsk(t('common.leave'), t('common.leave_text'), t('common.leave_ok'), true) })
}
/** Sorting every contract again: what would change is shown first. */
function sortAll(what) {
  let rows = null, on = new Set(), id = null, step = null, bad = ''
  const w = dialog(t('set.sort_title'), () => h('div', { id: 'sort-in' }), { width: 640, footer: (close) => [btn(t('common.close'), () => close()), btn(t('set.sort_apply'), async () => { const out = await act(() => call('sort.apply', { what, rows: rows.filter((r) => on.has(r.contract)) })); if (!out) return; close(); say(t('set.sort_done', { n: out.n }) + (out.skipped ? ' ' + t('set.sort_skipped', { n: out.skipped }) : '')); reread() }, 'main', { id: 'sort-apply', disabled: true })] })
  const draw = () => {
    const box = w.box.querySelector('#sort-in')
    if (!box) return
    w.box.querySelector('#sort-apply').disabled = !on.size
    putIn(box, bad ? h('div', { class: 'row' }, h('p', { class: 'bad' }, bad), btn(t('common.again'), start, 's')) : !rows ? h('div', { class: 'row' }, spin(), step ? t('set.sorting_n', { a: step.step, b: step.steps }) : t('set.sorting'), h('span', { class: 'gap' }), link(t('common.stop'), () => act(() => call('jobs.stop', { id }))))
      : !rows.length ? h('p', { class: 'sub' }, t('set.sort_same')) : h('div', { class: 'gridbox' }, h('table', { class: 'grid' }, h('thead', {}, h('tr', {}, h('th', {}, h('input', { type: 'checkbox', checked: on.size === rows.length, 'aria-label': t('common.all'), onchange: (e) => { on = new Set(e.target.checked ? rows.map((r) => r.contract) : []); draw() } })), h('th', {}, t('base.field.name')), h('th', {}, t('set.sort_now')), h('th', {}, t('set.sort_new')))),
        h('tbody', {}, rows.map((r) => h('tr', { 'data-id': r.contract }, h('td', {}, h('input', { type: 'checkbox', checked: on.has(r.contract), 'aria-label': r.name, onchange: (e) => { on[e.target.checked ? 'add' : 'delete'](r.contract); draw() } })), h('td', {}, h('span', { style: 'display:block;max-width:240px' }, clip(r.name))), h('td', { class: 'none' }, r.now_name), h('td', { class: 'strong' }, r.to_name)))))))
  }
  const start = async () => {
    rows = null; bad = ''; step = null; draw()
    try { id = (await call('sort.start', { what })).job; rows = (await job(id, (j) => { step = j; draw() })).result.rows; on = new Set(rows.map((r) => r.contract)) } catch (e) { bad = errorText(e) }
    draw()
  }
  start()
}

function setFields() {
  const mine = S.fields.filter((f) => !f.basic), basic = S.fields.filter((f) => f.basic)
  const group = (title, list) => list.length > 0 && h('section', { class: 'card setcard' }, h('h3', {}, title), list.map((f, i) => fieldLine(f, list, i)))
  return [h('div', { class: 'row' }, h('p', { class: 'sub gap' }, t('set.fields_text')), btn(t('set.field_add'), () => { const w = drawer(t('set.field_add'), (close) => fieldForm({ contract: null, done: () => { close(); reread() } })) }, 'main', { id: 'set-field-add', icon: 'plus', disabled: mine.length >= 100 })),
    group(t('set.scope_all'), mine.filter((f) => f.scope === 'all')),
    S.folders.map((x) => group(x.name, mine.filter((f) => f.scope === 'folder' && f.scope_id === x.id))), S.types.map((x) => group(x.name, mine.filter((f) => f.scope === 'type' && f.scope_id === x.id))),
    !mine.length && h('p', { class: 'sum' }, t('set.fields_none')),
    h('section', { class: 'card setcard' }, h('h3', {}, t('set.basic')), basic.map((f) => setLine(KIND_ICON[f.kind], f.name, t('set.kind_' + f.kind))))]
}
function fieldLine(f, list, i) {
  const swap = (by) => { const a = list.map((x) => x.key); [a[i], a[i + by]] = [a[i + by], a[i]]; run(() => call('fields.order', { keys: a })) }
  return setLine(KIND_ICON[f.kind], f.name, [t('set.kind_' + f.kind), t('set.by_' + f.by)].join(' · '), icoBtn('more', t('set.more', { name: f.name }), (e) => menu(e.currentTarget, [
    { icon: 'pen', text: t('common.edit'), run: () => editField(f) }, f.by === 'ai' && { icon: 'spark', text: t('set.field_fill'), run: () => fillField(f) },
    { icon: 'up', text: t('common.up'), off: i === 0, run: () => swap(-1) }, { icon: 'in', text: t('common.down'), off: i === list.length - 1, run: () => swap(1) },
    { icon: 'trash', text: t('common.delete'), danger: true, run: () => dropField(f) }], { right: true }), 's'), { 'data-field-key': f.key, 'data-id': f.key })
}
/** Name, words for the AI and choices. The detail page uses it too. */
function editField(f) {
  const v = { name: f.name, about: f.about, options: f.options.map((o) => ({ old: o, name: o })) }, start = JSON.stringify(v)
  const save = async () => {
    const gone = f.options.filter((o) => !v.options.some((x) => x.old === o))
    if (!v.name.trim()) return say(t('error.name_empty'), { error: true })
    if (gone.length) { const { used } = (await act(() => call('fields.set', { key: f.key, name: v.name.trim(), about: v.about, options: v.options, look: true }))) ?? {}; if (used == null) return; if (used > 0 && !(await confirmAsk(t('set.option_gone', { n: used }), t('common.no_undo'), t('common.save'), true))) return }
    if (!(await act(() => call('fields.set', { key: f.key, name: v.name.trim(), about: v.about, options: v.options.filter((o) => o.name.trim()) })))) return
    await panel.close(); say(t('common.saved')); reread()
  }
  const panel = drawer(t('set.field_edit'), (_, redraw) => [field(t('common.name'), h('input', { value: v.name, maxlength: 40, autofocus: true, oninput: (e) => { v.name = e.target.value } })), h('p', { class: 'tiny' }, t('set.field_fixed', { kind: t('set.kind_' + f.kind), by: t('set.by_' + f.by) })),
    f.by === 'ai' && field(t('set.field_about'), h('textarea', { rows: 4, value: v.about, maxlength: 1000, oninput: (e) => { v.about = e.target.value } })),
    f.kind === 'choice' && h('div', { class: 'field' }, h('span', { class: 'lab' }, t('set.options')), v.options.map((o, i) => h('div', { class: 'row', style: 'flex-wrap:nowrap' }, h('input', { value: o.name, maxlength: 80, 'aria-label': t('set.option_n', { n: i + 1 }), oninput: (e) => { o.name = e.target.value } }), icoBtn('x', t('common.delete'), () => { v.options.splice(i, 1); redraw() }, 's', { disabled: v.options.length < 2 }))), v.options.length < 50 && link('+ ' + t('set.option_add'), () => { v.options.push({ old: null, name: '' }); redraw() }))],
    { footer: (close) => [btn(t('common.cancel'), () => close(false)), btn(t('common.save'), save, 'main')], before: async () => JSON.stringify(v) === start || confirmAsk(t('common.leave'), t('common.leave_text'), t('common.leave_ok'), true) })
}
async function dropField(f) {
  const used = (await act(() => call('contracts.list', { state: 'ok', filter: { all: true, items: [{ key: f.key, op: 'empty' }] }, sort: [], page: 1, size: 1 })))?.total ?? 0
  const has = Math.max(0, S.folders.reduce((n, x) => n + x.count, 0) - used)
  if (await confirmAsk(t('set.field_delete', { name: f.name }), [has > 0 && t('set.field_delete_text', { n: has }), t('common.no_undo')].filter(Boolean).join(' '), t('common.delete'), true)) await run(() => call('fields.delete', { key: f.key }))
}
/** Fills one field in every contract it belongs to, behind the screen. */
async function fillField(f) {
  if (!(await confirmAsk(t('set.fill_ask', { name: f.name }), t('set.fill_text'), t('set.fill_go')))) return
  const out = await act(() => call('fields.fill', { key: f.key }))
  if (!out) return
  say(t('set.filling'), { ms: 6000 })
  const done = await act(() => job(out.job))
  if (done) { say(t('set.filled', { n: done.result.done }) + (done.result.skipped ? ' ' + t('set.fill_skipped', { n: done.result.skipped }) : '')); reread() }
}

const setGeneral = (d) => [h('section', { class: 'card panel setgen' },
  field(t('set.currency'), select(d.currency, d.currencies.map((c) => [c, currencyName(c)]), (v) => run(() => call('settings.set', { currency: v })), { id: 'set-currency' }), { hint: t('set.currency_text') }),
  field(t('set.country'), select(d.country, [['', t('set.country_none')], ...d.countries.map((c) => [c.code, c.name])], (v) => run(() => call('settings.set', { country: v })), { id: 'set-country' }), { hint: t('set.country_text') })),
  h('section', { class: 'card panel' }, h('header', {}, h('h3', {}, t('set.sample'))), h('div', { class: 'row' }, h('p', { class: 'sub gap' }, d.sample ? t('set.sample_on', { n: d.sample }) : t('set.sample_off')),
    d.sample ? btn(t('set.sample_clear'), async () => { if (await confirmAsk(t('set.sample_clear'), t('set.sample_clear_text'), t('common.delete'), true)) { await run(() => call('sample.clear')); say(t('common.deleted')) } }, 'danger', { id: 'sample-clear' }) : btn(t('set.sample_load'), async () => { if (await act(() => call('sample.load'))) go('home') }, '', { id: 'sample-load' })))]
const currencyName = (c) => { try { return `${new Intl.DisplayNames([lang], { type: 'currency' }).of(c)} (${c})` } catch { return c } }
