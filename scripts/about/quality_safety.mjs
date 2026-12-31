import { frameCover, take } from './shots.mjs'

/** What the pictures open: the example inspection that is not finished, and the permit that is at work. */
async function sampleIds(p) {
  const first = async (kind, f) => (await p.call('list', { kind, f })).rows[0].id
  return { inspection: await first('inspection', { status: 'open' }), permit: await first('permit', { tile: 'working' }) }
}

export async function seed(p) { await p.call('sample.load') }

export async function shoot(b, p, s, lang, out) {
  const ids = await sampleIds(p)
  // The pictures share one server, so only the made-up answer of the model is given, and nothing is finished for real.
  const drafts = await p.call('ai.actions', { id: ids.inspection })
  const finished = async (page) => {
    const record = await p.call('get', { kind: 'inspection', id: ids.inspection })
    const ask = (id) => [...record.form.cover, ...record.form.pages.flatMap((x) => x.sections.flatMap((y) => y.items))].find((i) => i.id === id)
    const shown = (i) => ask(i)?.options?.find((o) => o.id === record.answers[i]?.value)?.text ?? ''
    const flags = record.flagged.map((item) => ({ item, ask: ask(item)?.ask ?? '', answer: shown(item), note: record.answers[item]?.note ?? '', verdict: null, title: ask(item)?.ask ?? '', priority: 'medium', due: null, actions: [], older: [] }))
    await page.route('**/rpc', (route) => {
      const { method } = route.request().postDataJSON()
      if (method === 'inspection.finish') return route.fulfill({ json: { ok: true, value: { record: { ...record, status: 'done' }, flags } } })
      if (method === 'ai.actions') return route.fulfill({ json: { ok: true, value: drafts } })
      return route.continue()
    })
  }
  const inspection = async (f) => { await f.locator('#nav-inspections').click(); await f.locator(`[data-id="inspection-${ids.inspection}"] .link`).first().click(); await f.locator('#finish').waitFor() }
  const finish = async (f, page) => { await inspection(f); await finished(page); await f.locator('#finish').click(); await f.locator('#make-all').waitFor(); await page.waitForTimeout(800) }
  const words = async (f, page) => { await inspection(f); await page.waitForTimeout(600); await f.locator('#by-words').click(); await f.locator('#words-text').fill(p.m('answer.words_example')) }
  const permit = async (f) => { await f.locator('#nav-permits').click(); await f.locator(`[data-id="permit-${ids.permit}"] .link`).first().click(); await f.locator('#permit-pause').waitFor() }
  const risks = async (f) => { await f.locator('#nav-risks').click(); await f.locator('#grid-left').waitFor() }
  const form = async (f) => { await f.locator('#nav-checklists').click(); await f.locator('#checklist-ai').click(); await f.locator('#modal textarea').fill(p.m('checklist.ai_example')) }
  await take(b, p.base, lang, out, [
    { name: 'today', w: 1040, h: 650 },
    { name: 'answer', w: 1100, h: 688, go: inspection },
    { name: 'risks', w: 1100, h: 688, go: risks },
    { name: 'permit', w: 1100, h: 688, go: permit },
    { name: 'step-answer', w: 1100, h: 688, go: words },
    { name: 'step-finish', w: 1100, h: 688, go: finish },
    { name: 'step-form', w: 1100, h: 688, go: form },
  ])
  await frameCover(b, out, 'today', 1000)
}
