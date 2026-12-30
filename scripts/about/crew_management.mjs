import { frameCover, take } from './shots.mjs'

export async function seed(p) {
  await p.call('sample.load')
  await p.call('alert.seen')
}

export async function shoot(b, p, s, lang, out) {
  // The pictures share one server, so the AI is asked once and every page gets that answer.
  const plan = await planned(p)
  const answer = (page) => page.route('**/rpc', (route) => (route.request().postDataJSON().method === 'plan.make'
    ? route.fulfill({ json: { ok: true, value: plan } }) : route.continue()))
  // With --keep the sample can be from an earlier day, and then the window of the day is back.
  const go = async (f, tab) => {
    await f.locator('#go-today').waitFor()
    if (await f.locator('#alert-close').isVisible()) await f.locator('#alert-close').click()
    await f.locator(`#go-${tab}`).click()
  }
  const chart = async (f) => {
    await go(f, 'rotation')
    await f.locator('#mode-chart').click()
    await f.locator('[data-stint]').first().waitFor()
  }
  const make = async (f, page) => {
    await answer(page)
    await go(f, 'rotation')
    await f.locator('#plan-open').click()
    await f.locator('#plan-make').click()
    await f.locator('#plan-save:enabled').waitFor()
  }
  const paste = async (f) => {
    await go(f, 'today')
    await f.locator('#read-open').click()
    await f.locator('#read-text').fill(list(p))
  }
  const notice = async (f) => {
    await go(f, 'rotation')
    await f.locator('#doc-open').click()
    await f.locator('#doc-notice').click()
    await f.locator('#doc-frame[srcdoc*="<"]').waitFor()
  }
  await take(b, p.base, lang, out, [
    { name: 'chart', w: 1000, h: 625, go: chart },
    { name: 'plan', w: 1100, h: 688, go: make },
    { name: 'certs', w: 1100, h: 688, go: async (f) => { await go(f, 'certs'); await f.locator('[data-cert]').first().waitFor() } },
    { name: 'step-read', w: 1000, h: 625, go: paste },
    { name: 'step-plan', w: 1000, h: 625, go: make },
    { name: 'step-notice', w: 1000, h: 625, go: notice },
  ])
  await frameCover(b, out, 'chart', 1000)
}

/** A plan made by rules says so on the screen, which is not what the picture is about. */
async function planned(p) {
  for (let i = 0; i < 3; i++) {
    const plan = await p.call('plan.make', { vessels: null, days: 60 })
    if (plan.by === 'model') return plan
  }
  throw new Error('the AI did not make a plan in three tries')
}

/** A crew list the way it is copied from a spreadsheet, in the words of the screen. */
function list(p) {
  const rows = [
    ['Dario Valmorin', 'AB', 'country.PH', 'type.passport', 'SAMPLE-701', '2024-03-02', '2034-03-01'],
    ['Dario Valmorin', 'AB', 'country.PH', 'type.medical', 'SAMPLE-702', '2026-11-10', '2028-11-09'],
    ['Wira Santokusu', 'OLR', 'country.ID', 'type.seaman_book', 'SAMPLE-703', '2025-05-11', '2030-05-10'],
    ['Wira Santokusu', 'OLR', 'country.ID', 'type.medical', 'SAMPLE-704', '2026-05-11', '2028-05-10'],
  ]
  const head = ['name', 'rank', 'nationality', 'type', 'number', 'issued', 'expires'].map((k) => `col.${k}`)
  return [head, ...rows].map((r) => r.map((x) => (/^[a-z]+\.\w+$/i.test(x) ? p.m(x) : x)).join('\t')).join('\n')
}
