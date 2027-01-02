// The window where a post is written, and the small windows a post needs: tags, time, notes, repeating, files, emoji.

// ---------- typing ----------
let composing = false
addEventListener('compositionstart', () => { composing = true }, true)
addEventListener('compositionend', () => { composing = false }, true)
/** Runs `work` once no syllable is half typed. */
const whenTyped = (work) => composing ? addEventListener('compositionend', () => setTimeout(work), { once: true }) : work()
/** Draws again, and gives the cursor back to the element with the same id. */
function keepCursor(work) {
  const had = document.activeElement, id = had?.id, a = had?.selectionStart, b = had?.selectionEnd
  work()
  if (!id || had.isConnected) return
  const now = byId(id)
  now?.focus({ preventScroll: true })
  if (a != null && now?.setSelectionRange) try { now.setSelectionRange(a, b) } catch { /* a date box has no cursor */ }
}
async function copyOut(text) {
  try { await navigator.clipboard.writeText(text) } catch {
    const box = h('textarea', { value: text, style: 'position:fixed;opacity:0' })
    document.body.append(box); box.select(); document.execCommand('copy'); box.remove()
  }
}
/**
 * A text box that grows with its text. `mark(text)` gives where the text goes over the limit, or null.
 * The copy behind the box gives the height and holds the red part.
 */
function paper({ id, value, label, placeholder, mark = () => null, oninput, max, readOnly, ...extra }) {
  const shade = h('div', { class: 'shade', 'aria-hidden': 'true' })
  const paint = () => {
    const text = box.value, at = mark(text)
    fill(shade, at == null ? text : text.slice(0, at), at != null && h('mark', {}, text.slice(at)), '\n')
  }
  const box = h('textarea', { class: 'write', id, value, 'aria-label': label, placeholder, maxlength: max, readOnly, spellcheck: 'false', oninput: () => { paint(); oninput(box.value) }, ...extra })
  box.paint = paint
  paint()
  return h('div', { class: 'paper' }, shade, box)
}
/** `apart`: 'word' keeps a blank before the text, 'block' puts it into lines of its own. */
function putAtCursor(box, text, apart = null) {
  const a = box.selectionStart, b = box.selectionEnd, before = box.value.slice(0, a), after = box.value.slice(b)
  const lead = apart === 'word' ? (a > 0 && !/\s$/.test(before) ? ' ' : '') : apart === 'block' && !blank(before) ? (/\n[ \t]*\n$/.test(before) ? '' : /\n$/.test(before) ? '\n' : '\n\n') : ''
  const tail = apart === 'block' && !blank(after) && !after.startsWith('\n') ? '\n\n' : ''
  box.focus({ preventScroll: true })
  box.setRangeText(lead + text + tail, a, b, 'end')
  box.dispatchEvent(new Event('input', { bubbles: true }))
}

// ---------- files. A host is what holds them: a post or an idea. ----------
/**
 * host: `{ files: { id: file }, sending: [], failed: [], ids(key), setIds(key, ids), key(), most(), locked(), drawn() }`
 * `key` tells the channels of one post apart; an idea has one.
 */
const FILES_MOST = 10
function attach(host, jobs) {
  const key = host.key()
  host.failed = []
  const room = FILES_MOST - host.ids(key).length - host.sending.filter((x) => x.key === key).length
  if (jobs.length > room) host.failed.push(t('compose.files_max'))
  for (const job of jobs.slice(0, Math.max(0, room))) {
    const one = { key, name: job.name, step: 0 }
    host.sending.push(one)
    one.done = job.run((step) => { one.step = step; one.bar?.style.setProperty('width', `${Math.round(step * 100)}%`) }).then((file) => {
      host.sending.splice(host.sending.indexOf(one), 1)
      if (one.off) return
      host.files[file.id] = file
      host.setIds(one.key, [...host.ids(one.key), file.id])
    }).catch((e) => {
      host.sending.splice(host.sending.indexOf(one), 1)
      if (!one.off) host.failed.push(t('compose.file_failed', { name: job.name, why: errorText(e) }))
    }).finally(() => host.drawn())
  }
  host.drawn()
}
const chosen = (list) => [...list].map((f) => ({ name: f.name, run: (step) => upload(f, step) }))
const dropped = (items) => items.map((x) => ({ name: x.name, run: () => takeDropped(x) }))
const ACCEPT = 'image/png,image/jpeg,image/gif,image/webp,video/mp4,video/quicktime,video/webm'
/** The hidden box a button opens to choose files. */
const fileInput = (onpick, { many = true, accept = ACCEPT } = {}) => h('input', { type: 'file', accept, multiple: many, hidden: true, onchange: (e) => { const list = [...e.target.files]; e.target.value = ''; if (list.length) onpick(list) } })
async function replaceFile(host, id, f) {
  try {
    const made = await upload(f)
    await call('file.replace', { id, with: made.id })
    if (thumbs.has(made.id)) thumbs.set(id, thumbs.get(made.id)); else thumbs.delete(id)
    host.files[id] = { ...made, id, missing: false }
  } catch (e) { host.failed = [t('compose.file_failed', { name: f.name, why: errorText(e) })] }
  host.drawn()
}
function fileStrip(host) {
  const key = host.key(), ids = host.ids(key), locked = host.locked()
  const put_ = (next) => { host.setIds(key, next); host.drawn() }
  const move = (id, before) => { const rest = ids.filter((x) => x !== id); const at = before == null ? rest.length : rest.indexOf(before); rest.splice(at, 0, id); put_(rest) }
  const tile = (id, i) => {
    const f = host.files[id] ?? { name: '' }
    const el = h('div', { class: `file${i >= host.most() ? ' extra-file' : ''}`, 'data-tile': id }, thumb(id), f.kind === 'video' && h('span', { class: 'film' }, svg('play', 16)),
      f.missing ? [h('button', { class: 'lost', type: 'button', onclick: (e) => e.currentTarget.nextSibling.click() }, t('compose.file_missing'), h('b', {}, t('compose.file_again'))), fileInput(([x]) => replaceFile(host, id, x), { many: false })]
        : h('button', { class: 'whole', type: 'button', 'aria-label': f.name, title: f.name, disabled: locked, onclick: (e) => menu(e.currentTarget, [
          { label: t('compose.file_left'), icon: 'left', off: i === 0, act: () => move(id, ids[i - 1]) },
          { label: t('compose.file_right'), icon: 'right', off: i === ids.length - 1, act: () => move(id, ids[i + 2] ?? null) },
          '-', { label: t('common.delete'), icon: 'x', act: () => put_(ids.filter((x) => x !== id)) }]) }),
      !locked && icoBtn('x', t('compose.remove_file', { name: f.name }), () => put_(ids.filter((x) => x !== id)), { class: 'small', size: 14 }))
    if (!locked && ids.length > 1) draggable(el, {
      over: (x, y) => { const to = under(x, y, '[data-tile]'); return to && +to.dataset.tile !== id ? to : null },
      drop: (to) => { const other = +to.dataset.tile, from = ids.indexOf(id), dest = ids.indexOf(other); move(id, from < dest ? ids[dest + 1] ?? null : other) },
    })
    return el
  }
  const wait = (one) => { one.bar = h('i', { style: `width:${Math.round(one.step * 100)}%` }); return h('div', { class: 'file sending', role: 'img', 'aria-label': t('compose.sending', { name: one.name }), title: one.name }, spin(), h('span', { class: 'cut' }, one.name), h('span', { class: 'goal' }, one.bar), icoBtn('x', t('compose.remove_file', { name: one.name }), () => { one.off = true; host.sending.splice(host.sending.indexOf(one), 1); host.drawn() }, { class: 'small', size: 14 })) }
  const take = [h('button', { class: 'drop', type: 'button', onclick: (e) => e.currentTarget.nextSibling.click() }, svg('image', 20), h('span', {}, t('compose.drop'))), fileInput((list) => attach(host, chosen(list)))]
  return [
    h('div', { class: 'files' }, ids.map(tile), host.sending.filter((x) => x.key === key).map(wait), !locked && ids.length < FILES_MOST && take),
    ids.length > host.most() && h('p', { class: 'hint' }, t('compose.file_over', { n: host.most() })),
    host.failed.length > 0 && h('div', { class: 'stop-line bad', role: 'alert' }, svg('warn', 14), h('div', { class: 'gap' }, host.failed.map((x) => h('div', {}, x))), icoBtn('x', t('common.close'), () => { host.failed = []; host.drawn() }, { class: 'small', size: 13 })),
  ]
}
/** Files dragged in from a file manager, outside the app. */
function dropZone(el, host) {
  const on = (yes) => el.querySelector('.drop')?.classList.toggle('over', yes)
  el.addEventListener('dragover', (e) => { if (e.dataTransfer?.types.includes('Files') && !host.locked()) { e.preventDefault(); on(true) } })
  el.addEventListener('dragleave', (e) => { if (!el.contains(e.relatedTarget)) on(false) })
  el.addEventListener('drop', (e) => { if (!e.dataTransfer?.files.length || host.locked()) return; e.preventDefault(); on(false); attach(host, chosen(e.dataTransfer.files)) })
}
/** Files the app gave. False when nothing open can take them. */
function dropFiles(items) {
  const host = dialogs.at(-1)?.files
  if (!host || host.locked()) return false
  attach(host, dropped(items))
  return true
}

