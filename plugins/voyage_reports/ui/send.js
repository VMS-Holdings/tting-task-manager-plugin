// Taking reports to the mail: what will be in it, to whom, and that it was sent. The plugin sends nothing itself.
/** `ids`: one report, or some of the list with their `days` in order. None: all that were not sent. */
async function openSend({ ids = [], ship, kind, days = [], past = false }) {
  let m = { many: ids.length !== 1, rows: [], ids, human: true, data: true, lang: null, template: undefined, took: null, unsent: true, from: '', to: '', mail: null, address: null, keep: true, busy: true, bad: null, attach: true, past, sent: null, gone: 0 }
  let turn = 0
  let page = null
  if (m.many) {
    try { page = (await call('ship.page', { ship })).ship } catch (e) { return sayError(e) }
  }
  const dlg = openDialog(draw, { cls: m.many ? 'send many' : 'send' })
  if (past) await turnTo(true)
  else if (ids.length > 1) {
    Object.assign(m, { unsent: false }, days.every(Boolean) && { from: days[0], to: days.at(-1) })
    await list(new Set(ids))
  }
  else if (m.many) await list()
  else await read()

  /** Between what is to be sent and what was sent. */
  async function turnTo(past) {
    m.past = past
    if (!past) return m.mail || m.rows.length ? dlg.again() : list()
    m.busy = false
    dlg.again()
    try { m.sent = (await call('send.past', { ship })).rows } catch (e) { sayError(e) }
    dlg.again()
  }
  /** The same reports once more, as they are now. */
  function sendAgain(x) {
    Object.assign(m, { past: false, unsent: false, from: x.from, to: x.to, gone: x.gone })
    list(new Set(x.ids))
  }
  /** The reports that can go, oldest first. All of them are chosen, or those of `only`. */
  async function list(only) {
    const mine = ++turn
    m.busy = true
    dlg.again()
    try {
      const { rows } = await call('send.list', { ship, from: m.from, to: m.to, unsent: m.unsent })
      if (mine !== turn) return
      m.rows = rows
      m.ids = rows.filter((r) => !r.stops && (!only || only.has(r.id))).map((r) => r.id)
    } catch (e) { if (mine === turn) m.bad = errorText(e) }
    await read()
  }
  async function read() {
    const mine = ++turn
    m.took = m.note = m.copied = null
    if (!m.ids.length || !(m.human || m.data)) { m.busy = false; m.mail = m.ids.length ? m.mail : null; return dlg.again() }
    m.busy = true
    dlg.again()
    try {
      const mail = await call('message', { ids: m.ids, human: m.human, data: m.data, ...(m.lang ? { lang: m.lang } : {}), ...(m.template === undefined ? {} : { template: m.template }) })
      if (mine !== turn) return
      Object.assign(m, { mail, bad: null })
      m.address ??= mail.to
    } catch (e) {
      if (mine !== turn) return
      Object.assign(m, { mail: null, bad: errorText(e) })
    }
    m.busy = false
    dlg.again()
  }
  function goes() { return m.ids.filter((id) => !m.mail?.blocked.some((b) => b.id === id)) }
  /** The address is kept with the ship when the person has changed it here. Gives what kept it from being saved. */
  async function keepTo() {
    const { mail } = m
    const to = m.address.trim()
    if (!m.keep || to === mail.to) return null
    try {
      const { errors, conflicts } = await call('ship.save', { id: ship, changes: [{ key: 'mail_to', from: mail.to, to }] })
      const bad = errors.mail_to ? t(errors.mail_to) : 'mail_to' in conflicts ? t('report.clash', { value: conflicts.mail_to || t('c.none') }) : null
      if (!bad) mail.to = to
      return bad && `${t('send.to')}: ${bad}`
    } catch (e) { return `${t('send.to')}: ${errorText(e)}` }
  }
  const keepNow = () => keepTo().then((bad) => { if (bad) say(bad, { error: true, ms: 8000 }) })
  async function copy(what, text) {
    try {
      await copyText(text)
      if (what === 'body') { m.took = 'text'; m.token = m.mail.token; keepNow() }
      m.copied = what
      m.note = t('c.copied')
      dlg.again()
      if (what === 'body') byId('send-done')?.focus()
    } catch (e) { sayError(e) }
  }
  async function saveFile() {
    m.saving = true
    dlg.again()
    try {
      const { file, name } = await call('send.file', { ids: goes(), lang: m.mail.lang, template: m.mail.template, attach: m.attach })
      await keepFile(file)
      Object.assign(m, { took: 'file', token: m.mail.token })
      keepNow()
      m.note = t('c.saved_file', { name })
      if (DLG !== dlg) say(m.note)
    } catch (e) { sayError(e) }
    m.saving = false
    dlg.again()
    if (m.took) byId('send-done')?.focus()
  }
  async function done() {
    try {
      const { n } = await call('send.mark', { ids: goes(), how: m.took, token: m.token })
      const bad = await keepTo()
      dlg.close()
      say([t('send.marked', { n }), bad].filter(Boolean).join(' '), bad ? { error: true, ms: 10000 } : {})
      refresh()
    } catch (e) {
      sayError(e)
      if (/error\.changed/.test(e?.message)) await (m.many ? list(new Set(m.ids)) : read())
    }
  }
  function draw() {
    const { mail } = m
    const off = !(m.human || m.data)
    const can = mail && !m.busy && !off && goes().length > 0 && !m.bad
    const tick = (key) => h('label', {}, h('input', { type: 'checkbox', id: `send-${key}`, checked: m[key], onchange: (e) => { m[key] = e.target.checked; read() } }), t(`send.${key}`))
    const templates = NOW.state.templates
    return {
      title: m.many ? t('send.title_many') : t('send.title', { what: t(`report_of.${kind}`) }),
      body: [
        m.many && picker(),
        !m.past && h('div', { class: 'letter' },
          mail?.blocked.length > 0 && h('div', { class: 'lookline' }, t('send.blocked', { n: mail.blocked.length })),
          mail?.looks > 0 && h('div', { class: 'lookline' }, svg('look'), t('send.looks', { n: mail.looks })),
          mail && h('div', { class: 'line' }, h('label', { for: 'send-to' }, t('send.to')), h('div', { class: 'in' }, h('input', { id: 'send-to', type: 'text', inputmode: 'email', autocomplete: 'off', spellcheck: 'false', value: m.address, oninput: (e) => { const was = m.address.trim() === mail.to; m.address = e.target.value; if (was !== (m.address.trim() === mail.to)) dlg.again() } })), icoBtn(m.copied === 'to' ? 'ok' : 'copy', `${t('send.to')} ${t('c.copy')}`, () => copy('to', m.address.trim()))),
          mail && m.address.trim() !== mail.to && h('label', { class: 'keep' }, h('input', { type: 'checkbox', id: 'send-keep', checked: m.keep, onchange: (e) => { m.keep = e.target.checked } }), t('send.keep_to')),
          mail && h('div', { class: 'line' }, h('span', { class: 'name' }, t('send.subject')), h('div', { class: 'in ro', id: 'send-subject', title: mail.subject }, h('span', {}, mail.subject)), icoBtn(m.copied === 'subject' ? 'ok' : 'copy', `${t('send.subject')} ${t('c.copy')}`, () => copy('subject', mail.subject))),
          mail && h('div', { class: 'opts' }, tick('human'), tick('data'), h('span', { class: 'gap' }),
            h('select', { class: 'f', id: 'send-lang', 'aria-label': t('send.lang'), title: t('send.lang'), onchange: (e) => { m.lang = e.target.value; read() } }, LANGS.map((l) => h('option', { value: l, selected: l === mail.lang }, language(l)))),
            h('select', { class: 'f', id: 'send-template', 'aria-label': t('send.template'), title: t('send.template'), onchange: (e) => { m.template = e.target.value ? +e.target.value : null; read() } }, h('option', { value: '', selected: !mail.template }, t('send.basic')), templates.map((x) => h('option', { value: x.id, selected: x.id === mail.template }, x.name)))),
          m.bad ? h('div', { class: 'why stop', role: 'alert' }, h('p', {}, m.bad), btn(t('c.try_again'), read, { cls: 'small' }))
            : off ? h('p', { class: 'why stop' }, t('send.both_off'))
            : !mail ? (m.busy ? h('div', { class: 'mail busy' }, wait('')) : h('p', { class: 'nothing' }, t('send.none')))
            : h('pre', { class: `mail ${m.busy ? 'old' : ''}`.trim(), id: 'send-body', tabindex: '0', role: 'region', 'aria-label': t('send.body'), 'aria-busy': m.busy }, mail.body),
          mail?.dropped && h('p', { class: 'small-line' }, t('send.too_long')),
          mail?.files > 0 && h('div', { class: 'small-line attach' }, h('label', {}, h('input', { type: 'checkbox', id: 'send-attach', checked: m.attach, onchange: (e) => { m.attach = e.target.checked; dlg.again() } }), t('send.attach')), h('span', {}, svg('clip', 14), t('send.files', { n: mail.files })))),
      ],
      foot: !m.past && [
        h('small', { class: 'left', role: 'status' }, m.note && h('b', {}, svg('ok', 14), m.note), t(m.took ? 'send.press' : 'send.then')),
        btn([t('send.save_file'), can && h('small', { id: 'send-size' }, sizeText(mail.size[m.attach ? 0 : 1]))], saveFile, { icon: 'out', id: 'send-file', disabled: !can || m.saving }),
        btn(t('send.copy_body'), () => copy('body', mail.body), { icon: 'copy', cls: m.took ? '' : 'main', id: 'send-copy', disabled: !can }),
        m.took && btn(t('send.sent'), done, { icon: 'ok', cls: 'main', id: 'send-done', disabled: !can }),
      ],
    }
  }
  function picker() {
    const free = m.rows.filter((r) => !r.stops)
    const set = (patch) => { Object.assign(m, patch, { gone: 0 }); list() }
    const date = (key) => h('input', { class: m[key] ? 'f' : 'f blank', type: 'date', 'aria-label': `${t('report.date')} ${key === 'from' ? '≥' : '≤'}`, value: m[key], onchange: (e) => set({ [key]: e.target.value }) })
    const tab = (past, key) => h('button', { type: 'button', id: past ? 'send-past' : 'send-new', 'aria-pressed': m.past === past, title: t(key), onclick: () => turnTo(past) }, h('span', {}, t(key)))
    const tabs = h('div', { class: 'seg', role: 'group' }, tab(false, 'send.tab_new'), tab(true, 'home.past'))
    if (m.past) return h('div', { class: 'picker' }, tabs, !m.sent ? wait('') : !m.sent.length ? h('p', { class: 'nothing' }, t('send.past_none')) : h('div', { class: 'rows', id: 'past-rows' }, m.sent.map(pastRow)))
    return h('div', { class: 'picker' }, tabs,
      h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'send-unsent', autofocus: true, checked: m.unsent, onchange: (e) => set({ unsent: e.target.checked }) }), t('send.unsent')),
      h('div', { class: 'dates' }, h('span', {}, t('report.date')), date('from'), '–', date('to')),
      m.rows.length > 1 && h('label', { class: 'check all' }, tickAll(m.ids.length, free.length, { id: 'send-all', onchange: (e) => { m.ids = e.target.checked ? free.map((r) => r.id) : []; read() } }), t('c.all'), h('small', {}, `${m.ids.length}/${m.rows.length}`)),
      m.gone > 0 && h('p', { class: 'small-line', id: 'send-gone' }, t('send.past_gone', { n: m.gone })),
      h('div', { class: 'rows', id: 'send-rows' }, m.rows.map((r) => h('label', { 'data-id': r.id, class: r.stops ? 'off' : '' }, h('input', { type: 'checkbox', disabled: r.stops > 0, checked: m.ids.includes(r.id), onchange: (e) => { m.ids = m.rows.filter((x) => x.id === r.id ? e.target.checked : m.ids.includes(x.id)).map((x) => x.id); read() } }), svg(r.kind),
        h('span', {}, h('b', {}, whenShort(r.when)), h('small', {}, [t(`kind.${r.kind}`), r.place && optionText(r.place)].filter(Boolean).join(' · '))), r.stops > 0 && h('span', { class: 'cnt stop', title: t('report.stops'), role: 'img', 'aria-label': `${t('report.stops')} ${r.stops}` }, r.stops)))))
  }
  function pastRow(x, i) {
    const days = x.from === x.to ? x.from : `${x.from} – ${x.to}`
    return h('button', { type: 'button', 'data-id': i, disabled: !x.ids.length, onclick: () => sendAgain(x) }, svg('send'),
      h('span', { class: 'sent-line' }, h('b', {}, dayOf(x.at)), h('span', {}, x.from ? days : ''), h('span', {}, [t('send.past_count', { n: x.n }), t(`send.past_${x.how}`)].join(' · ')),
        h('span', { class: 'look' }, x.changed > 0 && t('send.past_changed', { n: x.changed }))))
  }
}
