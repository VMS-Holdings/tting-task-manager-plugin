// What happened to an item, and two to five versions side by side.
const KEPT_MAX = 5
const refOf = (id, r, newest) => r === newest ? { item: id } : { item: id, hist: r.id }
const diffText = (d) => d.old == null && d.new == null ? fieldName(d.field) : `${fieldName(d.field)} ${[d.old, d.new].map((v) => valueText(d.field, v)).join(' → ')}`
const histType = (r) => r.change ? link(r.change.number, () => openChange(r.change.id)) : t(`hist.${r.kind}`)

async function openHistory(anchor, item) {
  let rows
  try { rows = (await call('items.history', { id: item.id })).rows } catch (e) { return sayError(e) }
  const tops = rows.filter((r) => r.under == null || !rows.some((x) => x.id === r.under))
  const H = { on: new Set(rows.length ? [rows[0].id] : []), open: new Set() }
  const line = (r, child) => {
    const kids = child ? [] : rows.filter((x) => x.under === r.id)
    const on = H.on.has(r.id)
    const full = !on && H.on.size >= KEPT_MAX
    const what = r.memo || r.diffs.map(diffText).join(', ')
    return [h('tr', { 'data-id': r.id, class: on ? 'on' : null },
      h('td', { class: 'pic' }, h('input', { type: 'checkbox', checked: on, disabled: full, title: full ? t('hist.max') : null, 'aria-label': `${when(r.at)} ${revText(r.rev)}`, onchange: (e) => { e.target.checked ? H.on.add(r.id) : H.on.delete(r.id); draw() } })),
      h('td', {}, h('span', { class: 'level', style: child ? 'margin-left:14px' : null }, h('span', { class: 'fold' }, kids.length > 0 && h('button', { type: 'button', class: 'fold-button', 'aria-expanded': H.open.has(r.id), 'aria-label': t('hist.under', { n: kids.length }), title: t('hist.under', { n: kids.length }), onclick: () => { H.open.has(r.id) ? H.open.delete(r.id) : H.open.add(r.id); draw() } }, svg(H.open.has(r.id) ? 'down' : 'right', 13))), r.by === 'ai' ? h('span', { class: 'pill teal' }, svg('ai', 11), t('common.ai')) : who(r.by))),
      h('td', { class: 'num' }, link(when(r.at), () => r === rows[0] ? go('item', { id: item.id }) : go('item', { id: item.id, hist: r.id }), { title: t('hist.look') })), h('td', {}, histType(r)), h('td', {}, revision(r.rev, r.changed)), h('td', {}, status(r.status)), h('td', { class: 'wide named dim', title: what }, what || '-')),
    ...(H.open.has(r.id) ? kids.flatMap((k) => line(k, true)) : [])]
  }
  const compare = () => openCompare([...rows].reverse().filter((r) => H.on.has(r.id)).map((r) => refOf(item.id, r, rows[0])))
  const box = pop(byId('item-history') ?? anchor, (close) => [
    h('div', { class: 'head' }, h('h2', {}, t('item.history')), h('span', { class: 'dim small cut' }, t('hist.help')), h('span', { class: 'gap' }), btn(t('hist.compare'), compare, { cls: 'quiet small', icon: 'copy', why: H.on.size < 2 ? t('hist.two') : null, id: 'compare-run' }), icoBtn('x', t('common.close'), close)),
    h('div', { class: 'scroll' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', { class: 'pic' }, svg('copy', 13)), ['person', 'time', 'type', 'rev', 'status', 'what'].map((k) => h('th', {}, t(`hist.col_${k}`))))), h('tbody', {}, tops.flatMap((r) => line(r)))))], { cls: 'hist-pop' })
  const draw = () => drawAround(() => box.draw())
}

// ---------- side by side ----------
const openCompare = (refs) => go('compare', { refs })
const CMP = { tab: null, same: false, key: '' }
const PARTS = ['fields', 'docs', 'bom']
const differing = (rows) => rows.filter((r) => r.state !== 'same').length

screen('compare', {
  nav: 'items',
  async load({ refs }) {
    const data = await call('compare', { refs })
    const key = JSON.stringify(refs)
    if (CMP.key !== key) Object.assign(CMP, { key, same: false, tab: PARTS.reduce((a, b) => differing(data[b]) > differing(data[a]) ? b : a) })
    return data
  },
  draw(data, { refs }) {
    const { cols } = data
    const rows = data[CMP.tab]
    const two = cols.length === 2
    const shown = rows.filter((r) => CMP.same || r.state !== 'same')
    const count = (s) => rows.filter((r) => r.state === s).length
    const one = cols.every((c) => c.item.id === cols[0].item.id)
    const swap = (i, ref) => go('compare', { refs: refs.map((r, n) => n === i ? ref : r) }, { keepPlace: true })
    const title = (c) => `${one ? '' : `${c.item.number} `}${revText(c.rev)} · ${c.hist == null ? t(c.changed ? 'cmp.working' : 'docs.now') : day(dayOf(c.at))}`
    put('main', h('div', { class: 'page' }, h('div', { class: 'crumb' }, one ? [itemLink(cols[0].item), cols[0].item.name] : cols.map((c) => itemLink(c.item))),
      h('div', { class: 'head cmp-head' }, h('h1', {}, t('hist.compare')), cols.map((c, i) => [i > 0 && svg(two ? 'arrow' : 'right', 14), btn([title(c), svg('down', 12)], (e) => otherVersion(e.currentTarget, c, (ref) => swap(i, ref)), { cls: 'chip', 'aria-label': `${title(c)} ${t('cmp.change')}` })]),
        two && icoBtn('swap', t('cmp.swap'), () => go('compare', { refs: [...refs].reverse() }, { keepPlace: true }), { id: 'compare-swap' }), h('span', { class: 'gap' }), two && btn(t('cmp.ai'), () => wordsWindow(refs), { icon: 'ai', id: 'compare-ai' })),
      tabs(PARTS.map((key) => ({ id: `cmp-${key}`, key, text: t(`cmp.${key}`), n: differing(data[key]) })), CMP.tab, (key) => { CMP.tab = key; redraw() }),
      h('div', { class: 'tools' }, two ? [['added', 'green'], ['removed', 'red'], ['changed', 'amber']].map(([s, tone]) => h('span', { class: `pill fill ${count(s) ? tone : ''}` }, `${t(`cmp.${s}`)} ${comma(count(s))}`)) : h('span', { class: 'pill fill amber' }, `${t('cmp.differs')} ${comma(differing(rows))}`),
        h('span', { class: 'dim small' }, `${t('cmp.same')} ${comma(count('same'))}`), h('span', { class: 'gap' }), check(t('cmp.show_same'), CMP.same, (on) => { CMP.same = on; redraw() }, { id: 'compare-same' })),
      h('div', { class: 'box scroll', id: 'compare-table' }, shown.length ? h('table', { class: 'cmp', style: `min-width:${300 + cols.length * 200}px` }, h('colgroup', {}, h('col', { style: 'width:220px' }), cols.map(() => h('col', {})), h('col', { style: 'width:92px' })),
        h('thead', {}, h('tr', {}, h('th', {}, t(CMP.tab === 'fields' ? 'cmp.field' : 'field.name')), cols.map((c) => h('th', {}, title(c))), h('th', {}, t('field.status')))),
        h('tbody', {}, shown.map((r) => h('tr', { 'data-id': r.key }, h('td', { class: 'first' }, CMP.tab === 'fields' ? t(`field.${r.label}`) : r.label, r.sub && h('span', { class: 'dim small' }, ` ${r.sub}`)), r.values.map((v, i) => h('td', {}, cellOf(r, v, i, two))), h('td', {}, h('span', { class: `pill ${{ added: 'green', removed: 'red', changed: 'amber', differs: 'amber' }[r.state] ?? ''}` }, t(`cmp.${r.state}`))))))) :
        empty(t(rows.length ? 'cmp.nothing' : 'cmp.empty'), rows.length ? t('cmp.nothing_body') : null))))
  },
})
function cellOf(r, v, i, two) {
  if (!v) return h('span', { class: 'dim' }, '-')
  const text = (f) => ['refs', 'seq', 'note', 'qty', 'weight', 'file'].includes(f.field) ? f.field === 'qty' || f.field === 'weight' ? amount(f.text) : f.text || '-' : valueText(f.field, f.text)
  const elsewhere = (f) => r.values.some((o, n) => n !== i && (o?.find((x) => x.field === f.field)?.text ?? '') !== (f.text ?? ''))
  return h('span', { class: 'cmp-cell' }, v.map((f) => { const mark = r.state === 'same' ? '' : two ? r.state === 'added' ? 'now-is' : r.state === 'removed' ? 'was' : elsewhere(f) ? i ? 'now-is' : 'was' : '' : elsewhere(f) ? 'other' : ''
    return h('span', {}, CMP.tab !== 'fields' && h('span', { class: 'dim' }, `${t(`field.${f.field}`)} `), mark === 'was' ? h('del', { class: mark }, text(f)) : h('span', { class: mark }, text(f))) }))
}
async function otherVersion(anchor, col, set) {
  let rows
  try { rows = (await call('items.history', { id: col.item.id })).rows } catch (e) { return sayError(e) }
  menu(anchor, rows.slice(0, 40).map((r) => ({ text: `${revText(r.rev)} · ${when(r.at)} · ${r.change?.number ?? t(`hist.${r.kind}`)}`, icon: (r === rows[0] ? col.hist == null : col.hist === r.id) ? 'ok' : 'clock', run: () => set(refOf(col.item.id, r, rows[0])) })))
}
const TONGUES = [['ko', '한국어'], ['en', 'English'], ['ja', '日本語'], ['zh-Hans', '简体中文'], ['es', 'Español'], ['fr', 'Français'], ['pt-BR', 'Português']]
/** The differences in sentences, to copy. */
function wordsWindow(refs) {
  const W = { typed: false, lang: TONGUES.some(([k]) => k === lang) ? lang : 'en', text: '', by: null, job: null, bad: null }
  const write = () => {
    W.job?.stop()
    W.bad = null
    W.job = asking('ai.words', { kind: 'change', refs, lang: W.lang }, { over: () => { W.job = null }, done: (r) => { Object.assign(W, { text: r.text, by: r.by, typed: false }); box.draw() }, failed: (e) => { W.bad = problem(e); box.draw() } })
    box.draw()
  }
  const box = dialog((close) => ({ title: t('cmp.ai'), body: h('div', { class: 'form' }, h('div', { class: 'tools' }, h('span', { class: 'dim' }, t('cmp.lang')), pick(t('cmp.lang'), W.lang, TONGUES, (v) => { W.lang = v; write() }, { id: 'words-lang' }), h('span', { class: 'gap' }), btn(t('cmp.again'), write, { cls: 'quiet small', icon: 'ai' })),
    W.job?.live && waitingLine(t('cmp.writing'), () => { W.job.stop(); box.draw() }), W.bad && note('', 'warn', W.bad), W.by === 'rules' && !W.job && note('', 'warn', t('cmp.by_rules')),
    h('textarea', { rows: 9, id: 'words-text', 'aria-label': t('cmp.ai'), oninput: (e) => { W.text = e.target.value; W.typed = true } }, W.text)),
  foot: [h('span', { class: 'dim small' }, t('cmp.ai_note')), h('span', { class: 'gap' }), btn(t('common.close'), () => box.shut()), btn(t('common.copy'), () => { W.typed = false; copyText(W.text) }, { cls: 'main', icon: 'copy', why: W.text.trim() ? null : t('cmp.no_words'), id: 'words-copy' })] }), { closed: () => W.job?.stop(), sure: () => !W.typed || confirmAsk(t('common.throw_title'), t('common.throw_body'), t('common.throw'), true) })
  write()
}
