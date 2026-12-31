// Words to send with a document. The person's own mail opens with them: the plugin cannot send mail itself.
const LONGEST_URL = 6000
const MAIL_APPS = {
  gmail: { name: 'Gmail', copies: true, url: (m) => `https://mail.google.com/mail/?${query({ view: 'cm', fs: 1, to: m.to.join(','), cc: m.cc.join(','), bcc: m.bcc.join(','), su: m.subject, body: m.body })}` },
  // Its address has no place for copies, so the person pastes them.
  outlook: { name: 'Outlook', copies: false, url: (m) => `https://outlook.live.com/mail/0/deeplink/compose?${query({ to: m.to.join(','), subject: m.subject, body: m.body })}` },
}
const query = (o) => Object.entries(o).filter(([, v]) => v !== '' && v != null).map(([k, v]) => `${k}=${encodeURIComponent(v)}`).join('&')
const isMail = (x) => /^[^\s@,;<>]+@[^\s@,;<>]+\.[^\s@,;<>]+$/.test(x)

/** A field that holds mail addresses. */
function addressField(id, label, list, changed) {
  const box = h('div', { class: 'to' })
  const input = h('input', { id: `mail-${id}`, type: 'text', maxlength: 200, 'aria-label': label, autocomplete: 'off', spellcheck: 'false',
    onkeydown: (e) => {
      if (e.isComposing) return
      if ((e.key === 'Enter' || e.key === ',' || e.key === ';' || e.key === ' ') && input.value.trim()) { e.preventDefault(); take() }
      else if (e.key === 'Backspace' && !input.value && list.length) { list.pop(); draw(); input.focus(); changed() }
    }, onblur: () => take(), onpaste: () => setTimeout(take) })
  const take = () => {
    const found = input.value.split(/[\s,;<>"]+/).filter((x) => x.includes('@') || (x && input.value.trim() === x))
    if (!found.length) return
    const had = document.activeElement === input
    for (const x of found) if (!list.includes(x)) list.push(x)
    input.value = ''
    draw()
    if (had) input.focus()
    changed()
  }
  const draw = () => box.replaceChildren(...list.map((x, i) => h('span', { class: 'chip' + (isMail(x) ? '' : ' bad'), 'data-id': x, title: isMail(x) ? null : t('bad.email') }, h('b', { 'aria-hidden': 'true' }, [...x][0].toUpperCase()), h('span', { class: 'cut' }, x), icoBtn('x', t('mail.take_out', { name: x }), () => { list.splice(i, 1); draw(); input.focus(); changed() }))), input)
  draw()
  const put = (now) => { list.splice(0, list.length, ...now); draw() }
  return Object.assign(h('div', { class: 'row' }, h('label', { for: input.id }, label), box), { take, put })
}

screens.mail = async (route, root) => {
  const remind = route.use === 'remind', statement = route.use === 'statement'
  const target = statement ? { statement: route.statement } : { doc_id: route.doc_id }
  const doc_ = { at: 'list', kind: route.use === 'quote' ? 'quote' : 'invoice', id: route.doc_id }
  // After saving, the document that was just written; else where the person came from.
  const back = () => (route.saved ? go(doc_, { replace: true }) : goBack(statement ? { at: 'contacts', id: route.statement.contact_id, tab: 'statement' } : doc_))
  root.esc = () => { back(); return true }
  root.replaceChildren(h('div', { class: 'form' }, grayLines(8)))
  let m, doc
  try { [m, doc] = await Promise.all([call('message', { ...target, use: route.use }), route.doc_id ? call('doc.get', { id: route.doc_id }) : null]) } catch (e) {
    return root.replaceChildren(failed(e, () => screens.mail(route, root)))
  }
  if (!root.isConnected) return
  const mail = { to: [...m.to], cc: [...m.cc], bcc: [...m.bcc], subject: m.subject, body: m.body }
  let dirty = false, writing = 0, busy = false, before = null, opened = null
  leaveGuard = async () => !dirty || !!opened || confirmAsk(t('ask.leave'), t('mail.leave_body'), t('act.leave'), true)

  // Who and what.
  const touched = () => { dirty = true; contactLine() }
  const rows = ['to', 'cc', 'bcc'].map((k) => addressField(k, t(`mail.${k}`), mail[k], touched))
  const subject = h('input', { id: 'mail-subject', type: 'text', maxlength: 300, value: mail.subject, oninput: () => { mail.subject = subject.value; dirty = true } })
  const body = h('textarea', { id: 'mail-body', maxlength: 20000, value: mail.body, 'aria-label': t('mail.body'), oninput: () => { mail.body = body.value; dirty = true; grow() } })
  const grow = () => { const y = sheet.scrollTop; body.style.height = 'auto'; body.style.height = `${body.scrollHeight + 2}px`; sheet.scrollTop = y }
  const keep = h('input', { type: 'checkbox', id: 'mail-keep', checked: true })
  const keepRow = h('div', { class: 'row', hidden: true }, h('label', { for: 'mail-keep' }), h('label', { class: 'check' }, keep, t('mail.keep_address', { name: m.contact })))
  const contactLine = () => { keepRow.hidden = m.has_email || !mail.to.some(isMail) }
  async function keepAddress() {
    const contact = S.contacts.find((c) => c.id === m.contact_id)
    if (keepRow.hidden || !keep.checked || !contact) return
    const got = await attempt(() => call('contact.save', { contact: { ...contact, emails: mail.to.filter(isMail) } }))
    if (got?.ok) { m.has_email = true; contactLine(); await reboot() }
  }

  // Writing with AI: only when asked, and the words before stay one press away.
  const wish = h('input', { id: 'mail-ask', type: 'text', maxlength: 500, placeholder: t('mail.ask'), 'aria-label': t('mail.ask'), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) write() } })
  const tone = select('normal', ['soft', 'normal', 'firm'].map((x) => [x, t(`mail.tone_${x}`)]), () => {}, { id: 'mail-tone', 'aria-label': t('mail.tone') })
  const writer = h('div', { class: 'aiw' })
  const drawWriter = () => {
    const had = document.activeElement === wish
    writer.replaceChildren(svg('spark', 16), wish, tone, ...(busy ? [h('span', { class: 'btn sm', role: 'status' }, spin(), t('mail.writing')), btn(t('act.stop'), () => { writing++; busy = false; drawWriter() }, 'sm', { id: 'mail-stop' })]
      : [before && btn([svg('undo', 13), t('act.undo')], () => { put_(before); before = null; drawWriter() }, 'sm', { id: 'mail-undo' }), btn(t('mail.write'), write, 'sm', { id: 'mail-write' })].filter(Boolean)))
    if (had) wish.focus()
  }
  const put_ = (x) => { mail.subject = subject.value = x.subject; mail.body = body.value = x.body; dirty = true; grow() }
  async function write() {
    if (busy) return
    const mine = ++writing
    busy = true
    drawWriter()
    const got = await attempt(() => call('ai.message', { ...target, use: route.use, ask: wish.value, tone: tone.value, subject: mail.subject, body: mail.body }))
    if (mine !== writing || !root.isConnected) return
    busy = false
    if (got) {
      before = { subject: mail.subject, body: mail.body }
      put_(got)
      if (got.by === 'rules') say(t('mail.by_rules'), { error: true, ms: 6000 })
    }
    drawWriter()
  }

  // Sending.
  const withPdf = h('input', { type: 'checkbox', id: 'mail-pdf', checked: true })
  const sent = remind ? t('mail.reminded') : t('do.mark_sent')
  const canMark = remind || (doc && doc.actions.includes('mark_sent'))
  const marked = async () => {
    opened ??= {}
    if (remind) {
      if ((await attempt(() => call('doc.reminded', { id: route.doc_id }))) === undefined) return
      await reboot()
      await back()
      return say(t('mail.reminded_done'))
    }
    if (await markDocs([route.doc_id], 'sent')) back()
  }
  const copyAll = async () => { await copyText(`${mail.subject}\n\n${mail.body}`); say(t('say.copied')) }
  async function openMail() {
    rows.forEach((r) => r.take())
    const app = MAIL_APPS[S.settings.mail] ?? MAIL_APPS.gmail
    if ([...mail.to, ...mail.cc, ...mail.bcc].some((x) => !isMail(x))) return say(t('bad.email'), { error: true })
    const others = [...mail.cc, ...mail.bcc]
    if (!app.copies && others.length && !(await showCopies(app.name))) return
    let url = app.url(mail), long = url.length > LONGEST_URL
    if (long) {
      await copyText(mail.body)
      url = app.url({ to: mail.to, cc: [], bcc: [], subject: mail.subject, body: '' })
    }
    byId('mail-open').disabled = true
    opened = { long, file: '', wrong: false }
    if (withPdf.checked) await savePaper()
    openUrl(url)
    await keepAddress()
    if (!root.isConnected) return
    byId('mail-open').disabled = false
    drawOpened()
  }
  async function savePaper() {
    try {
      const got = await call('pdf', statement ? target : { ids: [route.doc_id], each: false })
      for (const f of got.files) await saveFile(f)
      Object.assign(opened, { file: got.names[0], wrong: false })
    } catch (e) { opened.wrong = true; sayError(e) }
  }
  const showCopies = (name) => dialog({ title: t('mail.copies_title', { app: name }), width: 480,
    body: h('div', { class: 'stack' }, h('p', {}, t('mail.copies_body')), ['cc', 'bcc'].filter((k) => mail[k].length).map((k) => h('div', { class: 'field' }, h('span', { class: 'name' }, t(`mail.${k}`)), h('div', { style: 'display:flex;gap:8px;align-items:center' }, h('b', { style: 'flex:1;min-width:0;overflow-wrap:anywhere' }, mail[k].join(', ')), btn([svg('copy', 13), t('mail.copy')], async (e) => { const b = e.currentTarget; await copyText(mail[k].join(', ')); b.replaceChildren(svg('check', 13), t('say.copied')) }, 'sm'))))),
    buttons: [{ label: t('mail.open', { app: name }), run: () => true }, { label: t('act.cancel') }] })
  const band = h('div')
  const drawOpened = () => {
    band.replaceChildren(h('div', { class: 'asked', role: 'status' },
      opened.long && h('p', {}, t('mail.body_copied')),
      opened.file && [h('p', {}, t('mail.attach')), h('p', { class: 'got' }, svg('pdf', 18), opened.file)],
      opened.wrong && h('p', { class: 'bad-text' }, t('error.pdf'), ' ', link(t('act.retry'), async () => { await savePaper(); drawOpened() })),
      h('div', { class: 'bar' }, canMark && [h('b', {}, t('mail.did_send')), markButton], btn(t(canMark ? 'mail.not_yet' : 'act.close'), canMark ? () => { markButton.classList.remove('pri'); byId('mail-copy').after(markButton); band.replaceChildren() } : back))))
    if (markButton) markButton.classList.add('pri')
    sheet.scrollTop = 0
  }

  const app = () => (MAIL_APPS[S.settings.mail] ? S.settings.mail : 'gmail')
  const openText = h('span', {}, t('mail.open', { app: MAIL_APPS[app()].name }))
  const choose = async (k) => {
    S.settings.mail = k
    openText.textContent = t('mail.open', { app: MAIL_APPS[k].name })
    const got = await attempt(() => call('settings.save', { settings: { mail: k } }))
    if (got?.ok) S.settings = { ...got.settings, mail: k }
  }
  // What the client would miss on the paper. It is said, and nothing is held back.
  const lacks = h('div', { class: 'tops' })
  let newer = null
  const drawLacks = () => {
    const now = S.settings.me, known = { who: !!(now.company || now.name), bank: !!now.bank }
    const old = m.sent && m.missing.some((k) => known[k])
    lacks.replaceChildren(...(newer ? [h('div', { class: 'top-note', id: 'mail-newer', role: 'status' }, svg('refresh', 15), h('span', {}, `${t('conflict.title')}. ${t('conflict.load_note')}`), h('span', { class: 'gap' }),
      btn(t('conflict.load'), () => { put_(newer); dirty = false; newer = null; drawLacks() }, 'sm', { id: 'mail-load' }))] : []), ...(m.missing.length ? [h('div', { class: 'top-note', id: 'mail-lacks', role: 'status' }, svg('user', 15),
      h('span', {}, t(old ? 'mail.no_old' : m.missing.length > 1 ? 'mail.no_both' : `mail.no_${m.missing[0]}`)), h('span', { class: 'gap' }),
      btn(t(old ? 'mail.no_fix' : 'detail.me_box'), old ? printAgain : writeMe, 'sm', { id: 'mail-me' }))] : []))
  }
  /** The message as it would be written now; words the person changed stay, and they are told. */
  root.refresh = async () => {
    const [got, now] = await Promise.all([call('message', { ...target, use: route.use }), route.doc_id ? call('doc.get', { id: route.doc_id }) : null])
    return () => {
      if (dirty && (got.subject !== m.subject || got.body !== m.body)) newer = got
      if (!dirty) { TYPED.field = null; put_(got); rows.forEach((r, i) => r.put(got[['to', 'cc', 'bcc'][i]])); dirty = false }
      m = got
      doc = now
      contactLine()
      drawLacks()
    }
  }
  async function writeMe() {
    const { me, rev } = S.settings
    const fields = [['company', 'input'], ['name', 'input'], ...(route.use === 'quote' || statement ? [] : [['bank', 'text']])]
    const label = { company: 'contact.company', name: 'setup.my_name', bank: 'setup.bank' }
    const ok = await fieldsDialog({ title: t('detail.me_box'), ok: t('act.save'), fields: fields.map(([k, type]) => ({ k, type, label: t(label[k]), value: me[k], max: 300 })),
      save: async (v) => ({ ok: !!(await saveSettings({ me: differs(v, me) }, { rev })), problems: [{ key: 'conflict.title' }] }) })
    if (ok) await changed()
  }
  /** The paper of a document that was sent keeps what was on it until it is saved again. */
  async function printAgain() {
    const got = await attempt(async () => call('doc.save_sent', { doc: await call('doc.edit', { id: route.doc_id }), then: 'keep' }))
    if (got?.ok) await changed()
  }
  // One button: in the bar at the foot, and in the notice once the mail was opened.
  const markButton = canMark && btn(sent, marked, '', { id: 'mail-sent' })
  const sheet = h('div', { class: 'sheet' }, lacks, band, h('div', { class: 'mail' }, rows[0], keepRow, h('div', { class: 'pairs' }, rows[1], rows[2]),
    h('div', { class: 'row' }, h('label', { for: 'mail-subject' }, t('mail.subject')), subject), writer, body,
    h('div', { class: 'row last' }, h('label', { class: 'check' }, withPdf, t('mail.pdf')), h('b', { class: 'cut' }, m.file))))
  root.replaceChildren(h('div', { class: 'form' },
    h('div', { class: 'hd' }, h('h1', {}, t(`mail.title_${route.use}`)), h('span', { class: 'dim cut' }, [m.contact, doc?.number].filter(Boolean).join(', ')), h('span', { class: 'gap' }), icoBtn('x', t('act.close'), back, { id: 'close' })),
    sheet,
    h('div', { class: 'foot' }, h('span', { class: 'duo' }, btn(openText, openMail, 'pri', { id: 'mail-open' }),
      btn(svg('up', 13), (e) => menu(e.currentTarget, Object.entries(MAIL_APPS).map(([k, x]) => ({ label: x.name, on: k === app(), act: `mail-${k}`, run: () => choose(k) }))), 'pri', { id: 'mail-app', 'aria-label': t('mail.app'), 'aria-haspopup': 'menu' })),
    btn(t('mail.copy_all'), copyAll, '', { id: 'mail-copy' }), markButton, btn(t('act.cancel'), back, 'bare', { id: 'mail-cancel' }))))
  drawLacks()
  drawWriter()
  contactLine()
  grow()
  new ResizeObserver(() => body.isConnected && grow()).observe(sheet)
}
