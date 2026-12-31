import { until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

const reportOf = async (p, status) => p.call('report', { id: (await p.call('reports', { status })).rows[0].id })

/** Fills the empty comments of the sample draft, so that the pictures show what the AI wrote. */
export async function seed(p, s, lang) {
  await p.call('sample.load')
  const { form } = await reportOf(p, 'draft')
  const { job } = await p.call('drafts.start', { form })
  const { items } = await until(async () => { const now = await p.call('drafts.poll', { job }); return now.finished && now }, `${lang} comments`)
  if (!items.length || items.some((x) => x.draft !== 'ai')) throw new Error(`${lang}: the AI did not write every comment`)
  const students = form.students.map((x) => {
    const made = items.find((y) => y.student_id === x.student_id)
    return made ? { ...x, ...made, phrase: x.touched ? x.phrase : made.phrase } : x
  })
  const saved = await p.call('report.save', { form: { ...form, students }, finish: false })
  if (saved.conflict) throw new Error(`${lang}: the draft was not saved: ${saved.conflict}`)
}

/** The student with the most to show: a comment, every kind of attendance, many exams. */
function fullest({ form, material }) {
  const weigh = (x) => {
    const m = material.students.find((y) => y.student_id === x.student_id)
    return (x.opinion ? 10 : 0) + Object.values(m?.marks ?? {}).filter(Boolean).length + (m?.took.length ?? 0)
  }
  return form.students.reduce((a, b) => (weigh(b) > weigh(a) ? b : a)).student_id
}

async function readSample(p, lang) {
  const { key, sheets: [{ n: sheet, plan }] } = await p.call('import.open', { sample: true })
  const read = await p.call('import.ai', { key, sheet, plan })
  await p.call('import.close', { key })
  if (read.plan.by !== 'ai') throw new Error(`${lang}: the AI did not read the sample file`)
  return read
}

const toTop = (locator) => locator.evaluate((e) => { e.style.scrollMarginTop = '16px'; e.scrollIntoView({ block: 'start' }) })
/** Waits for the answers to these methods, in this order. One wait for them all: between two waits an answer would go unseen. */
const answersTo = (page, ...methods) => page.waitForResponse((r) => {
  if (r.url().endsWith('/rpc') && r.request().postDataJSON().method === methods[0]) methods.shift()
  return !methods.length
})

export async function shoot(b, p, s, lang, out) {
  const [draft, done, read] = [await reportOf(p, 'draft'), await reportOf(p, 'done'), await readSample(p, lang)]
  const kid = `[data-kid="${fullest(done)}"]`
  // The pictures share one server: the AI answers once for all of them, and a page keeps its unsaved form to itself.
  const own = { 'import.ai': read, 'form.keep': {} }
  const alone = (page) => page.route('**/rpc', (route) => {
    const { method } = route.request().postDataJSON()
    return method in own ? route.fulfill({ json: { ok: true, value: own[method] } }) : route.continue()
  })
  const open = async (f, page, { form }) => {
    await alone(page)
    await f.locator(`[data-report="${form.id}"]`).click()
    await f.locator('#r-name').waitFor()
  }
  const write = async (f, page) => { await open(f, page, draft); await toTop(f.locator('#r-drafts')) }
  const finished = async (f, page) => { await open(f, page, done); await f.locator('#r-save-all').waitFor(); await toTop(f.locator(kid)) }
  const paper = async (f, page) => { await finished(f, page); await f.locator(`${kid} .preview`).click(); await f.locator('#paper').waitFor() }
  const files = async (f, page) => { await alone(page); await f.locator('#open-import').click(); await f.locator('#i-pick').waitFor() }
  const check = async (f, page) => {
    await files(f, page)
    // The table shows before the AI has answered, and is read again with what it said.
    await Promise.all([answersTo(page, 'import.ai', 'import.read'), f.locator('#i-sample').click()])
    await f.locator('#i-save').waitFor()
  }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1240, h: 775, go: paper },
    { name: 'paper', w: 1100, h: 688, go: paper },
    { name: 'write', w: 1100, h: 688, go: write },
    { name: 'check', w: 1100, h: 688, go: check },
    { name: 'step-file', w: 1000, h: 625, go: files },
    { name: 'step-check', w: 1000, h: 625, go: check },
    { name: 'step-finish', w: 1000, h: 625, go: finished },
  ])
  await frameCover(b, out, 'home', 1000)
}
