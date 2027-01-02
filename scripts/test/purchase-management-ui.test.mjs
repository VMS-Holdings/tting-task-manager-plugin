// plugins/purchase_management/ui: numbers as a person types them, and a field that was changed while the person was in it.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { ROOT } from '../lib.mjs'

const ui = (file) => readFileSync(join(ROOT, 'plugins/purchase_management/ui', file), 'utf8')
const load = (file, names, given = {}) => new Function(...Object.keys(given), `${ui(file)}\nreturn { ${names.join(', ')} }`)(...Object.values(given))
const parse = (lang) => load('parts.js', ['parseNumber'], { lang }).parseNumber

test('a mark between digits is a point unless it groups thousands', () => {
  for (const [lang, cases] of Object.entries({
    fr: { '1.5': 1500, '12.50': 12500, '1,5': 1500, '1 234,5': 1234500 },
    es: { '1.5': 1500, '1.234,5': 1234500, '1.234': 1234000, '1.234.567': 1234567000 },
    'pt-BR': { '12.50': 12500, '1.720': 1720000 },
    ko: { '1,5': 1500, '1,720': 1720000, '1,234,567.5': 1234567500, '1.5': 1500, '0,500': 500, '-2.5': -2500 },
    en: { '1,5': 1500, '1.234,5': 1234500, '$1,720': 1720000 },
  })) for (const [text, n] of Object.entries(cases)) assert.equal(parse(lang)(text, 1000), n, `${lang} ${text}`)
  for (const text of ['1,23,4', '1.2.3', '12,3456,789', 'x', '1-2']) assert.ok(Number.isNaN(parse('ko')(text, 1000)), text)
  assert.equal(parse('ko')(' ', 1000), null)
})

test('a field of a receipt tells the server what the person saw first', async () => {
  const sent = []
  const call = async (method, args) => { sent.push([method, args.was]); return {} }
  const { saver } = load('parts.js', ['saver'], { lang: 'ko', call })
  const { docSaver } = load('receipts.js', ['docSaver'], { SCREENS: {}, saver })
  await docSaver('receipt', { id: 1, rev: 1 }, 'receipts.line', 2, 'qty', 700).save(500, false, 1000)
  assert.deepEqual(sent, [['receipts.line', 1000]])
})
