import { frameCover, take } from './shots.mjs'

export async function seed(p) { await p.call('sample.load') }

const before = (day, n) => new Date(Date.parse(`${day}T00:00:00Z`) - n * 86_400_000).toISOString().slice(0, 10)

export async function shoot(b, p, s, lang, out) {
  const { today, digits, setup: { unit } } = await p.call('state')
  const list = async (state) => (await p.call('deposits.list', { state, q: '', reason: '', limit: 100 })).rows
  const held = await list('held')
  const family = held.find((d) => d.reasons.includes('unknown')), together = held.find((d) => d.reasons.includes('combined'))
  const known = (await list('ok')).find((d) => d.parts.length === 1)
  const { rows: people } = await p.call('members.list', { q: '', status: 'in', joined_from: '', joined_to: '', at: '' })

  const col = (key) => p.m(`cols.${key}`).split('|')[0]
  const money = (n) => (n / 10 ** digits).toLocaleString('en-US')
  const statement = [
    [col('date'), col('payer'), col('in')],
    [before(today, 1), people[0].name, money(unit * 5)],
    [before(today, 2), people.at(-1).name, money(unit * 3)],
    [known.date, known.name, money(known.amount)],
  ].map((row) => row.join('\t')).join('\n')

  // The pictures share one server, so the suggestion is put into the answer instead of asking a model and saving it.
  const hint = { parts: [{ kind: 'share', member: family.cands[0].member, amount: family.amount, note: '' }], why: p.m('cand.note').replace('{note}', p.m('sample.spouse_note')) }
  const suggest = (page) => page.route('**/rpc', async (route) => {
    if (route.request().postDataJSON().method !== 'deposits.list') return route.continue()
    const json = await (await route.fetch()).json()
    for (const d of json.value?.rows ?? []) if (d.id === family.id) d.hint = hint
    return route.fulfill({ json })
  })

  const open = async (f, name) => { await f.locator(`#go-${name}`).click(); await f.locator(`#go-${name}[aria-current=page]`).waitFor() }
  const unfold = async (f, id) => {
    await open(f, 'deposits')
    const row = f.locator(`.held[data-id="${id}"]`), fold = row.locator('.icon[aria-expanded]')
    await fold.waitFor()
    if (await fold.getAttribute('aria-expanded') !== 'true') await fold.click()
    await row.locator('[data-split]').waitFor()
    return row
  }
  const show = (row) => row.evaluate((e) => e.scrollIntoView({ block: 'nearest' }))

  await take(b, p.base, lang, out, [
    { name: 'home', w: 1100, h: 688, go: (f) => f.locator('#check').waitFor() },
    { name: 'deposits', w: 1100, h: 688, go: async (f, page) => { await suggest(page); await show(await unfold(f, family.id)) } },
    { name: 'gaps', w: 1100, h: 688, go: async (f) => { await open(f, 'gaps'); await f.locator('#todo').waitFor() } },
    { name: 'step-bring', w: 1000, h: 625, go: async (f) => {
      await open(f, 'deposits')
      await f.locator('#add-deposits').click()
      await f.locator('#text').fill(statement)
      await f.locator('#read').click()
      await f.locator('#import-save').waitFor()
    } },
    { name: 'step-link', w: 1000, h: 625, go: async (f) => {
      const row = await unfold(f, together.id)
      await row.locator('[data-split]').click()
      await f.locator('#split-save').waitFor()
      await show(row)
    } },
    // A year back, so that the picture is full in January too.
    { name: 'step-moves', w: 1000, h: 625, go: async (f) => { await open(f, 'moves'); await f.locator('#from').fill(before(today, 365)); await f.locator('#unit-of').waitFor() } },
  ])
  await frameCover(b, out, 'home', 1000)
}
