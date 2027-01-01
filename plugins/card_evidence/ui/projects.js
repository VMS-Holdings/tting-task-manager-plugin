// Card uses by project: what is settled, what is still missing, and the bundle to hand in.

const LINES_SHOWN = 200
/** The days looked at: from the first of last month to today, until the person takes others. */
function bundleSpan() {
  if (!U.span) {
    const now = S ? dateOf(S.today) : new Date()
    U.span = { from: new Date(now.getFullYear(), now.getMonth() - 1, 1).toLocaleDateString('sv'), to: now.toLocaleDateString('sv') }
  }
  return U.span
}
/** The two dates never cross: the one that was not touched follows. */
function setSpan(set) {
  const span = { ...U.span, ...set }
  if (!span.from || !span.to) return redraw()
  if (span.from > span.to) Object.assign(span, 'from' in set ? { to: span.from } : { from: span.to })
  U.span = span
  U.picked?.clear()
  load()
}
const spanInputs = () => h('span', { class: 'period' }, dateInput(U.span.from, (from) => setSpan({ from }), { id: 'span-from', 'aria-label': t('cards.from') }), h('span', { class: 'dim' }, '–'), dateInput(U.span.to, (to) => setSpan({ to }), { id: 'span-to', 'aria-label': t('cards.to') }))
/** Amounts of different currencies stand side by side, never added. */
const sumsText = (sums, key) => sums.length ? sums.map((s) => moneyText(s[key], s.currency)).join(' · ') : moneyText(0, S.filters.currencies[0] ?? t('sampledata.currency'))
const projectSpan = (p) => p.start || p.end ? `${dayText(p.start)}–${dayText(p.end)}` : ''

// ---------- all projects ----------
function projectList({ rows, none }) {
  const line = (p, id) => h('button', { type: 'button', 'data-id': id, onclick: () => go('projects/' + id) },
    h('span', { class: 'name' }, id ? dot(p.color) : h('i', { class: 'dot' }), h('b', { class: 'cut', title: p.name }, p.name ?? t('projects.none')), p.open === false && h('span', { class: 'tag' }, t('projects.closed'))),
    h('span', { class: 'cut dim num' }, p.number), h('span', { class: 'cut dim num' }, id ? projectSpan(p) : ''), h('span', { class: 'r num' }, comma(p.n)),
    h('b', { class: 'r num' }, sumsText(p.sums, 'amount')), h('span', { class: 'r num' }, sumsText(p.sums, 'settled')),
    h('span', { class: 'r num short' }, p.short > 0 && stateLike('short', comma(p.short))))
  return [
    h('div', { class: 'top' }, h('h1', {}, t('nav.projects')), spanInputs(), h('span', { class: 'grow' }), btn([icon('plus'), t('projects.add')], () => openProject(), 'main', { id: 'project-add' })),
    !rows.length && nothing(t('projects.empty')),
    (rows.length > 0 || none.n > 0) && h('div', { class: 'scroll' + (rows.length ? '' : ' last') }, h('div', { class: 'grid-rows' },
      h('div', { class: 'heads', 'aria-hidden': 'true' }, ['name', 'number', 'period', 'lines', 'sum', 'settled', 'short'].map((k, i) => h('span', { class: i > 2 ? 'r' : null }, t('projects.' + k)))),
      h('div', { class: 'rows', id: 'projects' }, rows.map((p) => line(p, p.id)), none.n > 0 && line(none, 0)))),
  ]
}

