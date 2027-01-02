// Reads the source of a screen without running it: the elements it builds with helper calls such as `h('button', { … }, text)`
// and the HTML it writes in .html files and strings. Good enough to find what is surely missing; what it cannot tell, it leaves out.

const REGEX_BEFORE = /(^|[(,=:[!&|?{};+\-*%~^<>]|\b(return|typeof|case|in|of|delete|void|throw|new|else|do))\s*$/

/** The end of the string, template, comment or regular expression that starts at `i`, or `i` when none does. */
function skip(src, i, inner) {
  const c = src[i]
  if (c === '/' && src[i + 1] === '/') { const e = src.indexOf('\n', i); return e < 0 ? src.length : e }
  if (c === '/' && src[i + 1] === '*') { const e = src.indexOf('*/', i + 2); return e < 0 ? src.length : e + 2 }
  if (c === "'" || c === '"') {
    let j = i + 1
    while (j < src.length && src[j] !== c && src[j] !== '\n') j += src[j] === '\\' ? 2 : 1
    return j + 1
  }
  if (c === '`') {
    let j = i + 1
    while (j < src.length && src[j] !== '`') {
      if (src[j] === '\\') { j += 2; continue }
      if (src[j] === '$' && src[j + 1] === '{') { const e = close(src, j + 1, inner); inner?.(j + 2, e - 1); j = e; continue }
      j++
    }
    return j + 1
  }
  if (c === '/' && REGEX_BEFORE.test(src.slice(Math.max(0, i - 24), i))) {
    let j = i + 1, set = false
    while (j < src.length && src[j] !== '\n') {
      if (src[j] === '\\') { j += 2; continue }
      if (src[j] === '[') set = true
      else if (src[j] === ']') set = false
      else if (src[j] === '/' && !set) break
      j++
    }
    return src[j] === '/' ? j + 1 : i
  }
  return i
}

/** Just past the bracket that closes the one at `open`. */
function close(src, open, inner) {
  let depth = 0
  for (let i = open; i < src.length;) {
    const e = skip(src, i, inner)
    if (e > i) { i = e; continue }
    if ('([{'.includes(src[i])) depth++
    if (')]}'.includes(src[i]) && --depth === 0) return i + 1
    i++
  }
  return src.length
}

/** True for each character that is code, not text, a comment or a regular expression. */
export function codeMask(src) {
  const mask = new Uint8Array(src.length)
  const walk = (from, to) => {
    for (let i = from; i < to;) {
      const e = skip(src, i, walk)
      if (e > i) { i = e; continue }
      mask[i++] = 1
    }
  }
  walk(0, src.length)
  return mask
}

/** `text` split at the commas outside every bracket and string. */
function pieces(text) {
  const out = []
  let from = 0
  for (let i = 0; i < text.length;) {
    const e = skip(text, i)
    if (e > i) { i = e; continue }
    if ('([{'.includes(text[i])) { i = close(text, i); continue }
    if (text[i] === ',') { out.push(text.slice(from, i)); from = i + 1 }
    i++
  }
  out.push(text.slice(from))
  return out.map((p) => p.trim()).filter(Boolean)
}

/** `{ a: 1, 'b-c': x, ...rest }` as a map of source texts. `open` when something in it is not known. */
function props(text) {
  if (text === undefined || /^(null|undefined)$/.test(text)) return { map: new Map(), open: false }
  if (!text.startsWith('{')) return { map: new Map(), open: true }
  const map = new Map()
  let open = false
  for (const p of pieces(text.slice(1, -1))) {
    const m = /^(?:'([^']+)'|"([^"]+)"|([\w$]+))\s*(?::([\s\S]*))?$/.exec(p)
    if (m) map.set(m[1] ?? m[2] ?? m[3], (m[4] ?? m[3] ?? '').trim())
    else open = true
  }
  return { map, open }
}

export const lineOf = (src, i) => src.slice(0, i).split('\n').length

const TAGS = 'button|a|input|select|textarea|summary|div|span|li|ul|ol|tr|td|th|p|section|article|header|label|img|i|b'
const NOT_ELEMENT = /^(call|hostCall|host|request|post|ask|t|rpc|on|off)$/
const LOOP = /^(map|flatMap|filter|from|concat|slice|entries|keys|values|sort|reverse|fill|reduce)$/
/**
 * Elements built in code: `{ tag, map, open, children, line, within }`. `within` is what is around it, the nearest first: a tag, or
 * `name()` for a function that is not known here.
 */
export function built(src, mask = codeMask(src)) {
  const out = []
  const re = new RegExp(`(?<![\\w$.])([A-Za-z_$][\\w$]*)\\(\\s*(['"])(${TAGS})\\2\\s*[,)]`, 'g')
  for (let m; (m = re.exec(src));) {
    if (!mask[m.index] || NOT_ELEMENT.test(m[1])) continue
    const at = m.index + m[1].length
    const end = close(src, at)
    const [, second, ...children] = pieces(src.slice(at + 1, end - 1))
    if (second !== undefined) out.push({ tag: m[3], ...props(second), children, line: lineOf(src, m.index), from: m.index, end })
  }
  const calls = []
  for (const m of src.matchAll(/([A-Za-z_$][\w$]*)\(/g)) if (mask[m.index]) calls.push({ name: m[1], from: m.index, at: m.index + m[1].length, end: 0 })
  const built = new Map(out.map((e) => [e.from, e]))
  for (const e of out) {
    e.within = calls
      .filter((c) => c.from < e.from && c.from > e.from - 4000 && !LOOP.test(c.name) && (c.end ||= close(src, c.at)) >= e.end)
      .sort((a, b) => b.from - a.from)
      .map((c) => built.get(c.from)?.tag ?? `${c.name}()`)
  }
  return out
}

/** Elements written as HTML: `{ tag, map, inner, line }`. Attribute values keep their `${…}`. */
export function written(src, inText = () => true) {
  const out = []
  for (const m of src.matchAll(/<(button|a|input|select|textarea|summary|div|span|li|tr|td)(?=[\s>])/g)) {
    if (!inText(m.index)) continue
    let i = m.index + m[0].length
    const map = new Map()
    while (i < src.length && src[i] !== '>') {
      if (src[i] === '$' && src[i + 1] === '{') { map.set('${', ''); i = close(src, i + 1); continue }
      const a = /^([@:\w-]+)(?:\s*=\s*)?/.exec(src.slice(i, i + 200))
      if (!a) { i++; continue }
      i += a[0].length
      let value = ''
      if (a[0].includes('=')) {
        const q = src[i] === '"' || src[i] === "'" ? src[i] : null
        const from = q ? ++i : i
        while (i < src.length && (q ? src[i] !== q : !/[\s>]/.test(src[i]))) i = src[i] === '$' && src[i + 1] === '{' ? close(src, i + 1) : i + 1
        value = src.slice(from, i)
        if (q) i++
      }
      map.set(a[1], value)
    }
    const end = src.indexOf(`</${m[1]}>`, i)
    out.push({ tag: m[1], map, inner: end < 0 ? '' : src.slice(i + 1, end), line: lineOf(src, m.index) })
  }
  return out
}

/** The methods a screen asks its server for by a written name. */
export function calledMethods(src, mask = codeMask(src)) {
  const out = new Set()
  for (const m of src.matchAll(/(?<![\w$.])call\(\s*(['"])([a-z][\w.]*)\1\s*[,)]/g)) if (mask[m.index]) out.add(m[2])
  return [...out]
}

/** What a screen gives with each request it makes: `{ state: ['shown'], undo: ['batch'] }`. Only the names that are written there. */
export function calledWith(src, mask = codeMask(src)) {
  const out = {}
  for (const m of src.matchAll(/(?<![\w$.])call\(\s*(['"])([a-z][\w.]*)\1\s*,\s*(?=\{)/g)) {
    if (!mask[m.index]) continue
    const open = m.index + m[0].length
    out[m[2]] = [...new Set([...(out[m[2]] ?? []), ...props(src.slice(open, close(src, open))).map.keys()])]
  }
  return out
}
