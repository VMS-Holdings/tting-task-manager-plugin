import { frameCover, take } from './shots.mjs'

const HOUR = 36e5
const ago = (hours) => new Date(Date.now() - hours * HOUR).toISOString()

/** What the screens ask for. Sellbird itself is not installed for the pictures, so every answer is made up. */
function answers(p, s) {
  const people = s.people.map(([company, who, job], i) => ({ company, who, job, email: `hello@clinic${i + 1}.example.com`, checked: 'verified', site: `https://clinic${i + 1}.example.com` }))
  const footer = p.m('company.opt_out_default')
  const mail = (id, who, [subject, body], more = {}) => ({ id, to: who.email, subject, body, status: 'pending_review', reply: false, step: 1, why: '', at: null, who: who.who, job: who.job, company: who.company, site: who.site, checked: who.checked, about: s.about, notes: '', facts: [], ...more })
  const [first, second, asked, handed] = people
  const draft = { id: 'm3', subject: `Re: ${s.mails[0][0]}`, body: s.draft }
  const talk = (id, who, status, text, hours, more = {}) => ({ id, who: who.who, email: who.email, company: who.company, status, at: ago(hours), draft: null, messages: [{ us: true, subject: s.mails[0][0], text: s.offer, at: ago(hours + 20) }, { us: false, text, at: ago(hours) }], ...more })
  const steps = [['find', 48, 0], ['read', 41, 48], ['contacts', 41, 48], ['check', 36, 41], ['write', 12, 36], ['sent', 9, 12], ['answers', 2, 0]]
  return {
    // Another value than the plugin's own, so the screen reads `state` again.
    rev: { rev: 'pictures' },
    state: { ai: true, error: null, installed: true, job: null, phase: 'on', step: 0, working: false, mailbox: { checker: 'reoon', has_password: true, mail: { kind: 'gmail', name: s.sender, address: 'sora@example.com' } } },
    today: { autopilot: false, companies: 48, company_known: true, handed_over: 1, held: [], paused: false, people: 36, running: true, signals: 26, talks: 2, waiting: 3, steps: steps.map(([key, done, total]) => ({ key, done, total, state: 'done' })) },
    'emails.list': { footer, waiting_total: 3, queued: [{}], sent: Array(9).fill({}), failed: [], waiting: [mail('m1', first, s.mails[0]), mail('m2', second, s.mails[1]), mail('m3', asked, [draft.subject, draft.body], { reply: true })] },
    'replies.list': { rows: [talk('t1', handed, 'needs_human', s.hand, 5), talk('t2', asked, 'open', s.ask, 1, { draft })] },
    'find.state': { running: false, failed: '', found: 48, added: 48, companies: people.map((x) => ({ name: x.company, people: 1, place: s.place, site: x.site, trade: 'dentist' })), people: people.map((x) => ({ ...x, status: 'queued' })) },
    'company.get': { known: true, form: { ...s, industries: ['dentist'], places: [s.place], size: '1-20', booking: '', address: '', tone: p.m('company.tone_default'), opt_out: footer } },
    'signals.get': { rows: [] },
  }
}

export async function seed() {}

export async function shoot(b, p, s, lang, out) {
  const own = answers(p, s)
  const go = (tab, then) => async (f, page) => {
    await page.route('**/rpc', (route) => {
      const { method } = route.request().postDataJSON()
      return method in own ? route.fulfill({ json: { ok: true, value: own[method] } }) : route.continue()
    })
    // The plugin's own answer says that nothing is installed yet. The screen asks `rev` within two seconds.
    await f.locator('.tabs').waitFor()
    await f.locator('[role=tab]').nth(['today', 'emails', 'replies', 'find', 'setup'].indexOf(tab)).click()
    await f.locator({ today: '#steps', emails: '.mail', replies: '.talk', find: '#companies', setup: '#company' }[tab]).first().waitFor()
    await then?.(f, page)
  }
  const top = (locator) => locator.evaluate((e) => { e.style.scrollMarginBlock = '12px'; e.scrollIntoView({ block: 'start' }) })
  await take(b, p.base, lang, out, [
    { name: 'today', w: 1100, h: 688, go: go('today') },
    { name: 'emails', w: 1000, h: 625, go: go('emails') },
    { name: 'replies', w: 1100, h: 688, go: go('replies') },
    { name: 'step-setup', w: 1000, h: 625, go: go('setup', (f) => top(f.locator('#setup-company'))) },
    { name: 'step-find', w: 1000, h: 625, go: go('find') },
    { name: 'step-approve', w: 1000, h: 625, go: go('emails', async (f) => { await f.locator('details summary').first().click(); await top(f.locator('.mail').first()) }) },
  ])
  await frameCover(b, out, 'emails', 1000)
}
