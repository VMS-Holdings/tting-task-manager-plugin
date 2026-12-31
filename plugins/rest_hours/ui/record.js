// The month on paper: one line a day, to look at, to save, and to sign by hand.
async function openRecord(crewId, month, onclosed) {
  let r = null, turn = 0, busy = null, at = BOOT.rev
  const layer = openModal({ id: 'record', wide: true, title: () => t('record.title'), body: [h('p', { class: 'hint' }, spin())], again: () => { if (r) draw() }, gone: () => !crewOf(crewId), live: () => { if (r && at !== BOOT.rev) return show(month) } }), drop = layer.drop
  layer.drop = () => { drop(); onclosed() }
  async function show(to) {
    const mine = ++turn, rev = BOOT.rev
    try {
      const got = await call('record', { crew_id: crewId, month: to })
      if (mine !== turn) return
      r = got
      at = rev
      month = to
      draw()
    } catch (e) { if (mine === turn) { sayError(e); if (!r) layer.drop() } }
  }
  /** Files go to the downloads folder one after another. */
  async function save(kind) {
    busy = kind
    draw()
    try {
      const out = await call('record.save', { crew_id: crewId, month, kind })
      for (const file of out.files) await saveFile(file)
      say(t('file.saved', { name: out.names.join(', ') }), { ms: 6000 })
    } catch (e) { sayError(e) } finally { busy = null; if (layers.includes(layer)) draw() }
  }
  const saveBtn = (kind) => btn([busy === kind ? spin() : svg('save', 14), t(`record.${kind}`)], () => save(kind), kind === 'html' ? 'accent' : '', { id: `record-${kind}`, disabled: !!busy })

  function facts() {
    const line = (key, value) => h('div', {}, h('dt', {}, t(`record.${key}`)), h('dd', {}, value || '-'))
    return h('dl', { class: 'paper-facts' }, line('ship', r.ship.name), line('imo', r.ship.imo), line('flag', r.ship.flag), line('seafarer', r.crew.name), line('rank', rankName(r.crew.rank)), line('watch', t(r.watch ? 'common.yes' : 'common.no')), line('month', monthName(month)),
      line('rule', r.rules.length > 1 ? r.rules.map((x) => t('record.rule_from', { date: dayShort(x.from), name: ruleName(x.rule) })).join(', ') : ruleName(r.rules[0]?.rule)))
  }
  /** Which of the two lowest rests is the one that broke the rule: the week only when its own limit did. */
  function marks(x) {
    if (!x.bad) return [false, false]
    const rule = r.rules.filter((y) => y.from <= x.date).at(-1)?.rule ?? r.rules[0]?.rule
    const under = (min, all, limit) => limit != null && (rule.basis === 'rest' ? min < limit : all - min > limit)
    const week = !!rule && under(x.min7, CELLS * 7, rule.week)
    return [!week || under(x.min24, CELLS, rule.day), week]
  }
  function row(x) {
    const [bad24, bad7] = marks(x)
    const least = (q, bad) => h('td', { class: `r num${bad ? ' broke' : ''}` }, x.off || q == null ? '' : `${total(q)}${bad ? '*' : ''}`)
    const words = [x.future && !x.off && t('record.planned'), x.off && t('sheet.c_off'), x.note, x.cause?.activity && t(`activity.${x.cause.activity}`), x.cause?.action && t(`action.${x.cause.action}`), x.cause?.remark].filter(Boolean).join(', ')
    return h('tr', { class: [x.off && 'off', x.future && 'future'].filter(Boolean).join(' '), 'data-day': x.date }, h('th', { scope: 'row', class: 'num' }, dayWeek(x.date)),
      h('td', { class: 'day-hours' }, h('div', { class: 'hours-box', role: 'img', 'aria-label': x.off ? t('sheet.c_off') : x.spans.map(spanText).join(', ') || t('common.rest') }, !x.off && [x.spans.map((s) => block('b-work', s)), (x.red ?? []).map((s) => block('b-red', s))], h('i', { class: 'hours-grid' }))),
      h('td', { class: 'r num' }, x.off ? '' : total(x.rest)), h('td', { class: 'remark' }, words), least(x.min24, bad24), least(x.min7, bad7))
  }
  function paper() {
    const th = (key, cls = '') => h('th', { scope: 'col', class: cls }, t(`record.${key}`))
    return h('article', { class: 'paper', 'aria-label': t('record.title') }, h('h3', {}, t('record.title')), facts(),
      h('table', {}, h('thead', {}, h('tr', {}, th('col_date'), h('th', { class: 'day-hours', 'aria-hidden': 'true' }, h('div', { class: 'hours-names num' }, [...Array(24)].map((_, i) => h('span', {}, i)))), th('col_rest', 'r'), th('col_remark'), th('col_24', 'r'), th('col_7', 'r'))), h('tbody', {}, r.rows.map(row))),
      h('div', { class: 'paper-sums' }, h('span', {}, t('record.total_work'), ' ', h('b', { class: 'num' }, total(r.work))), h('span', {}, t('record.total_rest'), ' ', h('b', { class: 'num' }, total(r.rest))), h('span', {}, t('record.bad_days'), ' ', h('b', { class: `num${r.bad_days ? ' broke' : ''}` }, r.bad_days)), h('span', { class: 'gap' }), h('span', {}, t('record.mark'))),
      h('div', { class: 'paper-signs' }, h('span', {}, t('record.sign_crew')), h('span', {}, t('record.sign_master'))))
  }
  function draw() {
    const turnTo = (icon, key, to) => to ? icoBtn(icon, t(`sheet.${key}`), () => show(to), { id: `record-${key}` }) : h('span', { class: 'icon' })
    layer.body(h('div', { class: 'record-tools' }, btn([svg('left', 14), t('common.back')], () => layer.close(), '', { id: 'record-close' }), h('span', { class: 'gap' }), turnTo('left', 'prev', r.prev), h('h2', { 'aria-live': 'polite' }, monthName(month)), turnTo('right', 'next', r.next), h('span', { class: 'gap' }), saveBtn('csv'), saveBtn('html'),
      h('p', { class: 'hint' }, t('record.print_hint'))),
    h('div', { class: 'paper-desk', 'data-scroll': 'paper', tabindex: '0', role: 'region', 'aria-label': t('record.title') }, paper()))
  }
  await show(month)
}
