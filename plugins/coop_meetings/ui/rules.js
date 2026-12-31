// The rules of the co-op: what a new meeting begins with, and finding them in the articles.
const RULE = { mine: null, was: null, v: null, find: false }
const ruleDirty = () => !!RULE.mine && JSON.stringify(RULE.mine) !== RULE.was
const FOR = {
  meeting: ['quorum', 'ordinary', 'special', 'sign_members', 'notice_days'], board: ['board_quorum', 'board_vote', 'board_sign'], proxy: ['proxy_kinds', 'holder_max', 'holder_who', 'deadline'],
}
/** `rules` is changed in place. `board`: only what a meeting of that kind goes by; left out, all of them. */
function rulesForm(rules, { board, onchange, disabled = false } = {}) {
  const set = (key, v, again) => { rules[key] = v; onchange?.(key); if (again) redraw() }
  const number = (key, value, onset, label, max = 1000) => input(value, { id: `rule-${key}`, type: 'number', min: 1, max, step: 1, disabled, 'aria-label': label, oninput: (e) => { if (e.target.value !== '') onset(Number(e.target.value)) } })
  const rule = (key) => {
    const r = rules[key]
    return h('fieldset', { class: 'f' }, h('legend', {}, t(`rules.${key}`)), h('div', { class: 'rule' },
      r.of && select(r.of, ['present', 'all'].map((x) => [x, t(`rules.of_${x}`)]), { id: `rule-${key}-of`, disabled, 'aria-label': `${t(`rules.${key}`)} ${t(`rules.of_${r.of}`)}`, onchange: (e) => set(key, { ...r, of: e.target.value }, true) }),
      select(r.t, [['majority', t('rules.majority')], ['fraction', t('rules.fraction')]], { id: `rule-${key}-t`, disabled, 'aria-label': t(`rules.${key}`), onchange: (e) => set(key, { t: e.target.value, ...(e.target.value === 'fraction' ? { a: 2, b: 3 } : {}), ...(r.of ? { of: r.of } : {}) }, true) }),
      r.t === 'fraction' && h('span', { class: 'frac' }, number(`${key}-a`, r.a, (a) => { r.a = a; onchange?.(key) }, t('rules.a'), 100), '/', number(`${key}-b`, r.b, (b) => { r.b = b; onchange?.(key) }, t('rules.b'), 100))))
  }
  const ticks = (key, all, label) => h('fieldset', { class: 'f' }, h('legend', {}, t(`rules.${key}`)), h('div', { class: 'ticks' }, all.map((x) => tick(label(x), rules[key].includes(x), (on) => set(key, all.filter((y) => (y === x ? on : rules[key].includes(y)))), { id: `rule-${key}-${x}`, disabled }))))
  const count = (key, unit) => h('div', { class: 'f' }, h('label', { for: `rule-${key}` }, t(`rules.${key}`)), h('div', { class: 'count' }, number(key, rules[key], (n) => set(key, n), t(`rules.${key}`)), h('span', {}, t(`rules.${unit}`))))
  const choose = (key, options, cls) => field(t(`rules.${key}`), select(rules[key], options, { id: `rule-${key}`, disabled, onchange: (e) => set(key, e.target.value) }), { cls })
  const make = {
    proxy_kinds: () => ticks('proxy_kinds', KINDS, (k) => t(`kind.${k}`)), holder_who: () => ticks('holder_who', ['member', 'family'], (k) => t(`rules.holder_${k}`)),
    holder_max: () => count('holder_max', 'people'), sign_members: () => count('sign_members', 'people'), notice_days: () => count('notice_days', 'days_before'),
    deadline: () => choose('deadline', ['before_start', 'day_before', 'any'].map((x) => [x, t(`rules.${x}`)])), board_sign: () => choose('board_sign', [['all', t('rules.sign_all')], ['picked', t('rules.sign_picked')]], 'wide'),
  }
  const part = (name) => [h('h3', {}, t(`rules.group_${name}`)), h('div', { class: 'grid' }, FOR[name].map((key) => (make[key] ? make[key]() : rule(key))))]
  return h('div', { class: 'rules' }, board !== true && part('meeting'), board !== false && part('board'), part('proxy'))
}