// ---------- emoji and hashtags ----------
const EMOJIS = '😀 😄 😁 😂 🤣 😊 😍 🥰 😘 😋 😎 🤩 🥳 🤔 🤗 😌 😴 😅 😭 😢 😤 😱 🥺 🙃 👍 👏 🙌 🙏 💪 🤝 👋 ✌️ 👌 🤞 👇 👉 ❤️ 🧡 💛 💚 💙 💜 🤍 💕 💖 💯 ✨ 🔥 ⭐ 🌟 💫 💥 🎉 🎊 🎁 🎂 🎈 🏆 🥇 🎯 📌 📍 📣 📢 🔔 💡 📷 🎬 🎥 🎧 🎵 📝 📚 📅 ⏰ ✅ ☑️ ❌ ⚠️ ❗ ❓ 💬 🛒 💰 🏷️ 🚀 🌱 🌿 🌸 🌷 🌼 🌻 🍀 🍁 🍂 ❄️ ⛄ 🎄 ☀️ 🌤️ 🌈 🌙 ☔ 🌊 🍞 🥐 🥖 🍰 🧁 🍪 🍩 🍫 🍓 🍎 🍋 🥑 🥗 🍜 🍣 🍕 🍔 ☕ 🍵 🥂 🍷 🐶 🐱 🐻 🐰 🦋 ✈️ 🚗 🏠 🏖️ 🏕️ 🏃 🧘 🚴 💄 👗 👟 💍'.split(' ')
function pickEmoji(anchor, onpick) {
  pop(anchor, h('div', { class: 'emojis' }, EMOJIS.map((x) => h('button', { type: 'button', 'aria-label': x, onclick: () => { closePop(); onpick(x) } }, x))), { label: t('compose.emoji'), width: 316 })
}
function pickHashtags(anchor, onpick) {
  pop(anchor, [
    h('div', { class: 'pop-head' }, h('b', {}, t('hashtags.title')), h('span', { class: 'gap' }), btn(t('hashtags.new'), () => editHashtags(null), 'small quiet', { icon: 'plus' })),
    S.hashtags.length ? h('div', { class: 'pop-list' }, S.hashtags.map((x) => h('div', { class: 'pop-row' },
      h('button', { type: 'button', class: 'pop-main', onclick: () => { closePop(); onpick(x.text) } }, h('b', { class: 'cut' }, x.name), h('span', { class: 'hint two' }, x.text)),
      icoBtn('edit', t('hashtags.edit'), () => editHashtags(x), { class: 'small', size: 14 }),
      icoBtn('trash', t('common.delete'), async () => {
        if (await confirmAsk(t('hashtags.delete_title', { name: x.name }), '', t('common.delete'), true)) { closePop(); await run(() => call('hashtags.delete', { id: x.id })) }
      }, { class: 'small', size: 14 })))) : h('p', { class: 'hint pop-empty' }, t('hashtags.none')),
  ], { label: t('hashtags.title'), width: 320 })
}
function editHashtags(x) {
  const v = { name: x?.name ?? '', text: x?.text ?? '' }
  smallForm(t(x ? 'hashtags.edit' : 'hashtags.new'), () => [
    labelled(t('common.name'), h('input', { class: 'field', value: v.name, maxlength: 40, 'data-focus': true, oninput: (e) => { v.name = e.target.value } })),
    labelled(t('hashtags.text'), h('textarea', { class: 'field', rows: 4, value: v.text, placeholder: t('hashtags.text_ph'), oninput: (e) => { v.text = e.target.value } })),
  ], () => call('hashtags.save', { id: x?.id, rev: x?.rev, ...v }))
}
/** A little window with boxes and a save button. It stays open when saving fails. */
function smallForm(title, body, save, { label = t('common.save'), width = 440, extra, saved } = {}) {
  let busy = false
  const go = async (box) => {
    if (busy) return
    busy = true
    try { const out = await save(); await box.close(true); await load(); saved?.(out) } catch (e) { sayError(e) } finally { busy = false }
  }
  const box = dialog((b) => ({
    head: [h('h2', {}, title), h('span', { class: 'gap' }), closeX(b)],
    body: body(b),
    foot: [extra?.(b), h('span', { class: 'gap' }), btn(t('common.cancel'), () => b.close(), 'quiet'), btn(label, () => go(b), 'accent')],
  }), { width, label: title })
  box.el.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing && e.target.matches('input')) { e.preventDefault(); go(box) } })
  return box
}

// ---------- tags ----------
const TAGS_MOST = 10
function pickTags(anchor, ids, onchange) {
  let now = [...ids], find = ''
  const set = (next, id) => { if (next.length > TAGS_MOST) return say(t('tag.most'), { error: true }); now = next; onchange([...now], id); list() }
  const flip = (id) => set(now.includes(id) ? now.filter((x) => x !== id) : [...now, id], id)
  const make = () => editTag(null, find.trim(), (id) => { if (now.length < TAGS_MOST) onchange([...now, id], id); else say(t('tag.most'), { error: true }) })
  const rows = h('div', { class: 'pop-list' })
  const found = () => S.tags.filter((x) => x.name.toLowerCase().includes(find.trim().toLowerCase()))
  const list = () => {
    const word = find.trim(), hits = found()
    fill(rows, hits.map((x) => h('button', { type: 'button', class: 'pop-main line', role: 'menuitemcheckbox', 'aria-checked': String(now.includes(x.id)), onclick: () => flip(x.id) },
      h('i', { class: 'dot-tag', style: `--tc:var(--t-${x.color})` }), h('span', { class: 'gap cut' }, x.name), now.includes(x.id) && svg('check', 15))),
    word && !S.tags.some((x) => x.name.toLowerCase() === word.toLowerCase()) && h('button', { type: 'button', class: 'pop-main line', id: 'tag-create', onclick: make }, svg('plus', 15), h('span', { class: 'gap cut' }, t('tag.create', { name: word }))),
    !S.tags.length && !word && h('p', { class: 'hint pop-empty' }, t('tag.none')))
    box?.place()
  }
  const input = h('input', { class: 'field', id: 'tag-find', placeholder: t('tag.find'), 'aria-label': t('tag.find'), maxlength: 40, oninput: (e) => { find = e.target.value; list() }, onkeydown: (e) => {
    if (e.key === 'ArrowDown') { e.preventDefault(); rows.querySelector('button')?.focus() }
    if (e.key !== 'Enter' || e.isComposing) return
    e.preventDefault()
    const hits = found()
    if (find.trim() && !hits.length) make(); else if (find.trim()) flip(hits[0].id)
  } })
  let box = null
  list()
  box = pop(anchor, [h('div', { class: 'pop-find' }, input), rows, h('div', { class: 'pop-foot' }, btn(t('tag.new'), make, 'small quiet', { icon: 'plus' }), h('span', { class: 'gap' }), S.tags.length > 0 && btn(t('tag.manage'), manageTags, 'small quiet', { icon: 'settings' }))], { label: t('compose.tags'), width: 268 })
  input.focus({ preventScroll: true })
}
function editTag(x, name, saved) {
  const v = { name: x?.name ?? name ?? '', color: x?.color ?? 'violet' }
  smallForm(t(x ? 'tag.edit' : 'tag.new'), (box) => [
    labelled(t('common.name'), h('input', { class: 'field', id: 'tag-name', value: v.name, maxlength: 40, 'data-focus': true, oninput: (e) => { v.name = e.target.value } })),
    h('div', { class: 'labelled' }, h('span', {}, t('tag.color')), h('div', { class: 'dots', role: 'radiogroup', 'aria-label': t('tag.color') }, F.colors.map((c) =>
      h('button', { type: 'button', role: 'radio', id: `color-${c}`, 'aria-checked': String(c === v.color), 'aria-label': t(`color.${c}`), title: t(`color.${c}`), style: `--tc:var(--t-${c})`, onclick: () => { v.color = c; keepCursor(() => box.redraw()) } }, c === v.color && svg('check', 18))))),
  ], () => call('tag.save', { id: x?.id, rev: x?.rev, name: v.name.trim(), color: v.color }), { width: 512, label: t('tag.save'), saved: (r) => saved?.(r.id) })
}
function manageTags() {
  const box = dialog((b) => ({
    head: [h('h2', {}, t('tag.manage')), h('span', { class: 'gap' }), btn(t('tag.new'), () => editTag(null, '', () => b.redraw()), 'small', { icon: 'plus' }), closeX(b)],
    body: S.tags.length ? h('div', { class: 'rows' }, S.tags.map((x) => h('div', { class: 'row', 'data-id': `tag-${x.id}` }, tagPill(x.id), h('span', { class: 'gap' }), h('span', { class: 'count' }, x.used),
      icoBtn('edit', `${t('tag.edit')} ${x.name}`, () => editTag(x, '', () => b.redraw())),
      icoBtn('trash', `${t('common.delete')} ${x.name}`, async () => {
        if (!(await confirmAsk(t('tag.delete_title', { name: x.name }), t('tag.delete_body', { n: x.used }), t('common.delete'), true))) return
        await run(() => call('tag.delete', { id: x.id })); if (box.el.isConnected) box.redraw()
      })))) : h('p', { class: 'hint' }, t('tag.none')),
  }), { width: 460, label: t('tag.manage') })
  box.follow = box.redraw
}
const tagsLabel = (ids) => { const have = ids.map(tagOf).filter(Boolean); return have.length ? [h('i', { class: 'dot-tag', style: `--tc:var(--t-${have[0].color})` }), h('span', { class: 'cut' }, have[0].name), have.length > 1 && h('span', { class: 'n' }, `+${have.length - 1}`)] : [svg('tag', 15), t('compose.tags')] }

// ---------- when ----------
const later = (date, time, minutes) => { const d = new Date(`${date}T${time}:00Z`); d.setUTCMinutes(d.getUTCMinutes() + minutes); const s = d.toISOString(); return [s.slice(0, 10), s.slice(11, 16)] }
/**
 * A small calendar and a clock. `ok(date, time)` gets the answer; `back()` shows a way back.
 * `sent: true` asks when a post went up: days before now can be chosen and days after cannot.
 */
