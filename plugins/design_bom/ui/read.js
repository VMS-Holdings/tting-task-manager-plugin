// Windows where the AI reads or writes. Nothing it gives is kept before the person has looked at it.
const READS = { change: { text: '' }, reply: { text: '' } }
const LANGS = ['ko', 'en', 'ja', 'zh-Hans', 'es', 'fr', 'pt-BR']
const langName = (code) => { const n = new Intl.DisplayNames([code], { type: 'language' }).of(code); return n[0].toUpperCase() + n.slice(1) }

/** What the reader said about its own answer. */
const readNotes = (out) => [out.by === 'rules' && note('', 'warn', h('span', {}, t('common.by_rules'))), out.cut && note('', 'warn', h('span', {}, t('common.cut'))), (out.notes ?? []).map((key) => note('', 'warn', h('span', {}, t(key))))]
/**
 * A window with a field for a text and what was found in it. Closing it does not stop the reading: a line says when it is done.
 * method, args(text), took(out): makes what `found(R, draw)` shows. use(R, close): takes it. why(R): what keeps it from being taken.
 */
function readWindow(R, { title, hint, holder, busy, method, args, took, found, useText, use, why }) {
  const w = dialog((close) => ({
    title,
    body: [
      h('textarea', { id: 'ai-text', rows: R.out ? 3 : 8, 'data-first': true, 'aria-label': hint, placeholder: holder, value: R.text, oninput: (e) => { R.text = e.target.value } }),
      R.job?.live && h('div', { class: 'below' }, waitingLine(busy, () => { R.job.stop(); w.draw() })),
      R.error && h('div', { class: 'below' }, note('red', 'bad', h('span', {}, R.error))),
      R.out && !R.job?.live && h('div', { class: 'below' }, readNotes(R.out), found(R, () => w.draw())),
    ],
    foot: [h('span', { class: 'dim small foot-hint' }, R.job?.live ? t('read.close_ok') : t('read.promise')), h('span', { class: 'gap' }),
      btn(t(R.out ? 'read.again' : 'read.run'), run, { cls: R.out ? '' : 'main', icon: 'ai', id: 'ai-run', why: R.job?.live && t('read.busy') }),
      R.out && !R.job?.live && btn(useText(R), () => use(R, close), { cls: 'main', id: 'ai-use', why: why(R) })],
  }), { cls: 'reader' })
  const open = () => readWindow(R, { title, hint, holder, busy, method, args, took, found, useText, use, why })
  function run() {
    if (!R.text.trim()) return say(t('error.text'))
    Object.assign(R, { out: null, error: null })
    const done = () => { if (w.box.isConnected) w.draw(); else if (!R.stopped) say(t(R.error ? 'read.failed_far' : 'read.done_far'), { error: !!R.error, act: [t('common.open'), open], ms: 12000 }) }
    R.stopped = false
    R.job = asking(method, args(R.text), { done: (out) => { R.out = out; took(R); done() }, failed: (e) => { R.error = problem(e); done() } })
    const stop = R.job.stop
    R.job.stop = () => { R.stopped = true; stop() }
    w.draw()
  }
  return w
}
const quoted = (text) => text && h('q', { class: 'small dim quote' }, text)

