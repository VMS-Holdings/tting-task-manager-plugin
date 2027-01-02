import { until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

/** `n` days from `date`, never after the 28th, so that the same day exists in every year and month. */
const later = (date, n, years = 0) => {
  const d = new Date(`${date}T00:00:00Z`)
  d.setUTCDate(d.getUTCDate() + n)
  return `${d.getUTCFullYear() + years}${d.toISOString().slice(4, 10).replace(/(29|30|31)$/, '28')}`
}

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const { today, vessels } = await p.call('shell')
  const names = p.m('sample.names').split('|')
  const ship = vessels.find((v) => v.name === names[2])
  const cert = (kind, number, n) => `${p.m(`cert.${kind}`)}, ${p.m('certificate.number')}: ${number}\n${p.m('certificate.issued')}: ${later(today, n)}, ${p.m('certificate.expires')}: ${later(today, n, 5)}`
  const text = [ship.name, cert('iapp', 'EX-7741', -50), cert('bwm', 'EX-7742', -50), `${p.m('sample.ports').split('|')[3]} ETA ${later(today, 64)} / ETD ${later(today, 66)}`].join('\n\n')

  // The pictures share one server, so the pages get these answers without asking the model again.
  const { job } = await p.call('read.start', { text, files: [], vessel: null })
  const read = await until(async () => { const l = await p.call('read.look', { job }); return l.state !== 'working' && l }, 'read')
  const plan = await p.call('plan', { vessel: ship.id })
  const advice = await p.call('plan.advise', { vessel: ship.id })
  const port = plan.ports.find((x) => x.id === advice.port)
  const day = port.arrive < today ? today : port.arrive
  const draft = { vessel: ship.id, items: port.can.map((i) => i.id), office: '', port: port.port, arrive: port.arrive, depart: port.depart, attend: day, attend_end: null, time: null, mail_to: '', note: '', subject: '', body: '', letter_lang: lang, letter_edited: false, prep: [] }
  const letter = await p.call('letter.write', { lang, draft })
  const prep = await p.call('prep.write', { draft })
  const answers = { 'read.start': { job }, 'read.look': read, 'plan.advise': advice, 'letter.write': letter, 'prep.write': prep }
  for (const [method, { by }] of Object.entries(answers)) if (by === 'rules') console.error(`[about] class_surveys ${lang}: ${method} was not written by the model`)
  const answer = (page) => page.route('**/rpc', (route) => {
    const value = answers[route.request().postDataJSON().method]
    return value ? route.fulfill({ json: { ok: true, value } }) : route.continue()
  })

  const open = async (f, page) => {
    await answer(page)
    await f.locator('#tab-vessels').click()
    await f.locator(`tr[data-go="${ship.id}"] button.link`).click()
    await f.locator('#plan').click()
    await f.locator('.panel[data-panel=plan] .why:not(:has(.spin))').waitFor()
  }
  const write = async (f, page) => { await answer(page); await f.locator('#read').click(); await f.locator('#read-text').fill(text) }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1100, h: 688, go: async (f) => { await f.locator('#fleet-card').waitFor() } },
    { name: 'plan', w: 1100, h: 688, go: open },
    { name: 'schedule', w: 1100, h: 688, go: async (f) => { await f.locator('#tab-schedule').click(); await f.locator('.bar').first().waitFor() } },
    { name: 'step-read', w: 1000, h: 625, go: write },
    { name: 'step-check', w: 1000, h: 625, go: async (f, page) => { await write(f, page); await f.locator('#read-go').click(); await f.locator('#read-save').waitFor() } },
    { name: 'step-letter', w: 1000, h: 625, go: async (f, page) => {
      await open(f, page)
      await f.locator('.panel[data-panel=plan] .group.best header button').click()
      await f.locator('#letter-lang').selectOption(lang)
      await f.locator('#write-letter').click()
      await f.locator('#write-letter:enabled').waitFor()
      await f.locator('#write-letter').evaluate((e) => { e.closest('.panel-body').scrollTop += e.getBoundingClientRect().top - e.closest('.panel-body').getBoundingClientRect().top - 24 })
    } },
  ])
  await frameCover(b, out, 'home', 1000)
}