function pickWhen(anchor, { date, time, channels = [], ok, back, sent = false }) {
  const start = date && time ? [date, time] : sent ? [S.today, clock()] : later(S.today, clock(), 60)
  let day = date ?? start[0], [hh, mm] = (time ?? start[1]).split(':'), month = `${day.slice(0, 7)}-01`, free = []
  const parts = new Intl.DateTimeFormat(lang, { hour: 'numeric', minute: '2-digit' }).formatToParts(new Date(2026, 0, 1, 15))
  const half = parts.some((p) => p.type === 'dayPeriod'), halfFirst = half && parts.findIndex((p) => p.type === 'dayPeriod') < parts.findIndex((p) => p.type === 'hour')
  const now = () => `${hh}:${mm}`
  const wrong = () => sent ? day > S.today || (day === S.today && now() > clock()) : isPast(day, now())
  const cal = h('div', { class: 'mini' }), clockBox = h('div', { class: 'clock' }), pills = h('div', { class: 'free' }), why = h('p', { class: 'why', role: 'alert' })
  const done = btn(t('common.done'), () => { const d = day, x = now(); closePop(); ok(d, x) }, 'accent small', { icon: 'check', id: 'when-ok' })
  const state = () => { done.disabled = wrong(); fill(why, wrong() && t(sent ? 'error.future' : 'when.past')) ; box?.place() }
  const drawCal = () => keepCursor(() => {
    const first = weekStart(month)
    const cells = Array.from({ length: 42 }, (_, i) => addDays(first, i)).filter((d, i) => i < 35 || d.slice(0, 7) === month.slice(0, 7) || addDays(first, 35).slice(0, 7) === month.slice(0, 7))
    fill(cal, h('div', { class: 'mini-head' }, h('b', { class: 'gap' }, monthText(month)), icoBtn('left', monthText(addMonths(month, -1)), () => { month = addMonths(month, -1); drawCal() }, { class: 'small', id: 'mini-prev' }), icoBtn('right', monthText(addMonths(month, 1)), () => { month = addMonths(month, 1); drawCal() }, { class: 'small', id: 'mini-next' })),
      h('div', { class: 'mini-grid' }, Array.from({ length: 7 }, (_, i) => h('span', {}, dayName(addDays(first, i), 'narrow'))), cells.map((d) => h('button', { type: 'button', id: `mini-${d}`, class: `${d === S.today ? 'today ' : ''}${d.slice(0, 7) === month.slice(0, 7) ? '' : 'other'}`, 'aria-pressed': String(d === day), 'aria-label': dayLong(d), disabled: sent ? d > S.today : d < S.today, onclick: () => { day = d; month = `${d.slice(0, 7)}-01`; drawCal(); state(); getFree() } }, +d.slice(8)))))
    box?.place()
  })
  const drawClock = () => {
    const n = +hh
    const shown = half ? n % 12 || 12 : hh
    const num = (value, label, low, high, set, id) => h('input', { class: 'field num', id, inputmode: 'numeric', maxlength: 2, value, 'aria-label': label, onfocus: (e) => e.target.select(), oninput: (e) => { const x = +e.target.value; if (/^\d+$/.test(e.target.value) && x >= low && x <= high) { set(x); state(); mark() } }, onblur: drawClock, onkeydown: (e) => {
      const step = { ArrowUp: 1, ArrowDown: -1 }[e.key]
      if (step) { e.preventDefault(); const span = high - low + 1; const x = ((+e.target.value - low + step + span) % span) + low; e.target.value = id === 'when-m' || !half ? String(x).padStart(2, '0') : x; set(x); state(); mark() }
      if (e.key === 'Enter' && !wrong()) { e.preventDefault(); done.click() }
    } })
    const ampm = half && h('button', { type: 'button', class: 'btn small', id: 'when-half', title: t('when.ampm'), onclick: () => { hh = String((+hh + 12) % 24).padStart(2, '0'); drawClock(); state(); mark() } }, t(n < 12 ? 'when.am' : 'when.pm'))
    keepCursor(() => fill(clockBox, svg('clock', 16), halfFirst && ampm,
      num(shown, t('when.hour'), half ? 1 : 0, half ? 12 : 23, (x) => { hh = String(half ? (x % 12) + (+hh >= 12 ? 12 : 0) : x).padStart(2, '0') }, 'when-h'), ':',
      num(mm, t('when.minute'), 0, 59, (x) => { mm = String(x).padStart(2, '0') }, 'when-m'), half && !halfFirst && ampm, h('span', { class: 'hint gap cut', title: S.tz }, S.tz.split('/').pop().replaceAll('_', ' '))))
  }
  const mark = () => { for (const b of pills.querySelectorAll('button')) b.setAttribute('aria-pressed', String(b.dataset.at === now())) }
  const getFree = async () => {
    const asked = day
    if (sent || !channels.length) return
    try {
      const { slots } = await call('slots', { from: day, to: day })
      if (asked !== day || !pills.isConnected) return
      free = [...new Set(slots.filter((s) => s.kind === 'slot' && s.date === day && channels.includes(s.channel)).map((s) => s.time))].sort()
    } catch { free = [] }
    fill(pills, free.length > 0 && h('span', { class: 'hint' }, t('when.free')), free.map((x) => h('button', { type: 'button', class: 'btn small', 'data-at': x, onclick: () => { [hh, mm] = x.split(':'); drawClock(); state(); mark() } }, timeText(x))))
    mark(); box?.place()
  }
  let box = null
  drawCal(); drawClock(); state()
  box = pop(anchor, [h('b', { class: 'when-title' }, t(sent ? 'post.posted_at' : 'when.title')), cal, clockBox, pills, why, h('div', { class: 'pop-foot' }, back && btn(t('common.back'), () => { closePop(); back() }, 'small quiet', { icon: 'left' }), h('span', { class: 'gap' }), done)], { cls: 'when-pop', label: t('when.title'), width: 320 })
  getFree()
}

// ---------- notes and repeating ----------
async function openNotes(anchor, id) {
  // Reading takes a moment, and the button may be drawn anew meanwhile.
  const r = anchor.getBoundingClientRect?.()
  const spot = r ? { getBoundingClientRect: () => r, contains: (x) => anchor.contains(x), focus: () => anchor.isConnected && anchor.focus(), isConnected: true } : anchor
  let notes, seen, box = null, text = '', editing = null
  const read = async () => { notes = (await call('post.get', { id })).notes; seen = S }
  try { await read() } catch (e) { return sayError(e) }
  const body = h('div', { class: 'notes' })
  /** After an error what was typed stays. A note that changed elsewhere is told, and the next press saves over it. */
  const change = async (work) => {
    try { await work(); editing = null } catch (e) { sayError(e) }
    try { await read() } catch (e) { sayError(e) }
    if (editing) editing.rev = notes.find((n) => n.id === editing.id)?.rev ?? editing.rev
    draw_(); load()
  }
  const draw_ = () => {
    fill(body, notes.length ? notes.map((n) => h('div', { class: 'note', 'data-id': `note-${n.id}` }, editing?.id === n.id
      ? [h('textarea', { class: 'field', id: 'note-edit', rows: 3, value: editing.text, 'aria-label': t('notes.title'), oninput: (e) => { editing.text = e.target.value } }), h('div', { class: 'note-acts' }, btn(t('common.cancel'), () => { editing = null; draw_() }, 'small quiet'), btn(t('common.save'), () => change(() => call('note.save', { id: n.id, rev: editing.rev, post_id: id, text: editing.text })), 'small accent'))]
      : [h('p', {}, n.text), h('div', { class: 'note-acts' }, h('span', { class: 'hint gap' }, whenText(n.date, n.time)), icoBtn('edit', t('common.edit'), () => { editing = { id: n.id, rev: n.rev, text: n.text }; draw_() }, { class: 'small', size: 14 }), icoBtn('trash', t('common.delete'), async () => { if (await confirmAsk(t('notes.delete_title'), t('post.delete_body'), t('common.delete'), true)) change(() => call('note.delete', { id: n.id })) }, { class: 'small', size: 14 }))]))
      : h('p', { class: 'hint pop-empty' }, t('notes.none')))
    box?.place()
  }
  const input = h('textarea', { class: 'field', id: 'note-text', rows: 2, placeholder: t('notes.ph'), 'aria-label': t('notes.title'), oninput: (e) => { text = e.target.value } })
  draw_()
  box = pop(spot, [h('div', { class: 'pop-head' }, h('b', {}, t('notes.title')), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), () => closePop(), { class: 'small' })), body, h('div', { class: 'note-new' }, input, btn(t('notes.add'), () => { if (!blank(text)) change(async () => { await call('note.save', { post_id: id, text: text.trim() }); text = ''; input.value = '' }) }, 'small accent', { id: 'note-add' }))], { label: t('notes.title'), width: 320 })
  box.follow = async () => { if (seen === S) return; try { await read(); if (box.el.isConnected) keepCursor(draw_) } catch (e) { console.warn(e) } }
  input.focus({ preventScroll: true })
}

function repeatDates(first, every, unit, times) {
  return Array.from({ length: times }, (_, i) => {
    if (unit !== 'month') return addDays(first, i * every * (unit === 'week' ? 7 : 1))
    const m = addMonths(first, i * every), last = addDays(addMonths(m, 1), -1)
    return `${m.slice(0, 7)}-${first.slice(8) > last.slice(8) ? last.slice(8) : first.slice(8)}`
  })
}
async function openRepeat(id) {
  let got
  try { got = await call('post.get', { id }) } catch (e) { return sayError(e) }
  const p = got.post, had = p.repeat_full
  const v = { every: had?.every ?? 1, unit: had?.unit ?? 'week', times: had?.times ?? 4 }
  const good = () => v.every >= 1 && v.every <= 30 && v.times >= 2 && v.times <= 52
  const days = h('p', { class: 'hint' })
  const show = () => {
    const all = good() && p.date ? repeatDates(p.date, v.every, v.unit, v.times) : []
    days.className = good() ? 'hint' : 'why'
    fill(days, good() ? all.slice(0, 6).map(dayText).join(' · ') + (all.length > 6 ? ` … ${dayText(all.at(-1))}` : '') : t('error.repeat'))
  }
  const number = (key, low, high, label) => h('input', { class: 'field num short', type: 'number', min: low, max: high, value: v[key], 'aria-label': label, oninput: (e) => { v[key] = Math.trunc(+e.target.value) || 0; show() } })
  show()
  smallForm(t('repeat.title'), () => [
    h('div', { class: 'labelled' }, h('span', {}, t('repeat.every')), h('div', { class: 'inline' }, number('every', 1, 30, t('repeat.every')), select(v.unit, ['day', 'week', 'month'].map((u) => [u, t(`repeat.${u}`)]), (u) => { v.unit = u; show() }, { 'aria-label': t('repeat.every') }))),
    h('div', { class: 'labelled' }, h('span', {}, t('repeat.times')), number('times', 2, 52, t('repeat.times'))),
    h('div', { class: 'labelled' }, h('span', {}, t('repeat.preview')), days),
  ], () => { if (!good()) throw new Error('error.repeat'); return call('post.repeat', { id, ...v }) }, {
    label: t('repeat.save'), width: 420, saved: () => say(t('repeat.saved')),
    extra: (box) => had && btn(t('repeat.stop'), async () => {
      if (!(await confirmAsk(t('repeat.stop_title'), t('repeat.stop_body'), t('repeat.stop'), true))) return
      await box.close(true)
      if (await run(() => call('post.repeat_stop', { id }))) say(t('repeat.stopped'))
    }, 'danger', { icon: 'stop' }),
  })
}

