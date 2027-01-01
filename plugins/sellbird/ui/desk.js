// The everyday tabs: today, emails, answers and finding. Each one reads what it needs and returns the function that draws it.
const when = (at) => { const d = new Date(/[zZ]|[+-]\d\d:\d\d$/.test(at) ? at : String(at).replace(' ', 'T') + 'Z'); return isNaN(d) ? '' : new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(d) }
const known = (prefix, key) => (typeof raw(`${prefix}.${key}`) === 'string' ? t(`${prefix}.${key}`) : key)

const readToday = async () => drawToday
function drawToday() {
  const todo = missing()
  const line = (n, text, label, tab) => n > 0 && h('div', { class: 'row' }, h('span', { class: 'what' }, text), btn(label, () => open(tab), 'small'))
  const waits = [line(T.waiting, t('today.emails', { n: T.waiting }), t('today.read'), 'emails'), line(T.handed_over, t('today.handed_over', { n: T.handed_over }), t('today.read'), 'replies')].filter(Boolean)
  put('view',
    todo.length > 0 && h('section', { class: 'card', id: 'todo' }, h('header', {}, h('h2', {}, t('today.setup'))), todo.map((k) => h('div', { class: 'row' }, h('span', { class: 'mark' }), h('span', { class: 'what' }, t('setup.' + k), h('span', { class: 'hint' }, t(`setup.${k}_need`))), btn(t('today.go'), () => open('setup', 'setup-' + k), 'small')))),
    h('section', { class: 'card', id: 'work' }, h('header', {}, h('h2', {}, t(T.running ? 'work.on' : 'work.off')),
      T.running ? btn(t('work.stop'), () => change(() => call('work.stop')), 'small') : btn(t('work.start'), startWork, 'accent small', { id: 'start-work', disabled: !T.company_known || !S.mailbox.mail?.address })),
    h('p', { class: 'sub' }, t(T.running ? 'work.on_sub' : 'work.off_sub')),
    T.running && !T.paused && h('div', { class: 'bar' }, link(t('work.pause'), () => change(() => call('sending.pause'))))),
    h('section', { class: 'card', id: 'waits' }, h('header', {}, h('h2', {}, t('today.waiting'))), waits.length ? waits : h('p', { class: 'empty' }, t('today.nothing'))),
    h('section', { class: 'card', id: 'steps' }, h('header', {}, h('h2', {}, t('today.progress'))), T.steps.map((x) => h('div', { class: 'row' },
      h('span', { class: 'what' }, t('step.' + x.key)), x.state === 'running' && spin(), h('span', { class: 'num' }, x.total ? `${comma(x.done)} / ${comma(x.total)}` : comma(x.done))))))
}
async function startWork() {
  if (await confirmAsk(t('work.start'), t('work.confirm'), t('work.start'))) await change(() => call('work.start'))
}

