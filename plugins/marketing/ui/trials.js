// Trial reels: an own reel filmed again with one thing changed, compared at the same age.
const PARTS = ['hook', 'place', 'flow', 'format']
const tryable = () => S.reels.filter((r) => !r.trial).sort((a, b) => b.won - a.won || (b.score ?? -1) - (a.score ?? -1))

function openVersion(base) {
  const state = { base: String((base ?? tryable()[0]).id), part: 'hook', hook: '', place: '', flow: '', format: '' }
  const b = boxes(state)
  const reel = () => S.reels.find((r) => String(r.id) === state.base)
  const suggest = async () => {
    const mine = P, asked = `${state.base}:${state.part}`
    mine.asking_ai = true
    mine.options = null
    drawPanel()
    let options = null
    try { ({ options } = await call('version.suggest', { reel_id: Number(state.base), part: state.part })) } catch (e) { sayError(e) }
    if (P !== mine) return
    mine.asking_ai = false
    if (asked === `${state.base}:${state.part}`) mine.options = options
    drawPanel()
  }
  const clean = () => { P.options = null; P.bad = {}; drawPanel() }
  openPanel({
    title: t('version.new'), state, first: '#part-hook', alive: () => !!reel(),
    make: () => {
      const r = reel(), now = r[state.part]
      return [
        field('base', t('version.base'), select(state.base, tryable().map((x) => [String(x.id), x.won ? `★ ${x.name}` : x.name]), (v) => { state.base = v; clean() }, { id: 'f-base' })),
        h('div', { class: 'field', role: 'group', 'aria-label': t('version.part') }, h('span', { class: 'name' }, t('version.part')),
          h('div', { class: 'segs' }, PARTS.map((p) => h('button', { class: 'seg', type: 'button', id: 'part-' + p, 'aria-pressed': String(state.part === p), onclick: () => { state.part = p; clean() } }, t('field.' + p)))),
          hint(t('version.one'))),
        now && h('div', { class: 'field' }, h('span', { class: 'name' }, t('version.now')), h('p', { class: 'was' }, now)),
        partBox(b, state.part),
        P.bad.text && h('span', { class: 'bad', role: 'alert' }, t(P.bad.text)),
        h('div', {}, btn([P.asking_ai && spin(), t(P.asking_ai ? 'version.asking' : 'version.ask')], suggest, 'small', { id: 'suggest', disabled: P.asking_ai })),
        P.options && h('div', { class: 'options' }, P.options.map((o, n) => h('button', { class: 'option', type: 'button', id: 'option-' + n, onclick: () => { state[state.part] = o; P.bad = {}; drawPanel() } }, o))),
        h('p', { class: 'hint' }, t('trials.anew'))]
    },
    after: () => { if (U.tab !== 'trials') { setTab('trials'); byId('tab-trials').focus() } },
    submit: submitWith(() => call('idea.save', { reel_id: Number(state.base), part: state.part, text: state[state.part] }), 'version.saved'),
  })
}

function drawTrials() {
  const none = S.account.trial === false, list = tryable()
  put('at-trials',
    h('section', { class: 'part' },
      h('header', {}, h('h2', {}, t('trials.title')), list.length > 0 && btn(t('version.new'), () => openVersion(), 'small', { id: 'new-version' })),
      h('p', { class: 'sub2' }, t('trials.hint')),
      h('p', { class: 'sub2' }, t('trials.anew'), ' ', link(t('trials.help'), () => openUrl(TRIAL_HELP), { id: 'trial-rules' })),
      none && h('div', { class: 'note' }, h('span', {}, trialText()))),
    S.trials.length ? S.trials.map(trialCard) : h('p', { class: 'empty' }, t(list.length ? 'trials.empty' : 'trials.empty_reels')))
}
function trialCard(x) {
  const lead = x.rows.find((r) => x.verdict === 'lead' && r.idea_id === x.lead)
  const base = S.reels.find((r) => r.id === x.base_id)
  const said = x.verdict === 'lead' ? t(x.lead ? 'verdict.lead' : 'verdict.lead_base', { text: lead?.text ?? '' }) : t('verdict.' + x.verdict)
  return h('article', { class: 'card', 'data-id': x.base_id },
    h('header', {}, link(x.name, () => openReel(base), { class: 'link who', id: 'base-' + x.base_id })),
    h('p', { class: 'verdict' + (x.verdict === 'lead' ? ' on' : '') }, said),
    h('div', { class: 'table trial', role: 'table', 'aria-label': x.name },
      h('div', { class: 'tr heads', role: 'row' }, ['trials.what', 'field.views', 'num.score', 'num.rate', 'field.follows_short', null].map((k) => h('span', { role: 'columnheader' }, k && t(k)))),
      x.rows.map((r) => trialRow(x, r, r === lead))),
    h('footer', {}, btn(t('version.more'), () => openVersion(base), 'small', { id: 'more-' + x.base_id })))
}
function trialRow(x, r, lead) {
  const idea = r.idea_id && S.ideas.find((i) => i.id === r.idea_id), reel = r.reel_id && S.reels.find((i) => i.id === r.reel_id)
  const fig = (label, v) => h('span', { role: 'cell', class: 'fig', 'data-label': t(label) }, v)
  const ready = r.state === 'ready'
  return h('div', { class: 'tr' + (lead ? ' lead' : ''), role: 'row', 'data-id': r.idea_id ?? 'base' },
    h('span', { role: 'cell', class: 'who' }, idea ? [tag(t('field.' + r.changed)), ' ', link(r.text, () => openIdea(idea), { class: 'link plain', id: 'version-' + idea.id })] : t('trials.base'),
      ready && h('small', {}, t(r.trial ? 'trials.at_trial' : 'trials.at', { n: Math.round(r.age_hours / 24) })),
      r.left_out && h('small', {}, t('trials.out_' + r.left_out))),
    ready ? [fig('field.views', count(r.views)), fig('num.score', count(r.score)), fig('num.rate', r.rate == null ? t('num.none') : one(r.rate)), fig('field.follows_short', r.follows == null ? t('num.none') : count(r.follows))]
      : h('span', { role: 'cell', class: 'span sub2' }, r.state === 'todo' ? t('trials.todo') : r.state === 'waiting' ? t('trials.waiting', { n: r.hours_left }) : t('trials.no_numbers')),
    h('span', { role: 'cell', class: 'end' }, r.state === 'todo' ? btn(t('posted.keep'), () => openPosted(idea), 'small', { id: 'posted-' + idea.id })
      : reel && r.state !== 'waiting' && !reel.insta ? btn(t('trials.numbers'), () => openReel(reel, { at: 'views' }), 'small quiet', { id: 'numbers-' + reel.id }) : null))
}