// ---------- the AI box: used beside a post and inside an idea ----------
const newAsk = () => ({ ask: '', state: '', text: '', check: false, how: 'write', token: 0 })
/** ctx: `{ text(), service, kind, source, replace(text), insert(text), drawn(), templates() }` */
function aiBox(ai, ctx) {
  const go = async (how) => {
    if (how === 'write' && blank(ai.ask) && !ctx.source) return byId('ai-ask')?.focus()
    const token = ++ai.token
    ai.how = how; ai.state = 'wait'; ctx.drawn()
    try {
      const r = await call('ai.write', { how, ask: how === 'write' ? ai.ask : '', text: ctx.text(), service: ctx.service?.id ?? null, kind: ctx.kind ?? null, source: ctx.source ?? null })
      if (ai.token !== token) return
      Object.assign(ai, { state: 'done', text: r.text, check: r.check })
    } catch (e) {
      if (ai.token !== token) return
      console.warn(e)
      ai.state = 'failed'
    }
    ctx.drawn()
    document.querySelector('.ai-box .ai-out')?.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
  }
  const stop = () => { ai.token++; ai.state = ''; ctx.drawn() }
  const again = btn(t('ai.again'), () => go(ai.how), 'small quiet', { icon: 'refresh', id: 'ai-again' })
  const over = ai.state === 'done' && ctx.service ? weigh(ctx.service, ai.text) - ctx.service.limit : 0
  const wait = ai.state === 'wait'
  return h('div', { class: 'ai-box' },
    ctx.source && h('p', { class: 'hint' }, t('ai.source', { title: ctx.source.title })),
    labelled(t('ai.ask'), h('textarea', { class: 'field', id: 'ai-ask', rows: 3, maxlength: 1000, placeholder: t('ai.ask_ph'), value: ai.ask, oninput: (e) => { ai.ask = e.target.value } })),
    btn(t('ai.go'), () => go('write'), 'accent', { id: 'ai-go', icon: 'wand', disabled: wait }),
    !blank(ctx.text()) && h('div', { class: 'labelled' }, h('span', {}, t('ai.from_text')), h('div', { class: 'chips' }, ['rephrase', 'shorter', 'longer', 'casual', 'formal'].map((how) => btn(t(`ai.${how}`), () => go(how), 'small', { disabled: wait, id: `ai-${how}` })))),
    wait && h('div', { class: 'ai-out', role: 'status' }, h('div', { class: 'shimmer' }), h('div', { class: 'ai-acts' }, spin(), h('span', { class: 'hint gap' }, t('ai.waiting')), btn(t('common.stop'), stop, 'small', { icon: 'stop', id: 'ai-stop' }))),
    ai.state === 'failed' && h('div', { class: 'ai-out', role: 'alert' }, h('p', {}, t('ai.failed')), h('div', { class: 'ai-acts' }, btn(t('common.retry'), () => go(ai.how), 'small', { icon: 'refresh' }), ctx.templates && btn(t('ai.to_templates'), ctx.templates, 'small', { icon: 'template' }))),
    ai.state === 'done' && h('div', { class: 'ai-out' }, h('p', { class: 'ai-text', id: 'ai-text' }, ai.text),
      ai.check && h('p', { class: 'stop-line' }, svg('warn', 14), h('span', {}, t('ai.check'))),
      over > 0 && h('p', { class: 'why' }, t('ai.over', { n: over })),
      h('div', { class: 'ai-acts' }, btn(t('ai.replace'), () => ctx.replace(ai.text), 'small accent', { id: 'ai-replace' }), !blank(ctx.text()) && btn(t('ai.insert'), () => ctx.insert(ai.text), 'small', { id: 'ai-insert' }), h('span', { class: 'gap' }), again)),
    h('p', { class: 'hint' }, t('ai.sent')))
}

