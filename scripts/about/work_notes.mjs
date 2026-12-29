import { frameCover, take } from './shots.mjs'

/** How to send a receipt again: one of the sample notes answers it. */
const QUESTION = {
  en: 'How do I resend a receipt?',
  ja: '領収書を送り直すには？',
  'zh-Hans': '怎么重新发送收据？',
  ko: '영수증 다시 보내려면?',
  es: '¿Cómo reenvío un recibo?',
  fr: 'Comment renvoyer un reçu ?',
  'pt-BR': 'Como reenviar um recibo?',
}

export async function seed(p) { await p.call('sample.load') }

/** Scrolls whatever holds `locator` until its `block` edge is 16 px from the edge of the screen. */
const bring = (locator, block = 'start') => locator.evaluate((e, to) => { e.style.scrollMarginBlock = '16px'; e.scrollIntoView({ block: to }) }, block)

/** Presses the lines of the first note until one shows the words it came from. */
async function showSource(f) {
  for (const line of await f.locator('[data-made="0"] .bodyline').all()) {
    await line.click({ timeout: 2000 }).catch(() => {})
    if (await f.locator('#preview .source .lit').count()) return
  }
  throw new Error('no line shows its source')
}

export async function shoot(b, p, s, lang, out) {
  const { example } = await p.call('state')
  const { preview } = await p.call('read', { text: example })
  await p.call('draft.save', { text: '', preview: null })
  if (preview?.by !== 'model') throw new Error('the AI did not sort the memo')
  const reply = await p.call('ask', { question: QUESTION[lang] })
  if (reply.by !== 'model') throw new Error(`the AI did not answer: ${reply.by}`)

  // The pictures share one server, and the light and the dark one show the same answer.
  const own = { read: { preview }, 'draft.save': null, ask: reply }
  const answer = (page) => page.route('**/rpc', (route) => {
    const { method } = route.request().postDataJSON()
    return method in own ? route.fulfill({ json: { ok: true, value: own[method] } }) : route.continue()
  })
  const write = async (f, page) => {
    await answer(page)
    const open = f.locator('#open-composer')
    if (await open.isVisible()) await open.click()
    await f.locator('#text').fill(example)
  }
  const check = async (f, page) => { await write(f, page); await f.locator('#read').click(); await f.locator('#save').waitFor() }
  const ask = async (f, page) => {
    await answer(page)
    await f.locator('#find').fill(QUESTION[lang])
    await f.locator('#ask').click()
    await f.locator('#answer').waitFor()
    await bring(f.locator('#find'))
  }
  await take(b, p.base, lang, out, [
    { name: 'window', w: 1000, h: 625 },
    { name: 'home', w: 1100, h: 688 },
    { name: 'check', w: 1100, h: 688, go: async (f, page) => { await check(f, page); await showSource(f); await bring(f.locator('#preview')) } },
    { name: 'ask', w: 1100, h: 688, go: ask },
    { name: 'step-write', w: 1000, h: 625, go: write },
    { name: 'step-save', w: 1000, h: 625, go: async (f, page) => { await check(f, page); await bring(f.locator('#save'), 'end') } },
    { name: 'step-ask', w: 1000, h: 625, go: ask },
  ])
  await frameCover(b, out, 'window', 1000)
}
