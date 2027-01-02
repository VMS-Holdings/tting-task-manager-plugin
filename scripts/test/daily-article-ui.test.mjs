import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import vm from 'node:vm'
import { ROOT, languages, readJson } from '../lib.mjs'

const PLUGIN = join(ROOT, 'plugins', 'daily_article')
const ui = (file) => readFileSync(join(PLUGIN, 'ui', file), 'utf8')
const texts = ui('core.js').split('// ---------- texts ----------')[1].split('// ---------- elements ----------')[0]
/** What the monitor says above the blogs when the server sends these numbers. */
const ruleText = (lang, rule) => {
  const h = (tag, props, ...kids) => kids.flat(Infinity).filter((k) => typeof k === 'string').join('')
  return vm.runInNewContext(`${texts}\n${ui('monitor.js')}\nsourcePanel({ sources: [], rule, opened_ever: rule.warm })`, { h, rule, lang, messages: readJson(join(PLUGIN, 'locales', `${lang}.json`)) })
}

test('daily_article: the monitor says over how many days it decides which blogs go, with the numbers of the server', () => {
  for (const lang of languages().required) {
    const said = ruleText(lang, { warm: 10, after_days: 21, within_days: 45, shown: 17, at_most: 6 })
    for (const n of [21, 45, 17, 6]) assert.match(said, new RegExp(`\\b${n}\\b`), lang)
  }
})