// ---------- how a post looks once it is up. Drawn anew for each channel, with plain shapes. ----------
/** How much of the text shows before a person has to press for the rest. */
const FOLDS = { instagram: 125, facebook: 400, linkedin: 210, tiktok: 90, google: 250, pinterest: 100, substack: 600 }
let unfolded = false
function lookLike(c, v) {
  const channel = channelOf(v.channel), s = service(channel.service), id = s.id, name = channel.name, kind = kindOf(s, v.kind)?.id
  const pics = v.files.filter((x) => !c.files[x]?.missing).slice(0, filesMost(s, v.kind))
  const face = h('span', { class: 'face', 'aria-hidden': 'true' }, letters(name.replace(/^@/, ''))[0]?.toUpperCase())
  const film = (x) => c.files[x]?.kind === 'video' && h('span', { class: 'film' }, svg('play', 22))
  const none = (icon = 'picture') => svg(icon, 40)
  const stage = (cls = '') => h('div', { class: `stage-pic ${cls}` }, pics.length ? [thumb(pics[0]), film(pics[0]), pics.length > 1 && h('span', { class: 'of' }, `1/${pics.length}`)] : none(s.need === 'video' || kind === 'reel' ? 'film' : 'picture'))
  const grid = () => pics.length > 0 && h('div', { class: `pics n${Math.min(4, pics.length)}` }, pics.slice(0, 4).map((x, i) => h('span', {}, thumb(x), film(x), i === 3 && pics.length > 4 && h('b', {}, `+${pics.length - 4}`))))
  const words = (text, lead) => {
    const all = letters(text), fold = FOLDS[id] && all.length > FOLDS[id]
    if (!text && !lead) return null
    return h('p', { class: 'words' }, lead && h('b', {}, lead, ' '), colored(fold && !unfolded ? all.slice(0, FOLDS[id]).join('').trimEnd() + '… ' : text), fold && !unfolded && h('button', { type: 'button', class: 'fold', onclick: () => { unfolded = true; c.drawSide() } }, t('compose.fold_here')))
  }
  const colored = (text) => text.split(/(https?:\/\/\S+|#[\p{L}\p{M}\p{N}_]+)/gu).map((x, i) => i % 2 ? h('i', { class: x[0] === '#' ? 'inked whole-tag' : 'inked' }, x) : x)
  const acts = (...icons) => h('div', { class: 'acts' }, icons.map((x) => x === '-' ? h('span', { class: 'gap' }) : svg(x, 17)))
  const has = (key) => !blank(v.extra[key]) && extrasOf(s, v).some((x) => x.id === key)
  const text = v.parts.join('\n\n'), when = c.how === 'at' && c.date ? dayText(c.date) : t('when.now')
  const first = has('comment') && h('div', { class: 'first-comment' }, h('span', { class: 'face small', 'aria-hidden': 'true' }, face.textContent), h('p', {}, h('b', {}, name, ' '), colored(v.extra.comment)))
  const top = (sub, icon = 'dots') => h('header', {}, face.cloneNode(true), h('span', { class: 'gap' }, h('span', { class: 'cut block' }, name), sub && h('small', {}, sub)), svg(icon, 16))
  const card = (...x) => h('div', { class: `phone is-${id}` }, x)

  if (kind === 'story' || kind === 'reel' || id === 'tiktok' || id === 'youtube') {
    const story = kind === 'story'
    return h('div', { class: `phone tall is-${id}` }, pics.length ? [h('div', { class: 'back' }, thumb(pics[0])), film(pics[0])] : h('div', { class: 'back none' }, none(id === 'tiktok' ? 'picture' : 'film')),
      story && h('div', { class: 'story-top' }, h('i', {}), h('span', {}, face, h('b', { class: 'cut' }, name))),
      !story && h('div', { class: 'rail' }, svg('heart', 22), svg('note', 22), svg('bookmark', 22), svg('share', 22)),
      h('div', { class: 'words' }, !story && h('span', { class: 'whose' }, face, h('b', { class: 'cut' }, name)), has('title') && h('b', { class: 'two' }, v.extra.title), h('span', { class: 'three' }, colored(text)), has('music') && h('span', { class: 'tune cut' }, svg('music', 13), v.extra.music)))
  }
  if (s.thread) {
    const row = (part, i) => h('div', { class: 'said-row' }, h('div', { class: 'line' }, face.cloneNode(true), i < v.parts.length - 1 && h('i', {})), h('div', { class: 'gap' },
      h('div', { class: 'by' }, h('b', { class: 'cut' }, name), h('small', {}, i ? `${i + 1}/${v.parts.length}` : when), id === 'threads' && !i && has('topic') && h('small', { class: 'cut' }, `› ${v.extra.topic}`)),
      id === 'mastodon' && !i && has('warning') && h('p', { class: 'stop-line' }, svg('warn', 13), h('span', {}, v.extra.warning)),
      words(part), !i && grid(), id === 'threads' && !i && has('location') && h('small', {}, v.extra.location),
      acts(...{ x: ['note', 'repeat', 'heart', '-', 'bookmark', 'share'], threads: ['heart', 'note', 'repeat', 'share'], mastodon: ['undo', 'repeat', 'sparkle', 'bookmark'], bluesky: ['note', 'repeat', 'heart', 'dots'] }[id])))
    return card(v.parts.map(row))
  }
  if (id === 'instagram') return card(top(null), stage(), acts('heart', 'note', 'share', '-', 'bookmark'), words(text, name), first)
  if (id === 'pinterest') return card(stage('tall-pic'), has('title') && h('b', { class: 'pin-title two' }, v.extra.title), words(text), h('header', {}, face, h('span', { class: 'gap cut' }, name), has('board') && h('small', { class: 'cut' }, v.extra.board)))
  if (id === 'google') return card(top(when), pics.length > 0 && stage('wide'), extrasOf(s, v).some((x) => x.id === 'title') && h('p', { class: 'offer' }, h('b', {}, v.extra.title || t('extra.title')), h('small', {}, [v.extra.start, v.extra.end].filter(Boolean).map(dayText).join(' – '))), words(text), !['', 'none', undefined].includes(v.extra.button) && h('span', { class: 'fake-btn' }, t(`option.button.${v.extra.button}`)))
  if (id === 'substack') return card(top(when), words(text), grid(), acts('heart', 'note', 'repeat', 'share'))
  return card(top(when), words(text), pics.length > 1 ? grid() : pics.length > 0 && stage('wide'), acts('heart', '-', 'note', '-', 'repeat', '-', 'share'), first)
}

// ---------- the window ----------
/** The post being written, or null. */
let C = null
let resumeAsked = null
const narrow = matchMedia('(max-width: 900px)')
const isDraft = (c) => c.status === 'draft'
const opened = (c) => c.variants.find((v) => v.channel === c.open) ?? c.variants[0]
const serviceOf = (v) => v.channel == null ? null : service(channelOf(v.channel)?.service)
const hasTimes = (id) => channelOf(id)?.schedule.some((d) => d.on && d.times.length)
const written = (c) => c.variants.some((v) => v.parts.some((p) => !blank(p)) || v.files.length || Object.values(v.extra).some((x) => typeof x === 'string' && !blank(x)))
const freshVariant = (channel, text = '', files = []) => ({ channel, kind: kindOf(serviceOf({ channel }), null)?.id ?? null, parts: [text], extra: {}, files })
function copyFor(channel, from) {
  const s = serviceOf({ channel })
  return { ...freshVariant(channel), parts: s.thread ? [...from.parts] : [from.parts.filter((p) => !blank(p)).join('\n\n')], files: [...from.files] }
}

async function openCompose(o = {}) {
  if (C && !(await C.box.close())) return
  const plain = !o.id && !o.text && !o.idea_id && !o.source && !o.files?.length
  if (plain && S.resume && resumeAsked !== S.resume) {
    resumeAsked = S.resume
    const how = await askResume(S.resume)
    if (!how) return
    if (how === 'resume') o = { ...o, id: S.resume }
    else leaveAlone(S.resume)
  }
  let got = null
  if (o.id) try { got = await call('post.get', { id: o.id }) } catch (e) { sayError(e); return load() }
  const c = C = { chain: Promise.resolve(), ver: 0, savedVer: 0, kept: new Map(), sending: [], failed: [], side: o.side ?? 'preview', sided: !!o.side, full: false, part: 0, ai: newAsk(), source: o.source ?? null, find: '', conflict: null, saveError: null, picked: false }
  if (got) take(c, got)
  else {
    const files = {}
    for (const f of o.files ?? []) files[f.id ?? f] = typeof f === 'object' ? f : { id: f, name: '', kind: 'image' }
    const ids = Object.keys(files).map(Number), text = o.text ?? ''
    const channels = (o.channels ?? []).filter(channelOf)
    Object.assign(c, { id: null, content_rev: undefined, status: 'draft', tags: [...(o.tags ?? [])], files, idea_id: o.idea_id, date: null, time: null, how: 'now', fresh: true, whenDirty: false,
      variants: channels.length ? channels.map((id) => copyFor(id, { parts: [text], files: ids })) : [freshVariant(null, text, ids)] })
    if (text || ids.length) c.ver = 1
  }
  if (o.date && !(got && c.date)) setWhen(c, o.date, o.time ?? '12:00')
  c.open = c.variants[0].channel
  unfolded = false
  buildCompose(c)
  if (c.ver) saveSoon(c)
}
/** Puts what is saved into the window. */
function take(c, got) {
  const p = got.post
  Object.assign(c, { id: p.id, content_rev: p.content_rev, rev: p.rev, status: p.status, due: p.due, tags: [...p.tags], files: got.files, idea_id: p.idea_id, date: p.date, time: p.time, how: p.date ? 'at' : 'now', fresh: false, whenDirty: false, sample: p.sample, group: got.group, conflict: null,
    variants: p.variants.length ? p.variants.map((v) => ({ ...v, parts: v.parts.length ? [...v.parts] : [''], extra: { ...v.extra }, files: [...v.files] })) : [freshVariant(null)] })
  c.savedVer = c.ver
}
/** A day of the calendar was pressed: the post stands there, and stays there as a draft when the window is closed. */
function setWhen(c, date, time) {
  c.how = 'at'; c.date = date; c.time = time; c.whenDirty = true; c.pressed = true
}
/** Now, or a time from the calendar that went by less than an hour ago. */
const isNow = (c) => c.how === 'now' || (c.how === 'at' && !!c.pressed && !c.picked && c.date === S.today && isPast(c.date, c.time) && later(c.date, c.time, 60).join() > [S.today, clock()].join())
/** The draft stays, and is not asked about again. */
async function leaveAlone(id) {
  try { const { post: p } = await call('post.get', { id }); await call('post.save', { id, content_rev: p.content_rev, rev: p.rev, variants: p.variants, tags: p.tags, kept: true }) } catch (e) { console.warn(e) }
}
function askResume(id) {
  return new Promise((done) => {
    let answer = null
    const text = S.posts.find((p) => p.id === id)?.text
    const pick = (box, x) => { answer = x; box.close(true) }
    dialog((box) => ({
      head: [h('h2', {}, t('compose.resume_title')), h('span', { class: 'gap' }), closeX(box)],
      body: h('p', { class: 'quote three' }, text || t('post.empty_text')),
      foot: [h('span', { class: 'gap' }), btn(t('compose.fresh'), () => pick(box, 'fresh'), '', { id: 'resume-new' }), btn(t('compose.resume'), () => pick(box, 'resume'), 'accent', { id: 'resume-go', 'data-focus': true })],
    }), { width: 440, label: t('compose.resume_title'), onclose: () => setTimeout(() => done(answer)) })
  })
}

// ---------- saving ----------
const touched = (c) => { c.ver++; c.saveError = null; saveSoon(c); drawFoot(c) }
function saveSoon(c) {
  clearTimeout(c.timer)
  if (isDraft(c) && !c.conflict) c.timer = setTimeout(() => flush(c), 800)
}
/** One save at a time; what was typed while waiting goes with the next. */
function flush(c, kept = false) {
  clearTimeout(c.timer)
  return c.chain = c.chain.then(() => saveNow(c, kept))
}
async function saveNow(c, kept) {
  if (c.conflict) return false
  if (!kept && c.ver === c.savedVer && !c.whenDirty) return true
  if (!c.id && !written(c)) return true
  const ver = c.ver, when = c.whenDirty || !c.id
  const args = { id: c.id ?? undefined, content_rev: c.content_rev, rev: c.rev, variants: c.variants, tags: c.tags, idea_id: c.idea_id ?? undefined, kept }
  if (when) Object.assign(args, { date: c.how === 'at' ? c.date : null, time: c.how === 'at' ? c.time : null })
  c.whenDirty = false; c.saving = true; drawFoot(c)
  try {
    const r = await call('post.save', args)
    if (r.conflict) { c.conflict = r.conflict; c.whenDirty = when; drawLines(c); return false }
    if (r.id == null) return true
    Object.assign(c, { id: r.id, content_rev: r.content_rev, rev: r.rev, savedVer: ver, saveError: null })
    if (r.merged) mergeState(c, r.merged)
    if (r.dropped && (r.dropped.channels?.length || r.dropped.tags?.length)) { say(t('compose.dropped')); await load(); dropLost(c) }
    if (c.ver !== c.savedVer) saveSoon(c)
    return true
  } catch (e) {
    c.saveError = errorText(e); c.whenDirty ||= when
    return false
  } finally { c.saving = false; drawFoot(c) }
}
function mergeState(c, m) {
  const was = c.status
  Object.assign(c, { status: m.status, date: m.date, time: m.time, how: m.date ? 'at' : 'now' })
  if (was !== m.status) drawAll(c); else drawFoot(c)
}
/** Channels and tags that were deleted elsewhere leave the window. */
function dropLost(c) {
  const lost = c.variants.filter((v) => v.channel != null && !channelOf(v.channel))
  c.tags = c.tags.filter(tagOf)
  if (lost.length) {
    const rest = c.variants.filter((v) => !lost.includes(v))
    c.variants = rest.length ? rest : [{ ...freshVariant(null, lost[0].parts.join('\n\n')), files: [...lost[0].files] }]
    if (!c.variants.some((v) => v.channel === c.open)) c.open = c.variants[0].channel
  }
  if (c.box.el.isConnected) drawAll(c)
}
/** The screen read the data again: channels, tags or this very post may have changed. */
async function followState(c) {
  if (c.seen === S || !c.box.el.isConnected) return
  const had = new Set(c.seen.channels.map((x) => x.id))
  c.seen = S
  if (c.adding) { const made = S.channels.find((x) => !had.has(x.id)); if (made) { c.adding = false; turn(c, made.id, true) } }
  if (c.variants.some((v) => v.channel != null && !channelOf(v.channel)) || c.tags.some((x) => !tagOf(x))) { dropLost(c); if (isDraft(c)) touched(c) }
  whenTyped(() => { drawHead(c); drawPick(c) })
  const card = S.posts.find((p) => p.id === c.id)
  if (!c.id || c.saving || c.conflict || card?.rev === c.rev) return
  try {
    const got = await call('post.get', { id: c.id }), p = got.post
    if (c.saving || c.conflict || p.rev === c.rev) return
    if (p.content_rev !== c.content_rev) {
      if (c.ver !== c.savedVer || c.whenDirty || c.sending.length || c.busy) { c.conflict = 'changed'; return drawLines(c) }
      return whenTyped(() => showNew(c, got))
    }
    c.rev = p.rev
    if (!c.whenDirty && (p.status !== c.status || p.date !== c.date || p.time !== c.time)) mergeState(c, p)
  } catch (e) { if (/error\.gone/.test(e.message)) { c.conflict = 'gone'; drawLines(c) } }
}
function showNew(c, got) {
  take(c, got)
  if (!c.variants.some((v) => v.channel === c.open)) c.open = c.variants[0].channel
  c.kept.clear()
  drawAll(c)
}
async function leaveCompose(c) {
  if (c.leaving) return false
  c.leaving = true
  try {
    const left = () => confirmAsk(t('compose.leave_title'), '', t('compose.leave'), true)
    if (c.conflict) return await left()
    if (!isDraft(c)) return c.ver === c.savedVer && !c.whenDirty ? true : await left()
    if (c.fresh && c.id && !written(c) && !c.sending.length) { await c.chain; await call('post.delete', { ids: [c.id] }).catch(() => {}); return true }
    if (await flush(c)) return true
    return c.conflict ? false : await left()
  } finally { c.leaving = false }
}

// ---------- what the main button does ----------
/** The first thing that keeps the post back, in words, or null. */
function blockedBy(c) {
  const many = c.variants.length > 1
  if (c.conflict) return t(c.conflict === 'gone' ? 'compose.gone' : 'compose.conflict')
  if (c.sending.length) return t('compose.sending', { name: c.sending[0].name })
  if (c.variants[0].channel == null) return t('problem.no_channel')
  if (c.status === 'posted') return null
  if (isDraft(c) && isNow(c)) return written(c) ? null : t('problem.empty')
  for (const v of c.variants) {
    const p = problemsOf(v.channel, v, c.files)[0]
    if (p) return many ? t('problem.in', { channel: channelOf(v.channel).name, why: problemText(p) }) : problemText(p)
  }
  if (c.how === 'at' && (c.status === 'draft' || c.whenDirty) && isPast(c.date, c.time)) return t('when.past')
  return null
}
async function submit(c, more = false) {
  if (c.busy) return
  const why = blockedBy(c)
  if (why) { drawFoot(c); return say(why, { error: true }) }
  c.busy = true; drawFoot(c)
  try {
    if (!isDraft(c)) return await saveKept(c)
    if (!(await flush(c, true)) || !c.id) { if (c.saveError) say(c.saveError, { error: true }); return }
    const now = isNow(c)
    const r = await call(now ? 'post.posted' : 'post.schedule', { id: c.id, ...(!now && { how: c.how, ...(c.how === 'at' && { date: c.date, time: c.time }) }) })
    const channels = c.variants.map((v) => v.channel)
    await c.box.close(true)
    await load()
    const one = r.posts?.[0]
    sayUndo(now ? t('post.posted_done') : r.posts?.length > 1 ? t('post.scheduled_n', { n: r.posts.length }) : t('post.scheduled', { when: whenText(one?.date ?? c.date, one?.time ?? c.time) }), r.undo)
    if (more) openCompose({ channels })
  } catch (e) { sayError(e) } finally { c.busy = false; drawFoot(c) }
}
/** A post that is scheduled or posted is saved only when the person says so. */
async function saveKept(c) {
  if (c.status === 'posted') {
    if (c.whenDirty) await call('post.posted_at', { id: c.id, date: c.date, time: c.time })
    if (c.ver !== c.savedVer) await call('post.tags', { id: c.id, tags: c.tags })
  } else if (c.ver !== c.savedVer || c.whenDirty) {
    if (!(await flush(c, true))) { if (c.saveError) say(c.saveError, { error: true }); return }
  }
  await c.box.close(true)
  await load()
  say(t('common.saved'))
}
async function backToDraft(c) {
  if (c.busy) return
  c.busy = true
  try {
    await call('post.draft', { id: c.id })
    c.status = 'draft'
    if (!(await flush(c, true))) return drawAll(c)
    await c.box.close(true); await load(); say(t('compose.draft_saved'))
  } catch (e) { sayError(e) } finally { c.busy = false; drawFoot(c) }
}
async function keepDraft(c) {
  if (!written(c)) return say(t('error.nothing'), { error: true })
  if (!(await flush(c, true))) { if (c.saveError) say(c.saveError, { error: true }); return }
  await c.box.close(true)
  if (c.how !== 'at' && typeof U !== 'undefined' && U.area === 'schedule' && U.sched === 'calendar') U.tray = true
  await load()
  say(t('compose.draft_saved'))
}

// ---------- drawing the window. The boxes for text are only made again when the channels or parts change. ----------
function buildCompose(c) {
  const main = h('div', { class: 'compose-main' }, h('div', { id: 'c-lines', class: 'c-lines' }), h('div', { id: 'c-pick', class: 'pick-line' }), h('div', { id: 'c-boxes', class: 'boxes' }))
  const side = h('aside', { class: 'compose-side', id: 'c-side' })
  const body = h('div', { class: 'compose-body', 'data-raw': '' }, main, side)
  c.locked = () => c.status === 'posted'
  c.key = () => c.open
  c.ids = (key) => (c.variants.find((v) => v.channel === key) ?? opened(c)).files
  c.setIds = (key, ids) => { (c.variants.find((v) => v.channel === key) ?? opened(c)).files = ids; touched(c) }
  c.most = () => filesMost(serviceOf(opened(c)), opened(c).kind)
  c.drawn = () => { if (c.box.el.isConnected) { drawFiles(c); drawShut(c); drawTold(c); drawSide(c); drawFoot(c) } }
  c.drawSide = () => drawSide(c)
  c.seen = S
  const onNarrow = () => { drawHead(c); drawSide(c) }
  const watch = setInterval(() => { followState(c); if (c.how === 'at') drawFoot(c) }, 1000)
  c.box = dialog(() => ({ head: [h('span')], body, foot: [h('span')] }), {
    width: 1100, cls: 'compose', label: t(c.fresh ? 'compose.new' : 'compose.edit'), leave: () => leaveCompose(c),
    onclose: () => { clearInterval(watch); narrow.removeEventListener('change', onNarrow); if (C === c) C = null; if (isDraft(c)) load() },
  })
  c.box.files = c
  c.box.el.id = 'compose'
  c.box.el.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter' || !(e.metaKey || e.ctrlKey)) return
    e.preventDefault(); e.stopPropagation()
    submit(c, e.shiftKey)
  })
  dropZone(c.box.el, c)
  narrow.addEventListener('change', onNarrow)
  drawAll(c)
  byId('text')?.focus({ preventScroll: true })
}
const drawAll = (c) => { if (c.box.el.isConnected) { drawHead(c); drawLines(c); drawPick(c); drawBoxes(c); drawSide(c); drawFoot(c) } }
const setTags = (c, ids) => { c.tags = ids; touched(c); drawHead(c) }

