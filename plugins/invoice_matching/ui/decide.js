// The panel where a person decides about an invoice, what happened to it, and the letter that asks the supplier.
const PICKS = ['hold', 'rejected', 'approved']
const LETTER_LANGS = ['en', 'ja', 'zh-Hans', 'ko', 'es', 'fr', 'pt-BR']

function openDecide() {
  if (!INV?.base.id || OPENED.length) return
  const me = INV
  let tab = 'decide', picked = '', changed = false, busy = false, error = ''
  let opinion = me.base.state === 'hold' ? me.base.opinion ?? '' : ''
  const first = opinion
  /** Why a choice cannot be made now, or nothing. */
  const whyNot = (k) => {
    if (k !== 'approved') return ''
    const { result: res, reasons, reading } = me.base
    if (['waiting', 'reading'].includes(reading)) return t('decide.no_reading')
    if (res === 'stop') return t('decide.no_stop')
    const missing = reasons.filter((r) => r.code === 'missing').map((r) => t(`field.${r.field ?? r.vars?.field}`))
    return missing.length ? t('decide.no_missing', { fields: missing.join(', ') }) : ''
  }
  const needsOpinion = () => (picked === 'rejected' || (picked === 'approved' && me.base.result !== 'ok')) && !opinion.trim()
  const isReady = () => !!picked && !busy && !hasDraft() && !whyNot(picked) && !needsOpinion()
  const sync = () => { byId('confirm').disabled = !isReady(); byId('need-opinion').hidden = !needsOpinion() }
  async function confirm() {
    if (!isReady()) return
    const seen = { result: me.base.result, total: me.base.set.total }, state = picked, next = me.side.next_new
    busy = true; error = ''
    w.redraw()
    try {
      const a = await call('invoice.decide', { id: me.base.id, state, opinion: opinion.trim(), seen })
      busy = false
      if (a.changed) {
        changed = true; picked = ''
        if (me === INV) { takeInvoice({ ...me.side, ...a.changed }); drawInvoice() }
        return w.redraw()
      }
      if (me === INV) { takeInvoice({ ...me.side, ...a.invoice }); drawInvoice() }
      w.close(true)
      say(t(`decide.done_${state}`), { act: next && next !== me.base.id ? [t('decide.next'), () => goTo(`invoices/${next}`)] : null, ms: 9000 })
      refresh()
    } catch (e) { busy = false; error = errorText(e); w.redraw() }
  }
  async function reopen() {
    if (busy) return
    busy = true
    w.redraw()
    const a = await change('reopen', 'invoice.reopen', {})
    busy = false; picked = ''; opinion = ''
    if (!a) return w.redraw()
    say(t('decide.reopened'))
    w.redraw()
    refresh()
  }
  const show = (k) => { tab = k; w.redraw(); byId(k === 'history' ? 'history' : 'tab-decide').focus() }
  const tabBtn = (k, id) => h('button', { type: 'button', role: 'tab', class: 'tab', id, 'aria-selected': tab === k, onclick: () => show(k), onkeydown: (e) => { if (['ArrowLeft', 'ArrowRight'].includes(e.key)) show(tab === 'decide' ? 'history' : 'decide') } }, t(`decide.${k === 'decide' ? 'title' : 'history'}`))
  const said = (words, act) => {
    const { state, decided } = me.base
    return h('div', { class: 'decided' }, h('div', { class: 'bar' }, pill(state), decided?.at && h('span', { class: 'sub' }, when(decided.at)), h('span', { class: 'gap' }), act), words && h('p', {}, words))
  }
  const facts = () => h('div', { class: `note ${me.base.result}` }, result(me.base.result), me.base.reasons.length > 0 && h('ul', {}, me.base.reasons.map((r) => h('li', {}, reason(r)))))
  const w = openHere({
    id: 'decide-panel', side: true, label: t('decide.title'), keep: () => opinion.trim() !== first.trim(),
    draw: () => {
      const locked = ['approved', 'rejected'].includes(me.base.state), blocked = whyNot('approved'), unsaved = hasDraft()
      const head = [h('div', { class: 'bar', role: 'tablist' }, tabBtn('decide', 'tab-decide'), tabBtn('history', 'history')), h('span', { class: 'gap' }), icoBtn('x', t('act.close'), () => w.close(), { class: 'icon close' })]
      if (tab === 'history') return { head, body: historyOf(me.side.events ?? []) }
      const reopenBtn = btn([busy && spin(), t('decide.reopen')], reopen, '', { id: 'reopen', disabled: busy })
      if (locked) return { head, body: [facts(), said(me.base.opinion)], foot: reopenBtn }
      return {
        head,
        body: [changed && h('p', { class: 'note look', role: 'alert' }, t('decide.changed')), facts(), me.base.state === 'hold' && said('', reopenBtn),
          h('label', { class: 'lab' }, t('decide.opinion'), h('textarea', { class: 'field', id: 'opinion', rows: 4, maxlength: 2000, autofocus: true, placeholder: t('decide.opinion_hint'), value: opinion, oninput: (e) => { opinion = e.target.value; sync() } }))],
        foot: [
          error && h('p', { class: 'why', role: 'alert' }, error),
          unsaved && h('div', { class: 'why bar' }, h('span', { class: 'gap' }, t('decide.no_unsaved')), btn(t('act.save'), async () => { await saveInvoice(); if (OPENED.includes(w)) w.redraw() }, 'small', { id: 'decide-save' })),
          !unsaved && blocked && h('div', { class: 'why bar' }, h('span', { class: 'gap', id: 'why-not' }, blocked), me.base.result === 'stop' && btn(t('field.account'), async () => { if (await w.close()) setTimeout(() => byId('account-how')?.focus()) }, 'small', { id: 'to-account' })),
          h('div', { class: 'three' }, PICKS.map((k) => h('button', { type: 'button', class: `pick ${k}`, id: `pick-${k}`, 'aria-pressed': picked === k, disabled: busy || unsaved || !!whyNot(k), 'aria-describedby': k === 'approved' && blocked ? 'why-not' : null, onclick: () => { picked = picked === k ? '' : k; w.redraw() } }, picked === k && svg('tick', 14), t(`state.${k}`)))),
          h('p', { class: 'why', id: 'need-opinion', hidden: !needsOpinion() }, t('decide.need_opinion')),
          btn([busy && spin(), t(picked ? `decide.confirm_${picked}` : 'decide.confirm')], confirm, 'main big', { id: 'confirm', disabled: !isReady() }),
        ],
      }
    },
  })
}

