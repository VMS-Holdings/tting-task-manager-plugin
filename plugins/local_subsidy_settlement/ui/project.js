// The project itself: what it is, what was granted, the budget of each category. What is not saved yet stays in a draft while
// the person looks at other tabs.
const FIELDS = ['name', 'region', 'year', 'start', 'end', 'org', 'national', 'contract', 'escrow', 'grant']
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b)
const PJ = { drafts: new Map(), clash: null, error: null, saving: false, next: 0 }

const fieldsOf = (p) => ({ name: p.name, region: p.region, year: p.year ?? null, start: p.start ?? '', end: p.end ?? '', org: p.org, national: p.national, contract: p.contract, escrow: p.escrow, grant: [...p.grant] })
const categoriesOf = (p) => p.categories.map((c) => ({ uid: `c${c.id}`, id: c.id, rev: c.rev, name: c.name, budget: [...c.budget] }))
const plainCategories = (list) => list.map(({ id, name, budget }) => ({ id: id ?? null, name: name.trim(), budget: budget.map((n) => n ?? 0) }))
const freshDraft = (p) => ({ id: p.id, rev: p.rev, base: fieldsOf(p), baseCats: categoriesOf(p), f: fieldsOf(p), cats: categoriesOf(p) })
const changedFields = (d) => FIELDS.filter((k) => !same(plainField(k, d.f[k]), plainField(k, d.base[k])))
const plainField = (k, v) => (k === 'grant' ? v.map((n) => n ?? 0) : typeof v === 'string' ? v.trim() : v)
const changedCats = (d) => !same(plainCategories(d.cats), plainCategories(d.baseCats))
const isDirty = (d) => changedFields(d).length > 0 || changedCats(d)

/** Whether someone else changed the same things: then the person is asked when saving. */
function touchedByBoth(d, p) {
  const now = fieldsOf(p)
  return changedFields(d).some((k) => !same(plainField(k, now[k]), plainField(k, d.base[k]))) || (changedCats(d) && !same(plainCategories(categoriesOf(p)), plainCategories(d.baseCats)))
}
/** The draft of the open project. One that nobody has touched follows what is saved. */
function projectDraft() {
  const p = P()
  let d = PJ.drafts.get(p.id)
  if (!d || !isDirty(d)) { const old = d; PJ.drafts.set(p.id, d = freshDraft(p)); if (old && old.rev !== d.rev) PJ.error = null }
  else if (!PJ.clash && !same([d.rev, d.base, d.baseCats], [p.rev, fieldsOf(p), categoriesOf(p)]) && !touchedByBoth(d, p)) d = rebaseProject(d, p)
  return d
}
/** Puts the person's changes on top of what is saved now. */
function rebaseProject(d, p) {
  const mine = Object.fromEntries(changedFields(d).map((k) => [k, d.f[k]])), cats = changedCats(d) ? d.cats : null, had = new Set(d.baseCats.map((c) => c.id))
  const now = freshDraft(p)
  Object.assign(now.f, mine)
  if (cats) {
    const saved = new Map(now.baseCats.map((c) => [c.id, c]))
    now.cats = [...cats.map((c) => (saved.has(c.id) ? { ...c, rev: saved.get(c.id).rev } : { ...c, id: undefined, rev: undefined })),
      // Added by someone else meanwhile: leaving it out would delete it.
      ...now.baseCats.filter((c) => !had.has(c.id))]
  }
  PJ.drafts.set(p.id, now)
  return now
}

