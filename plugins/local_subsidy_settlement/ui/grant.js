// The letter of the grant: what was read from it stands beside the words it was read from, and only what is ticked goes in.
const GRANT_KEYS = ['name', 'region', 'org', 'year', 'start', 'end', 'national', 'f1', 'f2', 'f3']
function openGrant(file = null) {
  const p = P(), project = p?.id
  const G = { text: '', items: null, cats: [], lump: null, lumpTo: null, ai: null, busy: false, error: null, clash: null, turn: 0, rev: p?.rev, saved: p }
  const isMoney = (k) => /^f[123]$/.test(k)
  const label = (k) => (isMoney(k) ? `${fundName(k[1])} ${t('review.grant')}` : t(`project.${k}`))
  const none = (v) => v == null || v === '' || v === 0 || v === 'unknown'
  const shown = (k, v) => (none(v) ? '–' : isMoney(k) ? won(v) : k === 'national' ? t(`project.national_${v}`) : String(v))
  const paint = async () => { await TYPED.composing; d.draw() }

  // ---------- reading ----------
  async function read(F) {
    const mine = ++G.turn
    Object.assign(G, { busy: true, error: null, ai: null, items: null, cats: [], lump: null, lumpTo: null })
    paint()
    try {
      const r = await call('grant.read', { project, file: F, ai: false })
      if (mine !== G.turn || d.closed) return
      G.text = r.text
      d.dirty = true
      Object.assign(G, { items: {}, busy: false, ai: 'busy' })
      fill(r)
      paint()
    } catch (e) { if (mine === G.turn) { G.busy = false; G.error = errorText(e); paint() } return }
    try {
      const r = await call('grant.read', { project, file: { text: G.text }, ai: true })
      if (mine !== G.turn || G.ai !== 'busy' || d.closed) return
      G.ai = r.failed ? 'failed' : 'done'
      if (!r.failed) fill(r)
    } catch (e) { console.error(e); if (mine === G.turn) G.ai = 'failed' }
    if (!d.closed && mine === G.turn) paint()
  }
  /** What the person has touched stays as it is. A value that is there already is only replaced when the person ticks it. */
  function fill(r) {
    for (const f of r.fields) {
      if (none(f.value) || G.items[f.key]?.touched) continue
      G.items[f.key] = { key: f.key, value: f.value, quote: f.quote, now: f.now, scaled: f.scaled, on: none(f.now), touched: false }
    }
    const kept = G.cats.filter((c) => c.touched), names = new Set(kept.map((c) => c.name.trim().toLowerCase()))
    if (r.categories.length) G.cats = [...kept, ...r.categories.filter((c) => !names.has(c.name.trim().toLowerCase())).map((c) => ({ ...c, on: !c.now || sum(c.now) === 0, touched: false }))]
    if (r.lump && !G.lumpTouched) G.lump = r.lump
  }
  const picked = () => (G.items ? Object.values(G.items).filter((x) => x.on).length + G.cats.filter((c) => c.on).length + (G.lump && G.lumpTo ? 1 : 0) : 0)
  const count = () => { const at = byId('dialog-ok'); if (at?.dataset.ok) { at.textContent = t('grant.ok', { n: picked() }); at.disabled = !picked() } }
  const touch = (x) => { x.touched = true; d.dirty = true; count() }

  // ---------- drawing ----------
  const control = (x) => {
    const id = `read-${x.key}`, set = (v) => { x.value = v; if (!x.on) { x.on = true; byId(`use-${x.key}`).checked = true } touch(x) }
    if (isMoney(x.key)) return cash(x, 'value', set, { id, 'aria-label': label(x.key) })
    if (x.key === 'national') return select(['none', 'yes', 'unknown'].map((v) => [v, t(`project.national_${v}`)]), x.value, set, { id, 'aria-label': label(x.key) })
    const date = x.key === 'start' || x.key === 'end'
    return h('input', { id, type: date ? 'date' : 'text', value: String(x.value), maxlength: x.key === 'year' ? 4 : 120, inputmode: x.key === 'year' ? 'numeric' : null, 'aria-label': label(x.key), oninput: (e) => set(e.target.value) })
  }
  const use = (x, id, name) => h('input', { type: 'checkbox', id, checked: x.on, 'aria-label': `${name} ${t('grant.use')}`, onchange: (e) => { x.on = e.target.checked; touch(x) } })
  const quoted = (x, now) => h('p', { class: 'sub quoted' }, h('span', {}, t('grant.quote'), ' ', h('q', {}, x.quote)), x.scaled && h('span', { class: 'tag' }, t('grant.scaled')), now && h('span', { class: 'was' }, t('grant.now'), ' ', now))
  const found = () => {
    const items = GRANT_KEYS.map((k) => G.items[k]).filter(Boolean)
    if (!items.length && !G.cats.length && !G.lump) return h('p', { class: 'blank sub' }, G.ai === 'busy' ? working(t('grant.reading')) : t('grant.nothing'))
    return [
      items.length > 0 && h('div', { class: 'tbl readings' }, items.map((x) => h('div', { 'data-id': x.key }, use(x, `use-${x.key}`, label(x.key)), h('label', { for: `use-${x.key}` }, label(x.key)), control(x), quoted(x, p && shown(x.key, x.now))))),
      G.lump && h('div', { class: 'alert' }, h('div', { class: 'field' }, h('label', { for: 'lump' }, t('grant.lump', { amount: won(G.lump.amount) })),
        select([['', t('act.choose')], ['1', fundName(1)], ['2', fundName(2)]], G.lumpTo ?? '', (v) => { G.lumpTo = v ? Number(v) : null; G.lumpTouched = true; d.dirty = true; count() }, { id: 'lump' }), quoted(G.lump))),
      G.cats.length > 0 && h('div', {}, h('h3', {}, t('project.categories'), h('span', { class: 'sub' }, ' ', t('word.unit'))), h('div', { class: 'tbl readings' }, G.cats.map((c, i) => h('div', { 'data-id': `cat-${i}`, class: 'cat' }, use(c, `use-cat-${i}`, c.name), h('label', { for: `use-cat-${i}` }, c.name),
        h('span', { class: 'shares' }, FUNDS.filter((n) => c.budget[n - 1]).map((n) => h('span', { class: 'share' }, fund(n), ' ', won(c.budget[n - 1])))), quoted(c, c.now && FUNDS.map((n) => won(c.now[n - 1])).join(' / ')))))),
    ]
  }

  // ---------- putting it in ----------
  function gather() {
    const fields = {}, grant = [...(G.saved?.grant ?? [0, 0, 0])]
    let granted = false
    for (const x of Object.values(G.items).filter((y) => y.on)) {
      if (isMoney(x.key)) { grant[x.key[1] - 1] = x.value ?? 0; granted = true } else fields[x.key] = x.key === 'year' && /^\d+$/.test(String(x.value).trim()) ? Number(x.value) : typeof x.value === 'string' ? x.value.trim() : x.value
    }
    if (G.lump && G.lumpTo) { grant[G.lumpTo - 1] = G.lump.amount; granted = true }
    if (granted) fields.grant = grant
    const take = G.cats.filter((c) => c.on)
    if (!take.length) return { fields }
    const categories = (G.saved?.categories ?? []).map((c) => ({ id: c.id, rev: c.rev, name: c.name, budget: [...c.budget] }))
    for (const c of take) {
      const old = categories.find((x) => x.name.trim().toLowerCase() === c.name.trim().toLowerCase())
      if (old) old.budget = c.budget
      else categories.push({ name: c.name, budget: c.budget })
    }
    return { fields, categories }
  }
  async function save() {
    if (Object.values(G.items).some((x) => x.on && Number.isNaN(x.value))) { G.error = t('error.amount'); return d.draw() }
    const { fields, categories } = gather()
    let other = false
    G.error = null
    const r = await change('project.save', { id: project, rev: G.rev, fields, categories }, { conflict: () => { other = true }, refused: (f) => { G.error = refusedText(f) } })
    if (r) {
      d.shut()
      if (project) { const mine = PJ.drafts.get(project); if (mine && isDirty(mine)) { rebaseProject(mine, P()); repaint() } else await moveTo('project') } else { await pickProject(r.id); await moveTo('project') }
      return say(t('grant.done'))
    }
    if (other && P()?.id === project) {
      const was = G.saved, now = P()
      G.saved = now
      G.rev = now.rev
      const rows = Object.values(G.items).filter((x) => x.on).map((x) => { const get = (q) => (isMoney(x.key) ? q.grant[x.key[1] - 1] : q[x.key]); return same(get(was), get(now)) ? null : [label(x.key), shown(x.key, get(now)), shown(x.key, x.value)] }).filter(Boolean)
      if (categories && !same(categoriesOf(was), categoriesOf(now))) rows.push([t('project.categories'), showCats(now.categories), showCats(gather().categories)])
      if (!rows.length) return save()
      G.clash = rows
    }
    d.draw()
  }

  const d = openMine({
    title: t('grant.title'), width: 880,
    files: (items) => read(items[0]),
    draw: () => ({
      body: [
        G.clash && clash(G.clash, () => { G.clash = null; save() }, () => { G.clash = null; for (const x of Object.values(G.items)) { x.now = isMoney(x.key) ? G.saved.grant[x.key[1] - 1] : G.saved[x.key]; x.on = none(x.now) } d.draw() }),
        h('div', { class: 'halves letter' },
          h('div', { class: 'half' }, source(G, { title: t('grant.file'), note: t('grant.file_note'), accept: '.txt,.xlsx,.xls,.csv', onfile: read, rows: 14, ontext: () => { d.dirty = !!G.text.trim(); byId('grant-read').disabled = !G.text.trim() } }),
            h('div', { class: 'under' }, h('span', { class: 'sub' }, t('grant.ai_note')), h('span', { class: 'gap' }), btn(G.busy ? working(t('import.reading')) : t('grant.read'), () => read({ text: G.text }), G.items ? '' : 'main', { id: 'grant-read', disabled: G.busy || !G.text.trim() }))),
          h('div', { class: 'half' }, h('header', {}, h('h3', {}, t('grant.found')), h('span', { class: 'gap' }), h('span', { class: 'sub', role: 'status' }, G.ai === 'busy' && working(t('grant.reading'))), G.ai === 'busy' && btn(t('act.stop'), () => { G.ai = null; d.draw() }, 'small quiet')),
            G.ai === 'failed' && alertBox(t('grant.failed')),
            G.items ? found() : h('p', { class: 'blank sub' }, G.busy ? working(t('import.reading')) : t('grant.file')))),
        G.error && h('p', { class: 'bad', role: 'alert' }, G.error),
      ],
      foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.close()), btn(t('grant.ok', { n: picked() }), save, 'main', { id: 'dialog-ok', disabled: !picked(), 'data-ok': '1' })],
    }),
  })
  if (file) read(file)
}
