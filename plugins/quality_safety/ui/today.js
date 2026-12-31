// Today: what needs a look now, the numbers, and what is under way.
const DOT = { next: 'now', done: 'done', stop: 'stop', skip: 'skip' }
const stageDots = (stages, title) => h('span', { class: 'dots', role: 'img', 'aria-label': `${title} ${stages.filter((s) => s.state === 'done').length}/${stages.length}` }, stages.map((s) => h('i', { class: DOT[s.state] ?? '' })))
SCREENS.today = {
  nav: 'today',
  load: () => call('today', { days: kept('today', { days: 30 }).days }),
  draw(d) {
    if (S.empty) return firstScreen()
    const k = kept('today', { days: 30 })
    const tile = (icon, tone, value, words, onclick) => h('button', { type: 'button', class: 'tile', onclick }, h('span', { class: `fig ${tone}` }, svg(icon, 19)), h('span', {}, h('b', {}, value), h('span', { class: 'sub' }, words)))
    const { pass, handled, permits, late } = d.tiles
    const rate = (key, r) => r.of ? `${t(key)} · ${comma(r.n)}/${comma(r.of)}` : t(key)
    return h('div', { class: 'wrap' },
      h('div', { class: 'top' }, h('h1', {}, t('nav.today')), sub(new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric', weekday: 'long' }).format(asDate(S.today))), gap(),
        seg(k.days, [7, 30, 90].map((n) => [n, t('today.days', { n })]), (v) => { k.days = v; keep('today'); reread() }, t('today.period')), btn(t('inspect.start'), () => startInspection(), 'go', { icon: 'plus', id: 'today-start' })),
      h('div', { class: 'tiles' },
        tile('clipboard-check', 'good', pass.pct == null ? '–' : percent(pass.pct), rate('today.pass', pass), () => showInspections({ status: 'done', days: String(k.days) })),
        tile('flag', 'warn', handled.pct == null ? '–' : percent(handled.pct), rate('today.handled', handled), () => showInspections({ days: String(k.days) })),
        tile('key-round', 'run', comma(permits), t('today.permits'), () => go('permits')),
        tile('timer', late ? 'risk' : '', comma(late), t('today.late'), () => { Object.assign(kept('actions', ACTIONS_FIRST), ACTIONS_FIRST, { tile: 'late', view: kept('actions', ACTIONS_FIRST).view }); go('actions') })),
      h('div', { class: 'cols' },
        h('section', {}, h('h2', { style: 'margin-bottom:8px' }, t('today.look')), d.todo.length ? h('ul', { class: 'todo' }, d.todo.map((x) => h('li', { class: x.tone, 'data-id': `todo-${x.key}` }, h('span', { class: 'fig' }, svg(x.icon, 20)), h('span', { class: 'what' }, h('span', { class: 'strong clip', style: 'display:block' }, x.title), h('span', { class: 'sub' }, whyText({ why: x.why, vars: todoVars(x.vars) }))), btn(t(x.act), () => open(x.go.kind, x.go.id, x.go.do ? { do: x.go.do } : {}), 'small', { 'aria-label': `${x.title}: ${t(x.act)}` }))))
          : h('div', { class: 'card empty' }, svg('circle-check', 28), h('p', {}, t('today.calm')))),
        h('aside', { class: 'stack' },
          h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('today.open'))), d.open.length ? d.open.map((x) => h('button', { type: 'button', class: 'mini', 'data-id': `inspection-${x.id}`, onclick: () => open('inspection', x.id) }, h('span', { class: 'strong' }, x.title), h('span', { class: 'sub', style: 'display:flex;justify-content:space-between;gap:8px' }, h('span', { class: 'clip' }, x.place), h('span', { class: 'num' }, `${x.done}/${x.total}`)), h('span', { class: 'track', style: 'display:block;margin-top:6px' }, h('i', { style: `width:${x.total ? x.done / x.total * 100 : 0}%` })), h('span', { class: 'link small', style: 'display:block;margin-top:6px' }, t('today.go_on')))) : h('p', { class: 'sub' }, t('today.open_none'))),
          h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('today.jobs'))), d.jobs.length ? d.jobs.map((x) => h('button', { type: 'button', class: 'mini', 'data-id': `job-${x.id}`, onclick: () => open('job', x.id) }, h('span', { class: 'strong' }, x.title), h('span', { class: 'sub', style: 'display:flex;align-items:center;gap:8px;margin-top:2px' }, h('span', { class: 'clip gap' }, x.place), stageDots(x.stages, x.title)))) : h('p', { class: 'sub' }, t('today.jobs_none'))))))
  },
}
const todoVars = (vars = {}) => ({ ...vars, ...(vars.ms != null ? { time: span(vars.ms) } : {}), ...(vars.date ? { date: day(vars.date) } : {}) })
function showInspections(set) { Object.assign(kept('inspections', INSPECTIONS_FIRST), INSPECTIONS_FIRST, set); go('inspections') }
function firstScreen() {
  const art = picture('hero')
  return h('div', { class: 'wrap' }, h('div', { class: 'top' }, h('h1', {}, t('nav.today'))), h('div', { class: 'empty', style: 'padding-top:44px' }, art, h('h2', { style: 'font-size:20px;line-height:28px' }, t('first.title')), h('p', {}, t('first.body')),
    h('div', { class: 'bar' }, btn(t('inspect.start'), () => startInspection(), 'go', { icon: 'clipboard-check', id: 'today-start' }), btn(t('first.risk'), () => go('risks'), '', { icon: 'triangle-alert' }), btn(t('first.job'), () => go('jobs'), '', { icon: 'hard-hat' })),
    btn(t('first.sample'), async (e) => { const b = e.currentTarget; b.disabled = true; b.prepend(spin()); if (!await change('sample.load')) { b.disabled = false; b.querySelector('.spin')?.remove() } }, 'quiet', { id: 'sample-load' })))
}
