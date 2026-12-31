import { until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

/** The first sample card in the person's own words: none of these may equal the back of the card, or AI has nothing to compare. */
const SAID = {
  ko: '여행 갈 때 들고 가는 짐',
  en: 'the bags you take with you on a trip',
  ja: '旅行のときに持っていくかばんなど',
  'zh-Hans': '出门旅行时随身带的箱子和包',
  es: 'las maletas y bolsas que llevas de viaje',
  fr: 'les valises et les sacs qu’on emporte en voyage',
  'pt-BR': 'as malas e bolsas que a gente leva na viagem',
}

export async function seed(p) { await p.call('sample.load') }

/** Undoes what an earlier try or a run with --keep left behind. */
async function fresh(p) {
  await p.call('sample.clear')
  await p.call('sample.load')
}

async function twice(what, lang, once) {
  let last
  for (let n = 0; n < 2; n++) {
    const { value, wrong } = await once()
    if (value) return value
    last = wrong
  }
  throw new Error(`${lang} ${what}: ${last}`)
}

const graded = (p, lang) => twice('study', lang, async () => {
  await fresh(p)
  const start = await p.call('study.start', { source: 'due', direction: 'forward', method: 'write' })
  if (start.question?.ask !== p.m('sample.w1.front')) return { wrong: `the first card is ${start.question?.ask}` }
  const answer = await p.call('study.answer', { card: start.question.card, said: SAID[lang] })
  if (!answer.answer.ask_ai) return { wrong: 'the answer was settled without AI' }
  const grade = await p.call('study.grade', { id: answer.answer.id })
  if (grade.verdict !== 'right' || !grade.why) return { wrong: `AI answered ${JSON.stringify({ verdict: grade.verdict, why: grade.why, failed: grade.failed })}` }
  return { value: { 'study.start': start, 'study.answer': answer, 'study.grade': grade } }
})

const proposed = (p, lang) => twice('make', lang, async () => {
  await p.call('make.start', { text: p.m('sample.text'), kind: 'word', level: 'auto', replace: true })
  const made = await until(async () => { const m = await p.call('make.state'); return m.state !== 'reading' && m }, `${lang} proposals`)
  return made.state === 'done' && made.rows.length >= 3 ? { value: made } : { wrong: `${made.state} with ${made.rows.length} cards` }
})

export async function shoot(b, p, s, lang, out) {
  const make = async (f) => { await f.locator('#make').click(); await f.locator('#text').waitFor() }
  // The today screen and the empty form have to be taken before anything is answered or made.
  await fresh(p)
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1280, h: 800, go: (f) => f.locator('#start').waitFor() },
    { name: 'step-paste', w: 1000, h: 625, go: make },
  ])

  const said = await graded(p, lang)
  await proposed(p, lang)
  // The pictures share one server and a card can be answered once, so each page gets the real answers recorded above.
  const write = async (f, page) => {
    await page.route('**/rpc', (route) => {
      const { method } = route.request().postDataJSON()
      return method in said ? route.fulfill({ json: { ok: true, value: said[method] } }) : route.continue()
    })
    await f.locator('#start').click()
    await f.locator('#said').fill(SAID[lang])
  }
  const list = async (f) => {
    await make(f)
    await f.locator('.proposals [data-id]').first().waitFor()
    await f.locator('#choose-all').evaluate((e) => { e.style.scrollMarginTop = '72px'; e.scrollIntoView({ block: 'start' }) })
  }
  await take(b, p.base, lang, out, [
    { name: 'study', w: 1100, h: 688, go: async (f, page) => { await write(f, page); await f.locator('#check').click(); await f.locator('#verdict[data-verdict=right]').waitFor() } },
    { name: 'make', w: 1100, h: 688, go: list },
    { name: 'step-choose', w: 1000, h: 625, go: async (f) => { await list(f); await f.locator('#save-proposals').evaluate((e) => { e.style.scrollMarginBottom = '24px'; e.scrollIntoView({ block: 'nearest' }) }) } },
    { name: 'step-answer', w: 1000, h: 625, go: write },
  ])
  await frameCover(b, out, 'home', 1000)
}