SCREENS.project = {
  async load() {},
  go(to) { PJ.want = to.section ?? null },
  draw() {
    const p = P(), d = projectDraft()
    if (PJ.want) { showSection(`sec-${PJ.want}`); PJ.want = null }
    return h('div', { class: 'screen', id: 'view-project' }, h('div', { class: 'stem' },
      PJ.clash?.id === p.id && clash(PJ.clash.rows, () => { PJ.clash = null; rebaseProject(d, P()); saveProject() }, () => { PJ.clash = null; PJ.drafts.delete(p.id); repaint() }),
      h('section', { class: 'sec', id: 'sec-basic', 'aria-label': t('project.basic') },
        h('header', {}, h('h2', {}, t('project.title')), h('span', { class: 'gap' }), btn(t('start.grant'), () => openGrant(), '', { id: 'read-grant' })),
        basicFields(d.f, 'p-', touched, { year: true, org: true, error: PJ.error })),
      h('section', { class: 'sec', id: 'sec-grant', 'aria-label': t('project.grants') }, h('header', {}, h('h3', {}, t('project.grants')), h('span', { class: 'sub' }, t('word.unit'))), grantTable(d, p)),
      h('section', { class: 'sec', id: 'sec-categories', 'aria-label': t('project.categories') }, h('header', {}, h('h3', {}, t('project.categories')), h('span', { class: 'sub' }, t('word.unit'))), categoryTable(d)),
      h('div', { class: 'away' }, p.sample ? btn(t('top.sample_clear'), clearSample, 'danger') : btn([svg('trash', 14), t('project.delete')], deleteProject, 'danger', { id: 'delete-project' }))),
    h('div', { class: 'savebar', id: 'savebar', hidden: !isDirty(d) }, h('div', {}, h('span', { class: 'bad', id: 'save-error', role: 'alert' }, PJ.error?.text), h('span', { class: 'gap' }),
      btn(t('act.cancel'), () => { PJ.drafts.delete(p.id); PJ.error = null; PJ.clash = null; repaint() }), btn(PJ.saving ? working(t('act.saving')) : t('project.save'), saveProject, 'main', { id: 'save-project', disabled: PJ.saving }))))
  },
}
function touched() {
  const d = PJ.drafts.get(U.project)
  if (!d) return
  byId('savebar').hidden = !isDirty(d)
  recount(d)
}