let shown = 'waiting'
let mails = null
const editing = {}
async function readEmails() {
  const v = await call('emails.list')
  return () => { mails = v; paintEmails() }
}
function paintEmails() {
  // Sellbird lists the first 100 that wait. One that is not in a longer row may still be waiting.
  if (mails.waiting_total <= mails.waiting.length) for (const id of Object.keys(editing)) if (!mails.waiting.some((m) => m.id === id)) { delete editing[id]; say(t('error.no_email'), { error: true, ms: 6000 }) }
  const pick = h('div', { class: 'pick' }, ['waiting', 'queued', 'sent', 'failed'].map((k) => btn(`${t('emails.' + k)} ${comma(k === 'waiting' ? mails.waiting_total : mails[k].length)}`, () => { shown = k; paintEmails() }, 'small', { 'aria-pressed': String(k === shown) })))
  put('view', pick, mails[shown].length ? mails[shown].map((m) => mail(m, shown === 'waiting')) : h('p', { class: 'card empty' }, t(`emails.no_${shown}`)))
}
const edit = (m) => { editing[m.id] ??= { subject: m.subject, body: m.body, was: { subject: m.subject, body: m.body } } }
/** One change to an email or a conversation, what it did, and the tab read again. */
const act = (work, said) => async () => {
  try { await work(); say(t(said)) } catch (x) { sayError(x) }
  await refresh()
}
const person = (m) => [m.who, m.job, m.company].filter(Boolean).join(' · ') || m.to
function facts(m) {
  const rows = [['about', m.about], ['notes', m.notes]].filter(([, v]) => v).map(([k, v]) => [t('mail_card.' + k), v]).concat(m.facts.map((f) => [f.label, f.value]))
  return rows.length > 0 && fold(`facts ${m.id}`, false, t('mail_card.facts'), h('dl', {}, rows.map(([k, v]) => [h('dt', {}, k), h('dd', {}, v)])))
}
function mail(m, waits) {
  const e = editing[m.id]
  // The assistant may have written another text while the person was at theirs.
  const other = e && (m.subject !== e.was.subject || m.body !== e.was.body)
  const text = e
    ? [other && h('div', { class: 'why' }, h('p', {}, t('mail_card.changed')), h('p', { class: 'subject' }, m.subject), h('div', { class: 'text' }, m.body)), !m.reply && field(t('mail_card.subject'), h('input', { value: e.subject, oninput: (x) => { e.subject = x.target.value } })), field(t('mail_card.body'), h('textarea', { class: 'long', value: e.body, oninput: (x) => { e.body = x.target.value } }))]
    : [h('p', { class: 'subject' }, m.subject), h('div', { class: 'text' }, m.body), waits && mails.footer && h('div', { class: 'foot' }, mails.footer)]
  return h('article', { class: 'card mail', 'data-id': m.id },
    h('header', {}, h('div', { class: 'what' }, h('h3', {}, person(m)), h('span', { class: 'hint' }, m.to, m.checked && ` · ${known('checked', m.checked)}`)),
      m.site ? outside(m.site, t('mail_card.site')) : m.at && h('span', { class: 'hint num' }, when(m.at))),
    waits && m.step > 1 && h('p', { class: 'hint' }, t('mail_card.follow_up', { n: m.step - 1, at: when(m.at) })),
    m.why && h('p', { class: 'why' }, t(waits ? 'mail_card.held' : 'mail_card.why'), ' ', m.why),
    text, !e && facts(m),
    waits && h('div', { class: 'bar' }, e ? [
      btn(t('mail_card.save'), act(async () => { await call('emails.edit', { id: m.id, subject: e.subject, body: e.body, was: { subject: m.subject, body: m.body } }); delete editing[m.id] }, 'mail_card.saved'), 'accent small'),
      btn(t('mail_card.cancel'), () => { delete editing[m.id]; paintEmails() }, 'quiet small'),
    ] : [
      btn(t('mail_card.approve'), act(() => call('emails.approve', { id: m.id, subject: m.subject, body: m.body }), 'mail_card.approved'), 'accent small approve'),
      btn(t('mail_card.edit'), () => { edit(m); paintEmails() }, 'small'),
      h('span', { class: 'gap' }),
      btn(t('mail_card.reject'), async () => { if (await confirmAsk(t('mail_card.reject'), t('mail_card.reject_ask', { who: person(m) }), t('mail_card.reject'), true)) await act(() => call('emails.reject', { id: m.id }), 'mail_card.rejected')() }, 'quiet small danger'),
    ]))
}

async function readReplies() {
  const { rows } = await call('replies.list')
  const order = { needs_human: 0, open: 1 }
  rows.sort((a, b) => (order[a.status] ?? 2) - (order[b.status] ?? 2))
  return () => put('view', rows.length ? rows.map(talk) : h('p', { class: 'card empty' }, t('replies.none')))
}
function talk(c) {
  const lines = c.messages.map((m) => [h('p', { class: 'said-by' }, m.us ? t('replies.us') : c.who || c.email, m.at && ` · ${when(m.at)}`), h('div', { class: 'text' + (m.us ? '' : ' them') }, m.text)])
  const last = lines.length - 1
  const closed = c.status === 'closed'
  return h('article', { class: 'card talk', 'data-id': c.id },
    h('header', {}, h('div', { class: 'what' }, h('h3', {}, [c.who, c.company].filter(Boolean).join(' · ') || c.email), h('span', { class: 'hint' }, c.email)), h('span', { class: 'hint' }, known('talk', c.status))),
    last > 0 && fold(`before ${c.id}`, false, t('replies.before', { n: last }), lines.slice(0, last)), lines[last],
    c.status === 'needs_human' && h('p', { class: 'hint field' }, t('replies.yours')),
    c.draft && h('div', { class: 'mail' }, h('p', { class: 'said-by' }, t('replies.draft')), h('div', { class: 'text' }, c.draft.body)),
    h('div', { class: 'bar' },
      c.draft && btn(t('mail_card.approve'), act(async () => { await call('emails.approve', c.draft); delete editing[c.draft.id] }, 'mail_card.approved'), 'accent small approve'),
      c.draft && btn(t('replies.edit'), () => { shown = 'waiting'; edit(c.draft); open('emails') }, 'small'),
      !closed && btn(t('replies.close'), act(() => call('replies.mark', { id: c.id, status: 'closed' }), 'replies.closed'), 'small'),
      c.status !== 'open' && btn(t('replies.hand_back'), act(() => call('replies.mark', { id: c.id, status: 'open' }), 'replies.handed_back'), 'small')))
}

