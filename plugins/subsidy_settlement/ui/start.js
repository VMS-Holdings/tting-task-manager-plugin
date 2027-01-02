// The first screen, choosing a project, and what a project is.
const PROJECT_IN = ['name', 'year', 'start', 'end', 'taxed', 'purpose', 'memo', 'due_months', 'alloc', 'settle', 'limits']
/** What is saved of a project: the fields a person fills in. */
const projectInput = (p) => ({ ...(p.id ? { id: p.id, rev: p.rev } : {}), ...Object.fromEntries(PROJECT_IN.filter((k) => p[k] !== undefined).map((k) => [k, p[k]])), funds: (p.funds ?? []).filter((f) => f.total > 0) })

function drawStart(el) {
  el.replaceChildren(h('div', { class: 'intro' }, drawn(RECEIPT), h('h1', {}, t('start.title')), h('p', {}, t('start.body')),
    h('div', { class: 'head' },
      btn(t('start.make'), () => openProject(null), 'accent', { id: 'new-project' }),
      btn(t('start.sample'), (e) => { e.currentTarget.disabled = true; run(() => call('sample.load')) }, '', { id: 'load-sample' }))))
}

/** Every project, to look at another one. */
function openProjects() {
  const p = openPanel({
    follows: true,
    draw: (p) => { const cur = S.project; return {
      title: t('band.projects'),
      body: h('div', { class: 'choices' }, S.projects.map((x) => {
        const on = x.id === S.project?.id
        return h('div', { class: 'choice-row' + (on ? ' on' : '') },
          h('button', { class: 'choice', type: 'button', 'aria-current': on ? 'true' : null, 'data-f': `project.${x.id}`, onclick: async () => {
            if (on || (await run(() => call('project.open', { id: x.id })))) p.close(true)
          } }, h('span', { class: 'mark-on' }, on && svg('tick', 16, 2.2)), h('span', { class: 'num hint' }, String(x.year)), h('b', { class: 'one' }, x.name), x.sample && pill(t('sample.tag'), 'brand')),
          on && [btn(t('ui.edit'), () => { p.close(true); openProject(x.id) }, 'small'), icoBtn('trash', t(x.sample ? 'project.clear_sample' : 'project.delete'), async () => { if (await removeProject(cur)) p.close(true) })])
      })),
      foot: [!S.projects.some((x) => x.sample) && btn(t('start.sample'), async () => { if (await run(() => call('sample.load'))) p.close(true) }, 'plain'), gap(), btn([svg('plus', 16), t('band.new')], () => { p.close(true); openProject(null) }, 'accent')],
    } },
  })
  p.onload = p.redraw
}

/** Asks, then deletes. The sample is taken out the same way. True when it is gone. */
async function removeProject(project) {
  const sure = project.sample
    ? await confirmAsk(t('project.clear_title'), t('project.clear_body'), t('project.clear_sample'), true)
    : await confirmAsk(t('project.delete_title'), t('project.delete_body', { name: project.name, expenses: project.expenses, files: project.files }), t('project.delete'), true)
  return sure && run(() => (project.sample ? call('sample.clear') : call('project.delete', { id: project.id })))
}

