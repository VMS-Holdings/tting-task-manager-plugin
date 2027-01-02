// The one window an activity is written in. It floats, so the record behind it can be read meanwhile.
Object.assign(ICONS, { bold: '<path d="M7 4h6a4 4 0 0 1 0 8H7zM7 12h7a4 4 0 0 1 0 8H7z"/>', bullets: '<path d="M9 6h12M9 12h12M9 18h12M4 6v.01M4 12v.01M4 18v.01"/>' })
const OUTCOMES = { call: ['connected', 'no_answer', 'busy', 'voicemail', 'message', 'booked', 'wrong_number'], meeting: ['scheduled', 'completed', 'rescheduled', 'no_show', 'canceled'] }
const CHANNELS = ['email', 'text', 'chat', 'post']
const LENGTHS = [15, 30, 45, 60, 90, 120, 180, 240]
const REMINDS = [0, 10, 30, 60, 1440]
const REMIND_UNITS = { minute: 1, hour: 60, day: 1440 }
const FOLLOWS = { week: (d) => plusDays(d, 7), two_weeks: (d) => plusDays(d, 14), month: (d) => plusMonths(d, 1), three_months: (d) => plusMonths(d, 3), six_months: (d) => plusMonths(d, 6) }
let COMPOSER = null
let opening = false

/** `preset` holds what is already known of an activity, or `{ act }` to change one. */
async function openComposer(type, links = [], preset = {}) {
  if (opening) return
  opening = true
  try {
    if (COMPOSER && !await COMPOSER.leave()) return
    const { act } = preset
    const [tied, boot, about] = await Promise.all([act || !links.length ? { links: act?.links ?? [] } : call('act.links', { ids: links }), call('boot'), act || links.length !== 1 ? null : call('record', { id: links[0] })])
    COMPOSER = composer(act?.type ?? type, tied.links, boot, preset, about?.ties?.contact ?? [])
  } catch (e) { sayError(e) } finally { opening = false }
}
const minutesOf = (a) => (a.end_at ? Math.round((a.end_at - a.at) / 60_000) : 60)

