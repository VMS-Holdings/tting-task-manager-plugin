import { frameCover, take } from './shots.mjs'

export async function seed(p) {
  await p.call('sample.load')
}

/** The choice the sample's story makes for a record under review. */
function pick(r) {
  const can = (code) => r.choices.find((c) => c.code === code && !c.blocked)
  if (r.target === 'attend') return r.reasons.includes('same_name') ? r.choices.filter((c) => c.code === 'person').sort((a, b) => String(a.member.no).localeCompare(String(b.member.no)))[0] : can('guest')
  if (r.reasons.includes('also_direct')) return can('direct')
  if (r.reasons.includes('holder_unfit')) return can('reject')
  return can('accept') ?? can('reject')
}
const first = (reviews) => reviews.find((r) => r.reasons.includes('also_direct')) ?? reviews[0]

async function decide(p, meeting, r) {
  const c = pick(r)
  const out = await p.call('decide', { meeting, target: r.target, id: r.id, choice: c?.code, member: c?.member?.id ?? c?.member ?? undefined, memo: c?.memo ? p.m('choice.accept_paper') : undefined, seen: r.seen })
  if (!out?.undo) throw new Error(`cannot decide ${r.target} ${r.id}`)
  return out.undo
}

/** What the screens read once `n` records are settled. The settling is taken back: the pictures share one server. */
async function after(p, meeting, n) {
  const undos = []
  for (let i = 0; i < n; i++) {
    const { reviews } = await p.call('check', { meeting })
    if (!reviews.length) break
    undos.push(await decide(p, meeting, first(reviews)))
  }
  const answers = {
    state: await p.call('state'),
    rev: await p.call('rev'),
    'meeting.card': await p.call('meeting.card', { id: meeting }),
    'meeting.open': await p.call('meeting.open', { id: meeting }),
    check: await p.call('check', { meeting }),
    'minutes.get': await p.call('minutes.get', { meeting, public: false }),
  }
  for (const undo of undos.reverse()) await p.call('undo', { undo })
  return answers
}

/** Gives the page those answers, from the start or once it presses a choice. */
const answer = (page, answers, waits = false) => {
  let on = !waits
  return page.route('**/rpc', (route) => {
    const { method } = route.request().postDataJSON()
    if (method === 'decide') { on = true; return route.fulfill({ json: { ok: true, value: { undo: 'shown' } } }) }
    return on && Object.hasOwn(answers, method) ? route.fulfill({ json: { ok: true, value: answers[method] } }) : route.continue()
  })
}

export async function shoot(b, p, s, lang, out) {
  const { id } = await p.call('sample.load')
  const review = first((await p.call('check', { meeting: id })).reviews)
  const one = await after(p, id, 1)
  const all = await after(p, id, 12)

  const open = async (f, step) => {
    await f.locator(`#meet-${id}`).click()
    await f.locator('#continue').click()
    const at = f.locator(`#step-${step}`)
    await at.waitFor()
    if (await at.getAttribute('aria-current') !== 'step') await at.click()
  }
  const check = async (f) => { await open(f, 'check'); await f.locator('#export-review').waitFor() }
  const minutes = async (f, page) => { await answer(page, all); await open(f, 'minutes'); await f.locator('#export-minutes').waitFor() }
  const bring = async (f) => {
    const names = [...p.m('sample.helpers').split('|'), p.m('sample.group_rep')]
    const head = ['member_no', 'name', 'joined'].map((k) => p.m(`member.${k}`))
    await open(f, 'members')
    await f.locator('#import-member').click()
    await f.locator('#paste').fill([head, ...names.map((name, i) => [`0${14 + i}`, name, '2025-04-01'])].map((row) => row.join('\t')).join('\n'))
    await f.locator('#read').click()
    await f.locator('#import-save').waitFor()
  }
  const decided = async (f, page) => {
    await answer(page, one, true)
    await check(f)
    const choice = f.locator(`[data-id="${review.target}-${review.id}"] [data-choice="direct"]`)
    await choice.click()
    await choice.waitFor({ state: 'detached' })
  }

  await take(b, p.base, lang, out, [
    { name: 'home', w: 1100, h: 688 },
    { name: 'check', w: 1100, h: 688, go: check },
    { name: 'minutes', w: 1100, h: 688, go: minutes },
    { name: 'step-bring', w: 1000, h: 625, go: bring },
    { name: 'step-decide', w: 1000, h: 625, go: decided },
    { name: 'step-minutes', w: 1000, h: 625, go: minutes },
  ])
  await frameCover(b, out, 'home', 1000)
}
