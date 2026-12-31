import { frameCover, take } from './shots.mjs'

const AI_MS = 120_000

/** The sample script that is written to the end: every picture is about it. */
async function finished(p, lang) {
  const { channel } = await p.call('state')
  const { rows } = await p.call('scripts.list', { channel: channel.id, q: '', limit: 50, offset: 0 })
  const row = rows.find((r) => r.sample && r.stage === 'script')
  if (!row) throw new Error(`${lang}: the sample has no finished script`)
  return row.id
}

/** The outline the video shows is one the AI wrote. */
export async function seed(p, s, lang) {
  await p.call('sample.load')
  await p.call('outline.make', { script: await finished(p, lang) })
}

/** Opens the plugin at a place, as the app does when the person comes back to it. */
async function openAt(page, place) {
  await page.route((url) => url.pathname === '/', async (route) => {
    const response = await route.fetch()
    const body = (await response.text()).replace('"route":null', `"route":${JSON.stringify({ at: place })},"places":true`)
    return route.fulfill({ response, body })
  })
  await page.reload()
}

/** All pictures share one server: until this page asks for the outline, its script has none, and asking changes nothing that is saved. */
async function beforeOutline(page) {
  let made = false
  await page.route('**/rpc', async (route) => {
    const { method } = route.request().postDataJSON()
    if (method === 'outline.make') { made = true; return route.fulfill({ json: { ok: true, value: { by: 'ai' } } }) }
    if (method !== 'script.get' || made) return route.continue()
    const response = await route.fetch()
    const json = await response.json()
    if (json.ok) Object.assign(json.value, { stage: 'plan', not_in_outline: false, outline: { ...json.value.outline, n: 0, last: 0, rev: 0, text: '', sections: [] } })
    return route.fulfill({ response, json })
  })
}

/** Marks the first sentence of the second section, as a person does with the mouse. */
const mark = (f) => f.locator('#words').evaluate((el) => {
  const doc = el.ownerDocument
  let at = el.querySelectorAll('h2')[1].nextElementSibling
  while (at.querySelector('.cue')) at = at.nextElementSibling
  const text = doc.createTreeWalker(at, 4).nextNode()
  const range = doc.createRange()
  range.selectNodeContents(text)
  el.focus()
  const chosen = doc.defaultView.getSelection()
  chosen.removeAllRanges()
  chosen.addRange(range)
})

export async function shoot(b, p, s, lang, out) {
  const id = await finished(p, lang)
  if ((await p.call('script.get', { id })).outline.why !== 'made') throw new Error(`${lang}: the AI did not write the outline`)
  /** A narrow window shows the talk or the text of a script, not both. */
  const toText = async (f, part) => {
    await f.locator('#desk').waitFor()
    if (!await f.locator(part).first().isVisible()) await f.locator('#desk').getByText(p.m('desk.text'), { exact: true }).first().click()
    await f.locator(part).first().waitFor()
  }
  const script = async (f, page) => { await openAt(page, `scripts/${id}/script`); await toText(f, '#words') }
  const mend = async (f, page) => {
    await script(f, page)
    await mark(f)
    await f.locator('#mend-open').click()
    await f.locator('#mend-simpler').click()
    await f.locator('#mend-swap').waitFor({ timeout: AI_MS })
  }
  const newScript = async (f) => {
    if (!await f.locator('#new-script').isVisible()) await f.locator('#burger').first().click()
    await f.locator('#new-script').click()
    await f.locator('#new-title').fill(p.m('demo.s1.title'))
  }
  const outline = async (f, page) => {
    await beforeOutline(page)
    await openAt(page, `scripts/${id}/plan`)
    await toText(f, '#make-outline')
    await f.locator('#make-outline').click()
    await f.locator('#outline h2').first().waitFor()
  }
  const prompter = async (f, page) => {
    await script(f, page)
    await f.locator('#prompter-open').click()
    await f.locator('#prompter').waitFor()
  }
  const wish = async (f) => { await f.locator('#make').click(); await f.locator('#make-wish').fill(p.m('make.wish_example').replace(/^[^:：]*[:：]\s*/u, '')) }
  await take(b, p.base, lang, out, [
    { name: 'ideas', w: 1280, h: 800, go: (f) => f.locator('.idea').first().waitFor() },
    { name: 'script', w: 1100, h: 688, go: mend },
    { name: 'swipe', w: 1100, h: 688, go: async (f) => { await f.locator('#deck-start').click(); await f.locator('#swipe-keep').waitFor() } },
    { name: 'good-next', w: 1000, h: 625, go: wish },
    { name: 'good-facts', w: 1000, h: 625, go: async (f, page) => { await script(f, page); await f.locator('#sources').first().click(); await f.locator('[role="dialog"]').waitFor() } },
    { name: 'good-self', w: 1000, h: 625, go: async (f, page) => { await script(f, page); await f.locator('#export').first().click(); await f.locator('#export-go').waitFor() } },
    { name: 'step-title', w: 1000, h: 625, go: newScript },
    { name: 'step-outline', w: 1000, h: 625, go: outline },
    { name: 'step-prompter', w: 1000, h: 625, go: prompter },
  ])
  await frameCover(b, out, 'ideas', 1000)
}