const search = { cities: null, limit: 50 }
async function readFind() {
  const [v, company] = await Promise.all([call('find.state'), call('company.get')])
  return () => drawFind(v, company.form)
}
function drawFind(v, f) {
  const adding = S.job?.kind === 'people' && S.job.running
  const list = (key, rows, row) => h('section', { class: 'card', id: key }, h('header', {}, h('h2', {}, t('find.' + key)), h('span', { class: 'hint num' }, comma(rows.length))), rows.length ? rows.slice(0, 100).map(row) : h('p', { class: 'empty' }, t('find.no_' + key)))
  put('view',
    h('section', { class: 'card', id: 'finder' }, h('header', {}, h('h2', {}, t('find.title'))), h('p', { class: 'sub' }, t('find.sub')),
      v.running ? h('div', { class: 'row' }, spin(), h('span', { class: 'what' }, t('find.running')), btn(t('find.stop'), () => change(async () => { await call('find.stop'); await refresh() }), 'small')) : [
        v.failed && h('p', { class: 'mail' }, v.failed.startsWith('no signals confirmed')
          ? [h('span', { class: 'bad' }, t('setup.signals'), ' · ', t('setup.signals_need')), ' ', link(t('find.change'), () => open('setup', 'setup-signals'))]
          : h('span', { class: 'bad' }, v.failed.includes('Overpass mirror') ? t('find.map_away') : [t('find.failed'), ' ', v.failed])),
        !v.failed && v.found != null && h('p', { class: 'mail', id: 'found' }, v.found ? t('find.result', { n: v.found, added: comma(v.added) }) : t('find.nothing')),
        h('p', { class: 'field' }, h('span', {}, t('field.industries')), f.industries.join(', ') || t('find.no_trades'), ' ', link(t('find.change'), () => open('setup', 'setup-company'))),
        form('find', h('div', { class: 'pair' }, field(t('find.cities'), area('cities', search.cities ?? f.places.join('\n'), { oninput: (e) => { search.cities = e.target.value } }), t('find.cities_hint')), field(t('find.limit'), input('limit', search.limit, { inputmode: 'numeric', oninput: (e) => { search.limit = e.target.value } }))), t('find.go'), async (x) => {
          const args = { cities: x.cities.split('\n').map((x) => x.trim()).filter(Boolean), limit: Number(search.limit) || 50 }
          const { searches } = await call('find.look', args)
          if (!(await confirmAsk(t('find.go'), t('find.confirm', { n: searches.length, list: searches.slice(0, 8).join(', ') + (searches.length > 8 ? ' …' : '') }), t('find.go')))) return
          await call('find.run', args)
          await refresh()
        })]),
    h('section', { class: 'card', id: 'own' }, h('header', {}, h('h2', {}, t('people.title'))), h('p', { class: 'sub' }, t('people.sub')),
      adding ? h('div', { class: 'row' }, spin(), h('span', { class: 'what' }, t('people.running'))) : form('own-people', [
        field(t('people.list'), area('text', '', { rows: 5, placeholder: t('people.example') }), t('people.hint')),
        h('label', { class: 'tick' }, h('input', { type: 'checkbox', name: 'agreed' }), h('span', {}, t('people.agree')))], t('people.go'), async (x, _, saved) => {
        await call('people.add', { text: x.text, agreed: x.agreed === 'on' })
        saved()
        await refresh()
      })),
    list('companies', v.companies, (c) => h('div', { class: 'row', 'data-id': c.site || c.name }, h('span', { class: 'what' }, c.name, h('span', { class: 'hint' }, [c.trade, c.place].filter(Boolean).join(' · '))), h('span', { class: 'hint num' }, t('find.contacts', { n: c.people })), c.site && outside(c.site, t('mail_card.site')))),
    list('people', v.people, (p) => h('div', { class: 'row', 'data-id': p.email || p.who }, h('span', { class: 'what' }, [p.who, p.job, p.company].filter(Boolean).join(' · ') || p.email, h('span', { class: 'hint' }, p.email)), h('span', { class: 'hint' }, p.email ? known('checked', p.checked) : ''))))
}
