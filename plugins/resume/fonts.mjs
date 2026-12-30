#!/usr/bin/env node
// node fonts.mjs --out <dir>: puts the paper's fonts and their licenses into <dir>. They are open (OFL), about 100 MB, and taken
// unchanged from their makers' repositories, so this repository keeps only where each one is and what it must hash to.
import { createHash } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { parseArgs } from 'node:util'

const GOOGLE = 'google/fonts/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl'
const SERIF = 'adobe-fonts/source-serif/80d3f8894c09c937bebfa9011247d2e1c79fd6f4'
const SANS = 'adobe-fonts/source-sans/6ff242b93a9b863cbe55a27630e0d2d26bcc11de'
const MONO = 'googlefonts/RobotoMono/7bf0b33178844cc7d0c9915b746ece1be7f46bea'

const PINS = JSON.parse(readFileSync(new URL('fonts.json', import.meta.url), 'utf8'))
const cache = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'target', 'fonts')

const four = (from, name, [regular, bold, italic, both], to = name) =>
  [[regular, 'Regular'], [bold, 'Bold'], [italic, 'Italic'], [both, 'BoldItalic']].map(([style, as]) => [`${from}/${name}-${style}.ttf`, `${to}-${as}.ttf`])
const PLAIN = ['Regular', 'Bold', 'Italic', 'BoldItalic']
const ADOBE = ['Regular', 'Bold', 'It', 'BoldIt']
const CJK = ['Sans', 'Serif'].flatMap((kind) => ['KR', 'JP', 'SC'].map((at) => `Noto${kind}${at}`))
export const FILES = [
  ...four(`${SERIF}/TTF`, 'SourceSerif4', ADOBE), ...four(`${SANS}/TTF`, 'SourceSans3', ADOBE),
  ...four(`${GOOGLE}/tinos`, 'Tinos', PLAIN), ...four(`${GOOGLE}/carlito`, 'Carlito', PLAIN),
  ...four(`${GOOGLE}/comicneue`, 'ComicNeue', PLAIN), ...four(`${GOOGLE}/courierprime`, 'CourierPrime', PLAIN),
  ...four(`${MONO}/fonts/ttf`, 'RobotoMono', PLAIN), ...CJK.map((name) => [`${GOOGLE}/${name.toLowerCase()}/${name}%5Bwght%5D.ttf`, `${name}.ttf`]),
  [`${SERIF}/LICENSE.md`, 'SourceSerif4-LICENSE.txt'], [`${SANS}/LICENSE.md`, 'SourceSans3-LICENSE.txt'], [`${GOOGLE}/carlito/OFL.txt`, 'Carlito-LICENSE.txt'],
  [`googlefonts/tinos/4106aab86ddefe26d58a69745e04ae9479d22993/OFL.txt`, 'Tinos-LICENSE.txt'], [`${GOOGLE}/comicneue/OFL.txt`, 'ComicNeue-LICENSE.txt'], [`${GOOGLE}/courierprime/OFL.txt`, 'CourierPrime-LICENSE.txt'],
  [`${GOOGLE}/robotomono/OFL.txt`, 'RobotoMono-LICENSE.txt'], [`${GOOGLE}/notosanskr/OFL.txt`, 'NotoSansCJK-LICENSE.txt'], [`${GOOGLE}/notoserifkr/OFL.txt`, 'NotoSerifCJK-LICENSE.txt'],
]
const sha = (bytes) => createHash('sha256').update(bytes).digest('hex')

async function one([from, name]) {
  const file = join(cache, name)
  if (existsSync(file) && sha(readFileSync(file)) === PINS[name]) return
  let last
  for (let n = 0; n < 4; n++) {
    try {
      const r = await fetch(`https://raw.githubusercontent.com/${from}`, { signal: AbortSignal.timeout(120_000) })
      if (!r.ok) throw new Error(`${r.status}`)
      const bytes = Buffer.from(await r.arrayBuffer())
      if (sha(bytes) !== PINS[name]) throw new Error(`hash is ${sha(bytes)}`)
      writeFileSync(`${file}.${process.pid}`, bytes)
      return renameSync(`${file}.${process.pid}`, file)
    } catch (e) { last = e }
    await new Promise((r) => setTimeout(r, 1000 * 2 ** n))
  }
  throw new Error(`${name}: ${last.message}`)
}

export async function fonts(out) {
  mkdirSync(cache, { recursive: true })
  const queue = [...FILES]
  await Promise.all([1, 2, 3, 4, 5, 6].map(async () => { for (let f = queue.shift(); f; f = queue.shift()) await one(f) }))
  if (!out) return
  mkdirSync(out, { recursive: true })
  for (const [, name] of FILES) copyFileSync(join(cache, name), join(out, name))
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { values } = parseArgs({ options: { out: { type: 'string' } } })
  await fonts(values.out)
}
