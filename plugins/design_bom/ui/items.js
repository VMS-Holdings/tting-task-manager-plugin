// The list of items, the window that makes one, and the window that finds one.
const LIST = { q: '', kind: '', status: '', changed: false, sort: 'number', desc: false, limit: 300 }
const KINDS = ['product', 'assembly', 'part', 'doc']
const STATUSES = ['design', 'proto', 'prod', 'old']
const CATEGORIES = ['product', 'assembly', 'made', 'bought', 'electric', 'fastener', 'raw', 'other', 'doc']
const UNITS = ['ea', 'm', 'kg', 'l', 'm2', 'set']
const holds = (x) => x.kind === 'product' || x.kind === 'assembly'
/** `{ key, vars }` of the server as the reason a button is off. */
const whyOf = (c) => c ? problem(new Error(`error.${c.key}|${JSON.stringify(c.vars ?? {})}`)) : null
const goodAmount = (s) => /^\d{1,6}(\.\d{1,4})?$/.test(decimal(s) ?? '')
const labelsOf = (s) => [...new Set(s.split(/[,，、]/).map((x) => x.trim()).filter(Boolean))]

const listSlow = later(() => refresh())
function setList(change) { Object.assign(LIST, { limit: 300 }, change); refresh() }

screen('items', {
  nav: 'items',
  load: () => call('items.list', { ...LIST, kind: LIST.kind || null, status: LIST.status || null, offset: 0 }),
  draw({ total, rows }) {
    const cut = LIST.q || LIST.kind || LIST.status || LIST.changed
    const head = (key, text, cls = '') => h('th', { class: cls, 'aria-sort': LIST.sort === key ? (LIST.desc ? 'descending' : 'ascending') : null },
      h('button', { type: 'button', class: 'sort', onclick: () => setList({ sort: key, desc: LIST.sort === key && !LIST.desc }) }, text, LIST.sort === key && h('span', { 'aria-hidden': 'true' }, LIST.desc ? '↓' : '↑')))
    const nothing = !cut && !total
    put('main', h('div', { class: 'page' },
      h('div', { class: 'head' }, h('h1', {}, t('nav.items')), h('span', { class: 'gap' }), btn(t('items.import'), () => openSheet({}), { icon: 'up', id: 'bom-import' }), btn(t('items.new'), () => newItem(), { cls: 'main', icon: 'plus', id: 'new-item' })),
      nothing ? h('div', { class: 'box' }, empty(t('items.none'), t('items.none_body'), btn(t('sample.load'), loadSample, { id: 'sample-load' }))) : [
        h('div', { class: 'tools' }, searchBox(t('items.find'), LIST.q, (q) => { LIST.q = q; LIST.limit = 300; listSlow() }, { id: 'items-find' }),
          pick(t('items.kind'), LIST.kind, [['', t('items.all_kinds')], ...KINDS.map((k) => [k, t(`kind.${k}`)])], (kind) => setList({ kind }), { id: 'items-kind' }),
          pick(t('field.status'), LIST.status, [['', t('items.all_status')], ...STATUSES.map((s) => [s, t(`status.${s}`)])], (status) => setList({ status }), { id: 'items-status' }),
          check(t('items.changed'), LIST.changed, (changed) => setList({ changed }), { id: 'items-changed' }),
          h('span', { class: 'gap' }), h('span', { class: 'dim small', role: 'status' }, t('common.count', { n: total }))),
        h('div', { class: 'box scroll', id: 'items-table' }, rows.length ? h('table', {},
          h('thead', {}, h('tr', {}, h('th', { class: 'pic' }, h('span', { class: 'sr' }, t('field.photo'))), head('number', t('field.number')), head('name', t('field.name')), h('th', { class: 'far' }, t('field.category')), head('rev', t('field.rev')), head('status', t('field.status')), h('th', {}, t('items.now')), head('updated', t('field.updated'), 'far'))),
          h('tbody', {}, rows.map(itemRow))) : empty(t('common.search_none'), null, btn(t('common.clear_filters'), () => setList({ q: '', kind: '', status: '', changed: false })))),
        rows.length < total && h('div', { class: 'acts' }, btn(t('common.more'), () => setList({ limit: LIST.limit + 300 })))]))
  },
})
function nowUse(w) {
  if (!w || w.kind === 'none') return h('span', { class: 'dim' }, '-')
  const from = w.next && (w.next.start ? day(w.next.start) : w.next.lot != null ? lotName(w.next.lot) : null)
  const next = from && h('span', { class: 'dim small' }, t('home.from', { from, rev: revText(w.next.rev) }))
  return w.kind === 'soon' ? next : [h('b', {}, revText(w.rev)), next && [' ', next]]
}
const itemRow = (b) => h('tr', { class: 'go', 'data-id': b.id, onclick: () => go('item', { id: b.id }) },
  h('td', { class: 'pic' }, thumb(b)), h('td', {}, itemLink(b)), h('td', { class: 'wide named', title: b.name }, b.name, ' ', example(b.sample)), h('td', { class: 'dim far' }, t(`category.${b.category}`)),
  h('td', {}, versionOf(b)), h('td', {}, status(b.status)), h('td', {}, nowUse(b.when)), h('td', { class: 'dim num far' }, dayOf(b.updated) === S.today ? t('common.today') : day(dayOf(b.updated))))

