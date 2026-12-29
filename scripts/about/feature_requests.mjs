import { until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

export async function seed(p) {
  const { text } = await p.call('samples.add')
  const [top] = (await p.call('requests.list', { sort: 'votes' })).rows
  await p.call('inbox.read', { text, kind: 'chat' })
  await p.call('requests.summarize', { id: top.id })
  await until(async () => !(await p.call('base.meta')).reading, 'reading')
  const one = await until(async () => { const r = await p.call('requests.get', { id: top.id }); return r.summary_state !== 'busy' && r }, 'summary')
  if (!one.summary) throw new Error('no summary')
  if (!(await p.call('inbox.list')).some((c) => c.kind === 'attach')) throw new Error('no proposal joins a request')
}

const key = (f, k) => f.locator(`[data-k="${k}"]`)
/** The 16:10 part of the screen that starts just above `sel`. */
const from = (sel) => async (f) => { const b = await f.locator(sel).first().boundingBox(), width = b.width + 24; return { x: b.x - 12, y: b.y - 12, width, height: width / 1.6 } }
/** Scrolls the page until `sel` is `off` below its top. */
const bring = (f, sel, off) => f.locator(sel).first().evaluate((e, o) => {
  const page = e.closest('main')
  page.scrollTop += e.getBoundingClientRect().top - page.getBoundingClientRect().top - o
}, off)

export async function shoot(b, p, s, lang, out) {
  const { text } = await p.call('samples.add')
  const [top] = (await p.call('requests.list', { sort: 'votes' })).rows
  // Without the strip that offers to delete the sample data.
  const go = (then) => async (f, page) => {
    await f.locator('body').evaluate((e) => e.ownerDocument.head.append(Object.assign(e.ownerDocument.createElement('style'), { textContent: '.strip { display: none }' })))
    await then?.(f, page)
  }
  const inbox = async (f) => { await key(f, 'tab-inbox').click(); await f.locator('.card').first().waitFor() }
  const detail = async (f) => { await key(f, 'tab-requests').click(); await key(f, `open${top.id}`).click(); await f.locator('.problem').waitFor(); await f.locator('.tiles').hover() }
  await take(b, p.base, lang, out, [
    { name: 'inbox', w: 1200, h: 750, go: go(inbox) },
    { name: 'list', w: 960, h: 600, go: go() },
    { name: 'detail', w: 1200, h: 750, go: go(async (f) => { await detail(f); await bring(f, '.summary', 16) }) },
    { name: 'companies', w: 1200, h: 750, go: go(async (f) => { await key(f, 'tab-companies').click(); await f.locator('.list .link').first().click(); await f.locator('.plain').waitFor() }) },
    { name: 'good-group', w: 800, h: 2200, go: go(detail), clip: from('section:has(> .evidence)') },
    { name: 'good-count', w: 700, h: 2200, go: go(detail), clip: from('.about') },
    { name: 'step-put', w: 1000, h: 625, go: go(async (f) => { await inbox(f); await f.locator('.put textarea').fill(text); for (const _ of 'ab') await key(f, 'more').click() }) },
    { name: 'step-rank', w: 1000, h: 625, go: go((f) => f.locator('.segments button').nth(1).click()) },
  ])
  // Approving changes the shared data, so one theme takes it back before the next one does it again.
  const takeBack = async () => {
    const ids = (await p.call('inbox.list', { state: 'handled' })).filter((c) => c.state === 'approved').map((c) => c.id)
    if (ids.length) await p.call('inbox.undo', { ids })
  }
  let queue = Promise.resolve()
  const approve = async (f) => {
    await takeBack()
    await inbox(f)
    const { id } = (await p.call('inbox.list')).find((c) => c.kind === 'attach')
    await key(f, `approve${id}`).click()
    await f.locator('.changes').waitFor()
    await bring(f, '.put', 90)
  }
  const alone = (f) => {
    const mine = queue.then(() => approve(f))
    queue = mine.catch(() => {}).then(() => new Promise((r) => setTimeout(r, 3000)))
    return mine
  }
  await take(b, p.base, lang, out, [{ name: 'step-approve', w: 1000, h: 625, go: go(alone) }])
  await takeBack()
  await frameCover(b, out, 'list', 1000)
}
