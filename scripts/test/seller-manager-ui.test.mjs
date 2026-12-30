import { test } from 'node:test'
import assert from 'node:assert/strict'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { readFileSync, readdirSync } from 'node:fs'
import { flatten, readJson, walk } from '../lib.mjs'

const HOME = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'plugins', 'seller_manager')
const read = (dir, ext) => walk(join(HOME, dir)).filter((f) => f.endsWith(ext) && f !== 'tests.rs').map((f) => readFileSync(join(HOME, dir, f), 'utf8')).join('\n')
const texts = Object.keys(flatten(readJson(join(HOME, 'locales', 'en.json'))))
const ui = read('ui', '.js'), src = read('src', '.rs')

test('seller_manager: every text the screen and the server ask for is there, and no other', () => {
  const manifest = readFileSync(join(HOME, 'plugin.json'), 'utf8')
  const asked = new Set([...ui.matchAll(/'([a-z_]+(?:\.[a-z0-9_]+)+)'/g), ...src.matchAll(/"((?:error|notice)\.[a-z_]+)"/g), ...manifest.matchAll(/"\$t:([^"]+)"/g)].map((m) => m[1]))
  const direct = [...ui.matchAll(/\bt\('([a-z0-9_.]+)'(?!\s*\+)/g), ...src.matchAll(/"((?:error|notice)\.[a-z_]+)"/g)].map((m) => m[1])
  assert.deepEqual(direct.filter((k) => !texts.includes(k)), [])
  const starts = [...ui.matchAll(/'([a-z_]+\.(?:[a-z_]+\.)*(?:[a-z]+_)?)'\s*\+/g), ...ui.matchAll(/`([a-z_]+\.(?:[a-z_]+\.)*(?:[a-z]+_)?)\$\{/g)].map((m) => m[1])
  assert.deepEqual([...new Set(starts)].filter((p) => !texts.some((k) => k.startsWith(p))), [])
  const connect = /^connect\.(naver|coupang)_[123]$/
  assert.deepEqual(texts.filter((k) => !asked.has(k) && !connect.test(k) && !starts.some((p) => k.startsWith(p)) && k !== 'name'), [])
})

test('seller_manager: every reason a marketplace gives has words', () => {
  const codes = [...src.matchAll(/Why::[A-Z][a-z]+ => "([a-z]+)"/g)].map((m) => m[1])
  assert.ok(codes.length >= 9, codes.join())
  assert.deepEqual(codes.flatMap((c) => [`why.${c}.title`, `why.${c}.body`]).filter((k) => !texts.includes(k)), [])
})

test('seller_manager: every screen file is loaded', () => {
  const html = readFileSync(join(HOME, 'ui', 'index.html'), 'utf8')
  const loaded = [...html.matchAll(/src="([^"]+)"/g)].map((m) => m[1]).sort()
  assert.deepEqual(loaded, readdirSync(join(HOME, 'ui')).filter((f) => f.endsWith('.js')).sort())
})