/** What happened, the newest first. An account number stays between the person and the screen. */
function historyOf(events) {
  if (!events.length) return h('p', { class: 'sub' }, t('decide.no_history'))
  return h('ol', { class: 'events', id: 'events' }, events.map((e) => {
    const word = (v) => (v && ['state', 'result'].includes(e.what) ? t(`${e.what}.${v}`) : v || '—')
    const title = t(`event.${e.what}`, { field: e.field ? t(`field.${e.field}`) : '', was: word(e.was), now: word(e.now) })
    const moved = e.what === 'changed' && (e.was || e.now)
    const more = moved ? `${shownText(e.was, HEAD_NUMBERS.includes(e.field)) || '—'} → ${shownText(e.now, HEAD_NUMBERS.includes(e.field)) || '—'}` : ['state', 'account'].includes(e.what) ? e.note ?? '' : ''
    return h('li', { 'data-id': e.id }, h('b', {}, title), more && h('span', { 'data-tting-private': e.field === 'account' }, more), h('span', { class: 'sub' }, `${t(`who.${e.who}`)} · ${when(e.at)}`))
  }))
}

/** A letter about what differs. It is only written here, never sent. */
function openAsk() {
  if (needsSaved()) return
  const id = INV.base.id
  let to = 'en', text = '', by = '', busy = false, error = '', turn = 0
  const nameOf = (l) => { try { const n = new Intl.DisplayNames([l], { type: 'language' }).of(l); return n.charAt(0).toLocaleUpperCase(l) + n.slice(1) } catch { return l } }
  const w = openHere({
    id: 'ask-window', width: 600, closed: () => { turn++ },
    draw: () => ({
      title: t('ask.title'),
      body: [
        h('form', { class: 'bar ask-to', onsubmit: (e) => { e.preventDefault(); write() } },
          h('label', { class: 'lab' }, t('ask.to'), h('select', { class: 'field', id: 'ask-lang', disabled: busy, onchange: (e) => { to = e.target.value } }, LETTER_LANGS.map((l) => h('option', { value: l, selected: l === to, lang: l }, nameOf(l))))),
          h('button', { class: `btn ${text ? '' : 'main'}`, type: 'submit', id: 'ask-write', disabled: busy }, busy && spin(), t(busy ? 'ask.writing' : text ? 'ask.again' : 'ask.write'))),
        error && h('p', { class: 'note stop', role: 'alert' }, error),
        by === 'rules' && h('p', { class: 'note' }, t('ask.by_rules')),
        text && h('label', { class: 'lab' }, t('ask.text'), h('textarea', { class: 'field', id: 'ask-text', rows: 13, lang: to, readOnly: busy, value: text, oninput: (e) => { text = e.target.value } })),
        h('p', { class: 'sub' }, t('ask.not_sent')),
      ],
      foot: text && btn([svg('copy'), t('act.copy')], copy, 'main', { id: 'ask-copy', disabled: busy }),
    }),
  })
  async function write() {
    if (busy) return
    const mine = ++turn
    if ((await aiAllowed(AI_HELP).catch(sayError)) === null || mine !== turn) return
    busy = true; error = ''
    w.redraw()
    try { const a = await call('invoice.ask', { id, lang: to }); if (mine !== turn) return; text = a.text; by = a.by } catch (e) { if (mine !== turn) return; error = errorText(e) }
    busy = false
    w.redraw()
    byId('ask-text')?.focus()
  }
  async function copy() {
    const area = byId('ask-text')
    try { await navigator.clipboard.writeText(area.value) } catch {
      area.select()
      if (!document.execCommand('copy')) return
    }
    say(t('act.copied'))
  }
}
