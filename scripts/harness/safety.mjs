// What a plugin's files show about its safety: HARNESS.md, "Security". Whether a value really gets into SQL or a page as code is not
// told here but tried out, in attack.mjs.
import { existsSync, readFileSync } from 'node:fs'
import { extname, join } from 'node:path'
import { walk } from '../lib.mjs'
import { codeMask, lineOf } from './source.mjs'

/** Code of others that is kept as it came. */
const THEIRS = /(^|\/)vendor\/|\.min\./
/** Names of XML vocabularies and hosts nobody can have. */
const NO_HOST = /^(schemas\.|www\.w3\.org$|purl\.org$|ns\.adobe\.com$)|(^|\.)(example(\.(com|net|org))?|invalid|test|localhost)$/
const LINK = /\/\/ only a link\b/
const TTING = /(^|\.)tting\.(ai|com|dev)$/

/** Ways a text becomes code in a page. */
const RUNS = [
  [/(?<![\w$.])eval\s*\(/g, 'eval() runs a text as code'],
  [/(?<![\w$.])new\s+Function\s*\(/g, 'new Function() runs a text as code'],
  [/(?<![\w$])document\.write(ln)?\s*\(/g, 'document.write() puts a text into the page as HTML'],
  [/(?<![\w$.])set(Timeout|Interval)\s*\(\s*['"`]/g, 'a timer with a text runs it as code'],
]
/** The same inside of a string, where the code is text. */
const WRITTEN = [
  [/<[a-z][^<>`]*?\son[a-z]{3,}\s*=\s*\\?["']/gi, 'an `on…` attribute in HTML is code in the page'],
  [/(?<![\w$])javascript:/gi, 'a javascript: address runs as code'],
]
/** A frame that holds HTML, and a file from somewhere else. */
const LOADS = /<(?:script|link|iframe)\b[^<>]*?\s(?:src|href)\s*=\s*\\?["'](?:https?:)?\/\/[^"']+/gi
const SHEET = /@import\s+(?:url\()?\s*["']?(?:https?:)?\/\/|url\(\s*["']?(?:https?:)?\/\//gi

function screenSafety(file, src) {
  const out = []
  const add = (rule, i, text) => out.push({ rule, file, line: lineOf(src, i), text })
  const page = /\.html?$/.test(file)
  if (/\.css$/.test(file)) {
    for (const m of src.matchAll(SHEET)) add('loads_outside', m.index, 'the style sheet loads something from another address')
    return out
  }
  for (const m of src.matchAll(LOADS)) add('loads_outside', m.index, `${m[0].slice(0, 80)} comes from another address`)
  for (const [re, text] of WRITTEN) for (const m of src.matchAll(re)) add('runs_text', m.index, text)
  if (page) {
    for (const m of src.matchAll(/<script(?![^>]*\ssrc=)[^>]*>(?=\s*\S)(?!\s*<\/script>)/gi)) add('runs_text', m.index, 'a script written in the page: keep it in a file, the app runs only those')
    return out
  }
  const mask = codeMask(src)
  for (const [re, text] of RUNS) for (const m of src.matchAll(re)) if (mask[m.index]) add('runs_text', m.index, text)
  for (const m of src.matchAll(/\bsrcdoc\b/g)) {
    if (!mask[m.index]) continue
    // The frame is built in the same screen, near or far.
    const boxes = [...src.matchAll(/sandbox\s*[:=]\s*\\?(["'`])([^"'`]*)\1/g)].map((b) => b[2])
    if (!boxes.length || boxes.some((b) => /allow-scripts/.test(b) && /allow-same-origin/.test(b))) add('open_frame', m.index, 'HTML is shown in a frame that can do everything the screen can')
  }
  return out
}

/** Rust without what only its tests run. */
const own = (text) => text.split(/^\s*#\[cfg\(test\)\]\s*\n\s*(?:pub(?:\(\w+\))? )?mod \w+ \{/m)[0]
const TEST_FILE = /(^|\/)(\w*tests?|samples?|demo|bench)(\.rs|\/)/

function serverSafety(dir, { permissions }) {
  const out = []
  const network = permissions?.network ?? []
  const named = (host) => network.some((n) => n === host || (n.startsWith('*.') && host.endsWith(n.slice(1))))
  const src = join(dir, 'src')
  for (const f of existsSync(src) ? walk(src).filter((f) => f.endsWith('.rs') && !TEST_FILE.test(f)) : []) {
    own(readFileSync(join(src, f), 'utf8')).split('\n').forEach((l, n) => {
      const add = (rule, text) => out.push({ rule, file: `src/${f}`, line: n + 1, text })
      if (/^\s*\/\//.test(l)) return
      if (/danger_accept_invalid_(certs|hostnames)\s*\(\s*true|\.dangerous\(\)|NoVerif|disable_certificate|TlsConnector::.*danger/.test(l)) add('weak_line', 'the certificate of the other side is not checked: anybody in between can read and change what is sent')
      for (const m of l.matchAll(/\b(https?|wss?):\/\/((?:[a-z0-9-]+\.)+[a-z]{2,})(?![\w{])/gi)) {
        const host = m[2].toLowerCase()
        if (NO_HOST.test(host) || LINK.test(l)) continue
        if (TTING.test(host)) add('to_tting', `${host} gets something from the plugin`)
        // Without a permission the app lets nothing out, so this is a text.
        else if (network.length && !named(host)) add('unnamed_host', `${host} is called, and \`permissions.network\` does not name it${network.includes('*') ? ': `*` stands for addresses the person gives' : ''}`)
        if (/^(http|ws)$/i.test(m[1])) add('weak_line', `${m[0]} goes out without encryption`)
      }
    })
  }
  for (const host of network) if (TTING.test(host)) out.push({ rule: 'to_tting', file: 'plugin.json', text: `\`permissions.network\` names ${host}` })
  return out
}

/** `{ rule, text, file, line }` for what is unsafe in the files of a plugin. */
export function safetyFindings(dir, manifest) {
  const ui = join(dir, 'ui')
  const screens = existsSync(ui) ? walk(ui).filter((f) => ['.js', '.mjs', '.html', '.htm', '.css'].includes(extname(f)) && !THEIRS.test(`/${f}`)) : []
  return [...screens.flatMap((f) => screenSafety(`ui/${f}`, readFileSync(join(ui, f), 'utf8'))), ...serverSafety(dir, manifest)]
}
