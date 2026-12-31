// Helpers of this plugin's screens: icons, buttons, dialogs, notices, dates and saving.
const ICONS = {
  up: '<path d="m18 15-6-6-6 6"/>', back: '<path d="m15 18-6-6 6-6"/>', right: '<path d="m9 18 6-6-6-6"/>', down: '<path d="m6 9 6 6 6-6"/>', plus: '<path d="M12 5v14M5 12h14"/>', x: '<path d="M18 6 6 18M6 6l12 12"/>',
  spark: '<path d="M12 3l1.900 5.600 5.600 1.900-5.600 1.900L12 18l-1.900-5.600-5.600-1.900 5.600-1.900z"/>', download: '<path d="M12 15V3m5 7-5 5-5-5M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>',
  pen: '<path d="M4 20l1-4.500L16.500 4a2 2 0 0 1 3 3L8.500 18.500z"/>', check: '<path d="m5 12.500 4.500 4.500L19 7.500"/>', warn: '<path d="M12 4 3 19.500h18zM12 10v4.500M12 17v.010"/>', find: '<circle cx="11" cy="11" r="6.500"/><path d="m16 16 4.500 4.500"/>', file: '<path d="M7 3h7l5 5v13H7zM14 3v5h5"/>',
}
function svg(name, size = 16) {
  const box = h('span', { class: 'ico', 'aria-hidden': 'true' })
  box.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return box
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** `kind`: main, quiet, s, stop, in any mix. */
const btn = (label, onclick, kind = '', props = {}) => h('button', { type: 'button', class: `btn ${kind}`, onclick, ...props }, label)
const link = (label, onclick, props = {}) => h('button', { type: 'button', class: 'link', onclick, ...props }, label)
const icoBtn = (icon, label, onclick, props = {}) => h('button', { type: 'button', class: 'icon', 'aria-label': label, title: label, onclick, ...props }, svg(icon))
const chip = (text, kind = '', props = {}) => h('span', { class: `chip ${kind}`, ...props }, text)
const STATUS_KIND = { agenda: '', calling: 'wait', called: 'wait', records: 'wait', signing: 'going', signed: 'ok' }
const statusChip = (status) => chip(t(`status.${status}`), STATUS_KIND[status])
const kindChip = (kind) => chip(t(`kind.${kind}`), kind === 'board' ? 'board' : 'general')
const RESULT_KIND = { pass: 'ok', fail: 'stop', over: 'stop', fill: 'wait', open: 'wait', unmet: 'stop' }
const resultChip = (result) => chip(t(`result.${result}`), RESULT_KIND[result] ?? '')

// ---------- fields ----------
let named = 0
/** A label over a control. `hint` is one line under it. */
function field(label, control, { hint, cls = '' } = {}) {
  control.id ||= `f${++named}`
  return h('div', { class: `f ${cls}` }, h('label', { for: control.id }, label), control, hint && h('p', { class: 'dim small' }, hint))
}
const input = (value, props = {}) => h('input', { type: 'text', autocomplete: 'off', value: value ?? '', ...props })
/** `options`: [[value, label], …] */
const select = (value, options, props = {}) => h('select', props, options.map(([v, label]) => h('option', { value: v, selected: String(v) === String(value) }, label)))
const tick = (label, checked, onchange, props = {}) => h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked, onchange: (e) => onchange?.(e.target.checked), ...props }), h('span', {}, label))

// ---------- dates ----------
const asDate = (d) => new Date(`${d}T00:00:00`)
const fmtDate = (d) => (d ? new Intl.DateTimeFormat(lang, { dateStyle: 'medium' }).format(asDate(d)) : '')
const fmtLong = (d) => (d ? new Intl.DateTimeFormat(lang, { dateStyle: 'long' }).format(asDate(d)) : '')
const fmtTime = (x) => (x ? new Intl.DateTimeFormat(lang, { timeStyle: 'short' }).format(new Date(`2000-01-01T${x}:00`)) : '')
const fmtAt = (ms) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(ms)
/** Date and time of a meeting in one text, or that there is none yet. */
const fmtWhen = (m, long = false) => (m.date ? [long ? fmtLong(m.date) : fmtDate(m.date), fmtTime(m.time)].filter(Boolean).join(' ') : t('home.no_when'))