function composer(type, links, boot, preset, contacts) {
  const { act } = preset
  const opened = Date.now()
  const from = act ?? preset
  const [day, time] = dayTime(from.at ?? boot.now)
  const people = act ? act.people : links.filter((l) => l.kind === 'contact').slice(0, links[0]?.kind === 'contact' ? 1 : 0)
  const v = {
    body: from.body ?? '', title: from.title ?? '', day, time, minutes: minutesOf(from), outcome: from.outcome ?? null, direction: from.direction ?? 'out', subtype: from.subtype ?? '', channel: from.channel ?? 'email',
    task_type: from.task_type ?? '', priority: from.priority ?? null, due: from.due ?? '', due_time: from.due_time ?? '', remind: from.remind ?? null, every: from.repeat?.every ?? 1, unit: from.repeat?.unit ?? '',
    owner: act ? act.owner : from.owner ?? boot.settings.me, links: new Set(links.map((l) => l.id)), people: new Set(people.map((p) => p.id)),
  }
  const known = new Map([...links, ...people, ...contacts].map((l) => [l.id, l]))
  const follow = { on: false, how: 'week', due: FOLLOWS.week(boot.today), title: '' }
  const files = [...(act?.files ?? [])]
  const to = act ? { activity: act.id } : {}
  let ownRemind = v.remind != null && !REMINDS.includes(v.remind)
  let remindUnit = v.remind && v.remind % 1440 === 0 ? 'day' : v.remind && v.remind % 60 === 0 ? 'hour' : 'minute'
  let outcomeTouched = !!from.outcome, timeTouched = !!from.at, folded = false, big = false, saving = false, sending = 0, spot = null
  if (type === 'meeting' && !outcomeTouched) v.outcome = 'completed'

  // ---- what is sent ----
  const payload = () => {
    const at = v.day && v.time ? (timeTouched || act ? msOf(v.day, v.time) : boot.now + Date.now() - opened) : null
    const common = { links: [...v.links], people: [...v.people], body: v.body.trim() || null }
    if (type === 'task') return { links: common.links, body: common.body, title: v.title.trim(), task_type: v.task_type || undefined, priority: v.priority, due: v.due || null, due_time: (v.due && v.due_time) || null, remind: v.due ? v.remind : null, repeat: v.due && v.unit ? { every: v.every, unit: v.unit } : null, owner: v.owner || null }
    // An untouched time of an activity that is being changed keeps its seconds.
    const same = act && v.day === day && v.time === time
    const when = same ? act.at : at
    if (type === 'note') return { links: common.links, body: common.body, at: when }
    if (type === 'call') return { ...common, at: when, outcome: v.outcome, direction: v.direction, subtype: v.subtype.trim() || null }
    if (type === 'meeting') return { ...common, at: when, end_at: when == null ? null : when + v.minutes * 60_000, outcome: v.outcome, subtype: v.subtype.trim() || null }
    return { ...common, at: when, channel: v.channel, direction: v.direction }
  }
  const snapshot = () => JSON.stringify([{ ...v, links: [...v.links], people: [...v.people] }, follow.on && follow, files.map((f) => f.id)])
  const enough = () => (type === 'task' ? v.title.trim() : v.body.trim() || type === 'meeting' || (type === 'call' && v.outcome))
  const wrong = () => {
    if (node.querySelector('input:invalid')) return 'bad.date'
    if (type !== 'task' && type !== 'note' && (!v.day || !v.time)) return 'bad.date'
    if (type === 'task' && v.unit && !v.due) return 'composer.repeat_due'
    if (v.unit && !(v.every >= 1 && v.every <= 365)) return 'composer.repeat_range'
    if (follow.on && !follow.due) return 'bad.date'
    return type !== 'task' && !v.links.size ? 'composer.one_link' : null
  }
  const save = async () => {
    if (saving || sending || !enough()) return
    const why = wrong()
    bad.textContent = why ? t(why) : ''
    if (why) return
    saving = true
    foot()
    const ok = act ? await saveChange() : await saveNew()
    saving = false
    if (ok) finish()
    else foot()
  }
  const saveNew = async () => {
    const answer = await run(() => call('act.add', { type, ...payload(), files: files.map((f) => f.id), follow: follow.on ? { due: follow.due, title: follow.title.trim() || undefined } : undefined }))
    const restore = async () => { await run(() => call('rec.restore', { ids: [...v.links] })); save() }
    if (!answer || !answerOk(answer, { restore })) return false
    const deals = type === 'task' ? [] : answer.deals ?? []
    undoable(t(follow.on ? 'composer.saved_both' : 'say.saved'), answer.batch, deals.length ? [[t('composer.find_values'), () => pickDeal(deals, (deal) => openValues(deal, answer.id))]] : [])
    return true
  }
  const saveChange = async (now = {}) => {
    const next = payload()
    const keys = Object.keys(next).filter((k) => next[k] !== undefined && JSON.stringify(next[k]) !== JSON.stringify(first[k]))
    if (!keys.length) return true
    const pick = (o) => Object.fromEntries(keys.map((k) => [k, o[k] ?? null]))
    const answer = await run(() => call('act.edit', { id: act.id, set: pick(next), was: { ...pick(first), ...now } }))
    if (!answer) return false
    const again = async (more) => { if (await saveChange(more)) finish() }
    if (!answerOk(answer, { again: (clash) => again({ ...now, [clash.field]: clash.now }), restore: async () => { await run(() => call('act.restore', { ids: [act.id] })); again(now) } })) return false
    undoable(t('say.saved'), answer.batch)
    return true
  }

  // ---- fields ----
  const body = h('textarea', { id: 'c-body', class: 'c-body', maxlength: 20_000, 'aria-label': t('field.body'), placeholder: t(`composer.ask_${type}`), oninput: () => { v.body = body.value; foot() } }, v.body)
  const title = type === 'task' && h('input', { id: 'c-title', class: 'c-title', value: v.title, maxlength: 300, 'aria-label': t('field.title'), placeholder: t('composer.ask_title'), oninput: () => { v.title = title.value; foot() } })
  const more = h('div', { class: 'compact c-fields', id: 'c-fields' })
  const tools = h('div', { class: 'c-tools' })
  const fileBox = h('div', { class: 'file-list' })
  const bad = h('p', { class: 'bad', role: 'alert' })
  const footer = h('footer', {})
  const change = (key) => (e) => { v[key] = e.target.value || null; fields(); foot() }
  const choice = (key, options, label, prefix, none = t('edit.empty')) => {
    const node = h('select', { id: `c-${key}`, onchange: change(key) }, none && h('option', { value: '' }, none), options.map((o) => h('option', { value: o }, t(`${prefix}.${o}`))))
    node.value = v[key] ?? ''
    return field(label, node)
  }
  const whenField = (dayKey, timeKey, label, optional) => {
    const touch = (key) => (e) => {
      v[key] = e.target.value
      if (key === dayKey && type !== 'task' || key === timeKey) timeTouched = true
      if (type === 'meeting' && !outcomeTouched && v.day && v.time) v.outcome = msOf(v.day, v.time) > boot.now ? 'scheduled' : 'completed'
      if (type === 'meeting' && byId('c-outcome')) byId('c-outcome').value = v.outcome ?? ''
      if (type === 'task') fields()
      foot()
    }
    return h('div', { class: 'field c-when' }, h('span', {}, label), h('div', { class: 'day-time' },
      h('input', { type: 'date', id: `c-${dayKey}`, value: v[dayKey], max: '2200-12-31', 'aria-label': `${label} · ${t('edit.pick_day')}`, onchange: touch(dayKey) }),
      h('input', { type: 'time', id: `c-${timeKey}`, value: v[timeKey], disabled: optional && !v[dayKey], 'aria-label': `${label} · ${t('edit.pick_time')}`, onchange: touch(timeKey) })))
  }
  const lengthField = () => {
    const node = h('select', { id: 'c-minutes', onchange: () => { v.minutes = Number(node.value); foot() } }, [...new Set([...LENGTHS, v.minutes])].sort((a, b) => a - b).map((m) => h('option', { value: m }, lengthText(m))))
    node.value = v.minutes
    return field(t('composer.length'), node)
  }
  const subtypeField = () => field(t('composer.subtype'), h('input', { id: 'c-subtype', value: v.subtype, maxlength: 80, placeholder: t(`composer.subtype_${type}`), oninput: (e) => { v.subtype = e.target.value; foot() } }))
  const peopleField = () => {
    const box = h('div', { class: 'c-people' }, [...v.people].map((id) => h('span', { class: 'pill brand' }, h('span', { class: 'cut' }, known.get(id).name), h('button', { type: 'button', class: 'pill-x', 'aria-label': t('composer.drop_person', { name: known.get(id).name }), onclick: () => { v.people.delete(id); fields(); foot() } }, svg('x', 12)))),
      btn([svg('plus', 13), t('kind.contact')], (e) => chooseLinks(e.currentTarget, { known: [...known.values()].filter((l) => l.kind === 'contact'), chosen: v.people, kinds: ['contact'], onclose: (all) => { all.forEach((l) => known.set(l.id, l)); v.people.forEach((id) => v.links.add(id)); fields(); drawTools(); foot() } }), 'small', { id: 'c-people' }))
    return h('div', { class: 'field' }, h('span', {}, t(`composer.people_${type}`)), box)
  }
  const remindField = () => {
    const node = h('select', { id: 'c-remind', disabled: !v.due, onchange: () => { ownRemind = node.value === 'own'; v.remind = node.value === '' ? null : ownRemind ? 15 : Number(node.value); remindUnit = 'minute'; fields(); foot() } }, h('option', { value: '' }, t('composer.remind.none')), REMINDS.map((m) => h('option', { value: m }, t(`composer.remind.m${m}`))), h('option', { value: 'own' }, t('composer.remind.own')))
    node.value = ownRemind ? 'own' : v.remind ?? ''
    if (!ownRemind || !v.due) return field(t('composer.remind.label'), node)
    const n = h('input', { type: 'number', id: 'c-remind-n', min: 0, max: 999, value: v.remind / REMIND_UNITS[remindUnit], 'aria-label': t('composer.remind.own'), onchange: () => { v.remind = Math.max(0, Math.round(Number(n.value) || 0)) * REMIND_UNITS[remindUnit]; foot() } })
    const unit = h('select', { id: 'c-remind-unit', 'aria-label': t('composer.remind.unit'), onchange: () => { remindUnit = unit.value; v.remind = Math.max(0, Math.round(Number(n.value) || 0)) * REMIND_UNITS[remindUnit]; foot() } }, Object.keys(REMIND_UNITS).map((u) => h('option', { value: u }, t(`composer.remind.${u}`))))
    unit.value = remindUnit
    return h('div', { class: 'field c-wide' }, h('span', {}, t('composer.remind.label')), h('div', { class: 'c-row' }, node, n, unit))
  }
  const repeatField = () => {
    const node = h('select', { id: 'c-repeat', disabled: !v.due, onchange: () => { v.unit = node.value; fields(); foot() } }, h('option', { value: '' }, t('composer.repeat.none')), ['day', 'week', 'month', 'year'].map((u) => h('option', { value: u }, t(`composer.repeat.${u}`, { n: v.every }))))
    node.value = v.due ? v.unit : ''
    const n = v.due && v.unit && h('input', { type: 'number', id: 'c-every', min: 1, max: 365, value: v.every, 'aria-label': t('composer.repeat.every'), onchange: () => { v.every = Math.round(Number(n.value)); fields(); foot() } })
    return h('div', { class: 'field' }, h('span', {}, t('composer.repeat.label')), h('div', { class: 'c-row' }, n, node))
  }
  const ownerField = () => { const node = ownerSelect(v.owner, { id: 'c-owner', onchange: () => { if (node.value !== NEW_OWNER) { v.owner = node.value; foot() } } }); return field(t('field.owner'), node) }
  const FIELDS = {
    note: () => [],
    call: () => [whenField('day', 'time', t('field.at')), choice('outcome', OUTCOMES.call, t('composer.outcome'), 'opt.outcome'), choice('direction', ['out', 'in'], t('composer.direction'), 'opt.direction_call', null), subtypeField(), peopleField()],
    meeting: () => { const outcome = choice('outcome', OUTCOMES.meeting, t('composer.outcome'), 'opt.outcome'); outcome.addEventListener('change', () => { outcomeTouched = true; foot() }); return [whenField('day', 'time', t('composer.start')), lengthField(), outcome, subtypeField(), peopleField()] },
    message: () => [h('p', { class: 'hint c-wide' }, t('composer.not_sent')), whenField('day', 'time', t('field.at')), choice('channel', CHANNELS, t('composer.channel'), 'opt.channel', null), choice('direction', ['out', 'in'], t('composer.direction'), 'opt.direction', null), peopleField()],
    task: () => [whenField('due', 'due_time', t('field.due'), true), remindField(), repeatField(), choice('task_type', ['todo', 'call', 'email'], t('composer.task_type'), 'opt.task_type', act ? null : t('composer.by_title')), choice('priority', ['low', 'medium', 'high'], t('field.priority'), 'opt.priority'), ownerField()],
  }
  const fields = () => drawAround(() => more.replaceChildren(...FIELDS[type]().flat()))

  // ---- letters, files, records ----
  const rewrite = (start, end, text, a, b) => { body.setRangeText(text, start, end); body.focus(); body.setSelectionRange(a, b); v.body = body.value; foot() }
  /** Each line gets its own marks: they do not reach over a line break. */
  const bold = () => {
    const [a, b] = [body.selectionStart, body.selectionEnd]
    const text = body.value.slice(a, b).split('\n').map((l) => l.replace(/^(- )?(.*)$/, (_, dash = '', words) => (words || a === b ? `${dash}**${words}**` : dash))).join('\n')
    rewrite(a, b, text, a + (a === b ? 2 : 0), a + text.length - (a === b ? 2 : 0))
  }
  const bullets = () => {
    const a = body.value.lastIndexOf('\n', body.selectionStart - 1) + 1
    const end = body.value.indexOf('\n', body.selectionEnd)
    const b = end < 0 ? body.value.length : end
    const lines = body.value.slice(a, b).split('\n')
    const text = lines.map((l) => (lines.every((x) => x.startsWith('- ')) ? l.slice(2) : l.startsWith('- ') ? l : `- ${l}`)).join('\n')
    rewrite(a, b, text, lines.length > 1 ? a : a + text.length, a + text.length)
  }
  body.addEventListener('keydown', (e) => { if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'b') { e.preventDefault(); bold() } })
  const addFiles = () => pickFiles(async (chosen) => {
    sending++
    const got = await sendFiles(chosen, to, files.length, () => { drawFiles(); foot() })
    sending--
    if (COMPOSER !== me) { if (!act && got.length) call('file.purge', { ids: got.map((f) => f.id) }).catch(console.error); return }
    files.push(...got)
    drawFiles()
    foot()
    if (act) reload()
  })
  const dropFile = async (f) => {
    try { await call(act ? 'file.trash' : 'file.purge', { ids: [f.id] }) } catch (e) { return sayError(e) }
    files.splice(files.indexOf(f), 1)
    drawFiles()
    foot()
    if (act) reload()
  }
  const drawFiles = () => fileBox.replaceChildren(...files.map((f) => h('div', { class: 'file-row' }, svg('file'), h('span', { class: 'gap cut' }, f.name), h('span', { class: 'hint' }, fileSize(f.size)), icoBtn('x', t('files.trash', { name: f.name }), () => dropFile(f), { class: 'small' }))), ...sendingRows(to))
  const drawTools = () => tools.replaceChildren(
    icoBtn('bold', t('composer.bold'), bold, { class: 'small' }), icoBtn('bullets', t('composer.bullets'), bullets, { class: 'small' }), icoBtn('clip', t('files.add'), addFiles, { class: 'small' }), h('span', { class: 'gap' }),
    btn([t('composer.links', { n: v.links.size }), svg('down', 13)], (e) => chooseLinks(e.currentTarget, { known: [...known.values()], chosen: v.links, onclose: (all) => { all.forEach((l) => known.set(l.id, l)); drawTools(); foot() } }), 'quiet small', { id: 'c-links' }))

  // ---- the window ----
  const foot = () => {
    drawAround(() => footer.replaceChildren(
      btn(saving ? [spin(), t('do.save')] : t('do.save'), save, 'accent', { id: 'c-save', disabled: saving || sending > 0 || !enough() }),
      ...(act || type === 'task' ? [] : [h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'c-follow', checked: follow.on, onchange: (e) => { follow.on = e.target.checked; if (follow.on && !follow.title) follow.title = t('composer.follow_title', { name: known.get([...v.links][0])?.name ?? '' }).trim(); foot() } }), t('composer.follow')),
        follow.how === 'own' ? h('input', { type: 'date', id: 'c-follow-day', class: 'compact c-follow-day', value: follow.due, min: boot.today, max: '2200-12-31', 'aria-label': t('composer.follow_due'), onchange: (e) => { follow.due = e.target.value } }) : null,
        h('button', { class: 'link', type: 'button', id: 'c-follow-due', 'aria-haspopup': 'menu', onclick: (e) => followMenu(e.currentTarget) }, follow.how === 'own' ? t('composer.follow_other') : followText(follow.how), svg('down', 12)),
        ...(follow.on ? [h('input', { id: 'c-follow-title', class: 'compact', value: follow.title, maxlength: 300, 'aria-label': t('composer.follow_name'), oninput: (e) => { follow.title = e.target.value } })] : [])].filter(Boolean))))
    inside()
  }
  const followText = (how) => t(`composer.in.${how}`, { day: dayText(FOLLOWS[how](boot.today), { near: false }) })
  const followMenu = (anchor) => menu(anchor, [...Object.keys(FOLLOWS).map((how) => ({ text: followText(how), on: follow.how === how, work: () => { Object.assign(follow, { how, due: FOLLOWS[how](boot.today), on: true }); if (!follow.title) follow.title = t('composer.follow_title', { name: known.get([...v.links][0])?.name ?? '' }).trim(); foot() } })), { text: t('composer.in.own'), on: follow.how === 'own', work: () => { Object.assign(follow, { how: 'own', on: true }); foot(); byId('c-follow-day')?.focus() } }])
  const foldBtn = h('span', {}), sizeBtn = h('span', {})
  const shape = () => {
    node.className = 'float composer' + (big ? ' big' : '') + (folded ? ' folded' : '')
    foldBtn.replaceChildren(icoBtn(folded ? 'up' : 'down', t(folded ? 'composer.unfold' : 'composer.fold'), () => { folded = !folded; if (folded) big = false; shape() }, { class: 'small', 'aria-expanded': !folded }))
    sizeBtn.replaceChildren(icoBtn('wide', t(big ? 'composer.smaller' : 'composer.bigger'), () => { big = !big; folded = false; shape() }, { class: 'small', 'aria-pressed': big }))
    inside()
  }
  /** Keeps the whole window, also a folded one, within the screen. */
  const inside = () => {
    if (!spot || big) { node.style.cssText = big ? 'left:auto;top:16px;bottom:16px' : ''; return }
    const { width, height } = node.getBoundingClientRect()
    node.style.cssText = `inset:${Math.max(8, Math.min(spot.y, innerHeight - height - 8))}px auto auto ${Math.max(8, Math.min(spot.x, innerWidth - width - 8))}px`
  }
  const drag = (e) => {
    if (e.button || big || e.target.closest('button')) return
    e.preventDefault()
    const r = node.getBoundingClientRect(), dx = e.clientX - r.left, dy = e.clientY - r.top
    const move = (m) => { spot = { x: m.clientX - dx, y: m.clientY - dy }; inside() }
    const end = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', end); removeEventListener('pointercancel', end); if (spot) { const at = node.getBoundingClientRect(); spot = { x: at.left, y: at.top } } }
    addEventListener('pointermove', move)
    addEventListener('pointerup', end)
    addEventListener('pointercancel', end)
  }
  const node = h('section', { class: 'float composer', id: 'composer', role: 'dialog', 'aria-label': t(act ? 'composer.edit' : `composer.new_${type}`) },
    h('header', { onpointerdown: drag }, foldBtn, kindMark(type), h('b', {}, t(`kind.${type}`)), h('span', { class: 'hint cut gap' }, links[0]?.name), sizeBtn, icoBtn('x', t('do.close'), () => me.leave(), { class: 'small' })),
    h('div', { class: 'in' }, title, body, more, fileBox, tools, bad), footer)
  const finish = () => { removeEventListener('resize', inside); own.remove(); COMPOSER = null }
  const me = {
    async leave() {
      if (!await mayDiscard(snapshot() !== start || !!(preset.body && !act))) return false
      if (COMPOSER !== me) return true
      finish()
      if (!act && files.length) call('file.purge', { ids: files.map((f) => f.id) }).catch(console.error)
      return true
    },
  }
  node.addEventListener('keydown', (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) { e.preventDefault(); save() } })
  const own = layer(node, { close: () => me.leave(), focus: title || body })
  addEventListener('resize', inside)
  fields()
  drawFiles()
  drawTools()
  foot()
  shape()
  const start = snapshot(), first = payload()
  return me
}
const lengthText = (m) => { const hours = Math.floor(m / 60); return [hours && t('composer.hours', { n: hours }), m % 60 && t('composer.minutes', { n: m % 60 })].filter(Boolean).join(' ') }