function drawHead(c) {
  if (!c.box?.el.isConnected) return
  const side = (name, icon) => {
    const on = c.side === name && (!narrow.matches || c.sided)
    return h('button', { type: 'button', id: `side-${name}`, class: `btn ${on ? 'on' : 'quiet'}`, 'aria-pressed': String(on), 'aria-label': t(`compose.${name}`), title: t(`compose.${name}`), onclick: () => { if (on) { c.sided = false; if (!narrow.matches) c.side = null } else { c.side = name; c.sided = true } drawHead(c); drawSide(c) } }, svg(icon), h('span', { class: 'lbl' }, t(`compose.${name}`)))
  }
  const wide = c.full ? 'smaller' : 'bigger'
  keepCursor(() => fill(c.box.el.querySelector(':scope > header'),
    h('h2', {}, t(c.fresh ? 'compose.new' : 'compose.edit')),
    h('button', { type: 'button', class: 'btn small tags-btn', id: 'c-tags', 'aria-haspopup': 'dialog', onclick: (e) => pickTags(e.currentTarget, c.tags, (ids) => setTags(c, ids)) }, tagsLabel(c.tags), svg('down', 13)),
    c.id && !c.fresh && icoBtn('note', t('post.notes'), (e) => openNotes(e.currentTarget, c.id), { id: 'c-notes' }),
    h('span', { class: 'gap' }),
    !c.locked() && [side('templates', 'template'), side('ai', 'wand')], side('preview', 'eye'),
    icoBtn(c.full ? 'shrink' : 'expand', t(`compose.${wide}`), () => { c.full = !c.full; c.box.el.classList.toggle('full', c.full); drawHead(c) }, { class: 'hide-narrow', id: 'c-full' }),
    closeX(c.box)))
}

function drawLines(c) {
  const el = c.box.el.querySelector('#c-lines')
  if (!el) return
  const keep = () => { Object.assign(c, { id: null, content_rev: undefined, rev: undefined, status: 'draft', conflict: null, fresh: true, whenDirty: true }); c.ver++; flush(c); drawAll(c) }
  const lines = []
  if (c.conflict) lines.push(h('div', { class: 'note-line', role: 'alert' }, svg('warn'), h('span', { class: 'gap' }, t(c.conflict === 'gone' ? 'compose.gone' : 'compose.conflict')),
    c.conflict === 'gone' ? btn(t('common.close'), () => c.box.close(true), 'small') : btn(t('compose.conflict_take'), async () => {
      try { showNew(c, await call('post.get', { id: c.id })) } catch (e) { if (/error\.gone/.test(e.message)) { c.conflict = 'gone'; drawLines(c) } else sayError(e) }
    }, 'small'), btn(t(c.conflict === 'gone' ? 'compose.gone_keep' : 'compose.conflict_keep'), keep, 'small')))
  if (c.locked()) lines.push(h('div', { class: 'note-line calm' }, svg('check'), h('span', { class: 'gap' }, t('compose.posted_only'))))
  for (const v of sameNear(c)) lines.push(h('div', { class: 'note-line' }, svg('warn'), h('span', { class: 'gap' }, t('compose.twin', { channel: channelOf(v.channel).name }))))
  fill(el, lines)
  drawFoot(c)
}
/** Channels where the very same text goes up within a day of this one. */
function sameNear(c) {
  if (c.locked()) return []
  const at = (d, x) => Date.parse(`${d}T${x}:00Z`), mine = c.how === 'at' ? at(c.date, c.time) : at(S.today, clock())
  return c.variants.filter((v) => v.channel != null && !blank(v.parts.join('')) && S.posts.some((p) => p.id !== c.id && p.status !== 'draft' && p.date && p.channels.includes(v.channel) && Math.abs(at(p.date, p.time) - mine) <= 864e5 && p.text === [...v.parts.join('\n\n')].slice(0, 300).join('')))
}

function turn(c, id, on) {
  if (on) {
    const base = opened(c), kept = c.kept.get(id)
    const made = kept && base.channel != null ? kept : { ...copyFor(id, base), ...(kept && { kind: kept.kind, extra: kept.extra }) }
    c.variants = [...c.variants.filter((v) => v.channel != null), made].sort((a, b) => S.channels.findIndex((x) => x.id === a.channel) - S.channels.findIndex((x) => x.id === b.channel))
    if (base.channel == null) c.open = id
  } else {
    const gone = c.variants.find((v) => v.channel === id)
    c.kept.set(id, gone)
    c.variants = c.variants.filter((v) => v !== gone)
    if (!c.variants.length) c.variants = [{ ...freshVariant(null, gone.parts.join('\n\n')), files: [...gone.files] }]
    if (c.open === id) { c.open = c.variants[0].channel; c.part = 0 }
  }
  unfolded = false
  touched(c)
  whenTyped(() => { drawLines(c); drawPick(c); drawBoxes(c); drawSide(c) })
}
function drawPick(c) {
  const el = c.box.el.querySelector('#c-pick')
  if (!el) return
  const fixed = !isDraft(c)
  const many = c.variants.length > 1 && c.variants.some((v) => v.parts.some((p) => !blank(p)))
  keepCursor(() => fill(el,
    h('div', { class: 'pick' }, S.channels.filter((x) => !fixed || c.variants.some((v) => v.channel === x.id)).map((x) => {
      const on = c.variants.some((v) => v.channel === x.id), name = `${serviceName(x.service)} · ${x.name}`
      return h('button', { type: 'button', id: `pick-${x.id}`, 'aria-pressed': String(on), 'aria-label': name, title: name, disabled: fixed, onclick: () => turn(c, x.id, !on) }, serviceIcon(x.service, 38, { off: !on, label: name }))
    }), !fixed && h('button', { type: 'button', class: 'plus', id: 'pick-add', 'aria-label': t('compose.add_channel'), title: t('compose.add_channel'), onclick: () => { c.adding = true; editChannel(null) } }, svg('plus'))),
    !fixed && c.adapt === 'wait' && h('span', { class: 'adapting', role: 'status' }, spin(), h('span', { class: 'hint' }, t('ai.adapt_waiting')), btn(t('common.stop'), () => { c.adaptToken = null; c.adapt = null; drawPick(c) }, 'small', { icon: 'stop', id: 'adapt-stop' })),
    !fixed && many && c.adapt !== 'wait' && btn(t('compose.adapt'), () => adapt(c), 'ai', { icon: 'wand', id: 'adapt', title: t('ai.sent') }),
    !fixed && c.variants[0].channel == null && S.channels.length > 0 && h('span', { class: 'hint' }, t('compose.tap_channel'))))
}

