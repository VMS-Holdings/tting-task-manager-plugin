import { until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

const LIMIT = 150_000
const RUNNING = 32 * 60

/** The date and time `secs` after an entry's start, counted on the plugin's own clock so that midnight does not matter. */
const wall = (entry, secs) => {
  const [date, time] = new Date(Date.parse(`${entry.date}T${entry.from}:00Z`) + secs * 1000).toISOString().split('T')
  return { date, time: time.slice(0, 5) }
}
const ok = (value) => { if (value?.wrong) throw new Error(`refused: ${JSON.stringify(value.wrong)}`); return value }

/** Moves the start of the running timer so that the clock shows 0:32. */
async function set(p) {
  const { now, running } = await p.call('state')
  const minute = running.start - (running.start % 60)
  ok(await p.call('timer.update', wall(running, now - RUNNING - minute)))
}

export async function seed(p) {
  await p.call('sample.add')
  // The newest sample entry ended 15 minutes ago. An hour earlier, it does not overlap the timer started below.
  const { now } = await p.call('state')
  const [last] = (await p.call('entries.list', { limit: 1 })).entries
  if (last.end > now - RUNNING - 60) {
    const { date, time } = wall(last, -3600)
    ok(await p.call('entry.save', { id: last.id, date, from: time, secs: last.secs, subject_id: last.subject_id, memo: last.memo }))
  }

  await p.call('draft.read', { text: p.m('sample.text'), replace: true })
  const draft = await until(async () => { const s = await p.call('state'); return s.draft.state !== 'reading' && s.draft }, 'draft', LIMIT)
  if (draft.state !== 'ready' || draft.by !== 'model') throw new Error(`the text was not read by AI: ${draft.state} ${draft.by}`)

  const last7 = { period: 'last7', offset: 0, subjects: [] }
  const { from, to } = await p.call('stats', last7)
  await p.call('review.write', { from, to })
  await until(async () => !(await p.call('state')).reviewing, 'review', LIMIT)
  const { review } = await p.call('stats', last7)
  if (!review || review.failed || review.by !== 'model') throw new Error('the review was not written by AI')

  const math = (await p.call('state')).subjects.find((s) => s.name === p.m('sample.subject.math'))
  await p.call('timer.start', { subject_id: math.id, memo: p.m('sample.memo.book2') })
  await set(p)
}

/** The page gets the state after `change`, and what `answers` says for a call named there. The server, which every picture shares, keeps its own. */
async function pretend(page, change, answers = {}) {
  await page.route('**/rpc', async (route) => {
    const { method } = route.request().postDataJSON()
    if (answers[method]) return route.fulfill({ json: { ok: true, value: answers[method]() } })
    if (method !== 'state') return route.continue()
    const json = await (await route.fetch()).json()
    change(json.value)
    return route.fulfill({ json })
  })
  await page.reload()
}

export async function shoot(b, p, s, lang, out) {
  // With --keep the timer has been running since the last time.
  await set(p)
  const home = (f) => f.locator('[data-subject][aria-pressed="true"]').first().waitFor()
  /** Nothing runs yet. The video goes on to press the first subject, and its clock begins. */
  const start = async (f, page) => {
    let entry, began
    await pretend(page, (state) => {
      entry = { ...state.running, memo: '', start: began ?? state.now }
      const { date, time } = wall(state.running, entry.start - state.running.start)
      state.running = began ? { ...entry, date, from: time } : null
      if (!began) for (const x of state.subjects) x.running = false
    }, { 'timer.start': () => { began = Math.floor(Date.now() / 1000); return { entry } } })
    const subject = f.locator('[data-subject]').first()
    await f.locator('[data-subject][aria-pressed="false"]').first().waitFor()
    if (!b.record) return
    await subject.click()
    await f.locator('[data-subject][aria-pressed="true"]').first().waitFor()
    await page.waitForTimeout(2200)
  }
  const before = async (f, page) => {
    await pretend(page, ({ draft }) => Object.assign(draft, { state: 'none', by: null, dropped: 0, on: 0, secs: 0, rows: [] }))
    await f.locator('#write').click()
    await f.locator('#read').waitFor()
  }
  const write = async (f) => {
    await f.locator('#write').click()
    const row = f.locator('[data-row]').last()
    await row.waitFor()
    await row.evaluate((e) => e.scrollIntoView({ block: 'nearest' }))
  }
  const stats = async (f) => { await f.locator('#tab-stats').click(); await f.locator('[data-stat]').first().waitFor() }
  const review = async (f) => {
    await stats(f)
    const box = f.locator('#review[data-state="ready"]')
    await box.waitFor()
    await box.evaluate((e) => { e.style.scrollMarginTop = '16px'; e.scrollIntoView({ block: 'start' }) })
  }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1000, h: 625, go: home },
    { name: 'write', w: 1100, h: 688, go: write },
    { name: 'stats', w: 1100, h: 688, go: stats },
    { name: 'step-start', w: 1000, h: 625, go: start },
    { name: 'step-write', w: 1000, h: 625, go: before },
    { name: 'step-review', w: 1000, h: 625, go: review },
  ])
  await frameCover(b, out, 'home', 1000)
}