// ---------- one project ----------
const LINE_WIDTHS = [34, 104, 96, 0, 92, 140, 120, 72]
function projectPage({ project: p, n, cards, sums, short, lines }, id) {
  if (U.pickedOf !== id) Object.assign(U, { pickedOf: id, picked: new Set(), linesShown: LINES_SHOWN })
  for (const x of U.picked) if (!lines.some((l) => l.split === x)) U.picked.delete(x)
  const some = !lines.length, span = p && projectSpan(p)
  const make = (kind) => () => call('export.project', { project: id, ...U.span, kind })
  return [
    h('div', { class: 'top' }, iconBtn('left', t('act.back'), () => go('projects')), p ? dot(p.color) : null, h('h1', { class: 'cut', title: p?.name }, p?.name ?? t('projects.none')),
      p && (p.number || span) && h('span', { class: 'cut dim num' }, [p.number, span].filter(Boolean).join(' · ')), p?.open === false && h('span', { class: 'tag' }, t('projects.closed')),
      p && iconBtn('edit', t('projects.edit'), () => openProject(id), { id: 'project-edit' }),
      h('span', { class: 'bundle' }, btn([icon('print'), t('projects.print')], () => printBundle(make('pdf')), '', { id: 'project-print', disabled: some }),
        btn(t('projects.xlsx'), () => keepFiles(make('xlsx')), '', { id: 'project-xlsx', disabled: some }),
        btn(t('projects.pdf'), () => keepFiles(make('pdf')), 'main', { id: 'project-pdf', disabled: some }))),
    h('div', { class: 'figures' },
      h('div', {}, h('span', {}, `${t('projects.sum')} ${t('cards.count', { n: cards })}`), h('b', {}, sumsText(sums, 'amount'))),
      h('div', {}, h('span', {}, t('projects.settled')), h('b', {}, sumsText(sums, 'settled'))),
      h('div', {}, h('span', {}, t('projects.short')), h('b', { class: short.length ? 'bad' : null }, t('cards.count', { n: short.length }))),
      h('span', { class: 'grow' }), spanInputs()),
    U.picked.size > 0 && pickedLines(lines.filter((l) => U.picked.has(l.split)), id),
    lines.length ? linesTable(lines) : nothing(t('projects.empty_period')),
  ]
}
/** The page of the app cannot print, so the person prints the file. */
async function printBundle(make) {
  if (await keepFiles(make)) say(t('projects.print_how'), { ms: 9000 })
}
function linesTable(lines) {
  const shown = lines.slice(0, U.linesShown), rest = lines.length - shown.length, ids = [...new Set(lines.map((l) => l.card))]
  const every = shown.every((l) => U.picked.has(l.split))
  const pick = (of, on) => { for (const l of of) on ? U.picked.add(l.split) : U.picked.delete(l.split); redraw() }
  return h('div', { class: 'sheet' }, h('table', { class: 'uses lines' },
    h('colgroup', {}, LINE_WIDTHS.map((w) => h('col', { style: w ? `width:${w}px` : null }))),
    h('thead', {}, h('tr', {}, h('th', {}, h('input', { type: 'checkbox', checked: every, 'aria-label': t('cards.check_all'), onchange: (e) => pick(shown, e.target.checked) })),
      ['state', 'day', 'shop', 'purpose', 'note', 'money', 'proofs'].map((k) => h('th', { scope: 'col', class: k === 'money' ? 'r' : null }, t(k === 'proofs' ? 'field.proofs_col' : 'field.' + k))))),
    h('tbody', { id: 'lines' }, shown.map((l) => {
      const open = () => openCard(l.card, { ids }), state = { settled: 'done', excluded: 'done' }[l.line_state] ?? l.state
      const why = l.line_state === 'open' ? l.whys.map((w) => whyText(w, l.currency)).join(' · ') : ''
      return h('tr', { class: `is-${state}` + (l.line_state === 'excluded' ? ' out' : ''), 'data-id': l.split, onclick: open },
        h('td', { onclick: (e) => e.stopPropagation() }, h('input', { type: 'checkbox', checked: U.picked.has(l.split), 'aria-label': t('cards.check', { shop: l.shop }), onchange: (e) => pick([l], e.target.checked) })),
        h('td', { title: why }, l.line_state === 'excluded' ? h('span', { class: 'state is-done' }, icon('x', 14), t('projects.excluded')) : stateTag(state)),
        h('td', { class: 'num' }, dayText(l.day)), h('td', {}, h('button', { class: 'shop', type: 'button', onclick: (e) => { e.stopPropagation(); open() } }, l.shop)),
        h('td', { title: l.purpose }, l.purpose), h('td', { title: l.note }, l.note),
        h('td', { class: 'r num' + (l.amount < 0 ? ' minus' : '') }, l.amount === l.whole ? moneyNumber(l.amount, l.currency) : t('projects.part', { all: moneyNumber(l.whole, l.currency), part: moneyNumber(l.amount, l.currency) })),
        h('td', {}, h('span', { class: 'proofs' }, l.proofs.map(proofSign))))
    }))), rest > 0 && btn(t('projects.more_n', { n: Math.min(rest, LINES_SHOWN) }), () => { U.linesShown += LINES_SHOWN; redraw() }, 'bare', { id: 'lines-more' }))
}
function pickedLines(of, id) {
  const sums = new Map()
  for (const l of of) sums.set(l.currency, (sums.get(l.currency) ?? 0) + l.amount)
  const splits = of.map((l) => l.split), open = of.some((l) => l.line_state === 'open'), closed = of.some((l) => l.line_state !== 'open')
  const change = (method, text, more = {}) => changeLines(() => call(method, { splits, ...more }), text)
  const others = S.projects.filter((p) => p.open && p.id !== id)
  return h('div', { class: 'picked' }, h('b', {}, t('cards.picked', { n: of.length, amount: [...sums].map(([c, n]) => moneyText(n, c)).join(' · ') })),
    open && btn(t('projects.settle'), () => settleLines(splits), '', { id: 'lines-settle' }),
    open && btn(t('projects.exclude'), () => change('lines.exclude', 'projects.excluded_n'), '', { id: 'lines-exclude' }),
    open && btn(t('projects.move'), (e) => menu(e.currentTarget, [
      ...others.map((p) => ({ text: p.name, act: () => change('lines.move', 'projects.moved_n', { project: p.id }) })), id && { text: t('projects.none'), act: () => change('lines.move', 'projects.moved_n', { project: null }) },
    ]), '', { id: 'lines-move', 'aria-haspopup': 'menu', 'aria-expanded': 'false', disabled: !others.length && !id }),
    closed && btn(t(of.every((l) => l.line_state !== 'settled') ? 'projects.include' : 'projects.reopen'), () => change('lines.reopen', 'projects.reopened_n'), '', { id: 'lines-reopen' }),
    btn(icon('x'), () => { U.picked.clear(); redraw() }, 'icon', { 'aria-label': t('cards.pick_clear'), title: t('cards.pick_clear') }))
}
async function changeLines(work, text) {
  const out = await run(async () => { const got = await work(); if (got.n != null) U.picked.clear(); return got })
  if (out?.n == null) return out
  const left = out.skipped?.length ? t('projects.skipped', { n: out.skipped.length }) : ''
  say(out.n ? [t(text, { n: out.n }), left].filter(Boolean).join('. ') : left || t('error.nothing'), { act: out.n ? undoAct(out.undo) : null })
  return out
}
/** Settles at once when nothing is missing. Else the person sees what is, and chooses. */
async function settleLines(splits) {
  const settle = (how) => changeLines(() => call('lines.settle', { splits, how }), 'projects.settled_n')
  const out = await settle('ask')
  if (!out || out.n != null) return
  const { ready, short, never } = out
  const list = (of) => h('ul', { class: 'rows' }, of.map((x) => h('li', { 'data-id': x.split }, h('b', { class: 'cut' }, x.shop), h('span', { class: 'dim num' }, dayText(x.day, 'short')), h('span', { class: 'grow dim' }, x.whys.map((w) => whyText(w, U.data?.lines?.find((l) => l.split === x.split)?.currency)).join(' · ')))))
  const choose = (how) => async () => { await win.close(); settle(how) }
  const win = dialog('settle', {
    title: t('projects.settle_title'), width: 520,
    body: () => [list(short), never.length > 0 && [h('p', { class: 'note gap-top' }, t('projects.settle_never')), list(never)]],
    foot: () => [h('span', { class: 'grow' }), btn(t('act.cancel'), () => win.close()),
      short.length > 0 && btn(t('projects.settle_all', { n: ready.length + short.length }), choose('all'), 'tall', { id: 'settle-all' }),
      ready.length > 0 && btn(t('projects.settle_ready', { n: ready.length }), choose('ready'), 'main', { id: 'settle-ready' })],
  })
}