const shortOf = (p) => ({ too_long: () => `-${comma(p.vars.n)}`, tags: () => `# -${comma(p.vars.n)}`, comment_tags: () => t('extra.comment'), comment: () => t('extra.comment'), field: () => p.vars.name, url: () => t('need.url'), parts: () => t('need.parts'), dates: () => t('extra.end') }[p.key.slice(8)] ?? (() => t(['empty', 'media', 'video'].includes(p.key.slice(8)) ? `need.${p.key.slice(8)}` : `extra.${p.key.slice(8)}`)))()
function shutBox(c, v) {
  const x = channelOf(v.channel), problems = problemsOf(v.channel, v, c.files)
  return h('button', { type: 'button', class: `box shut${problems.length && !c.locked() ? ' stop' : ''}`, 'data-box': v.channel, 'aria-expanded': 'false', title: problems.map(problemText).join('\n') || x.name, onclick: () => { c.open = v.channel; c.part = 0; unfolded = false; drawBoxes(c); drawSide(c); byId('text')?.focus({ preventScroll: true }); c.box.el.querySelector('.box.open').scrollIntoView({ block: 'nearest' }) } },
    channelIcon(v.channel, 24), h('span', { class: 'one gap' }, v.parts[0].split('\n').find((l) => !blank(l)) || x.name), v.files.length > 0 && h('span', { class: 'hint inline-ico' }, svg('picture', 14), v.files.length),
    problems.length > 0 && !c.locked() && h('span', { class: 'badge due' }, svg('warn', 12), h('span', { class: 'cut' }, problems.map(shortOf).join(', '))))
}
function drawShut(c) {
  for (const v of c.variants) c.box.el.querySelector(`.box.shut[data-box="${v.channel}"]`)?.replaceWith(shutBox(c, v))
}
function drawBoxes(c) {
  const el = c.box.el.querySelector('#c-boxes')
  if (!el) return
  const v = opened(c)
  c.open = v.channel
  c.part = Math.min(c.part, v.parts.length - 1)
  keepCursor(() => fill(el, c.variants.map((x) => x === v ? openBox(c, v) : shutBox(c, x))))
  drawTold(c)
}
function openBox(c, v) {
  const s = serviceOf(v), locked = c.locked(), many = v.parts.length > 1
  const rebuild = () => { touched(c); whenTyped(() => { drawBoxes(c); drawSide(c) }) }
  const typed = (i, text) => { v.parts[i] = text; touched(c); drawTold(c); soonSide(c); if (c.variants.length > 1 && !c.adapt && !byId('adapt')) drawPick(c) }
  const focusPart = (i) => { c.part = i; setTimeout(() => { const b = byId(i ? `text-${i + 1}` : 'text'); b?.focus(); b?.scrollIntoView({ block: 'nearest' }) }) }
  const addPart = (after) => { if (v.parts.length >= partsMost) return say(t('problem.parts'), { error: true }); v.parts.splice(after + 1, 0, ''); rebuild(); focusPart(after + 1) }
  const box = (i) => paper({
    id: i ? `text-${i + 1}` : 'text', value: v.parts[i], readOnly: locked, label: `${s ? t('compose.text_of', { channel: channelOf(v.channel).name }) : t('templates.body')}${many ? ` ${i + 1}` : ''}`,
    placeholder: i ? t('compose.part', { n: i + 1 }) : `${t('compose.placeholder')}\n${t('compose.placeholder_ai')}`, mark: (text) => overAt(s, text), oninput: (text) => typed(i, text), onfocus: () => { c.part = i },
    onkeydown: (e) => { if (e.key === 'Enter' && e.shiftKey && !e.metaKey && !e.ctrlKey && !e.isComposing && s?.thread) { e.preventDefault(); addPart(i) } },
  })
  const divide = (i) => () => { const cut = splitParts(s, v.parts[i]).slice(0, partsMost - v.parts.length + 1 + 100); v.parts.splice(i, 1, ...cut); c.part = i; rebuild(); say(t('compose.split_done', { n: cut.length })) }
  const count = (i) => s && [h('button', { type: 'button', class: 'btn small', id: `split-${i}`, hidden: true, onclick: divide(i) }, svg('split', 14), t('compose.split')), h('span', { class: 'left-n', id: `left-${i}` })]
  const cursor = () => byId(c.part ? `text-${c.part + 1}` : 'text')
  return h('div', { class: 'box open', 'data-box': v.channel, onclick: (e) => { if (e.target.matches('.box, .files, .box-foot, .gap')) cursor()?.focus({ preventScroll: true }) } },
    s && h('div', { class: 'box-head' }, channelIcon(v.channel, 24), s.kinds && h('span', { class: 'kinds', role: 'radiogroup' }, s.kinds.map((k) => h('label', {}, h('input', { type: 'radio', name: 'kind', id: `kind-${k.id}`, checked: kindOf(s, v.kind).id === k.id, disabled: locked, onchange: () => { v.kind = k.id; rebuild() } }), t(`kind.${k.id}`)))), !s.kinds && h('b', { class: 'cut' }, channelOf(v.channel).name)),
    h('div', { id: 'c-told', class: 'c-lines' }),
    v.parts.map((_, i) => many ? h('div', { class: 'part' }, h('span', { class: 'line' }, h('b', {}, i + 1), i < v.parts.length - 1 && h('i', {})), h('div', { class: 'gap' }, box(i), !locked && h('div', { class: 'part-foot' }, h('span', { class: 'gap' }), count(i), icoBtn('x', t('compose.part_remove', { n: i + 1 }), () => { v.parts.splice(i, 1); c.part = Math.max(0, i - 1); rebuild() }, { class: 'small', size: 14 })))) : box(i)),
    h('div', { id: 'c-files', class: 'c-lines' }, fileStrip(c)),
    !locked && h('div', { class: 'box-foot' },
      icoBtn('smile', t('compose.emoji'), (e) => pickEmoji(e.currentTarget, (x) => putAtCursor(cursor(), x)), { id: 'c-emoji', size: 18 }),
      icoBtn('hash', t('compose.hashtags'), (e) => pickHashtags(e.currentTarget, (x) => putAtCursor(cursor(), x, 'word')), { id: 'c-hash', size: 18 }),
      h('span', { class: 'gap' }), s?.tags && h('span', { class: 'left-n', id: 'left-tags' }), !many && count(0),
      s?.thread && btn(t('compose.thread'), () => addPart(v.parts.length - 1), 'small quiet', { icon: 'plus', id: 'c-thread' })),
    s && extraBoxes(c, v, s, locked))
}
function extraBoxes(c, v, s, locked) {
  const shown = extrasOf(s, v)
  if (!shown.length) return null
  const kind = kindOf(s, v.kind)
  const set = (x, value, again) => { v.extra[x.id] = value; touched(c); drawTold(c); soonSide(c); if (again) { drawBoxes(c) } }
  const must = (x) => (kind?.need_extra?.includes(x.id) || x.unless) && h('i', { class: 'must', 'aria-hidden': 'true' }, '*')
  const one = (x) => {
    const id = `extra-${x.id}`, value = v.extra[x.id] ?? '', ph = raw(`extra.${x.id}_ph`)
    const same = { class: 'field', id, 'aria-label': t(`extra.${x.id}`), disabled: locked, placeholder: x.type === 'url' ? t('extra.url_ph') : typeof ph === 'string' ? ph : null }
    if (x.type === 'choice') return select(value || x.options[0], x.options.map((o) => [o, t(`option.${x.id}.${o}`)]), (o) => set(x, o, s.extra.some((y) => y.unless?.[x.id])), same)
    if (x.type === 'date') return h('input', { ...same, type: 'date', value, oninput: (e) => set(x, e.target.value) })
    if (x.type === 'area') return h('span', { class: 'with-n' }, h('textarea', { ...same, rows: 2, value, oninput: (e) => set(x, e.target.value) }), h('span', { class: 'left-n', id: `left-${x.id}` }))
    return h('input', { ...same, value, inputmode: x.type === 'url' ? 'url' : null, oninput: (e) => set(x, e.target.value) })
  }
  const toggles = shown.filter((x) => x.type === 'toggle')
  return h('div', { class: 'extra' }, shown.filter((x) => x.type !== 'toggle').map((x) => [h('span', {}, t(`extra.${x.id}`), must(x)), one(x)]),
    toggles.length > 0 && h('div', { class: 'checks' }, toggles.map((x) => h('label', {}, h('input', { type: 'checkbox', id: `extra-${x.id}`, checked: v.extra[x.id] ?? x.default, disabled: locked, onchange: (e) => set(x, e.target.checked) }), t(`extra.${x.id}`)))))
}
function drawFiles(c) { const el = byId('c-files'); if (el) fill(el, fileStrip(c)) }
/** Counts, warnings and red borders of the open box. The text itself is not touched. */
function drawTold(c) {
  const el = byId('c-told')
  if (!el) return
  const v = opened(c), s = serviceOf(v)
  if (!s) return
  const number = (id, left, text, label) => { const n = byId(id); if (n) { n.textContent = text ?? comma(left); n.classList.toggle('bad', left < 0); n.title = label; n.setAttribute('aria-label', label) } }
  v.parts.forEach((p, i) => {
    const left = s.limit - weigh(s, p)
    number(`left-${i}`, left, null, t('compose.left', { n: left }))
    const cut = byId(`split-${i}`); if (cut) cut.hidden = !(left < 0 && s.thread)
  })
  if (s.tags) { const left = s.tags - hashtags(v.parts.join('\n')).length; number('left-tags', left, `# ${t('compose.tags_left', { n: left })}`, t('compose.hashtags')) }
  if (c.locked()) return
  const problems = problemsOf(v.channel, v, c.files)
  for (const x of extrasOf(s, v)) {
    const value = v.extra[x.id] ?? '', box = byId(`extra-${x.id}`)
    const bad = !blank(value) && ((x.type === 'url' && !isUrl(value)) || (x.max && letters(String(value)).length > x.max)) || (x.id === 'end' && problems.some((p) => p.key === 'problem.dates'))
    box?.classList.toggle('bad', !!bad)
    if (x.type === 'area') number(`left-${x.id}`, x.max - letters(value).length)
  }
  const shown = problems.filter((p) => !['problem.too_long', 'problem.tags', 'problem.empty'].includes(p.key))
  fill(el, shown.length > 0 && h('div', { class: 'stop-line' }, svg('warn', 14), h('span', {}, shown.map(problemText).join(' · '))))
}

