// Turning Sellbird on, and what it has to know first: the company, the mailbox, a key for checking addresses and what to look at.
const LISTS = ['benefits', 'industries', 'titles', 'places']
const LONG = ['description', 'benefits', 'offer', 'tone', 'industries', 'titles', 'places', 'pricing']
const NEEDED = ['company', 'product', 'description', 'industries', 'places']
const MAILS = ['gmail', 'naver', 'daum', 'other']
const HELP = { gmail: 'https://myaccount.google.com/apppasswords', naver: 'https://mail.naver.com', daum: 'https://mail.daum.net' }
const CHECKERS = [['reoon', 'Reoon', 'https://www.reoon.com/email-verifier/'], ['zerobounce', 'ZeroBounce', 'https://www.zerobounce.net/'], ['hunter', 'Hunter', 'https://hunter.io/email-verifier']]
const zone = () => Intl.DateTimeFormat().resolvedOptions().timeZone || ''
const outside = (url, text) => link(text, () => post({ kind: 'open', url }))

const field = (label, control, hint) => h('label', { class: 'field' }, h('span', {}, label), control, hint && h('span', { class: 'hint' }, hint))
const input = (name, value = '', extra = {}) => h('input', { name, value, autocomplete: 'off', spellcheck: 'false', ...extra })
const area = (name, value = '', extra = {}) => h('textarea', { name, value, ...extra })
/** A form with one button. The button waits for the work, and what went wrong stays under it. */
function form(id, children, label, work, extra = []) {
  const wrong = h('p', { class: 'bad', role: 'alert' })
  const go = h('button', { class: 'btn accent', type: 'submit' }, label)
  const el = h('form', { id, novalidate: true, onsubmit: async (e) => {
    e.preventDefault()
    if (go.disabled) return
    go.disabled = true
    go.prepend(spin())
    wrong.textContent = ''
    try { await work(Object.fromEntries([...new FormData(el)].map(([k, v]) => [k, v]))) } catch (x) { wrong.textContent = errorText(x) }
    go.disabled = false
    go.replaceChildren(label)
  } }, children, h('div', { class: 'bar' }, go, extra), wrong)
  return el
}

function drawOff() {
  const busy = S.phase !== 'off'
  const steps = S.phase === 'installing' && ['python', 'packages', 'sellbird'].map((k, n) => h('div', { class: 'row' },
    n + 1 < S.step ? h('span', { class: 'mark done' }, svg('check', 12)) : n + 1 === S.step ? spin() : h('span', { class: 'mark' }), h('span', { class: 'what' }, t('off.step_' + k))))
  put('view', h('section', { class: 'card', id: 'off' },
    h('h2', {}, t(busy ? 'phase.' + S.phase : S.installed ? 'off.title' : 'off.first_title')),
    busy ? (steps || h('div', { class: 'row' }, spin(), h('span', { class: 'what' }, t('off.wait')))) : [
      h('ul', { class: 'points' }, (S.installed ? ['approve', 'app'] : ['approve', 'install', 'ai', 'app', 'law']).map((k) => h('li', {}, svg(k === 'law' ? 'alert' : 'check', 14), h('span', {}, t('off.point_' + k))))),
      S.error && h('p', { class: 'bad', role: 'alert' }, errorText(S.error)),
      h('div', { class: 'bar' }, btn(t(S.installed ? 'off.start' : 'off.install'), async () => { await change(() => call('turn_on', { timezone: zone() })) }, 'accent', { id: 'turn-on' }),
        outside('https://github.com/ethanplusai/sellbird', t('off.about')))]))
}

const done = () => ({ company: T?.company_known, mail: !!S.mailbox.mail?.address, check: !!S.mailbox.checker, signals: T?.signals > 0 })
const missing = () => Object.entries(done()).filter(([, ok]) => !ok).map(([k]) => k)