// ---------- a change order from a text ----------
function readChange() {
  const R = READS.change
  const target = NOW.name === 'change' ? CE : null
  if (R.target !== target) { R.job?.stop(); Object.assign(R, { target, out: null, error: null, job: null }) }
  readWindow(R, {
    title: t('read.change_title'), hint: t('read.change_hint'), holder: t('read.change_holder'), busy: t('read.change_busy'), method: 'ai.change', args: (text) => ({ text }),
    took(R) {
      const o = R.out
      R.on = { name: !!o.name && !target?.name.trim(), descr: !!o.descr && !target?.descr.trim(), kind: !!o.kind && (!target || !target.lines.length), eff: o.eff.by_date || o.eff.by_lot, lines: new Set(o.lines.filter((l) => l.item.lock?.state !== 'open').map((l) => l.item.id)), suppliers: new Set(o.suppliers.map((s) => s.id)) }
    },
    found(R, draw) {
      const o = R.out, on = R.on
      const flag = (key, name, body, quote) => h('div', { class: 'found' }, h('input', { type: 'checkbox', checked: on[key], 'aria-label': name, onchange: (e) => { on[key] = e.target.checked; draw() } }), h('span', { class: 'dim' }, name), h('div', {}, body, quoted(quote)))
      const many = (key, id, name, body, quote, why) => h('div', { class: 'found' }, h('input', { type: 'checkbox', checked: on[key].has(id), disabled: !!why, 'aria-label': body.textContent, onchange: (e) => { e.target.checked ? on[key].add(id) : on[key].delete(id); draw() } }), h('span', { class: 'dim' }, name), h('div', {}, body, why && h('div', { class: 'small amber-text' }, why), quoted(quote)))
      const words = effectWords(o.eff).map(([x]) => x).join(' · ')
      return h('div', { class: 'box founds' },
        o.name && flag('name', t('field.name'), h('b', {}, o.name)), o.kind && flag('kind', t('change.kind'), t(`eco.${o.kind}`)), o.descr && flag('descr', t('field.descr'), h('span', { class: 'said-text' }, o.descr)),
        o.lines.map((l) => many('lines', l.item.id, t(`kind.${l.item.kind}`), h('span', {}, h('span', { class: 'num dim' }, l.item.number), ' ', l.item.name), l.quote, l.item.lock?.state === 'open' && t('common.locked_in', { number: l.item.lock.number }))),
        words && flag('eff', t('change.effect'), words, o.eff_quote), o.suppliers.map((s) => many('suppliers', s.id, t('del.supplier'), h('span', {}, s.name), s.quote)),
        o.missing.length > 0 && h('div', { class: 'found miss' }, svg('warn', 15), h('span', { class: 'dim' }, t('read.missing')), h('div', {}, o.missing.join(', '), h('div', { class: 'small dim' }, t('read.missing_body')))),
        !o.name && !o.descr && !o.lines.length && !words && !o.suppliers.length && !o.missing.length && h('p', { class: 'dim pad center' }, t('read.nothing')))
    },
    useText: () => t('read.use_change'),
    why: (R) => !(R.on.name || R.on.descr || R.on.kind || R.on.eff || R.on.lines.size || R.on.suppliers.size) && t('read.choose_first'),
    async use(R, close) {
      const o = R.out, on = R.on
      const fill = { ...(on.name && { name: o.name }), ...(on.descr && { descr: o.descr }), ...(on.kind && { kind: o.kind }), ...(on.eff && { eff: o.eff, eff_quote: o.eff_quote }), lines: o.lines.filter((l) => on.lines.has(l.item.id)), suppliers: o.suppliers.filter((s) => on.suppliers.has(s.id)), missing: o.missing }
      close()
      if (target && CE === target) { fillChange(fill); touchChange(); changePane(true); say(t('read.filled')) } else if (!await newChange({ prefill: fill })) return
      READS.change = { text: '' }
    },
  })
}

