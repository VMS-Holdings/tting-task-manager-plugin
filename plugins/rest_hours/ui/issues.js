// What broke the rules in a period, why, and what was done about it.
SCREENS.issues = (() => {
  const PERIODS = ['this_month', 'last_month', 'last_30', 'custom']
  const PAGE = 100
  let d = null, turn = 0, shown = PAGE, wrong = ''
  const view = { period: 'this_month', from: null, to: null, tab: 'summary', crew: new Set(), ranks: new Set() }
  /** What was written for a range, kept until the range or the data is another. */
  let words = null

  // ---------- the range ----------
  const monthOf = (d) => ({ from: `${d.slice(0, 7)}-01`, to: plusDays(`${plusDays(`${d.slice(0, 7)}-01`, 31).slice(0, 7)}-01`, -1) })
  function span() {
    if (view.period === 'custom') return { from: view.from, to: view.to }
    if (view.period === 'last_30') return { from: plusDays(BOOT.today, -29), to: BOOT.today }
    const now = monthOf(BOOT.today)
    return view.period === 'last_month' ? monthOf(plusDays(now.from, -1)) : now
  }
  const range = () => ({ ...span(), ...(view.crew.size && { crew: [...view.crew] }), ...(view.ranks.size && { ranks: [...view.ranks] }) })
  const rangeText = () => { const { from, to } = span(); return t('common.range', { from: dayFull(from), to: dayFull(to) }) }
  const wordsKey = () => JSON.stringify([range(), BOOT.rev])
  const kept = () => words?.key === wordsKey() ? words : null
  /** Reads what is chosen. A range that cannot be read says so beside it, and the table stays. */
  async function read() {
    const { from, to } = span()
    wrong = from && to && from <= to && to <= Form.yearOn(from) ? '' : t('error.range')
    if (byId('range-wrong')) byId('range-wrong').textContent = wrong
    if (wrong) return
    const mine = ++turn
    try {
      const got = await call('violations', range())
      if (mine === turn) { d = got; shown = PAGE; result() }
    } catch (e) {
      if (mine !== turn) return
      if (Form.keyOf(e) !== 'error.range' || !byId('range-wrong')) throw e
      byId('range-wrong').textContent = t('error.range')
    }
  }
  const change = () => read().catch(sayError)
  async function open({ tab } = {}) {
    view.tab = tab ?? view.tab
    const here = new Set(BOOT.crew.map((c) => c.id))
    for (const id of view.crew) if (!here.has(id)) view.crew.delete(id)
    if (!d) redraw('page', h('p', { class: 'nothing' }, spin()))
    await read()
    draw()
  }

  // ---------- choosing several ----------
  function several({ id, all, count, label, options, chosen }) {
    const text = () => !chosen.size ? all : chosen.size === 1 ? options.find(([v]) => chosen.has(v))?.[1] ?? count(1) : count(chosen.size)
    const name = h('span', {}, text())
    const button = h('button', { class: 'btn several-open', type: 'button', id, 'aria-haspopup': 'true', 'aria-expanded': 'false', 'aria-label': `${label}: ${text()}`, onclick: () => pop.hidden ? show() : hide() }, name, svg('down', 12))
    const tell = () => { name.textContent = text(); button.setAttribute('aria-label', `${label}: ${text()}`); none.disabled = !chosen.size; change() }
    const none = btn(all, () => { chosen.clear(); for (const b of pop.querySelectorAll('input')) b.checked = false; tell(); pop.querySelector('input')?.focus() }, 'small quiet', { disabled: !chosen.size })
    const pop = h('div', { class: 'several-pop', role: 'group', 'aria-label': label, hidden: true }, none, options.map(([v, text]) => Form.tick(text, chosen.has(v), (on) => { on ? chosen.add(v) : chosen.delete(v); tell() })))
    const box = h('div', { class: 'several', onfocusout: (e) => { if (e.relatedTarget && !box.contains(e.relatedTarget)) hide() }, onkeydown: (e) => {
      if (pop.hidden) return
      if (e.key === 'Escape') { e.preventDefault(); hide(); button.focus() }
      const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
      if (!step) return
      e.preventDefault()
      const all = [...pop.querySelectorAll('input')], at = all.indexOf(document.activeElement)
      all[(at + step + all.length) % all.length]?.focus()
    } }, button, pop)
    const away = (e) => { if (!box.contains(e.target)) hide() }
    const show = () => { pop.hidden = false; button.setAttribute('aria-expanded', 'true'); document.addEventListener('pointerdown', away); pop.querySelector('input')?.focus() }
    const hide = () => { pop.hidden = true; button.setAttribute('aria-expanded', 'false'); document.removeEventListener('pointerdown', away) }
    return box
  }

  // ---------- the table ----------
  const to = (r, date) => go('sheet', { crew_id: r.crew_id, date, tab: 'day' })
  const lastBad = (r) => d.detail.find((x) => x.crew_id === r.crew_id && !x.future)?.day.date
  function summary() {
    const top = Math.max(1, ...d.summary.map((r) => r.red_q))
    return h('table', { class: 'table' }, h('thead', {}, h('tr', {}, ['who', 'rank'].map((k) => h('th', {}, t(`issues.col_${k}`))), ['on', 'bad'].map((k) => h('th', { class: 'r' }, t(`issues.col_${k}`))), h('th', {}, t('issues.col_time')), h('th', { class: 'r' }, t('issues.col_missing')))),
      h('tbody', {}, d.summary.map((r) => h('tr', { 'data-crew': r.crew_id, class: r.bad ? '' : 'calm', onclick: () => to(r, lastBad(r)) }, h('td', {}, h('span', { class: 'row' }, h('button', { class: 'link who-link', type: 'button' }, r.name), r.often && h('span', { class: 'pill red', title: t('issues.often_hint') }, t('issues.often')))), h('td', {}, rankName(r.rank)), h('td', { class: 'r num' }, r.on),
        h('td', { class: 'r num' }, r.bad ? h('b', { class: 't-bad' }, r.bad) : h('span', { class: 't-good' }, svg('check', 15), h('span', { class: 'unseen' }, '0'))), h('td', {}, r.red_q > 0 && h('span', { class: 'amount' }, h('i', { style: `width:${(r.red_q / top) * 100}%` }), h('span', { class: 'num' }, long(r.red_q)))), h('td', { class: 'r num' }, r.missing > 0 && h('span', { class: 'pill red' }, r.missing))))))
  }
  const causeOf = (c) => c && [c.activity && h('div', {}, t(`activity.${c.activity}`)), h('div', { class: 'hint' }, [c.action && t(`action.${c.action}`), c.remark].filter(Boolean).join(', '))]
  function detail() {
    return [h('table', { class: 'table detail' }, h('thead', {}, h('tr', {}, ['who', 'date', 'what', 'time', 'day', 'cause'].map((k) => h('th', {}, t(`issues.col_${k}`))))),
      h('tbody', {}, d.detail.slice(0, shown).map((r) => h('tr', { class: r.future ? 'future' : '', onclick: () => to(r, r.day.date) }, h('td', {}, h('button', { class: 'link who-link', type: 'button', 'aria-label': `${r.name}, ${dayWeek(r.day.date)}` }, r.name), h('div', { class: 'hint' }, rankName(r.rank))), h('td', { class: 'num' }, dayWeek(r.day.date), r.future && h('div', {}, h('span', { class: 'pill plain' }, t('issues.future')))),
        h('td', {}, r.day.issues.filter((i) => i.level === 'red').map((i) => h('div', {}, issueText(i), ' ', h('span', { class: 'hint num' }, spanText([i.from, i.to]))))), h('td', { class: 'num' }, long(r.day.red_q)), h('td', { class: 'day-col' }, strip(r.day, { scale: false })),
        h('td', {}, r.day.missing ? h('span', { class: 'pill red' }, t('issues.no_cause')) : causeOf(r.day.cause)))))),
    d.detail.length > shown && h('div', { class: 'more-row' }, btn(t('issues.more', { n: d.detail.length - shown }), () => { shown += PAGE; result() }, 'small quiet'))]
  }
  function result() {
    if (!byId('issues-result')) return
    const seg = (id) => h('button', { type: 'button', role: 'tab', id: `view-${id}`, 'aria-selected': String(view.tab === id), onclick: () => { view.tab = id; result(); byId(`view-${id}`).focus() } }, t(`issues.${id}`))
    const more = d.more_missing?.n > 0 && h('button', { class: 'link', type: 'button', id: 'more-missing', onclick: wider }, t('issues.more_missing', { n: d.more_missing.n }))
    redraw('issues-result', (d.missing > 0 || more) && h('div', { class: `banner ${d.missing > 0 ? 'stop' : 'warn'}` }, svg('warn', 16), d.missing > 0 && h('b', {}, t('issues.missing', { n: d.missing })), more, h('span', { class: 'gap' }), d.missing > 0 && btn([svg('spark', 14), t('issues.fill')], openFill, 'small accent', { id: 'fill-causes' })),
      h('section', { class: 'panel' }, !d.people ? h('div', { class: 'nothing' }, svg('people', 40), h('h2', {}, t('issues.nobody')))
        : [h('div', { class: 'row panel-head' }, h('h1', {}, t('issues.head', { people: d.people, bad: d.bad_people, days: d.bad_days })), h('span', { class: 'hint num' }, rangeText()), h('span', { class: 'gap' }), h('div', { class: 'seg', role: 'tablist', 'aria-label': t('issues.view') }, seg('summary'), seg('detail'))),
          d.detail.length ? (view.tab === 'summary' ? summary() : detail()) : h('div', { class: 'nothing' }, h('span', { class: 't-good' }, svg('check', 40)), h('h2', {}, t('issues.none')))]))
    byId('explain').disabled = byId('save-issues').disabled = !d.people
    byId('with-words').hidden = !kept()?.use
    tellPlace()
  }
  /** The days without a cause outside the period come into it. */
  function wider() {
    const now = span()
    const from = d.more_missing.from < now.from ? d.more_missing.from : now.from
    const to = now.to > BOOT.today ? now.to : BOOT.today
    Object.assign(view, { period: 'custom', from, to: to <= Form.yearOn(from) ? to : BOOT.today, tab: 'detail' })
    draw()
    change()
  }

  // ---------- the page ----------
  function draw() {
    if (!d) return
    const names = BOOT.crew.map((c) => [c.id, c.name])
    const ranks = [...new Set([...BOOT.crew.map((c) => c.rank), ...d.summary.map((r) => r.rank), ...view.ranks])].filter(Boolean).map((r) => [r, rankName(r)])
    const day = (key) => h('input', { type: 'date', id: `period-${key}`, value: view[key], 'aria-label': t(`common.${key}`), onchange: (e) => { view[key] = e.target.value || null; change() } })
    redraw('page', h('div', { class: 'row issues-tools' }, select(view.period, PERIODS.map((k) => [k, t(`issues.${k}`)]), (v) => {
      if (v === 'custom') Object.assign(view, span())
      view.period = v
      draw()
      byId('period').focus()
      change()
    }, { id: 'period', 'aria-label': t('issues.period') }),
    view.period === 'custom' && [day('from'), h('span', { 'aria-hidden': 'true' }, '–'), day('to')],
    several({ id: 'pick-crew', label: t('issues.crew'), all: t('issues.crew_all'), count: (n) => t('issues.crew_n', { n }), options: names, chosen: view.crew }),
    several({ id: 'pick-ranks', label: t('now.ranks'), all: t('issues.ranks_all'), count: (n) => t('now.ranks_n', { n }), options: ranks, chosen: view.ranks }),
    h('span', { class: 'bad', role: 'alert', id: 'range-wrong' }, wrong), h('span', { class: 'gap' }),
    btn([svg('pen', 14), t('issues.explain')], openWords, '', { id: 'explain' }), btn([svg('save', 14), t('issues.save_table'), h('span', { class: 'pill plain', id: 'with-words' }, t('issues.with_words'))], saveTable, '', { id: 'save-issues' })),
    h('div', { id: 'issues-result' }))
    result()
  }
  const saveTable = () => Form.once('save-issues', async () => {
    const text = kept()?.use ? words.text : undefined
    const out = await call('violations.save', { ...range(), ...(text && { text }) })
    for (const [i, file] of out.files.entries()) { await saveFile(file); say(t('file.saved', { name: out.names[i] })) }
  })

  // ---------- filling in the causes ----------
  function openFill() {
    const args = range()
    const lines = new Map(), left = new Set()
    let waiting = true, by = null, failed = false
    const key = (r) => `${r.crew_id}:${r.day.date}`
    const whole = (r) => r.activity && r.action
    const layer = Form.returnTo(openModal({ id: 'causes', wide: true, title: () => t('issues.fill_title'), body: [], again: () => { for (const r of lines.values()) paint(r); tell(); foot() }, leave: () => ![...lines.values()].some((r) => r.touched) || Form.mayDrop(),
      gone: async () => {
        // A day that got its cause elsewhere, or is no violation any more, leaves the list: saving would write over it.
        const now = new Set((await call('violations', args)).detail.filter((r) => r.day.missing).map(key))
        for (const [k, r] of lines) if (!now.has(k)) { r.el.remove(); lines.delete(k); left.add(k) }
        if (!lines.size) return 'gone.causes'
        tell()
        foot()
      } }), () => byId('fill-causes') ?? byId('period'))
    const state = h('div', { class: 'cause-state', role: 'status' }), list = h('ul', { class: 'cause-rows' })

    function pick(r) {
      const actions = BOOT.activities.find((a) => a.id === r.activity)?.actions ?? []
      const touch = () => { r.touched = true; foot() }
      return h('div', { class: 'cause-pick' },
        select(r.activity, activityOptions(), (v) => {
          r.activity = v || null
          const may = BOOT.activities.find((a) => a.id === v)?.actions ?? []
          if (!may.includes(r.action)) r.action = may.length === 1 ? may[0] : null
          touch(); paint(r); r.el.querySelector('select').focus()
        }, { 'aria-label': `${r.name}, ${dayWeek(r.day.date)}, ${t('sheet.activity')}` }),
        select(r.action, [['', t('sheet.action')], ...actions.map((a) => [a, t(`action.${a}`)])], (v) => { r.action = v || null; touch(); paint(r); r.el.querySelectorAll('select')[1].focus() }, { 'aria-label': `${r.name}, ${dayWeek(r.day.date)}, ${t('sheet.action')}`, disabled: !actions.length }),
        h('input', { value: r.remark, maxlength: 200, placeholder: t('sheet.remark'), 'aria-label': `${r.name}, ${dayWeek(r.day.date)}, ${t('sheet.remark')}`, oninput: (e) => { r.remark = e.target.value; touch() } }))
    }
    function paint(r) {
      const el = h('li', { class: `cause-row${whole(r) ? ' done' : ''}` },
        h('div', { class: 'cause-day' }, h('b', {}, r.name), h('span', { class: 'hint' }, rankName(r.rank)), h('span', { class: 'num' }, dayWeek(r.day.date))),
        h('div', { class: 'cause-what' }, strip(r.day, { scale: false }), h('div', { class: 'hint num' }, r.day.issues.filter((i) => i.level === 'red').map((i) => h('div', {}, issueText(i), ' ', spanText([i.from, i.to]))))),
        h('div', { class: 'cause-why' }, pick(r),
          r.basis.length > 0 ? h('div', { class: 'hint' }, t('issues.fill_basis', { text: r.basis.join(' / ') })) : r.why === 'no_note' && !whole(r) && h('div', { class: 't-ex' }, t('issues.fill_none')),
          r.near.length > 0 && h('div', { class: 'row cause-near' }, h('span', { class: 'hint' }, t('sheet.near_hint')), r.near.map((n) => btn(t('sheet.near', { name: n.name, activity: t(`activity.${n.activity}`) }), () => { Object.assign(r, { activity: n.activity, action: n.action, remark: r.remark || n.remark || '', touched: true }); paint(r); foot(); r.el.querySelector('select').focus() }, 'small')))))
      r.el ? r.el.replaceWith(el) : list.append(el)
      r.el = el
    }
    function add(r, got = {}) {
      const c = r.day.cause ?? {}
      const row = { ...r, activity: c.activity ?? null, action: c.action ?? null, remark: c.remark ?? '', basis: [], why: null, near: [], touched: false, ...got }
      lines.set(key(r), row)
      paint(row)
    }
    function tell() {
      state.replaceChildren(waiting ? h('div', { class: 'banner' }, spin(), h('span', {}, t('issues.fill_reading', { n: lines.size }))) : by === 'rules' || failed ? h('div', { class: 'banner warn' }, h('span', {}, t('issues.fill_rules')), h('span', { class: 'gap' }), btn(t('error.retry'), ask, 'small')) : h('p', {}, t('common.by_ai')),
        h('p', { class: 'hint' }, t('issues.fill_sent')))
    }
    function foot() {
      const n = [...lines.values()].filter(whole).length
      layer.foot(h('span', { class: 'hint' }, t('issues.fill_left', { n: lines.size - n })), h('span', { class: 'gap' }), btn(t('common.cancel'), () => layer.close()), btn(t('issues.fill_save', { n }), save, 'accent', { id: 'save-causes', disabled: !n }))
    }
    async function ask() {
      waiting = true
      failed = false
      left.clear()
      tell()
      try {
        const out = await call('causes.fill', args)
        by = out.by
        for (const got of out.rows) {
          // It got its cause elsewhere while the notes were being read.
          if (left.has(key(got))) continue
          const mine = lines.get(key(got))
          if (!mine) { add(got, { activity: got.activity, action: got.action, remark: got.remark ?? '', basis: got.basis ?? [], why: got.why, near: got.near ?? [] }); continue }
          const busy = mine.el.contains(document.activeElement)
          Object.assign(mine, { basis: got.basis ?? [], why: got.why, near: got.near ?? [] }, !busy && !mine.touched && got.activity && { activity: got.activity, action: got.action, remark: got.remark ?? '' })
          if (!busy) paint(mine)
        }
      } catch (e) { failed = true; sayError(e) }
      waiting = false
      if (!layers.includes(layer)) return
      tell()
      foot()
    }
    const save = () => Form.once('save-causes', async () => {
      const rows = [...lines.values()].filter(whole).map((r) => ({ crew_id: r.crew_id, date: r.day.date, activity: r.activity, action: r.action, remark: r.remark.trim() }))
      const out = await call('causes.save', { rows })
      layer.drop()
      say(t('issues.fill_saved', { n: out.n ?? rows.length }))
      await reload()
    })
    // The days are there at once, so a person can begin while the notes are being read.
    for (const r of d.detail) if (r.day.missing && !r.future) add(r)
    layer.body(state, list)
    foot()
    ask()
  }

  // ---------- writing it out ----------
  function openWords() {
    const args = range()
    let key = wordsKey(), mine = kept() ?? { key, text: '', by: null, use: false }, waiting = false, old = false
    const text = h('textarea', { id: 'explain-text', rows: 9, maxlength: 4000, 'aria-label': t('issues.explain_title'), oninput: (e) => { mine.text = e.target.value; mine.edited = true; words = mine; foot() } })
    const state = h('div', { role: 'status' })
    const layer = Form.returnTo(openModal({ id: 'words', title: () => t('issues.explain_title'), again: () => { text.setAttribute('aria-label', t('issues.explain_title')); show() }, live: follow, body: () => [h('p', { class: 'hint num' }, rangeText()), state, text, h('p', { class: 'hint' }, t('issues.explain_hint')), h('p', { class: 'hint' }, t('issues.explain_sent'))] }), () => byId('explain'))
    const foot = () => layer.foot(btn([svg('copy', 14), t('issues.copy')], copy, 'quiet', { disabled: waiting || !mine.text.trim() }), btn([svg('redo', 14), t('issues.again')], write, 'quiet', { id: 'explain-again', disabled: waiting }), h('span', { class: 'gap' }), btn(t('issues.in_file'), use, 'accent', { id: 'explain-use', disabled: waiting || !mine.text.trim() }))
    /** The numbers changed under the window: the text stays, and the person is told to look at it again. */
    function follow() {
      if (key === wordsKey()) return
      mine.key = key = wordsKey()
      old = true
      show()
    }
    function show() {
      text.value = mine.text
      text.readOnly = waiting
      state.replaceChildren(...(waiting ? [h('div', { class: 'banner' }, spin(), h('span', {}, t('issues.explain_reading', { n: d.bad_days })))] : [mine.by === 'rules' && h('div', { class: 'banner warn' }, t('issues.explain_rules')), old && h('div', { class: 'banner warn' }, t('issues.explain_moved'))].filter(Boolean)))
      foot()
    }
    async function write() {
      if (mine.edited && mine.text.trim() && !await Form.mayDrop()) return
      waiting = true
      old = false
      show()
      try {
        const out = await call('explain', args)
        mine = words = { key, text: out.text, by: out.by, use: false }
      } catch (e) { sayError(e) }
      waiting = false
      if (!layers.includes(layer)) return
      show()
      result()
    }
    async function copy() {
      try { await navigator.clipboard.writeText(text.value) } catch {
        // The app may not allow it: the older way.
        text.select()
        if (!document.execCommand('copy')) return say(t('error.failed'), { error: true })
      }
      say(t('issues.copied'))
    }
    function use() {
      mine.use = true
      words = mine
      layer.drop()
      result()
      say(t('issues.in_file_done'), { ms: 6000, act: [t('issues.save_table'), saveTable] })
    }
    mine.text ? show() : write()
  }

  return { open, draw, refresh: open, leave: async () => true, at: () => view.tab === 'detail' ? ['detail'] : [], args: ([tab]) => ({ tab: tab === 'detail' ? tab : 'summary' }) }
})()