// ---------- notices ----------
let sayTimer = 0
/** `undo`: what a call gave to take it back with. */
function say(text, { undo, act } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'toast' }, h('span', {}, text),
    undo && link(t('act.undo'), () => { close(); change(() => call('undo', { undo }), { said: t('said.undone') }) }, { id: 'undo' }),
    act && link(act[0], () => { close(); act[1]() })))
  sayTimer = setTimeout(close, undo || act ? 8000 : 4000)
}
const sayError = (e) => say(errorText(e))

// ---------- saving ----------
let changing = false
/**
 * One change at a time: runs `work`, says so with an undo when there is one, and reads the screen again. A second press meanwhile
 * does nothing. Gives what `work` gave, or null when it failed.
 */
async function change(work, { said } = {}) {
  if (changing) return null
  changing = true
  document.body.classList.add('busy')
  // An undo still offered may be about the rows this one changes.
  put('say')
  let out = null
  try {
    out = (await work()) ?? {}
    if (!out.conflict && !out.changed && said) say(typeof said === 'function' ? said(out) : said, { undo: out.undo })
  } catch (e) { sayError(e) }
  changing = false
  document.body.classList.remove('busy')
  await refresh()
  return out
}
async function download(what, args) {
  try {
    const { file, name } = await call(what, args)
    await Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(r, 6000))])
    say(t('said.downloaded', { name }))
  } catch (e) { sayError(e) }
}
async function copyText(text) {
  try { await navigator.clipboard.writeText(text) } catch {
    const box = h('textarea', { class: 'away', value: text })
    document.body.append(box)
    box.select()
    document.execCommand('copy')
    box.remove()
  }
  say(t('said.copied'))
}
const readBase64 = (file) => new Promise((done, bad) => { const r = new FileReader(); r.onload = () => done(String(r.result).split(',')[1] ?? ''); r.onerror = () => bad(new Error('error.file_broken')); r.readAsDataURL(file) })

// ---------- dialogs ----------
const DIALOGS = []
/**
 * Opens a dialog over the screen. `body` and `foot` are nodes; `dirty()` says whether closing would lose something. Gives
 * `{ el, close(force), redraw(body, foot) }`. Focus goes back to what opened it.
 */
function dialog({ title, body, foot, dirty = () => false, wide = false, onclose }) {
  const from = document.activeElement
  const inside = h('div', { class: 'in' }), bottom = h('footer', {})
  const el = h('dialog', { class: `dialog${wide ? ' wide' : ''}`, 'aria-label': title }, h('header', {}, h('h2', {}, title), icoBtn('x', t('act.close'), () => me.close())), inside, bottom)
  const me = {
    el,
    async close(force = false) {
      if (!force && dirty() && !(await confirmAsk(t('leave.title'), t('leave.body'), t('leave.yes'), true))) return false
      DIALOGS.splice(DIALOGS.indexOf(me), 1)
      el.close()
      el.remove()
      onclose?.()
      if (from?.isConnected) from.focus({ preventScroll: true })
      else if (from?.id) byId(from.id)?.focus({ preventScroll: true })
      return true
    },
    redraw(newBody, newFoot) {
      inside.replaceChildren(...[newBody].flat(Infinity).filter(Boolean))
      bottom.replaceChildren(...[newFoot].flat(Infinity).filter(Boolean))
      bottom.hidden = !bottom.childNodes.length
    },
  }
  me.redraw(body, foot)
  el.addEventListener('cancel', (e) => { e.preventDefault(); me.close() })
  document.body.append(el)
  DIALOGS.push(me)
  el.showModal()
  ;(inside.querySelector('input:not([type=checkbox], [type=file]), select, textarea') ?? inside.querySelector('button'))?.focus()
  return me
}
/**
 * Saves what a form holds. When the row was changed elsewhere since it was opened, shows both values of each changed field and
 * lets the person choose. `mine`: { field: value }, `labels`: { field: [label, value => text] }, `send(v)`: the call, with `v` left
 * out to save over it. Gives the answer, or null when the person took the values there are now.
 */