function drawFoot(c) {
  const el = c.box?.el.querySelector(':scope > footer')
  if (!el || !c.box.el.isConnected) return
  const why = blockedBy(c), draft = isDraft(c), now = draft && isNow(c)
  const state = c.saveError ? ['warn', c.saveError] : c.saving ? [null, t('compose.saving')] : c.id && c.ver === c.savedVer && !c.whenDirty ? ['check', t('compose.saved')] : null
  const label = c.how === 'at' && c.date ? whenText(c.date, c.time) : t(`when.${c.how === 'at' ? 'set' : c.how}`)
  const late = c.how === 'at' && !now && !c.locked() && (draft || c.whenDirty) && isPast(c.date, c.time)
  const quiet = why && !c.conflict && (written(c) || late) && c.variants[0].channel != null
  const key = JSON.stringify([why, draft, now, state, label, late, quiet, c.busy, c.status, lang])
  if (c.footKey === key && el.childElementCount > 1) return
  c.footKey = key
  keepCursor(() => fill(el,
    draft && btn(t('compose.save_draft'), () => keepDraft(c), 'quiet', { id: 'save-draft' }),
    !draft && c.status === 'scheduled' && why && (c.ver !== c.savedVer || c.whenDirty) && btn(t('compose.back_to_draft'), () => backToDraft(c), '', { id: 'back-draft' }),
    draft && state && h('span', { class: `hint saved${c.saveError ? ' why' : ''}`, role: 'status' }, state[0] && svg(state[0], 13), state[1]),
    h('span', { class: 'gap foot-why one', title: why }, quiet && [svg('warn', 14), why]),
    h('span', { class: 'joined', title: why },
      h('button', { type: 'button', class: `btn big${late ? ' late' : ''}`, id: 'when', 'aria-haspopup': 'menu', onclick: (e) => whenMenu(c, e.currentTarget) }, svg(now ? 'clock' : 'calendar'), h('span', { class: 'one' }, label), svg('down', 13)),
      h('button', { type: 'button', class: 'btn big accent', id: 'schedule', disabled: !!why || c.busy, onclick: () => submit(c) }, c.busy && spin(), t(!draft ? 'compose.save' : now ? 'compose.posted' : 'compose.schedule')))))
}
function whenMenu(c, anchor) {
  const set = (how, date = null, time = null) => { Object.assign(c, { how, date, time, whenDirty: true, picked: true }); touched(c); drawLines(c); soonSide(c) }
  const channels = c.variants.map((v) => v.channel).filter((x) => x != null)
  const clockOf = (back) => pickWhen(byId('when') ?? anchor, { date: c.date, time: c.time, channels, sent: c.locked(), back, ok: (d, x) => set('at', d, x) })
  if (!isDraft(c)) return clockOf()
  const row = (how, icon, act) => h('button', { type: 'button', role: 'menuitemradio', 'aria-checked': String(c.how === how), id: `when-${how}`, class: 'two-lines', onclick: () => { closePop(); act() } }, svg(icon), h('span', { class: 'gap' }, h('b', {}, t(how === 'at' ? 'when.set' : `when.${how}`)), h('small', {}, t(how === 'at' ? 'when.set_desc' : `when.${how}_desc`))), c.how === how && svg('check', 15))
  const slots = channels.length > 0 && channels.every(hasTimes)
  const box = pop(anchor, [row('now', 'clock', () => set('now')), row('at', 'calendar', () => clockOf(() => whenMenu(c, byId('when')))), slots && [row('next', 'next', () => set('next')), row('first', 'top', () => set('first'))]], { cls: 'menu', width: 280, label: t('when.title') })
  box.el.addEventListener('keydown', (e) => {
    const all = [...box.el.querySelectorAll('button')], step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (step) { e.preventDefault(); all[(all.indexOf(document.activeElement) + step + all.length) % all.length].focus() }
  })
}

// ---------- the side ----------
function soonSide(c) {
  if (c.side !== 'preview' && c.side !== 'ai') return
  clearTimeout(c.sideTimer)
  c.sideTimer = setTimeout(() => { if (c.side === 'preview' || !blank(opened(c).parts[c.part]) !== c.hadText) drawSide(c) }, 160)
}
function drawSide(c) {
  const el = c.box.el.querySelector('#c-side')
  if (!el) return
  el.hidden = !c.side
  c.box.el.querySelector('.compose-body').classList.toggle('sided', !!c.side && c.sided)
  const v = opened(c)
  c.hadText = !blank(v.parts[c.part])
  whenTyped(() => keepCursor(() => {
    if (c.side === 'preview') fill(el, sidePreview(c, v))
    if (c.side === 'templates') fill(el, sideTemplates(c))
    if (c.side === 'ai') fill(el, h('h3', { class: 'side-title' }, t('compose.ai')), aiBox(c.ai, {
      text: () => opened(c).parts[c.part] ?? '', service: serviceOf(v), kind: v.kind, source: c.source, drawn: () => { if (c.side === 'ai') drawSide(c) },
      replace: (text) => { const had = opened(c), i = c.part, was = had.parts[i]; writePart(c, had, i, text); say(t('ai.replaced'), { act: [t('common.undo'), () => writePart(c, had, i, was)] }) },
      insert: (text) => { const x = opened(c), i = c.part; writePart(c, x, i, `${x.parts[i].trimEnd()}\n\n${text}`.trimStart()) },
      templates: () => { c.side = 'templates'; drawHead(c); drawSide(c) },
    }))
  }))
}
function writePart(c, v, i, text) {
  v.parts[i] = text
  touched(c); drawBoxes(c); drawSide(c)
}
function sidePreview(c, v) {
  if (v.channel == null) return h('div', { class: 'empty' }, h('div', { class: 'blank-post', 'aria-hidden': 'true' }, h('i', {}), h('b', {}), h('b', {}), h('span', {}, svg('image', 26))), h('p', {}, t('compose.preview_none')))
  const text = v.parts.filter((p) => !blank(p)).join('\n\n')
  return [h('h3', { class: 'side-title' }, h('span', { class: 'gap' }, t('compose.preview_of', { channel: serviceName(serviceOf(v).id) })), text && btn(t('common.copy'), async () => { await copyOut(text); say(t('common.copied')) }, 'small quiet', { icon: 'copy', id: 'side-copy' })), lookLike(c, v)]
}
function sideTemplates(c) {
  const list = h('div', { class: 'tpls' })
  const use = (body) => {
    const v = opened(c), box = byId(c.part ? `text-${c.part + 1}` : 'text')
    if (blank(v.parts[c.part]) || !box) writePart(c, v, c.part, body); else putAtCursor(box, body, 'block')
    if (narrow.matches) { c.sided = false; drawHead(c); drawSide(c) }
    byId('text')?.focus({ preventScroll: true })
  }
  const show = () => fill(list, templatesFound({ find: c.find }).map((x) => h('button', { type: 'button', class: 'tpl', style: `--tc:var(--t-${CAT_COLORS[x.cat] ?? 'gray'})`, title: x.about || null, 'data-template': x.id, onclick: () => use(x.body) }, h('span', { class: 'emoji' }, x.emoji), h('span', { class: 'two' }, x.title))))
  show()
  if (!list.childElementCount) fill(list, h('p', { class: 'hint' }, t('templates.none')))
  return [h('h3', { class: 'side-title' }, t('compose.templates')),
    h('input', { class: 'field', id: 'side-find', type: 'search', value: c.find, placeholder: t('templates.search'), 'aria-label': t('templates.search'), oninput: (e) => { c.find = e.target.value; show(); if (!list.childElementCount) fill(list, h('p', { class: 'hint' }, t('templates.none'))) } }),
    c.hadText && btn(t('templates.save_this'), () => editTemplate(null, { body: opened(c).parts[c.part] }, () => { if (C === c) drawSide(c) }), 'small', { icon: 'plus', id: 'save-template' }), list]
}

// ---------- fitting the text to every channel ----------
async function adapt(c) {
  const from = opened(c), token = c.adaptToken = {}
  c.adapt = 'wait'; drawPick(c)
  let r
  try {
    r = await call('ai.adapt', { from: { channel: from.channel, parts: from.parts, files: from.files }, to: c.variants.filter((v) => v !== from).map((v) => v.channel), variants: c.variants })
  } catch (e) { if (c.adaptToken === token) { c.adapt = null; sayError(e); drawPick(c) } return }
  if (c.adaptToken !== token) return
  c.adapt = null
  if (!c.box.el.isConnected) return
  drawPick(c)
  const items = r.items.filter((x) => c.variants.some((v) => v.channel === x.channel)).map((x) => ({ ...x, on: true }))
  const of = (x) => c.variants.find((v) => v.channel === x.channel)
  const n = () => items.filter((x) => x.on && of(x)).length
  const news = (x) => Object.entries(x.extra ?? {}).filter(([k, value]) => typeof value === 'string' && !blank(value) && blank(of(x)?.extra[k]))
  dialog((box) => ({
    head: [h('h2', {}, t('ai.adapt_title')), h('span', { class: 'gap' }), closeX(box)],
    body: [r.by === 'rules' && h('p', { class: 'note-line' }, svg('warn'), h('span', {}, t('ai.adapt_rules'))), items.map((x) => {
      const v = of(x), s = serviceOf(v), left = Math.min(...x.parts.map((p) => s.limit - weigh(s, p)))
      return h('div', { class: `adapted${x.on ? '' : ' off'}` },
        h('header', {}, channelIcon(x.channel, 22), h('b', { class: 'gap cut' }, channelOf(x.channel).name), toggle(x.on, t('ai.adapt_use', { channel: channelOf(x.channel).name }), (on) => { x.on = on; keepCursor(() => box.redraw()) }, { id: `use-${x.channel}` })),
        h('div', { class: 'sides' },
          h('div', {}, h('small', {}, t('ai.before')), h('p', {}, v.parts.join('\n\n') || t('post.empty_text'))),
          h('div', { class: 'after' }, h('small', {}, t('ai.after'), h('span', { class: `left-n${left < 0 ? ' bad' : ''}` }, comma(left))), x.parts.map((p) => h('p', {}, p)), news(x).map(([k, value]) => h('p', { class: 'hint' }, h('b', {}, t(`extra.${k}`), ' '), value)))),
        x.check && h('p', { class: 'stop-line' }, svg('warn', 14), h('span', {}, t('ai.check'))))
    })],
    foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => box.close(), 'quiet'), btn(t('common.apply'), () => {
      const was = new Map()
      for (const x of items) {
        const v = of(x)
        if (!x.on || !v) continue
        was.set(x.channel, { parts: [...v.parts], extra: { ...v.extra } })
        const more = Object.fromEntries(news(x))
        v.parts = [...x.parts]; Object.assign(v.extra, more)
      }
      const done = n()
      box.close(true); touched(c); drawBoxes(c); drawSide(c)
      say(t('ai.adapted', { n: done }), { act: [t('common.undo'), () => { for (const [id, had] of was) Object.assign(c.variants.find((v) => v.channel === id) ?? {}, had); touched(c); drawBoxes(c); drawSide(c) }] })
    }, 'accent', { id: 'adapt-save', disabled: !n() })],
  }), { width: 760, label: t('ai.adapt_title') })
}