SCREENS.projects = {
  read(at) {
    const id = at.split('/')[1]
    return id ? call('project', { id: Number(id), ...bundleSpan() }) : call('projects', bundleSpan())
  },
  draw(data, at) {
    const id = at.split('/')[1]
    return id ? projectPage(data, Number(id)) : projectList(data)
  },
}

// ---------- the window of a project ----------
function openProject(id) {
  const old = S.projects.find((p) => p.id === id)
  const { name = '', number = '', start = null, end = null, open = true, color = S.projects.length % 8 } = old ?? {}
  const show = (key, v) => ({ start: dayText, end: dayText, open: (x) => t(x ? 'projects.open' : 'projects.closed'), color: (x) => comma(x + 1) }[key]?.(v) ?? v) || t('field.none')
  let ideas = []
  const win = formWindow('project', {
    title: t(old ? 'projects.edit' : 'projects.add'), was: { name, number, start, end, open, color }, show, at: { 'bad.name_taken': 'name', 'bad.period': 'end' },
    check: (form) => !form.name.trim() ? 'bad.name' : form.start && form.end && form.start > form.end && 'bad.period',
    rows: (form, bad, set) => h('div', { class: 'fields' },
      field(t('projects.name'), textInput(form.name, (v) => set('name', v), { id: 'project-name', maxlength: 100 }), { wide: true, required: true, bad: bad('name') }),
      ideas.length > 0 && h('div', { class: 'wide' }, h('div', { class: 'lab' }, t('projects.ideas')), h('div', { class: 'chips' }, ideas.map((x) => h('button', { type: 'button', class: 'chip', onclick: () => set('name', x, true) }, x)))),
      field(t('projects.number'), textInput(form.number, (v) => set('number', v), { maxlength: 60 }), { wide: true }),
      field(t('projects.start'), dateInput(form.start, (v) => set('start', v))), field(t('projects.end'), dateInput(form.end, (v) => set('end', v)), { bad: bad('end') }),
      h('div', { class: 'wide' }, h('div', { class: 'lab', id: 'project-color' }, t('projects.color')), h('div', { class: 'swatches', role: 'radiogroup', 'aria-labelledby': 'project-color' }, Array.from({ length: 8 }, (_, i) =>
        h('label', { title: `${t('projects.color')} ${i + 1}`, style: `--dot:var(--p${i})` }, h('input', { type: 'radio', name: 'color', checked: form.color === i, 'aria-label': `${t('projects.color')} ${i + 1}`, onchange: () => set('color', i) }))))),
      old && h('div', {}, h('div', { class: 'lab' }, t('field.state')), segment([[true, t('projects.open')], [false, t('projects.closed')]], form.open, (v) => set('open', v, true), t('field.state')))),
    save: ({ base, set, force }, form) => old ? call('project.save', { id, base, set, force }) : call('project.add', { ...form, open: undefined }),
    more: () => old && iconBtn('trash', t('act.delete'), () => deleteProject(old, win), { id: 'project-delete' }),
    done: async (out) => {
      say(t('act.saved'), { act: undoAct(out.undo) })
      await load()
      if (!old && U.screen === 'projects') go('projects/' + out.id)
    },
  })
  if (!old) outside().then(({ projects }) => { ideas = projects.filter((x) => !S.projects.some((p) => p.name === x)).slice(0, 8); if (ideas.length && !win.closed) win.draw() })
  return win
}
async function deleteProject(p, win) {
  if (!await askDelete(t('projects.delete_title', { name: p.name }), t('projects.delete_body'))) return
  try { await call('project.delete', { id: p.id }) } catch (e) { return sayError(e) }
  await win.close(true)
  U.at === 'projects/' + p.id ? go('projects') : load()
}