async function saveOver({ was, mine, labels, send }) {
  const out = await send(was?.v)
  if (!out?.conflict) return out
  const { now } = out.conflict
  return new Promise((done) => {
    let settled = false
    const finish = (value) => { settled = true; box.close(true); done(value) }
    const text = (key, v) => labels[key][1]?.(v) ?? (v === null || v === undefined || v === '' ? '–' : String(v))
    const other = now ? Object.keys(labels).filter((k) => JSON.stringify(now[k] ?? null) !== JSON.stringify(mine[k] ?? null)) : []
    const box = dialog({
      title: t(now ? 'conflict.title' : 'conflict.gone'),
      body: now && [h('p', {}, t('conflict.body')), h('div', { class: 'scroll' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}), h('th', {}, t('conflict.now')), h('th', {}, t('conflict.mine')))), h('tbody', {}, other.map((k) => h('tr', {}, h('td', { class: 'dim' }, labels[k][0]), h('td', {}, text(k, now[k])), h('td', {}, text(k, mine[k])))))))],
      foot: [btn(t(now ? 'conflict.use_now' : 'act.close'), () => finish(null)), btn(t(now ? 'conflict.use_mine' : 'conflict.again'), async () => { try { finish(await send(undefined, !now)) } catch (e) { sayError(e) } }, 'main')],
      onclose: () => { if (!settled) done(null) },
    })
  })
}

// ---------- attendance ----------
/** The bar of the attendance: filled is certain, hatched is under review, the mark is how many are needed. */
function tallyBar(x) {
  if (!x.voters) return null
  const part = (n) => `${Math.min(100, (n / x.voters) * 100)}%`
  return h('span', { class: 'bar', role: 'img', 'aria-label': t('tally.bar', { sure: x.sure, most: x.most, need: x.need }) },
    h('i', { class: `may${x.most >= x.voters ? ' full' : ''}`, style: `width:${part(x.most)}` }), h('i', { class: `fill${x.sure >= x.voters ? ' full' : ''}`, style: `width:${part(x.sure)}` }), h('i', { class: 'need', style: `left:${part(x.need)}` }))
}
const tallyChip = (x) => chip(t(x.state === 'met' && x.open ? 'tally.met_open' : `tally.${x.state}`), { met: 'ok', open: 'wait', unmet: 'stop', none: 'stop' }[x.state])

// ---------- the steps of a meeting ----------
/**
 * Each step's file puts itself here: `load(meeting)` reads what it shows, `draw(data)` gives the nodes. Optional: `dirty()` when it
 * holds something not saved, `left()` when the person goes to another screen.
 */
const STEPS = {}
/** Records of a final meeting cannot be changed. */
const locked = () => M.meeting.final
const isBoard = () => M.meeting.kind === 'board'

// ---------- more pieces ----------
const redraw = () => S && drawAround(draw)
const nameNo = (p) => [p.no, p.name].filter(Boolean).join(' ')
const plain = (x) => String(x ?? '').toLowerCase().replace(/\s/g, '')
const note = (kind, ...inside) => h('div', { class: `note ${kind}` }, inside)
const empty = (text, ...acts) => h('div', { class: 'empty' }, h('p', {}, text), h('div', { class: 'line' }, acts))
const table = (heads, rows, cls = '') => h('div', { class: 'scroll' }, h('table', { class: cls }, h('thead', {}, h('tr', {}, heads.map((x) => (Array.isArray(x) ? h('th', { class: x[1] }, x[0]) : h('th', {}, x))))), h('tbody', {}, rows)))
/** A field to find a person in, with the first few who fit under it. */
function picker(label, people, onpick, props = {}) {
  const found = h('div', { class: 'found' })
  const box = input('', { ...props, placeholder: t('member.find'), oninput: () => show() })
  const show = () => {
    const q = plain(box.value)
    const hits = people.filter((p) => plain(`${p.no}${p.name}`).includes(q)).slice(0, 8)
    found.replaceChildren(...(hits.length ? hits.map((p) => btn(nameNo(p), () => onpick(p), 's', { 'data-pick': p.id })) : [h('span', { class: 'dim small' }, t('member.no_match'))]))
  }
  show()
  return h('div', { class: 'picker' }, field(label, box), found)
}
/** What a rule or another value of the articles says, in words. */
function ruleText(rule) {
  const what = rule.t === 'majority' ? t('rules.majority') : t('rules.fraction_is', { a: rule.a, b: rule.b })
  return rule.of ? t('rules.said', { of: t(`rules.of_${rule.of}`), what }) : what
}
function valueText(key, v) {
  if (v && typeof v === 'object' && v.t) return ruleText(v)
  if (key === 'proxy_kinds') return v.map((k) => t(`kind.${k}`)).join(', ') || t('card.none')
  if (key === 'holder_who') return v.map((k) => t(`rules.holder_${k}`)).join(', ') || t('card.none')
  if (key === 'deadline') return t(`rules.${v}`)
  if (key === 'board_sign') return t(`rules.sign_${v}`)
  return `${comma(v)}${/^(ko|ja|zh)/.test(lang) ? '' : ' '}${t(key === 'notice_days' ? 'rules.days_before' : 'rules.people')}`
}

