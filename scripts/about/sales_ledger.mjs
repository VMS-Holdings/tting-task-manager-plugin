import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { CACHE, until } from './rig.mjs'
import { frameCover, take } from './shots.mjs'

const TODAY = '2026-12-29'

/** What the model would say: when to deliver, why this customer comes first or second, and what to write to them. */
const SAID = {
  ko: {
    memo: '내일 오전까지',
    why: ['가장 오래 지났고 아직 일부만 들어왔어요.', '이제 막 기한이 지났으니 가볍게 확인하면 돼요.'],
    text: (us, date, amount) => `안녕하세요, ${us}입니다. ${date} 거래분 가운데 ${amount}이 아직 확인되지 않아 연락드려요. 바쁘시겠지만 한번 확인 부탁드려요. 고맙습니다.\n{account}`,
  },
  en: {
    memo: 'by tomorrow morning',
    why: ['This is the oldest one, and only part of it has come in.', 'It has only just become late, so a light reminder will do.'],
    text: (us, date, amount) => `Hi, this is ${us}. We have not yet seen ${amount} for the order of ${date}. Could you take a look when you have a moment? Thank you.\n{account}`,
  },
  ja: {
    memo: '明日の午前中まで',
    why: ['いちばん長く遅れていて、まだ一部しか入金がありません。', '期限を過ぎたばかりなので、軽い確認で十分です。'],
    text: (us, date, amount) => `お世話になっております。${us}です。${date}のお取引分のうち${amount}のご入金がまだ確認できておりません。お手すきの際にご確認をお願いいたします。\n{account}`,
  },
  'zh-Hans': {
    memo: '明天上午前',
    why: ['拖得最久，而且只收到了一部分。', '刚过期限，轻轻提醒一下就好。'],
    text: (us, date, amount) => `您好，这里是${us}。${date}的货款中还有${amount}尚未到账，方便的时候麻烦您核对一下。谢谢！\n{account}`,
  },
  es: {
    memo: 'antes de mañana al mediodía',
    why: ['Es el retraso más largo y solo ha llegado una parte.', 'Acaba de vencer, así que basta con un aviso amable.'],
    text: (us, date, amount) => `Hola, somos ${us}. Todavía no nos consta el pago de ${amount} de la venta del ${date}. ¿Podrían revisarlo cuando tengan un momento? Gracias.\n{account}`,
  },
  fr: {
    memo: 'avant demain midi',
    why: ['C’est le retard le plus ancien, et une partie seulement a été réglée.', 'L’échéance vient de passer : un petit rappel suffit.'],
    text: (us, date, amount) => `Bonjour, ici ${us}. Nous n’avons pas encore reçu ${amount} pour la vente du ${date}. Pourriez-vous vérifier quand vous aurez un moment ? Merci.\n{account}`,
  },
  'pt-BR': {
    memo: 'até amanhã de manhã',
    why: ['É o atraso mais antigo, e só uma parte foi paga.', 'Acabou de vencer, então um lembrete leve já resolve.'],
    text: (us, date, amount) => `Olá, aqui é da ${us}. Ainda não identificamos o pagamento de ${amount} da venda de ${date}. Você pode verificar quando tiver um momento? Obrigado.\n{account}`,
  },
}

const ASIDE = `import { readFileSync, readdirSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
import { join } from 'node:path'
const here = import.meta.dirname
const input = readFileSync(0, 'utf8')
const hit = readdirSync(here).filter((f) => f.endsWith('.json')).flatMap((f) => JSON.parse(readFileSync(join(here, f), 'utf8'))).find((a) => a.has.every((x) => input.includes(x)))
if (hit?.fail) process.exit(1)
if (hit) setTimeout(() => console.log(JSON.stringify({ structured_output: hit.value })), hit.wait ?? 0)
else {
  const PATH = process.env.PATH.split(':').filter((d) => d !== here).join(':')
  const r = spawnSync('claude', process.argv.slice(2), { input, encoding: 'utf8', maxBuffer: 1 << 26, env: { ...process.env, PATH } })
  process.stdout.write(r.stdout ?? '')
  process.exit(r.status ?? 1)
}
`
/**
 * Fixed answers in place of the model, so that the pictures do not change from one run to the next: a `claude` that stands
 * first on PATH. What it has no answer for goes to the real one. `list`: [{ has: [part of the input], value | fail, wait }]
 */