const RULES = {
  dirty: ruleDirty,
  left() { RULE.mine = null },
  load: () => call('rules.get'),
  draw(d) {
    if (!ruleDirty()) {
      const mine = JSON.parse(JSON.stringify({ name: d.name, rules: d.rules, sources: d.sources ?? {} }))
      Object.assign(RULE, { mine, was: JSON.stringify(mine), v: d.v })
    }
    const mine = RULE.mine
    const foot = () => [ruleDirty() && h('span', { class: 'dim small' }, t('rules.unsaved')), btn(t('act.save'), saveRules, 'main', { id: 'save-rules', disabled: !ruleDirty() })].filter(Boolean)
    // A value set by hand is no longer the one the articles were read for.
    const touched = (key) => { if (key) delete mine.sources[key]; byId('rules-foot')?.replaceChildren(...foot()) }
    const sources = Object.entries(mine.sources).filter(([, s]) => s?.quote)
    return [h('div', { class: 'top' }, icoBtn('back', t('act.back'), () => go(''), { id: 'back' }), h('h1', {}, t('rules.title'))),
      h('div', { class: 'two wide-left' },
        h('section', { class: 'card' }, note('calm', t('rules.caution')), h('div', { class: 'spaced' }, field(t('rules.name'), input(mine.name, { id: 'coop-name', maxlength: 100, oninput: (e) => { mine.name = e.target.value; touched() } }))),
          rulesForm(mine.rules, { onchange: touched }), h('p', { class: 'dim small' }, t('rules.scope')), h('div', { class: 'foot', id: 'rules-foot' }, foot())),
        h('div', { class: 'stack' }, findCard(mine),
          sources.length > 0 && h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('rules.clauses'))), h('ul', { class: 'quotes' }, sources.map(([key, s]) => h('li', {}, h('b', {}, `${t(`rules.${key}`)} · ${valueText(key, mine.rules[key])}`), h('p', { class: 'dim small' }, [s.article, s.quote].filter(Boolean).join(' · ')))))),
          d.sample && h('section', { class: 'card' }, btn(t('rules.sample_clear'), clearSample, 'stop', { id: 'clear-sample' }))))]
  },
}
async function clearSample() {
  if (!(await confirmAsk(t('rules.sample_ask'), t('rules.sample_body'), t('rules.sample_clear'), true))) return
  await change(() => call('sample.clear'), { said: t('said.deleted') })
}
async function saveRules() {
  if (!ruleDirty()) return
  const mine = RULE.mine
  await change(async () => {
    const out = await saveOver({ was: { v: RULE.v }, mine: { name: mine.name, ...mine.rules }, labels: { name: [t('rules.name')], ...Object.fromEntries(Object.keys(mine.rules).map((k) => [k, [t(`rules.${k}`), (v) => valueText(k, v)]])) }, send: async (v) => {
      const got = await call('rules.save', { ...mine, v })
      return got.conflict?.now ? { conflict: { now: { ...got.conflict.now, ...got.conflict.now.rules } } } : got
    } })
    RULE.mine = null
    return out ?? { conflict: true }
  }, { said: t('said.saved') })
}
/** The articles themselves are not kept: only the values the person takes, with the sentence each is from. */
function findCard(mine) {
  const me = job('rules') ?? {}
  const box = JOBS['rules-text'] ??= { text: '', file: null }
  const read = () => {
    if (!box.file && !box.text.trim()) return byId('rules-text')?.focus()
    const what = box.file ? { name: box.file.name, data: box.file.data } : { text: box.text }
    askModel('rules', () => call('ai.rules', what), { done: () => { box.text = ''; box.file = null } })
  }
  const file = h('input', { type: 'file', class: 'away', id: 'rules-file', accept: '.txt,.docx,.md', tabindex: -1, 'aria-hidden': 'true', onchange: async (e) => {
    const f = e.target.files[0]
    if (!f) return
    if (f.size > 5e6) return say(t('error.file_big'))
    try { box.file = { name: f.name, data: await readBase64(f) }; redraw() } catch (err) { sayError(err) }
  } })
  const found = me.out?.found ?? []
  const take = (f) => { mine.rules[f.key] = f.value; mine.sources[f.key] = { article: f.article, quote: f.quote }; redraw() }
  return h('section', { class: 'card', id: 'find' }, h('header', {}, h('h2', {}, t('rules.find'))),
    me.busy ? busyNote(t('rules.busy'), 'rules') : [
      h('p', { class: 'dim small' }, t('rules.find_hint')),
      box.file ? h('div', { class: 'line spaced' }, chip(box.file.name), link(t('act.remove'), () => { box.file = null; redraw() })) : h('textarea', { id: 'rules-text', rows: 6, 'aria-label': t('rules.find'), value: box.text, oninput: (e) => { box.text = e.target.value } }),
      h('p', { class: 'dim small' }, t('rules.sent')),
      h('div', { class: 'line' }, btn([svg('spark', 14), t('rules.read')], read, 's', { id: 'rules-read' }), btn(t('bring.choose'), () => file.click(), 's quiet', { id: 'rules-choose' }), file)],
    me.error && note('stop', me.error),
    me.out && [me.out.by === 'rules' && note('stop', t('rules.failed')), me.out.by !== 'rules' && me.out.failed_parts > 0 && note('wait', t('rules.part', { n: me.out.failed_parts })),
      found.length > 0 && h('ul', { class: 'quotes', id: 'found-rules' }, found.map((f) => {
        const same = JSON.stringify(mine.rules[f.key]) === JSON.stringify(f.value) && mine.sources[f.key]?.quote === f.quote
        return h('li', { 'data-id': `found-${f.key}` }, h('b', {}, t(`rules.${f.key}`)), h('p', {}, `${t('rules.now')}: ${valueText(f.key, mine.rules[f.key])}`), h('p', {}, `${t('rules.found')}: `, h('b', {}, valueText(f.key, f.value))), h('p', { class: 'dim small' }, [f.article, f.quote].filter(Boolean).join(' · ')), btn(t(same ? 'act.used' : 'act.use'), () => take(f), 's', { disabled: same }))
      })),
      me.out.missing?.length > 0 && h('p', { class: 'dim small' }, `${me.out.missing.map((k) => t(`rules.${k}`)).join(', ')}: ${t('rules.missing')}`),
      me.out.clauses?.length > 0 && [h('h3', {}, t('rules.clauses')), h('ul', { class: 'quotes' }, me.out.clauses.map((c) => h('li', {}, h('p', { class: 'small pre' }, c))))]])
}