// ---------- a supplier's reply ----------
function readReply({ delivery } = {}) {
  const R = READS.reply
  if (R.delivery !== delivery) { R.job?.stop(); Object.assign(R, { delivery, out: null, error: null, job: null }) }
  readWindow(R, {
    title: t('read.reply_title'), hint: t('read.reply_hint'), holder: t('read.reply_holder'), busy: t('read.reply_busy'), method: 'ai.reply', args: (text) => ({ text, ...(delivery != null && { delivery }) }),
    took(R) { for (const r of R.out.rows) Object.assign(r, { on: !!r.kind && !(r.said_rev && r.said_rev !== r.rev), day: r.day ?? '', time: r.time ?? '', person: r.person ?? '' }) },
    found(R, draw) {
      const o = R.out
      return [o.rows.length ? o.rows.map((r, n) => h('div', { class: `box reply${r.on ? '' : ' faded'}`, 'data-id': r.line ?? n },
        h('div', { class: 'reply-head' }, h('input', { type: 'checkbox', checked: r.on, 'aria-label': `${r.supplier.name} ${r.item.name}`, onchange: (e) => { r.on = e.target.checked; draw() } }), h('b', {}, r.supplier.name), h('span', { class: 'num dim' }, r.item.number), h('span', { class: 'cut' }, r.item.name), h('b', { class: 'num' }, revText(r.rev))),
        quoted(r.quote), r.said_rev && r.said_rev !== r.rev && h('p', { class: 'small amber-text' }, t('read.other_rev', { said: r.said_rev, rev: revText(r.rev) })),
        h('div', { class: 'reply-fields' }, pick(t('del.which'), r.kind ?? '', [['', t('read.choose')], ['opened', t('pair.opened')], ['confirmed', t('pair.latest')]], (v) => { r.kind = v || null; r.on = !!v; draw() }, { class: r.on && !r.kind ? 'bad' : null }),
          h('input', { type: 'date', value: r.day, max: S.today, 'aria-label': t('field.day'), class: r.on && !r.day ? 'bad' : null, onchange: (e) => { r.day = e.target.value; drawSoon(draw) } }), h('input', { type: 'time', value: r.time, 'aria-label': t('field.time'), onchange: (e) => { r.time = e.target.value } }),
          h('input', { type: 'text', value: r.person, placeholder: t('del.person'), 'aria-label': t('del.person'), oninput: (e) => { r.person = e.target.value } })))) : h('p', { class: 'dim pad center' }, t('read.reply_none')),
        o.missing.length > 0 && note('', 'warn', h('span', {}, t('read.missing_reply', { names: o.missing.join(', ') })))]
    },
    useText: (R) => t('read.use_reply', { n: R.out.rows.filter((r) => r.on).length }),
    why: (R) => { const on = R.out.rows.filter((r) => r.on); return [!on.length && t('read.choose_first'), on.some((r) => !r.kind) && t('read.kind_first'), on.some((r) => !r.day) && t('change.day_first')] },
    async use(R, close) {
      const rows = R.out.rows.filter((r) => r.on).map((r) => ({ line: r.line, kind: r.kind, day: r.day, time: r.time || null, person: r.person.trim(), note: r.quote }))
      const out = await act(() => call('deliveries.ack', { rows }))
      if (!out) return
      close()
      READS.reply = { text: '' }
      sayAcked(out)
    },
  })
}

// ---------- what changed, in words ----------
/** kind: change or delivery with `id`, or `refs` of a comparison. use(text): where the text goes. Without it the text can only be copied. */
function wordsDialog({ kind, id, refs, use }) {
  const W = { lang, text: '', copied: '', by: null, error: null, job: null }
  const w = dialog((close) => ({
    title: t('read.words_title'),
    body: [
      h('div', { class: 'tools' }, pick(t('read.words_lang'), W.lang, LANGS.map((x) => [x, langName(x)]), (v) => { W.lang = v }, { id: 'words-lang' }), btn(t(W.by ? 'read.words_again' : 'read.words_run'), run, { cls: W.by ? '' : 'main', icon: 'ai', id: 'ai-run', why: W.job?.live && t('read.busy') })),
      W.job?.live && waitingLine(t('read.words_busy'), () => { W.job.stop(); w.draw() }), W.error && note('red', 'bad', h('span', {}, W.error)), W.by === 'rules' && !W.job?.live && note('', 'warn', h('span', {}, t('read.words_rules'))),
      h('textarea', { rows: 9, id: 'ai-text', 'aria-label': t('read.words_title'), placeholder: t('read.words_holder'), value: W.text, oninput: (e) => { W.text = e.target.value } }),
    ],
    foot: [h('span', { class: 'dim small foot-hint' }, t('read.words_promise')), h('span', { class: 'gap' }), btn(t('common.copy'), () => W.text.trim() ? (W.copied = W.text, copyText(W.text)) : say(t('read.words_first')), { icon: 'copy' }),
      use && btn(t('read.words_use'), () => { if (!W.text.trim()) return say(t('read.words_first')); close(); use(W.text) }, { cls: 'main', id: 'ai-use' })],
  }), { closed: () => W.job?.stop(), sure: () => !W.text.trim() || W.text === W.copied || throwAway() })
  function run() {
    const before = W.text
    W.error = null
    W.job = asking('ai.words', { kind, ...(id != null && { id }), ...(refs && { refs }), lang: W.lang }, {
      // What was typed while it was writing stays above.
      done: (out) => { W.by = out.by; W.text = W.text === before ? out.text : `${W.text}\n\n${out.text}`; if (w.box.isConnected) { w.box.querySelector('textarea').value = W.text; w.draw() } },
      failed: (e) => { W.error = problem(e); if (w.box.isConnected) w.draw() },
    })
    w.draw()
  }
  return w
}