export function answers(name, list, dir = join(CACHE, 'sales_ledger-answers')) {
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'claude'), `#!/bin/sh\nexec "${process.execPath}" "${join(dir, 'claude.mjs')}" "$@"\n`, { mode: 0o755 })
  writeFileSync(join(dir, 'claude.mjs'), ASIDE)
  writeFileSync(join(dir, `${name}.json`), JSON.stringify(list))
  if (!process.env.PATH.split(':').includes(dir)) process.env.PATH = `${dir}:${process.env.PATH}`
}

/** A part of the input as it stands in JSON. */
export const inJson = (text) => JSON.stringify(text).slice(1, -1)
const byId = (list) => [...list].sort((a, b) => a.id - b.id)

/** A name the way a line writes it, which may leave out its spaces. */
const asIn = (line, name) => new RegExp([...name.replace(/\s/g, '')].map((c) => c.replace(/[^\p{L}\p{N}]/gu, '\\$&')).join('\\s*'), 'iu').exec(line)?.[0] ?? name

/** The answer to the sample text. Its lines and the sample's customers and items come in the same order in every language. */
export async function readingOf(p, lang) {
  const { text } = await p.call('sample.text')
  const { customers, items, places } = await p.call('state')
  const [snail, , pine, , sunset] = byId(customers)
  const [cup, , napkin] = byId(items)
  const lines = text.split('\n')
  const line = (item, qty) => ({ item: item.name, item_id: item.id, qty, unit: item.unit, price: null })
  const sale = (who, quote, more) => ({ customer: who.name, customer_id: who.id, date: TODAY, tax: null, same_as_last: false, is_return: false, memo: '', quotes: [quote], lines: [], ...more })
  const paid = (who, name, won, quote) => ({ payer: asIn(quote, name), customer_id: who.id, date: TODAY, amount: places ? won / 1000 : won, method: 'bank', memo: '', quotes: [quote] })
  const value = {
    sales: [sale(snail, lines[1], { memo: SAID[lang].memo, lines: [line(cup, 10), line(napkin, 3)] }), sale(pine, lines[2], { same_as_last: true })],
    payments: [paid(snail, snail.name, 484_000, lines[6]), paid(sunset, sunset.payers[0], 165_000, lines[8])],
  }
  return { has: [inJson(lines[1]), '"items"'], value }
}

/** The answer to who should be reminded: the oldest first, though it is the smaller amount. */
export async function remindersOf(p, lang) {
  const { customers, prefs, currency, places } = await p.call('state')
  const late = customers.filter((c) => c.overdue > 0).sort((a, b) => b.overdue - a.overdue)
  const money = (n) => lang === 'ko' && currency === 'KRW' ? `${n.toLocaleString('ko')}원` : new Intl.NumberFormat(lang, { style: 'currency', currency, currencyDisplay: 'narrowSymbol', minimumFractionDigits: places }).format(n / 10 ** places)
  const rows = []
  for (const c of late) {
    const open = (await p.call('ledger', { customer_id: c.id })).open.find((o) => o.overdue_days > 0)
    const [y, m, d] = open.date.split('-').map(Number)
    const date = new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric' }).format(new Date(y, m - 1, d))
    rows.push({ no: rows.length + 1, days: c.overdue_days, text: SAID[lang].text(prefs.us.name, date, money(c.overdue)) })
  }
  rows.sort((a, b) => b.days - a.days)
  return { has: ['"has_account"', `"language":"${lang}"`], value: { customers: rows.map(({ no, text }, n) => ({ no, reason: SAID[lang].why[n], text })) } }
}

const settled = (p, what, busy) => until(async () => { const s = await p.call('state'); return !busy(s) && s }, what, 60_000)