// ---------- a new item ----------
/** A name field that also offers what the stock keeps. onpick(row) takes one. */
function stockName({ value, oninput, onpick, ...extra }) {
  const box = h('div', { class: 'offers', hidden: true })
  let n = 0
  const ask = later(async (q) => {
    const mine = ++n
    const rows = q.trim().length < 2 ? [] : await call('ask.stock', { q }).then((r) => r.rows.slice(0, 5), () => [])
    if (mine !== n || !box.isConnected) return
    box.hidden = !rows.length
    box.replaceChildren(h('p', { class: 'dim small' }, t('items.stock')), ...rows.map((r) => h('button', { type: 'button', onclick: () => { n++; box.hidden = true; onpick(r) } },
      h('span', { class: 'cut' }, r.name), h('span', { class: 'dim small cut' }, [r.detail, r.sku].filter(Boolean).join(' · ')), r.taken && h('span', { class: 'pill' }, t('items.taken', { number: r.taken.number })))))
  }, 300)
  return h('div', { class: 'stock' }, h('input', { type: 'text', value, maxlength: 120, autocomplete: 'off', oninput: (e) => { oninput(e.target.value); ask(e.target.value) }, ...extra }), box)
}
const field = (text, control, { why, cls = '' } = {}) => h('div', { class: `field ${cls}` }, h('span', { class: 'field-name' }, text), control, why && h('span', { class: 'small red-text' }, why))

/** done(id): what to do instead of opening the new item. */
function newItem({ name = '', category, done } = {}) {
  const N = { name, category: category ?? 'made', ext: '', descr: '', unit: 'ea', weight: '', labels: '', from: null, hint: '' }
  const first = JSON.stringify(N)
  const whys = () => [!N.name.trim() && t('error.name'), N.ext.trim().length > 25 && t('error.ext_long'), N.weight.trim() && !goodAmount(N.weight) && t('error.weight')].filter(Boolean)
  const text = (key, extra = {}) => h('input', { type: 'text', value: N[key], 'aria-label': t(`field.${key}`), id: `new-${key}`, oninput: (e) => { N[key] = e.target.value; foot() }, ...extra })
  const foot = () => byId('new-save')?.replaceWith(save())
  const save = () => btn(t('items.make'), make, { cls: 'main', why: whys(), id: 'new-save' })
  async function make() {
    const out = await act(() => call('items.save', { name: N.name.trim(), category: N.category, ext: N.ext.trim(), descr: N.descr.trim(), unit: N.unit, weight: N.weight.trim() ? decimal(N.weight) : null, labels: labelsOf(N.labels), ...(N.from && { from: N.from }) }))
    if (!out) return
    box.close()
    say(t('items.made', { number: out.number }))
    done ? done(out.id) : go('item', { id: out.id })
  }
  const box = dialog(() => ({
    title: t('items.new'),
    body: h('form', { class: 'form', onsubmit: (e) => { e.preventDefault(); if (!whys().length) make() } },
      h('div', { class: 'tiles', role: 'group', 'aria-label': t('field.category') }, CATEGORIES.map((c) => h('button', { type: 'button', 'aria-pressed': N.category === c, id: `cat-${c}`, onclick: () => { N.category = c; box.draw() } }, picture(c, 34), h('span', {}, t(`category.${c}`))))),
      field(t('field.name'), stockName({ value: N.name, 'aria-label': t('field.name'), id: 'new-name', 'data-first': true, oninput: (v) => { N.name = v; foot() },
        onpick: (r) => { Object.assign(N, { name: r.name, ext: r.sku_note ? '' : r.sku ?? '', from: { plugin: 'inventory', id: r.id }, hint: r.sku_note ? t(`items.sku_${r.sku_note}`) : '' }); box.draw() } })),
      h('div', { class: 'two' }, field(t('field.ext'), text('ext'), { why: N.hint }), field(t('field.labels'), text('labels', { placeholder: t('items.labels_hint') }))),
      h('div', { class: 'two' }, field(t('field.unit'), pick(t('field.unit'), N.unit, UNITS.map((u) => [u, t(`unit.${u}`)]), (v) => { N.unit = v }, { id: 'new-unit' })), field(`${t('field.weight')} (kg)`, text('weight', { inputmode: 'decimal' }))),
      field(t('field.descr'), h('textarea', { rows: 2, 'aria-label': t('field.descr'), id: 'new-descr', oninput: (e) => { N.descr = e.target.value } }, N.descr)),
      h('button', { type: 'submit', hidden: true })),
    foot: [h('span', { class: 'dim small' }, t('items.number_auto')), h('span', { class: 'gap' }), btn(t('common.cancel'), () => box.shut()), save()],
  }), { sure: () => JSON.stringify(N) === first || confirmAsk(t('common.throw_title'), t('common.throw_body'), t('common.throw'), true) })
}

/** Finds one item. none: the words of the button that chooses nothing. */
function chooseItem({ title, q = '', kind = null, keep = () => true, none, done }) {
  let rows = null
  const list = h('div', { class: 'choices' })
  const read = async (words) => {
    try { rows = (await call('items.list', { q: words, kind, limit: 60 })).rows.filter(keep) } catch (e) { return sayError(e) }
    list.replaceChildren(...rows.map((r) => h('button', { type: 'button', 'data-id': r.id, onclick: () => { box.close(); done(r) } }, thumb(r), h('span', { class: 'num dim' }, r.number), h('span', { class: 'cut' }, r.name), h('span', { class: 'gap' }), status(r.status))), ...(rows.length ? [] : [h('p', { class: 'dim pad' }, t('common.search_none'))]))
  }
  const slow = later(read)
  const box = dialog((close) => ({ title, body: [searchBox(t('items.find'), q, slow, { id: 'choose-find', 'data-first': true }), list], foot: none && [btn(none, () => { close(); done(null) }), h('span', { class: 'gap' }), btn(t('common.cancel'), close)] }))
  read(q)
  return box
}
