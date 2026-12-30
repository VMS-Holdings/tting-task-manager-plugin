import { until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

/** Starts one piece of AI work and waits for it, once more when it fails. */
async function ask(p, method, args, done) {
  for (const _ of 'ab') {
    await p.call(method, args)
    const s = await until(async () => { const s = await p.call('state'); return (s.job ? s.job.state === 'failed' : done(s)) && s }, method, 400_000)
    if (!s.job) return
  }
  throw new Error(`${method}: the AI failed twice`)
}

/** What the AI makes is kept, so `--keep` does not ask for it again. */
async function prepare(p) {
  const { sample: project, tries: [{ goal, start, due, people, name }], draft } = await p.call('state')
  if (!draft) await ask(p, 'plan.start', { goal, start, due, people, name }, (s) => s.draft)
  await p.call('look', { project, tab: 'timeline' })
  const offer = (s) => s.project?.offer && !s.project.offer.stale
  if (!offer(await p.call('state'))) await ask(p, 'fix.start', { project, say: '' }, offer)
}

/** The pictures share one server: each page remembers its own tab, and sees the state through `change`. */
const view = (change, then) => async (f, page) => {
  const seen = {}
  await page.route('**/rpc', async (route) => {
    try {
      const { method, args } = route.request().postDataJSON()
      if (method === 'look') {
        if (args.tab) seen.tab = args.tab
        return await route.fulfill({ json: { ok: true, value: {} } })
      }
      if (method !== 'state') return await route.continue()
      const answer = await (await route.fetch()).json()
      if (answer.ok) { change(answer.value); Object.assign(answer.value, seen) }
      await route.fulfill({ json: answer })
    } catch (e) { if (!page.isClosed()) console.error(`[about] ${e.message.split('\n')[0]}`) }
  })
  await page.reload()
  await then(f)
}
/** As it is for someone who has no project yet. */
const nothing = (s) => Object.assign(s, { projects: [], project: null, sample: null, undo: null })
/** Without the strip that offers to delete the sample. */
const plain = (s) => { s.sample = null; for (const x of [s.project, ...s.projects]) x.sample = false }

export async function shoot(b, p, s, lang, out) {
  await prepare(p)
  const tab = (name, wait, then) => view(plain, async (f) => {
    await f.locator(`#tab-${name}`).click()
    await f.locator(wait).first().waitFor()
    await then?.(f)
  })
  const goal = view((s) => Object.assign(nothing(s), { draft: null, job: null }), async (f) => { await f.locator('#try-a').click() })
  const draft = (then) => view(nothing, async (f) => { await f.locator('#draft [data-no]').first().waitFor(); await then?.(f) })
  await take(b, p.base, lang, out, [
    { name: 'timeline', w: 1100, h: 688, go: tab('timeline', '#timeline [data-bar]') },
    { name: 'draft', w: 1100, h: 688, go: draft() },
    { name: 'fix', w: 1100, h: 688, go: tab('status', '#fix [data-change]', (f) => f.locator('#fix').evaluate((e) => { e.style.scrollMarginTop = '16px'; e.scrollIntoView() })) },
    { name: 'step-goal', w: 1000, h: 625, go: goal },
    { name: 'step-draft', w: 1000, h: 625, go: draft((f) => f.locator('#draft-start').scrollIntoViewIfNeeded()) },
    { name: 'step-late', w: 1000, h: 625, go: tab('board', '#band-fix') },
  ])
  await frameCover(b, out, 'timeline', 1000)
}