export async function read(p, text, sample = true) {
  await p.call('draft.read', { text, ...(sample && { sample }) })
  return (await settled(p, 'the draft', (s) => s.draft?.state === 'reading')).draft
}
export async function remind(p, tone = 'soft') {
  await p.call('chase.write', { tone })
  return (await settled(p, 'the reminders', (s) => s.chase?.writing)).chase
}

export async function seed(p, s, lang) {
  await p.call('clock.set', { date: TODAY })
  await p.call('sample.load')
  answers(lang, [await readingOf(p, lang), await remindersOf(p, lang)])
  const draft = await read(p, (await p.call('sample.text')).text)
  const on = (rows) => rows.filter((r) => r.on).length
  if (draft.state !== 'ready' || on(draft.sales) !== 2 || on(draft.payments) !== 2 || !draft.can_apply) throw new Error(`the text was not read as it should be: ${JSON.stringify(draft)}`)
  const chase = await remind(p)
  if (chase.by !== 'model' || chase.rows.length !== 2 || chase.rows.some((r) => r.fixed || !r.reason)) throw new Error(`the reminders were not used: ${JSON.stringify(chase)}`)
}

/** Scrolls until the `block` edge of `locator` is `gap` px from the edge of what scrolls. */
const bring = (locator, block = 'start', gap = 20) => locator.first().evaluate((e, [to, px]) => { e.style.scrollMarginBlock = `${px}px`; e.scrollIntoView({ block: to }) }, [block, gap])

export async function shoot(b, p, s, lang, out) {
  await p.call('clock.set', { date: TODAY })
  // With --keep the draft was put in the last time.
  const before = await p.call('state')
  if (before.draft.state === 'applied') await p.call('draft.undo', { id: before.draft.id })

  /** Without the strip that offers to delete the sample. `change`: what this page is told instead of what the server says. */
  const go = (then, change) => async (f, page) => {
    if (change) {
      await page.route('**/rpc', async (route) => {
        if (route.request().postDataJSON().method !== 'state') return route.continue()
        const json = await (await route.fetch()).json()
        change(json.value)
        return route.fulfill({ json })
      })
      await page.reload()
    }
    await f.locator('#tab-sales').waitFor()
    await f.locator('body').evaluate((e) => e.ownerDocument.head.append(Object.assign(e.ownerDocument.createElement('style'), { textContent: '#banner { display: none }' })))
    await then?.(f, page)
  }
  const tab = (name, wait) => async (f) => { await f.locator(`#tab-${name}`).click(); await f.locator(wait).first().waitFor() }

  await take(b, p.base, lang, out, [
    { name: 'draft', w: 1100, h: 688, go: go(async (f) => bring(f.locator('#draft'))) },
    { name: 'owed', w: 1200, h: 750, go: go(tab('receive', '#chase textarea')) },
    { name: 'step-write', w: 1000, h: 625, go: go(async (f) => { await until(() => f.locator('#read-text').inputValue(), 'the sample text', 10_000); await bring(f.locator('#read-go'), 'nearest') }, (state) => { state.draft = null }) },
    // The bar with the buttons lies over the last 60 px.
    { name: 'step-put', w: 1000, h: 625, go: go(async (f) => bring(f.locator('#draft .rest'), 'end', 76)) },
    { name: 'step-chase', w: 1000, h: 625, go: go(tab('receive', '#chase-write'), (state) => { state.chase = null }) },
  ])

  const { applied } = await p.call('draft.apply', { id: before.draft.id })
  await take(b, p.base, lang, out, [
    { name: 'home', w: 1100, h: 688, go: go((f) => f.locator('[id^="sale-row-"]').first().waitFor()) },
    { name: 'statement', w: 1100, h: 688, go: go(async (f) => { await f.locator(`#sale-row-${applied.sale_ids[0]}`).click(); await f.locator('#statement').waitFor() }) },
    { name: 'report', w: 1100, h: 688, go: go(async (f) => { await tab('report', '#report-rows')(f); await f.locator('#report-period').selectOption('this_month') }) },
  ])
  await frameCover(b, out, 'home', 1000)
}
