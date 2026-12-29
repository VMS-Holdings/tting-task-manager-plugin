import { until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

export async function seed(p) {
  await p.call('sample.load')
  const { id } = await p.call('draft.read', { text: p.m('sample.text') })
  const draft = await until(async () => (await p.call('state')).drafts.find((d) => d.id === id && d.state !== 'reading'), 'the draft')
  if (draft.state !== 'ready') throw new Error(`the syllabus was not read: ${draft.error}`)
}

const toTop = (locator) => locator.evaluate((e) => { e.style.scrollMarginTop = '16px'; e.scrollIntoView({ block: 'start' }) })
const toEnd = (locator) => locator.evaluate((e) => { e.style.scrollMarginBottom = '24px'; e.scrollIntoView({ block: 'end' }) })

export async function shoot(b, p, s, lang, out) {
  const exam = (await p.call('state')).items.find((x) => x.kind === 'exam').id
  const plan = await p.call('plan', { id: exam, minutes: 360 })
  if (plan.failed || !plan.rows.length) throw new Error('the exam was not planned')

  const week = (f) => f.locator('#grid .class[data-course]').first().waitFor()
  const write = async (f) => {
    await f.locator('#tab-read').click()
    await f.locator('#text').fill(p.m('sample.text'))
  }
  const draft = async (f) => {
    await f.locator('#tab-read').click()
    const it = f.locator('.draft[data-state=ready]').first()
    await it.locator('.draft-item').first().waitFor()
    await toTop(it)
    return it
  }
  // The add button is what this step is about: go down to it when it is below the picture.
  const apply = async (f) => {
    const button = (await draft(f)).locator('.apply')
    if (await button.evaluate((e) => e.getBoundingClientRect().bottom > e.ownerDocument.defaultView.innerHeight)) await toEnd(button)
  }
  const open = async (f) => {
    await f.locator('#tab-items').click()
    await f.locator(`.item[data-id="${exam}"]`).click()
    await f.locator('#plan').click()
    await f.locator('#plan-go').waitFor()
    await toEnd(f.locator('#plan-go'))
  }
  // The pictures share one server, so every page gets the one answer asked for above.
  const planned = async (f, page) => {
    await page.route('**/rpc', (route) => (route.request().postDataJSON().method === 'plan' ? route.fulfill({ json: { ok: true, value: plan } }) : route.continue()))
    await open(f)
    await f.locator('#plan-go').click()
    await f.locator('.plan-row').first().waitFor()
    await toEnd(f.locator('#plan-save'))
  }
  await take(b, p.base, lang, out, [
    { name: 'week', w: 1280, h: 800, go: week },
    { name: 'draft', w: 1100, h: 688, go: draft },
    { name: 'plan', w: 1100, h: 688, go: planned },
    { name: 'step-read', w: 1000, h: 625, go: write },
    { name: 'step-apply', w: 1000, h: 625, go: apply },
    { name: 'step-plan', w: 1000, h: 625, go: open },
  ])
  await frameCover(b, out, 'week', 1000)
}