// ---------- the fields, also of the window for a new one ----------
function basicFields(f, pre, changed, { year = false, org = false, error = null } = {}) {
  const id = (k) => pre + k
  const err = (k) => (error?.field === k ? error.text : null)
  const input = (k, extra = {}) => h('input', { id: id(k), value: f[k] ?? '', autocomplete: 'off', maxlength: 120, ...extra, 'aria-invalid': !!err(k), oninput: (e) => { f[k] = e.target.value; extra.oninput?.(e); changed() } })
  const pick = (k, options, value = f[k], set = (v) => { f[k] = v }) => select(options, value, (v) => { set(v); changed() }, { id: id(k) })
  return h('div', { class: 'basics' },
    h('div', { class: 'full' }, field(t('project.name'), input('name', { class: f.name ? null : 'need', oninput: (e) => e.target.classList.toggle('need', !e.target.value.trim()) }), { need: true, error: err('name') })),
    field(t('project.region'), input('region')),
    org && field(t('project.org'), input('org')),
    year && field(t('project.year'), input('year', { inputmode: 'numeric', maxlength: 4, value: f.year == null ? '' : String(f.year), oninput: (e) => { const n = e.target.value.trim(); f.year = n === '' ? null : /^\d+$/.test(n) ? Number(n) : n } }), { error: err('year') }),
    h('div', { class: 'two' }, field(t('project.start'), input('start', { type: 'date', max: '9999-12-31' }), { error: err('start') }), field(t('project.end'), input('end', { type: 'date', max: '9999-12-31' }), { error: err('end') ?? err('period') })),
    field(t('project.national'), pick('national', ['none', 'yes', 'unknown'].map((v) => [v, t(`project.national_${v}`)]))),
    field(t('project.contract'), pick('contract', ['subsidy', 'consign'].map((v) => [v, t(`project.contract_${v}`)]))),
    h('div', { class: 'full' }, field(t('project.escrow'), pick('escrow', [['no', t('project.escrow_no')], ['yes', t('project.escrow_yes')]], f.escrow ? 'yes' : 'no', (v) => { f.escrow = v === 'yes' }), { error: err('escrow') })))
}
function grantTable(d, p) {
  return h('div', { class: 'tbl wide' }, h('table', { class: 'grants' },
    h('thead', {}, h('tr', {}, th(t('fund.label'), false), th(t('review.grant')), th(t('review.grant_ratio')), h('th', { scope: 'col', class: 'num' }, t('account.label')))),
    h('tbody', {}, FUNDS.map((n) => h('tr', {}, h('th', { scope: 'row' }, fund(n)),
      h('td', { class: 'in-cell' }, cash(d.f.grant, n - 1, touched, { id: `g${n}`, 'aria-label': `${fundName(n)} ${t('review.grant')}` })),
      h('td', { class: 'num', id: `grant-ratio-${n}` }),
      n !== 2 && h('td', { class: 'num sub', rowspan: n === 1 ? 2 : null }, t('project.bank_in', { amount: won(n === 1 ? p.in_grant : p.in_own) })))),
    h('tr', { class: 'sum' }, h('th', { scope: 'row' }, t('word.sum')), h('td', { class: 'num', id: 'grant-sum' }), h('td', {}), h('td', {})))))
}
function categoryTable(d) {
  const add = () => { const uid = `n${++PJ.next}`; d.cats.push({ uid, name: '', budget: [null, null, null] }); repaint().then(() => { touched(); byId(`cat-${uid}`)?.focus() }) }
  const move = (i, by) => { const [c] = d.cats.splice(i, 1); d.cats.splice(i + by, 0, c); repaint() }
  const more = btn([svg('plus', 14), t('project.add_category')], add, '', { id: 'add-category' })
  setTimeout(() => { if (byId('grant-sum')) recount(d) })
  if (!d.cats.length) return h('div', { class: 'tbl blank' }, h('p', {}, t('project.category_empty')), more)
  return [h('div', { class: 'tbl wide' }, h('table', { class: 'budget' },
    h('thead', {}, h('tr', {}, th(t('project.category'), false), FUNDS.map((n) => th(fundName(n))), th(t('word.sum')), h('th', { scope: 'col', 'aria-label': t('act.move') }))),
    h('tbody', { id: 'budget-rows' }, d.cats.map((c, i) => h('tr', { 'data-id': c.uid },
      h('td', { class: 'in-cell name' }, h('input', { id: `cat-${c.uid}`, value: c.name, maxlength: 120, class: c.name ? null : 'need', 'aria-label': t('project.category_name'), oninput: (e) => { c.name = e.target.value; e.target.classList.toggle('need', !c.name.trim()); touched() } })),
      FUNDS.map((n) => h('td', { class: 'in-cell' }, cash(c.budget, n - 1, touched, { 'aria-label': `${c.name} ${fundName(n)}` }))),
      h('td', { class: 'num', id: `cat-sum-${c.uid}` }),
      h('td', { class: 'moves' }, h('div', {}, icoBtn('up', `${c.name} ${t('act.up')}`, () => move(i, -1), { disabled: i === 0 }), icoBtn('down', `${c.name} ${t('act.down')}`, () => move(i, 1), { disabled: i === d.cats.length - 1 }), icoBtn('trash', t('project.delete_category', { name: c.name }), () => dropCategory(d, c)))))),
    h('tr', { class: 'sum' }, h('th', { scope: 'row' }, t('word.sum')), FUNDS.map((n) => h('td', { class: 'num', id: `budget-sum-${n}` })), h('td', { class: 'num', id: 'budget-sum' }), h('td', {})),
    h('tr', { class: 'differ' }, h('th', { scope: 'row' }), FUNDS.map((n) => h('td', { class: 'num', id: `budget-differs-${n}` })), h('td', { class: 'num', id: 'budget-differs' }), h('td', {}))))), h('div', { class: 'below' }, more)]
}
/** The sums of what is being typed. Everything else is counted by the server. */
function recount(d) {
  const set = (id, v) => byId(id)?.replaceChildren(...[v].flat().filter((x) => x != null))
  const total = (list) => { const n = sum(list.map((x) => x ?? 0)); return Number.isNaN(n) ? null : n }
  const p = P(), kept = same(plainField('grant', d.f.grant), p.grant)
  FUNDS.forEach((n) => set(`grant-ratio-${n}`, pct(kept ? p.ratio?.[n - 1] : null)))
  set('grant-sum', won(total(d.f.grant)))
  d.cats.forEach((c) => set(`cat-sum-${c.uid}`, won(total(c.budget))))
  const differs = (have, want) => (have == null || want == null ? null : have === want ? h('span', { class: 'okt' }, svg('check', 12), t('project.same')) : h('span', { class: 'warnt' }, t('project.differs', { amount: won(have - want) })))
  FUNDS.forEach((n) => { const v = total(d.cats.map((c) => c.budget[n - 1])); set(`budget-sum-${n}`, won(v)); set(`budget-differs-${n}`, differs(v, total([d.f.grant[n - 1]]))) })
  const every = total(d.cats.flatMap((c) => c.budget))
  set('budget-sum', won(every))
  set('budget-differs', differs(every, total(d.f.grant)))
}