// ---------- waiting for the model ----------
/** What was asked of the model, by what it is about and the meeting, so that it is there when the person comes back to the step. */
const JOBS = {}
const jobKey = (what) => `${what}:${U.id ?? ''}`
const job = (what) => JOBS[jobKey(what)]
/** `done(out)` runs when the answer is here and was not stopped, `late(out)` when the person had stopped it. */
function askModel(what, send, { done, late } = {}) {
  const key = jobKey(what)
  const me = (JOBS[key] = { ...JOBS[key], busy: true, out: null, error: null })
  redraw()
  send().then((out) => { me.out = out }, (e) => { me.error = errorText(e) }).then(async () => {
    if (JOBS[key] !== me || !me.busy) return me.out && late?.(me.out)
    me.busy = false
    if (me.out) await done?.(me.out)
    redraw()
  })
}
function dropJob(what) {
  const me = job(what)
  delete JOBS[jobKey(what)]
  if (me) me.busy = false
  redraw()
}
const busyNote = (text, what) => note('calm', spin(), h('span', {}, text), h('span', { class: 'gap' }), btn(t('act.stop'), () => dropJob(what), 's', { id: `stop-${what}` }))

// ---------- changing one row ----------
/**
 * A dialog for one member, proxy, person who came or line of the accounts. `fields`: [{ key, label, type, options, wide, hint, show }].
 * `type`: text, date, time, number, area, tick or select.
 */
function editRow({ what, row, title, fields, removable = true }) {
  const mine = Object.fromEntries(fields.map((f) => [f.key, row[f.key] ?? (f.type === 'tick' ? false : f.type === 'date' || f.type === 'time' ? null : '')]))
  const was = JSON.stringify(mine)
  const control = (f) => {
    const id = `r-${f.key}`
    const set = (v) => { mine[f.key] = v }
    if (f.type === 'tick') return h('div', { class: 'f' }, tick(f.label, mine[f.key], (v) => { set(v); draw() }, { id }))
    if (f.type === 'select') return field(f.label, select(mine[f.key], f.options, { id, onchange: (e) => set(e.target.value) }), f)
    if (f.type === 'area') return field(f.label, h('textarea', { id, rows: 2, value: mine[f.key], maxlength: 500, oninput: (e) => set(e.target.value) }), { cls: 'wide' })
    return field(f.label, input(mine[f.key], { id, type: f.type === 'date' || f.type === 'time' ? f.type : 'text', inputmode: f.type === 'number' ? 'numeric' : null, maxlength: /no$/.test(f.key) ? 30 : 100, oninput: (e) => set(e.target.value || (f.type === 'date' || f.type === 'time' ? null : '')) }), { ...f, cls: f.wide ? 'wide' : '' })
  }
  const save = async () => {
    const data = { ...mine }
    for (const f of fields) if (f.type === 'number') data[f.key] = Number(String(data[f.key]).replace(/[,\s]/g, '') || NaN)
    const labels = Object.fromEntries(fields.map((f) => [f.key, [f.label, f.options ? (v) => f.options.find((o) => o[0] === v)?.[1] ?? '–' : f.type === 'tick' ? (v) => t(v ? 'sheet.yes' : 'sheet.no') : null]]))
    await change(async () => {
      const out = await saveOver({ was: row, mine: data, labels, send: (v, fresh) => call('row.save', { what, meeting: U.id, id: fresh ? undefined : row.id, v, row: { ...(row.side ? { side: row.side } : {}), ...data } }) })
      box.close(true)
      return out ?? { conflict: true }
    }, { said: t('said.saved') })
  }
  const form = h('form', { class: 'grid', onsubmit: (e) => { e.preventDefault(); save() } })
  const draw = () => form.replaceChildren(...fields.filter((f) => !f.show || f.show(mine)).map(control), h('button', { type: 'submit', hidden: true }))
  draw()
  const box = dialog({
    title, body: form, dirty: () => JSON.stringify(mine) !== was,
    foot: [row.id && removable && btn(t(what === 'member' ? 'member.remove' : 'act.remove'), async () => { await change(() => call('rows.remove', { what, meeting: U.id, ids: [row.id] }), { said: t('said.removed') }); box.close(true) }, 'quiet stop', { id: 'r-remove' }), h('span', { class: 'gap' }), btn(t('act.cancel'), () => box.close()), btn(t('act.save'), save, 'main', { id: 'r-save' })],
  })
}