async function drawSetup() {
  const mine = ++turn
  const [company, signals] = await Promise.all([call('company.get'), call('signals.get')])
  if (mine !== turn) return
  const ok = done()
  const part = (key, body) => h('section', { class: 'card', id: 'setup-' + key }, h('header', {}, h('h2', {}, t(`setup.${key}`)), h('span', { class: 'mark' + (ok[key] ? ' done' : ''), role: 'img', 'aria-label': t(ok[key] ? 'setup.done' : 'setup.todo') }, ok[key] && svg('check', 12))), h('p', { class: 'sub' }, t(`setup.${key}_sub`)), body)
  put('view', part('company', [drawTrain(), drawCompany(company)]), part('mail', drawMail()), part('check', drawChecker()), part('signals', drawSignals(signals.rows)))
}
function drawTrain() {
  if (S.job?.kind === 'train' && S.job.running) return h('div', { class: 'row', id: 'training' }, spin(), h('span', { class: 'what' }, t('train.running', { n: Math.max(1, S.job.step) }), h('span', { class: 'hint' }, t('train.wait'))))
  return form('train', [field(t('train.url'), input('url', '', { placeholder: 'example.com', inputmode: 'url' }), t('train.hint'))], t('train.go'), async (v) => {
    await call('company.train', v)
    await load()
    drawSetup()
  })
}
const FIELDS = [['company', 'product'], 'description', 'pricing', 'benefits', ['industries', 'places'], ['titles', 'size'], 'offer', 'booking', ['role', 'tone'], 'address', 'opt_out']
function drawCompany({ known, form: f }) {
  const one = (k) => {
    const value = LISTS.includes(k) ? f[k].join('\n') : f[k]
    const hint = raw('hint.' + k)
    return field(t('field.' + k) + (NEEDED.includes(k) ? ' *' : ''), LONG.includes(k) ? area(k, value, { rows: 3 }) : input(k, value), typeof hint === 'string' && hint)
  }
  return h('details', { open: known }, h('summary', {}, t('company.by_hand')),
    form('company', FIELDS.map((x) => Array.isArray(x) ? h('div', { class: 'pair' }, x.map(one)) : one(x)), t('company.save'), async (v) => {
      for (const k of LISTS) v[k] = v[k].split('\n').map((x) => x.trim()).filter(Boolean)
      await call('company.save', v)
      say(t('company.saved'))
      await load()
      drawSetup()
    }))
}
function drawMail() {
  const m = S.mailbox.mail ?? {}
  const more = h('div')
  const servers = () => kind.value === 'other' ? [
    h('div', { class: 'pair' }, field(t('mail.smtp_host'), input('smtp_host', m.smtp_host, { placeholder: 'smtp.example.com' })), field(t('mail.port'), input('smtp_port', m.smtp_port ?? 587, { inputmode: 'numeric' }))),
    h('div', { class: 'pair' }, field(t('mail.imap_host'), input('imap_host', m.imap_host, { placeholder: 'imap.example.com' })), field(t('mail.port'), input('imap_port', m.imap_port ?? 993, { inputmode: 'numeric' }))),
  ] : h('p', { class: 'hint' }, t('mail.help_' + kind.value), ' ', outside(HELP[kind.value], t('mail.help_open')))
  const kind = select(m.kind ?? 'gmail', MAILS.map((k) => [k, t('mail.kind_' + k)]), () => more.replaceChildren(...[servers()].flat()), { name: 'kind' })
  more.replaceChildren(...[servers()].flat())
  return form('mail', [
    field(t('mail.kind'), kind), more,
    h('div', { class: 'pair' }, field(t('mail.name'), input('name', m.name)), field(t('mail.address'), input('address', m.address, { type: 'email', placeholder: 'name@example.com' }))),
    field(t('mail.password'), input('password', '', { type: 'password', 'data-tting-private': true, autocomplete: 'new-password', placeholder: S.mailbox.has_password ? t('mail.password_kept') : null }), t('mail.password_hint')),
  ], t('mail.save'), async (v) => {
    for (const k of ['smtp_port', 'imap_port']) if (k in v) v[k] = Number(v[k])
    await call('mailbox.save', v)
    say(t('mail.saved'))
    await load()
  })
}
function drawChecker() {
  const where = h('span')
  const show = () => { const [, name, url] = CHECKERS.find(([k]) => k === kind.value); where.replaceChildren(outside(url, t('check.get', { name }))) }
  const kind = select(S.mailbox.checker ?? 'reoon', CHECKERS.map(([k, name]) => [k, name]), show, { name: 'kind' })
  show()
  return form('check', h('div', { class: 'pair' }, field(t('check.service'), kind), field(t('check.key'), input('key', '', { type: 'password', 'data-tting-private': true, autocomplete: 'new-password', placeholder: S.mailbox.checker ? t('mail.password_kept') : null }))),
    t('check.save'), async (v) => {
      await call('checker.save', v)
      say(t('check.saved'))
      await load()
    }, [where])
}
function drawSignals(rows) {
  const on = (r) => r.status === 'confirmed' || (r.status === 'proposed' && r.free)
  const group = (g) => h('div', {}, h('h3', { class: 'field' }, t('signal.' + g)), rows.filter((r) => r.group === g).map((r) => h('label', { class: 'tick' },
    h('input', { type: 'checkbox', name: r.code, checked: on(r) }), h('span', { class: 'what' }, r.label, h('span', { class: 'hint' }, ` · ${r.about}${r.free ? '' : ` · ${r.cost}`}`)))))
  return form('signals', h('details', { open: !T.signals }, h('summary', {}, t('signal.show')), [...new Set(rows.map((r) => r.group))].map(group)), t('signal.save'), async (v) => {
    await call('signals.save', { yes: rows.filter((r) => r.code in v).map((r) => r.code), no: rows.filter((r) => !(r.code in v)).map((r) => r.code) })
    say(t('signal.saved'))
    await load()
    drawSetup()
  })
}
