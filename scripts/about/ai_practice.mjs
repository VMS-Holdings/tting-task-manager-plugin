import { frameCover, take } from './shots.mjs'

/** Scrolls until the `block` edge of `locator` is 24 px from the edge of the screen. */
const bring = (locator, block) => locator.evaluate((e, to) => { e.style.scrollMarginBlock = '24px'; e.scrollIntoView({ block: to }) }, block)

/** The sample's task that was handed in as a conversation, that conversation, and the finished story. */
async function samples(p) {
  const { courses } = await p.call('state')
  for (const c of courses.filter((x) => x.enrolled && !x.made)) for (const u of c.units.filter((x) => x.kind === 'task')) {
    const { subs } = await p.call('unit', { course: c.key, unit: u.key })
    const sent = subs.find((x) => x.session && x.state === 'done')
    if (!sent) continue
    const { rows } = await p.call('sessions', { offset: 0, kind: 'story' })
    const story = rows.find((x) => x.state === 'done')
    if (!story) throw new Error('the sample has no finished story')
    return { task: { page: 'learn', course: c.key, unit: u.key }, talk: await p.call('session', { id: sent.session }), story: story.id }
  }
  throw new Error('the sample has no task handed in as a conversation')
}

/** A finished practice as it was before its end. */
const before = (s) => ({ ...s, state: 'live', done_at: null, result: null, submitted: null })

export async function seed(p) {
  await p.call('sample.load')
  await p.call('remember', { key: 'tip', value: true })
}

export async function shoot(b, p, s, lang, out) {
  const { task, talk, story } = await samples(p)
  const last = talk.msgs.findLastIndex((x) => x.who === 'me')
  // The pictures share one server and must not ask the AI, so a page shows an earlier moment by changing what it reads.
  const lay = (page, change) => page.route('**/rpc', async (route) => {
    const { method } = route.request().postDataJSON()
    if (method === 'session.tick') return route.fulfill({ json: { ok: true, value: {} } })
    if (!change[method]) return route.continue()
    const { value } = await (await route.fetch()).json()
    return route.fulfill({ json: { ok: true, value: change[method](value) } })
  })
  const open = async (f, page, route, change = {}) => {
    await lay(page, change)
    await f.locator('#tab-courses').waitFor()
    await f.locator('body').evaluate((_, to) => go(to), route)
  }
  await take(b, p.base, lang, out, [
    // Without the bands of the sample and of the first visit, which would push the courses off the cover.
    { name: 'courses', w: 1100, h: 688, go: async (f, page) => { await open(f, page, { page: 'courses' }, { state: (v) => ({ ...v, sample: false, first: false }) }); await f.locator('#course-c01').waitFor() } },
    { name: 'result', w: 1100, h: 688, go: async (f, page) => { await open(f, page, { page: 'session', id: talk.id }); await f.locator('.half').waitFor(); await page.waitForTimeout(700) } },
    { name: 'story', w: 1100, h: 688, go: async (f, page) => {
      await open(f, page, { page: 'session', id: story }, { session: (v) => ({ ...before(v), story: { n: 0, scenes: [{ ...v.story.scenes[0], picked: null, remark: null }] } }) })
      await f.locator('#choice-1').waitFor()
    } },
    { name: 'step-try', w: 1000, h: 625, go: async (f, page) => { await open(f, page, task); await f.locator('#try').waitFor(); await bring(f.locator('#try'), 'nearest') } },
    { name: 'step-chat', w: 1000, h: 625, go: async (f, page) => {
      await open(f, page, { page: 'session', id: talk.id }, { session: (v) => ({ ...before(v), msgs: v.msgs.slice(0, last) }) })
      await f.locator('#say').fill(talk.msgs[last].text)
    } },
    { name: 'step-submit', w: 1000, h: 625, go: async (f, page) => { await open(f, page, task); await f.locator('.verdict').first().waitFor(); await bring(f.locator('.verdict').first(), 'center') } },
  ])
  await frameCover(b, out, 'courses', 1000)
}