// ---------- saving ----------
const badMoney = (list) => list.some((n) => Number.isNaN(n))
const showField = (k, text) => {
  if (k === 'grant') return `${fundName(1)} ${won(text[0] ?? 0)} · ${fundName(2)} ${won(text[1] ?? 0)} · ${fundName(3)} ${won(text[2] ?? 0)}`
  if (k === 'national' || k === 'contract') return t(`project.${k}_${text}`)
  if (k === 'escrow') return t(text ? 'project.escrow_yes' : 'project.escrow_no')
  return text == null || text === '' ? '–' : String(text)
}
const showCats = (list) => (list.length ? list.map((c) => `${c.name} ${won(sum(c.budget))}`).join(', ') : '–')
async function saveProject() {
  const d = PJ.drafts.get(U.project)
  if (!d || PJ.saving) return
  const keys = changedFields(d), withCats = changedCats(d)
  PJ.error = !d.f.name.trim() ? { field: 'name', text: t('error.name') } : badMoney([...d.f.grant, ...d.cats.flatMap((c) => c.budget)]) ? { field: 'grant', text: t('error.amount') } : d.cats.some((c) => !c.name.trim()) ? { field: 'category', text: t('error.name') } : null
  if (PJ.error) return showError(d)
  const fields = Object.fromEntries(keys.map((k) => [k, plainField(k, d.f[k])]))
  for (const k of ['start', 'end']) if (fields[k] === '') fields[k] = null
  let other = false
  PJ.saving = true
  repaint()
  const r = await change('project.save', { id: d.id, rev: d.rev, fields, categories: withCats ? d.cats.map((c) => ({ id: c.id, rev: c.rev, name: c.name.trim(), budget: c.budget.map((n) => n ?? 0) })) : undefined },
    { conflict: () => { other = true }, refused: (f) => { PJ.error = { field: f.key === 'error.same_name' ? 'same_name' : f.field ?? f.key.replace('error.', ''), text: refusedText(f) } } })
  PJ.saving = false
  if (r) {
    PJ.drafts.delete(d.id)
    PJ.error = null
    say(t('project.saved'))
  } else if (other && P()?.id === d.id) {
    const now = P(), f = fieldsOf(now), cats = categoriesOf(now)
    const rows = keys.filter((k) => !same(plainField(k, f[k]), plainField(k, d.base[k])) && !same(plainField(k, f[k]), plainField(k, d.f[k]))).map((k) => [t(k === 'grant' ? 'project.grants' : `project.${k}`), showField(k, f[k]), showField(k, d.f[k])])
    if (withCats && !same(plainCategories(cats), plainCategories(d.baseCats))) rows.push([t('project.categories'), showCats(cats), showCats(d.cats)])
    if (rows.length) { PJ.clash = { id: d.id, rows }; byId('view-project')?.scrollTo(0, 0) } else { rebaseProject(d, now); return saveProject() }
  }
  await repaint()
  if (PJ.error) showError(d)
}
async function showError(d) {
  await repaint()
  const { field: k } = PJ.error
  const at = k === 'grant' || k === 'amount' ? [...document.querySelectorAll('#view-project input[aria-invalid=true]')][0] ?? byId('g1') : k === 'category' || k === 'same_name' ? byId(`cat-${d.cats.find((c, i) => !c.name.trim() || d.cats.some((o, j) => j < i && o.name.trim().toLowerCase() === c.name.trim().toLowerCase()))?.uid}`) : byId(`p-${k === 'period' ? 'end' : k}`)
  at?.focus()
}

