import { frameCover, take } from './shots.mjs'

const ROB = 'fuel.HFO.rob'
const size = { w: 1100, h: 688 }

export async function seed(p) {
  await p.call('sample.load')
}

const answer = (page, method, value) => page.route('**/rpc', (route) =>
  route.request().postDataJSON().method === method ? route.fulfill({ json: { ok: true, value } }) : route.fallback())

export async function shoot(b, p, s, lang, out) {
  const ship = (await p.call('state')).ships.find((x) => x.own).id
  // The pictures and the video run this on the same data: each starts with today's noon report not written.
  const { noon_id } = await p.call('ship.page', { ship })
  if (noon_id) await p.call('report.delete', { ids: [noon_id] })
  const { text } = await p.call('sample.text', { ship })
  const read = await p.call('text.read', { id: null, ship, kind: 'noon', text, job: 'about' })
  const voyage = (await p.call('voyages', { ship })).rows.find((v) => !v.running)

  const home = async (f) => {
    await f.locator('#list, #ship-pick').first().waitFor({ state: 'attached' })
    // A narrow window has a list of ships in place of the side.
    if (await f.locator('#fleet').isVisible()) await f.locator(`#fleet [data-id="${ship}"]`).click()
    else await f.locator('#ship-pick').selectOption(String(ship))
    await f.locator('#list [data-id]').first().waitFor()
  }
  const noon = async (f) => {
    await home(f)
    await f.locator('#noon').click()
    await f.locator(`[data-key="${ROB}"]`).waitFor()
  }
  const flagged = async (f) => {
    await noon(f)
    await f.locator('.fix').first().waitFor()
    await f.locator(`[data-key="${ROB}"]`).evaluate((e) => e.scrollIntoView({ block: 'center' }))
  }

  await take(b, p.base, lang, out, [
    { name: 'fleet', ...size, go: home },
    { name: 'step-read', ...size, go: async (f, page) => {
      await answer(page, 'text.read', read)
      await noon(f)
      await f.locator('#fill').click()
      await f.locator('#read-example').click()
      await f.locator('#read-go').click()
      await f.locator('#read-save').waitFor()
    } },
  ])

  const changes = read.rows.filter((r) => r.on).map((r) => ({ key: r.key, from: r.now ?? '', to: r.to }))
  const { report } = await p.call('report.save', { id: null, ship, kind: 'noon', changes })
  if (report.values[ROB] !== '1082.6') throw new Error(`the sample text did not give a wrong ROB: ${report.values[ROB]}`)
  const set = (from, to) => p.call('report.save', { id: report.id, ship, kind: 'noon', changes: [{ key: ROB, from, to }] })
  // Both themes press the button at once, so the page is given the answer and the data stays.
  const fixed = await set('1082.6', '1028.6')
  await set('1028.6', '1082.6')

  await take(b, p.base, lang, out, [
    { name: 'report', ...size, go: flagged },
    { name: 'abstract', ...size, go: async (f) => {
      await home(f)
      await f.locator(`#voyage-${voyage.first}`).click()
      await f.locator('.paper').first().waitFor()
    } },
    { name: 'step-fix', ...size, go: async (f, page) => {
      await answer(page, 'report.save', fixed)
      await flagged(f)
      await f.locator('.fix').first().click()
      await f.locator('.fix').first().waitFor({ state: 'detached' })
    } },
  ])

  await set('1082.6', '1028.6')
  await take(b, p.base, lang, out, [
    { name: 'step-send', ...size, go: async (f) => {
      await noon(f)
      await f.locator('#send').click()
      await f.locator('#send-body').waitFor()
    } },
  ])
  await frameCover(b, out, 'fleet', 1000)
}
