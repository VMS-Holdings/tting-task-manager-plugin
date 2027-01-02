// How a channel counts, what it asks for, and where a long text is cut. The server checks the same rules again before it schedules.
const ADDRESS = /https?:\/\/\S+/gi
const EMOJI = /\p{Extended_Pictographic}|\p{Regional_Indicator}|\u20e3/u
const light = (c) => c <= 0x10ff || (c >= 0x2000 && c <= 0x200d) || (c >= 0x2010 && c <= 0x201f) || (c >= 0x2032 && c <= 0x2037)
const letters = (text) => [...new Intl.Segmenter('en', { granularity: 'grapheme' }).segment(text)].map((x) => x.segment)
const blank = (text) => !String(text ?? '').trim()
const isUrl = (text) => /^https?:\/\/[^\s/]+\S*$/i.test(String(text).trim())
const partsMost = 25

/** The pieces of a text in order, each with what it costs: `[text, cost]`. */
function costs(service, text) {
  if (service?.count !== 'weighted') return letters(text).map((x) => [x, 1])
  const out = []
  const plain = (s) => { for (const x of letters(s)) out.push([x, EMOJI.test(x) ? 2 : [...x.normalize('NFC')].reduce((n, c) => n + (light(c.codePointAt(0)) ? 1 : 2), 0)]) }
  let at = 0
  for (const m of text.matchAll(ADDRESS)) { plain(text.slice(at, m.index)); out.push([m[0], 23]); at = m.index + m[0].length }
  plain(text.slice(at))
  return out
}
const weigh = (service, text) => costs(service, text).reduce((n, [, cost]) => n + cost, 0)

/** Where the text goes over the limit, as an index into it. Null when it fits. */
function overAt(service, text) {
  if (!service || (service.count !== 'weighted' && text.length <= service.limit)) return null
  let used = 0, at = 0
  for (const [x, cost] of costs(service, text)) {
    used += cost
    if (used > service.limit) return at
    at += x.length
  }
  return null
}

const hashtags = (text) => (String(text).match(/#[\p{L}\p{M}\p{N}_]+/gu) ?? []).filter((x) => !/^#\p{N}+$/u.test(x))

const kindOf = (service, id) => service?.kinds?.find((k) => k.id === id) ?? service?.kinds?.[0] ?? null
const filesMost = (service, kind) => kindOf(service, kind)?.files ?? service?.files ?? 10
/** The extra boxes a person sees for this kind of post. */
const extrasOf = (service, variant) => (service?.extra ?? []).filter((x) => (!x.kinds || x.kinds.includes(kindOf(service, variant.kind)?.id)) && !excused(x, variant))
const excused = (x, variant) => !!x.unless && Object.entries(x.unless).some(([k, free]) => free.includes(variant.extra[k] ?? ''))

/** What keeps the post from being scheduled: `[{ key, vars }]`. `files` is `{ id: file }`. */
function problemsOf(channelId, variant, files = {}) {
  const s = channelId == null ? null : service(channelOf(channelId)?.service)
  if (!s) return [{ key: 'problem.no_channel', vars: {} }]
  const out = []
  const add = (key, vars = {}) => out.push({ key: `problem.${key}`, vars })
  const kind = kindOf(s, variant.kind)
  const own = variant.files.filter((id) => !files[id]?.missing).slice(0, filesMost(s, variant.kind))
  const need = kind?.need ?? s.need
  if (variant.parts.every(blank) && !own.length) add('empty')
  if (need === 'video' && !own.some((id) => files[id]?.kind === 'video')) add('video')
  if (need === 'media' && !own.length) add('media')
  const over = Math.max(...variant.parts.map((p) => weigh(s, p) - s.limit))
  if (over > 0) add('too_long', { n: over })
  if (variant.parts.length > partsMost) add('parts')
  const tags = s.tags ? hashtags(variant.parts.join('\n')).length - s.tags : 0
  if (tags > 0) add('tags', { n: tags })
  for (const x of extrasOf(s, variant)) {
    const value = String(variant.extra[x.id] ?? '')
    if (blank(value)) {
      if (kind?.need_extra?.includes(x.id) || x.unless) add(x.id)
      continue
    }
    if (x.type === 'url' && !isUrl(value)) add('url')
    if (x.max && letters(value).length > x.max) x.id === 'comment' ? add('comment') : add('field', { name: t(`extra.${x.id}`) })
    if (x.tags && hashtags(value).length > x.tags) add('comment_tags', { n: hashtags(value).length - x.tags })
  }
  if (extrasOf(s, variant).some((x) => x.id === 'end') && variant.extra.start && variant.extra.end && variant.extra.end < variant.extra.start) add('dates')
  return out
}
const problemText = (p) => t(p.key, p.vars)

/** Cuts a long text into parts that fit: at an empty line, else after a sentence, else between words. */
function splitParts(service, text) {
  const out = []
  let rest = text.trim()
  while (rest) {
    const at = overAt(service, rest)
    if (at == null) { out.push(rest); break }
    const last = (re) => { let cut = 0; for (const m of rest.matchAll(re)) { const end = m.index + m[0].length; if (m.index + m[0].trimEnd().length > at) break; cut = end } return cut }
    // A cut near the beginning would leave a part of a word or two.
    const far = (cut) => cut > at / 3 && cut
    const cut = far(last(/\n[^\S\n]*\n\s*/g)) || far(last(/[.!?…]+["'”’)\]]*\s+|[。！？]+[」』”’）]*\s*|\n+/g)) || last(/\s+/g) || Math.max(at, letters(rest)[0].length)
    const part = rest.slice(0, cut).trim()
    if (part) out.push(part)
    rest = rest.slice(cut).trim()
  }
  return out.length ? out : ['']
}