/** Records to check, and more to find. `chosen` (ids) changes in place; `onclose` gets all records of the list. */
function chooseLinks(anchor, { known, chosen, kinds = ['deal', 'contact', 'company'], onclose }) {
  const all = new Map(known.map((l) => [l.id, l]))
  const box = h('div', { class: 'edit link-list' })
  const fill = () => drawAround(() => box.replaceChildren(...(all.size ? [...all.values()].map((l) => h('label', { class: 'check', 'data-id': l.id }, h('input', { type: 'checkbox', checked: chosen.has(l.id), onchange: (e) => (e.target.checked ? chosen.add(l.id) : chosen.delete(l.id)) }), face(l.kind, l.name), h('span', { class: 'gap' }, h('span', { class: 'cut name-line' }, l.name || t('none')), h('span', { class: 'hint cut name-line' }, l.sub)))) : [h('p', { class: 'hint' }, t('composer.no_links'))]),
    h('div', { class: 'edit-foot' }, btn([svg('search', 14), t('composer.find_more')], find, 'quiet small'), h('span', { class: 'gap' }), btn(t('do.done'), () => own.close(), 'accent small'))))
  const find = () => openPicker({ kinds, not: [...all.keys()], many: true, add: true }, (ids, lites) => {
    for (const lite of lites) { all.set(lite.id, lite); chosen.add(lite.id) }
    if (box.isConnected) fill()
    else onclose([...all.values()])
  })
  const own = popover(anchor, box, { cls: 'edit-box link-box', label: t('composer.choose_links'), onclose: () => onclose([...all.values()]) })
  fill()
  place(own.node, anchor)
}
/** One of several open deals. With a single one there is nothing to ask. */
function pickDeal(deals, done) {
  if (deals.length === 1) return done(deals[0].id)
  const win = openWindow(() => ({ title: t('composer.which_deal'), body: deals.map((d) => h('button', { class: 'pick-row', type: 'button', onclick: () => { win.done(); done(d.id) } }, face('deal', d.name), h('span', { class: 'gap' }, h('b', {}, d.name), h('span', { class: 'hint name-line' }, d.sub)))) }))
}
