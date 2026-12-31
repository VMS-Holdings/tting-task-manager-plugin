import { until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

// What the person writes when approving NV-8830, whose freight is not on the order.
const OPINION = { en: 'Freight confirmed with the supplier', ja: '運送費は仕入先に確認済み', 'zh-Hans': '运费已向供应商确认', ko: '운송비는 공급사에 확인했어요', es: 'Flete confirmado con el proveedor', fr: 'Fret confirmé avec le fournisseur', 'pt-BR': 'Frete confirmado com o fornecedor' }

export async function seed(p) { await p.call('sample.load') }

// Reads the made-up invoice once, so both themes and the video open the same one.
async function readSample(p) {
  const rows = async () => (await p.call('invoices', {})).rows
  let id = (await rows()).find((r) => r.number === 'PC-5525')?.id
  id ??= (await p.call('sample.read', { ai: true })).id
  await until(async () => (await rows()).some((r) => r.id === id && !['waiting', 'reading'].includes(r.reading)), 'sample invoice read')
  return id
}

export async function shoot(b, p, s, lang, out) {
  const open = (row) => async (f) => { await f.locator(row).click(); await f.locator('#band').waitFor() }
  const match = open('#rows [data-number="NV-8830"]')
  const decide = async (f) => {
    await match(f)
    await f.locator('#decide').click()
    await f.locator('#pick-approved').click()
    await f.locator('#opinion').fill(OPINION[lang])
    await f.locator('#confirm').waitFor()
  }
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1280, h: 800 },
    { name: 'match', w: 1280, h: 800, go: match },
    { name: 'decide', w: 1280, h: 800, go: decide },
    { name: 'step-compare', w: 1000, h: 625, go: async (f) => { await match(f); await f.locator('#extra').scrollIntoViewIfNeeded() } },
    { name: 'step-decide', w: 1000, h: 625, go: decide },
  ])
  // After the list pictures: the read adds an invoice.
  const id = await readSample(p)
  await take(b, p.base, lang, out, [{ name: 'step-add', w: 1100, h: 688, go: open(`#rows [data-id="${id}"]`) }])
  await frameCover(b, out, 'home', 1000)
}