async function dropCategory(d, c) {
  const take = () => { d.cats = d.cats.filter((x) => x.uid !== c.uid); repaint() }
  const saved = P().categories.find((x) => x.id === c.id)
  if (!saved) return take()
  const drop = async (move_to, on = {}) => {
    const r = await change('category.delete', { id: c.id, rev: saved.rev, move_to }, on)
    if (!r) return false
    // Gone on the server, so out of the draft and of what it is compared with. Undo brings it back into both.
    const mine = PJ.drafts.get(d.id) ?? d
    mine.cats = mine.cats.filter((x) => x.id !== c.id)
    mine.baseCats = mine.baseCats.filter((x) => x.id !== c.id)
    if (P()?.id === d.id) rebaseProject(mine, P())
    repaint()
    sayUndo(t('project.category_deleted'), r.undo)
    return true
  }
  if (!saved.n) return drop()
  const others = P().categories.filter((x) => x.id !== c.id)
  let to = null, error = null
  const w = openMine({
    title: t('project.delete_category', { name: saved.name }), width: 440,
    draw: () => ({
      body: [h('p', {}, t('project.move_note', { n: saved.n })), field(t('project.move_to'), select([['', t('side.choose_category')], ...others.map((x) => [x.id, x.name])], to ?? '', (v) => { to = v ? Number(v) : null; error = null; w.draw() }, { id: 'move-to' }), { error })],
      foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.close()), btn(t('act.delete'), async () => { if (!to) { error = t('error.no_category'); return w.draw() } if (await drop(to, { refused: (f) => { error = refusedText(f) } })) w.shut(); else w.draw() }, 'main', { id: 'dialog-ok' })],
    }),
  })
}
async function deleteProject() {
  const p = P()
  if (!await confirmAsk(t('project.delete_ask', { name: p.name }), t('project.delete_body', { lines: S.counts.lines, spendings: sum(p.categories.map((c) => c.n)) }), t('project.delete'), true)) return
  const tab = U.tab
  Object.assign(U, { project: null, tab: null })
  const r = await change('project.delete', { id: p.id })
  if (!r) { Object.assign(U, { project: p.id, tab }); return reloadAll() }
  PJ.drafts.delete(p.id)
  say(t('project.deleted'))
}

// ---------- a new one ----------
function newProject() {
  const f = { name: '', region: '', start: '', end: '', national: 'unknown', contract: 'subsidy', escrow: false, grant: [null, null, null] }
  // Over the project tab the same ids would stand twice, and the focus would go back to the wrong one.
  const pre = P() && U.tab === 'project' ? 'n-' : 'p-', g = pre === 'p-' ? 'g' : 'n-g'
  let error = null
  async function save() {
    error = !f.name.trim() ? { field: 'name', text: t('error.name') } : badMoney(f.grant) ? { field: 'grant', text: t('error.amount') } : null
    if (!error) {
      const r = await change('project.save', { fields: { ...f, name: f.name.trim(), start: f.start || null, end: f.end || null, grant: f.grant.map((n) => n ?? 0) } }, { refused: (x) => { error = { field: x.field ?? x.key.replace('error.', ''), text: refusedText(x) } } })
      if (r) { d.shut(); await pickProject(r.id); return say(t('project.created')) }
    }
    d.draw()
    if (error) byId(error.field === 'grant' ? `${g}1` : pre + (error.field === 'period' ? 'end' : error.field))?.focus()
  }
  const d = openMine({
    title: t('project.new_title'), width: 640,
    draw: () => ({
      body: [basicFields(f, pre, () => { d.dirty = true }, { error }),
        h('div', { class: 'three' }, FUNDS.map((n) => field(h('span', {}, fund(n)), cash(f.grant, n - 1, () => { d.dirty = true }, { id: `${g}${n}` })))),
        error && !['name', 'start', 'end', 'period', 'escrow'].includes(error.field) && h('p', { class: 'bad', role: 'alert' }, error.text)],
      foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.close()), btn(t('project.ok'), save, 'main', { id: 'dialog-ok' })],
    }),
  })
}