/** `null`: a new project, in three steps. */
async function openProject(id) {
  if (id && id !== S.project?.id && !(await run(() => call('project.open', { id })))) return
  const year = Number(S.today.slice(0, 4))
  const fresh = !id
  let x = fresh ? { name: '', year, start: `${year}-01-01`, end: `${year}-12-31`, taxed: true, purpose: '', memo: '', due_months: 2, alloc: { mode: 'auto', unit: 1 }, funds: [] } : structuredClone(S.project)
  const totals = Object.fromEntries((x.funds ?? []).map((f) => [f.kind, f.total]))
  const input = () => projectInput({ ...x, funds: FUNDS.map((kind) => ({ kind, total: totals[kind] || 0 })) })
  let kept = JSON.stringify(input())
  let step = 1, busy = false, sides = null, budget = null, gone = false
  const reread = async () => { budget = await call('budget', { project: x.id }).catch(() => null); if (p.el.isConnected) p.redraw() }

  async function save(sent = input()) {
    if (busy) return false
    busy = true
    p.redraw()
    try {
      let r = await call('project.save', sent)
      if (r.ask?.recalc != null) {
        if (!(await confirmAsk(t('project.recalc_title'), t('project.recalc_body', { n: r.ask.recalc }), t('project.recalc')))) return false
        r = await call('project.save', { ...sent, recalc: true })
      }
      if (r.conflict) {
        sides = sidesOf({ base: JSON.parse(kept), mine: sent, now: projectInput(r.conflict.now), name: projectField, show: projectValue, quiet: ['settle', 'limits'] })
        sides.rev = r.conflict.now.rev
        return false
      }
      if (r.gone) { gone = true; return false }
      const made = !sent.id
      if (made) await call('project.open', { id: r.id })
      sides = null
      await load()
      if (S.project?.id !== (sent.id ?? r.id)) return true
      x = structuredClone(S.project)
      p.home = S.project
      kept = JSON.stringify(input())
      return true
    } catch (e) {
      busy = false
      p.redraw()
      refuse(p, e)
      return false
    } finally {
      busy = false
      if (!p.el.querySelector('.refused')) p.redraw()
    }
  }
  const form = () => {
    const total = calc(comma(sumOf(totals)))
    const money = (k) => field(t(`fund.${k}`), moneyIn(totals[k] || null, (v) => { totals[k] = v ?? 0; total.textContent = comma(sumOf(totals)) }), { w: 'w2', f: `funds.${k}` })
    return [
      h('section', { class: 'block' }, h('div', { class: 'fields' },
        field(t('project.name'), textIn(x.name, (v) => { x.name = v }, { maxlength: 100 }), { w: 'w6', must: true, f: 'name' }),
        field(t('project.year'), h('input', { class: 'in num', inputmode: 'numeric', maxlength: 4, value: x.year, oninput: (e) => { x.year = Number(e.target.value.replace(/\D/g, '')) } }), { w: 'w2', f: 'year' }),
        field(t('project.start'), dateIn(x.start, (v) => { x.start = v }), { w: 'w2', must: true, f: 'start' }),
        field(t('project.end'), dateIn(x.end, (v) => { x.end = v }), { w: 'w2', must: true, f: 'end' }),
        h('div', { class: 'field w6' }, h('span', { class: 'label', id: 'taxed-name' }, t('project.taxed')),
          h('div', { class: 'head slim' }, tabs(x.taxed, [[true, t('band.taxed'), 'taxed-yes'], [false, t('band.exempt'), 'taxed-no']], (v) => { x.taxed = v; p.redraw() }, { label: t('project.taxed') }), h('span', { class: 'hint' }, t('project.taxed_help')))))),
      h('section', { class: 'block' }, h('header', {}, h('h2', {}, t('project.funds')), h('span', { class: 'hint' }, `${t('won')} · ${t('project.funds_help')}`)),
        h('div', { class: 'fields' }, FUNDS.map(money), field(t('project.total'), total, { w: 'w6' }))),
      h('section', { class: 'block' }, h('div', { class: 'fields' },
        field(t('project.purpose'), areaIn(x.purpose, (v) => { x.purpose = v }, { maxlength: 500 }), { w: 'w6', under: t('project.purpose_help'), f: 'purpose' }),
        field(t('project.due_months'), select(String(x.due_months), Array.from({ length: 13 }, (_, n) => [String(n), t('project.due_months_unit', { n })]), (v) => { x.due_months = Number(v) }), { w: 'w3', f: 'due_months' }),
        field(t('project.memo'), textIn(x.memo, (v) => { x.memo = v }), { w: 'w3', f: 'memo' }))),
    ]
  }
  const steps = () => h('ol', { class: 'wizard' }, [1, 2, 3].map((n) => h('li', { class: n < step ? 'gone-by' : null, 'aria-current': n === step ? 'step' : null }, h('span', { class: 'num' }, n < step ? svg('tick', 13, 2.4) : String(n)), h('span', {}, t(`start.step${n}`)))))
  const way = (icon, title, body, onclick, id) => h('button', { class: 'door', type: 'button', id, onclick }, svg(icon, 22), h('span', {}, h('b', {}, title), body && h('span', { class: 'hint' }, body)), svg('right', 16))
  const second = () => [h('p', { class: 'hint' }, t('start.budget_help')), h('div', { class: 'choices' },
    way('bulk', t('budget.paste'), t('budget.paste_body'), () => openBudgetPaste(reread), 'step-paste'),
    way('list', t('budget.pick'), null, () => openStandard(reread), 'step-standard')),
  budget?.lines.length > 0 && h('div', { class: 'card' }, h('table', { class: 'table tight' }, h('tbody', {}, budget.lines.map((l) => h('tr', {}, h('td', {}, l.category), h('td', {}, l.item), h('td', { class: 'r num' }, comma(l.budget))))),
    h('tfoot', {}, h('tr', {}, h('td', { colspan: 2 }, t('project.total')), h('td', { class: 'r num' }, comma(budget.total.budget))))))]
  const third = () => [h('p', { class: 'hint' }, t('start.rules_help')), h('div', { class: 'choices' },
    way('spark', t('rules.read'), t('rules.read_body'), () => openRulesRead(() => load().then(() => p.redraw())), 'step-read'),
    S.counts.unconfirmed > 0 && way('ok', t('rules.confirm_all'), null, () => confirmAllRules(() => load().then(() => p.redraw())), 'step-all')),
  S.counts.unconfirmed > 0 ? note('warn', t('check.unconfirmed_line', { rules: S.counts.rules, n: S.counts.unconfirmed })) : note('ok', t('rules.used'), 'good')]
  const go = (n) => { step = n; p.redraw(); p.el.querySelector('.body').scrollTop = 0; p.el.focus({ preventScroll: true }); if (n === 2) reread() }

  /** A project that was deleted elsewhere can be kept as a new one. */
  const anew = () => { gone = false; Object.assign(x, { id: null, rev: null }); return save() }
  const p = openPanel({
    dirty: () => step === 1 && JSON.stringify(input()) !== kept,
    draw: () => {
      if (gone) return { title: t('project.title'), body: [note('stop', t('error.gone'), 'bad'), form()], foot: [gap(), btn(t('ui.close'), () => p.close(true), 'plain'), btn(t('panel.gone_new'), async () => { if (await anew()) { p.close(true); say(t('ui.saved')) } }, 'accent', { id: 'save', disabled: busy })] }
      if (sides) return { title: t('project.title'), body: sidesTable(sides), foot: [btn(t('ui.back'), () => { sides = null; p.redraw() }, 'plain'), gap(), btn(t('panel.conflict_save'), async () => { if (await save({ ...sides.result(), rev: sides.rev })) p.close(true) }, 'accent', { disabled: busy })] }
      if (!fresh) return { title: t('project.title'), body: form(), foot: [btn(t(x.sample ? 'project.clear_sample' : 'project.delete'), async () => { if (await removeProject(p.home)) p.close(true) }, 'plain danger'), gap(), btn(t('ui.save'), async () => { if (await save()) { p.close(true); say(t('ui.saved')) } }, 'accent', { id: 'save', disabled: busy })] }
      return {
        title: t('start.make'),
        body: [steps(), step === 1 ? form() : step === 2 ? second() : third()],
        foot: step === 1 ? [gap(), btn(t('start.finish'), async () => { if (await save()) p.close(true) }, 'plain', { id: 'finish', disabled: busy }), btn(t('start.next'), async () => { if (await save()) go(2) }, 'accent', { id: 'next', disabled: busy })]
          : step === 2 ? [gap(), btn(t(budget?.lines.length ? 'start.next' : 'start.later'), () => go(3), budget?.lines.length ? 'accent' : '', { id: 'next' })]
            : [gap(), btn(t(S.counts.unconfirmed ? 'start.later' : 'start.done'), () => p.close(true), S.counts.unconfirmed ? '' : 'accent', { id: 'finish' })],
      }
    },
  })
  p.onoutside = () => {
    if (!x.id || busy || sides || gone) return
    if (!S.projects.some((v) => v.id === x.id)) {
      if (!p.dirty()) return goneAway(p)
      gone = true
    } else if (S.project.id !== x.id) return
    else if (step === 2) return reread()
    else if (!p.dirty()) {
      p.home = S.project
      x = structuredClone(S.project)
      for (const k of FUNDS) delete totals[k]
      for (const f of x.funds) totals[f.kind] = f.total
      kept = JSON.stringify(input())
    }
    p.redraw()
  }
  if (fresh) p.focus('name')
}
const projectField = (path) => (path.startsWith('funds') ? t('project.funds') : path === 'alloc' ? t('panel.alloc') : t(`project.${path}`))
const projectValue = (path, v) => {
  if (path === 'funds') return v.map((f) => `${t(`fund_short.${f.kind}`)} ${comma(f.total)}`).join(' · ')
  if (path === 'taxed') return t(v ? 'band.taxed' : 'band.exempt')
  if (path === 'due_months') return t('project.due_months_unit', { n: v })
  if (path === 'alloc') return `${t(v.mode === 'auto' ? 'panel.auto' : 'panel.direct')} · ${t(v.unit === 10 ? 'panel.unit10' : 'panel.unit1')}`
  return typeof v === 'object' ? Object.values(v ?? {}).map((n) => comma(n)).join(' · ') : String(v ?? '')
}
