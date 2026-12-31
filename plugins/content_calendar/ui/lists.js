// The lists and the board of posts, what they are narrowed down to, and what can be done with one post.

// ---------- the posts on the screen ----------
const Older = { posts: [], pages: 0, more: false, shown: 50 }
/** Posts older than what `state` gives, as many pages as were opened. */
async function readOlder() {
  Older.more = S.older
  let posts = []
  for (let i = 0; i < Older.pages && Older.more; i++) {
    const r = await call('posts.older', { before: oldestOf([...S.posts, ...posts]) })
    posts = [...posts, ...r.posts]
    Older.more = r.older
  }
  Older.posts = posts
}
const oldestOf = (posts) => Math.min(...posts.filter((p) => p.status === 'posted').map((p) => p.at))
async function moreOlder(match) {
  Older.shown += 50
  try {
    while (Older.more && postedShown(match).length < Older.shown) {
      const r = await call('posts.older', { before: oldestOf([...S.posts, ...Older.posts]) })
      Older.pages++
      Older.posts = [...Older.posts, ...r.posts]
      Older.more = r.older && r.posts.length > 0
    }
  } catch (e) { sayError(e) }
  draw()
}
const allPosts = () => [...new Map([...Older.posts, ...Range.past, ...S.posts].map((p) => [p.id, p])).values()]
const postOf = (id) => S.posts.find((p) => p.id === id) ?? Older.posts.find((p) => p.id === id) ?? Range.past.find((p) => p.id === id)
const early = (a, b) => (a.at ?? Infinity) - (b.at ?? Infinity) || a.id - b.id
const postedShown = (match) => [...new Map([...S.posts, ...Older.posts].map((p) => [p.id, p])).values()].filter((p) => p.status === 'posted' && match(p)).sort((a, b) => b.at - a.at)

// ---------- narrowing down. The id 0 stands for a post without a channel, or without a tag. ----------
const LOOKS = ['draft', 'late', 'scheduled', 'due', 'posted']
const someOf = (picked, ids) => !picked.length || (ids.length ? ids.some((id) => picked.includes(id)) : picked.includes(0))
const matches = (p) => someOf(U.filter.channels, p.channels) && someOf(U.filter.tags, p.tags) && (!U.filter.looks.length || U.filter.looks.includes(lookOf(p)))
const filterCount = () => U.filter.channels.length + U.filter.tags.length + U.filter.looks.length
const noFilter = () => ({ channels: [], tags: [], looks: [] })
const noMatch = () => empty('filter', t('sched.no_match'), null, btn(t('filter.clear'), () => show({ filter: noFilter() })))
const filterButton = () => btn(t('sched.filter'), (e) => openFilter(e.currentTarget), `quiet s1${filterCount() ? ' on' : ''}`, { icon: 'filter', id: 'filter', title: t('sched.filter'), n: filterCount() || null, 'aria-haspopup': 'dialog' })
function openFilter(anchor) {
  const box = pop(anchor, [], { cls: 'filter', label: t('sched.filter') })
  const set = (key, list) => { show({ filter: { ...U.filter, [key]: list } }); paint() }
  const part = (key, title, rows) => h('section', { role: 'group', 'aria-label': title },
    h('header', {}, h('b', {}, title), h('span', { class: 'gap' }), key === 'channels' && rows.length > 2 && link(t('common.select_all'), () => set(key, S.channels.map((c) => c.id)))),
    rows.map(([id, label, dot]) => checkRow(`${key}-${id}`, U.filter[key].includes(id), () => set(key, flip(U.filter[key], id)), dot, h('span', { class: 'cut' }, label))))
  const paint = () => {
    const at = box.el.querySelector('.parts')?.scrollTop ?? 0, focus = [...box.el.querySelectorAll('input, button')].indexOf(document.activeElement)
    fill(box.el,
      h('div', { class: 'parts' },
        part('channels', t('filter.channels'), [...S.channels.map((c) => [c.id, c.name, serviceIcon(c.service, 20)]), [0, t('filter.none'), svg('file', 16)]]),
        h('div', {}, part('looks', t('filter.looks'), LOOKS.map((l) => [l, t(`look.${l}`), h('span', { class: `mark ${l}` }, svg(LOOK_ICONS[l], 13))])),
          part('tags', t('filter.tags'), [...S.tags.map((x) => [x.id, x.name, h('i', { class: 'dot-tag', style: `--tc:var(--t-${x.color})` })]), [0, t('filter.untagged'), h('i', { class: 'dot-tag none' })]]))),
      h('footer', {}, btn(t('filter.clear'), () => { show({ filter: noFilter() }); paint() }, 'quiet small', { disabled: !filterCount() }), h('span', { class: 'gap' }), btn(t('common.done'), () => closePop(), 'small accent')))
    box.el.querySelector('.parts').scrollTop = at
    if (focus >= 0) box.el.querySelectorAll('input, button')[focus]?.focus({ preventScroll: true })
  }
  paint()
  box.place()
  box.follow = paint
}

// ---------- the head of the schedule ----------
function drawSchedule(root) {
  const { streak } = S, one = oneChannel()
  const said = streak && [streak.weeks > 0 && t('sched.streak', { n: streak.weeks }), t(`sched.streak_${streak.state}`)].filter(Boolean)
  root.append(h('div', { class: 'head', 'data-fit': true },
    menuButton(), h('h1', {}, t('sched.title')),
    streak && h('span', { class: `streak s2${streak.state === 'risk' ? ' risk' : ''}`, title: said.join(' · ') }, svg('flame', 14), h('span', { class: 'said-streak' }, said.join(' · '))),
    h('span', { class: 'gap' }),
    seg(U.sched, [['calendar', t('sched.calendar'), 'calendar'], ['list', t('sched.list'), 'list'], ['board', t('sched.board'), 'board']], (v) => goTo('schedule', v), { class: 'seg s4', 'aria-label': t('sched.title') }),
    btn(t('side.new_post'), newPost, 's1', { icon: 'plus', id: 'new-post-2', title: t('side.new_post') })))
  if (U.sched === 'calendar') drawCalendar(root)
  else if (U.sched === 'board') drawBoard(root)
  else drawList(root, one)
  markHere()
}
const moreButton = () => icoBtn('dots', t('common.more'), (e) => menu(e.currentTarget, [
  { label: t('sched.csv'), icon: 'upload', act: openCsv },
  { label: t('sched.save_view'), icon: 'bookmark', act: () => saveView() },
]), { id: 'more' })

// ---------- list ----------
let freeShown = 5
const entries = {
  queue: (match) => S.posts.filter((p) => p.status === 'scheduled' && match(p)).sort(early),
  drafts: (match) => S.posts.filter((p) => p.status === 'draft' && match(p)).sort(early),
  posted: (match) => postedShown(match),
}
function showPosts(ids) {
  Older.shown = 50
  return show({ area: 'schedule', sched: 'list', ids: [...new Set(ids)], menu: false })
}
function drawList(root, one) {
  if (U.ids) return drawThese(root)
  const count = (tab) => tab === 'posted' && !filterCount() ? S.posted_n : entries[tab](matches).length
  root.append(...[one && channelHead(one),
    h('div', { class: 'tabs', 'data-fit': true },
      h('div', { class: 'tab-row', role: 'tablist' }, ['queue', 'drafts', 'posted'].map((tab) => h('button', { type: 'button', role: 'tab', 'data-tab': tab, 'data-id': `tab-${tab}`, 'aria-selected': String(U.list_tab === tab), onclick: () => { freeShown = 5; Older.shown = 50; show({ list_tab: tab }) } }, t(`sched.${tab}`), h('span', { class: 'count' }, comma(count(tab)))))),
      h('span', { class: 'gap' }),
      h('span', { class: 'tab-tools' }, filterButton(), zoneButton(), moreButton())),
    h('div', { class: 'body' }, h('div', { class: 'lines' }, h('div', {}, { queue: queueLines, drafts: draftLines, posted: postedLines }[U.list_tab](one))))].filter(Boolean))
}
const dayHead = (date) => { const near = relDay(date); return h('h2', {}, near ?? dayLong(date), near && h('small', {}, dayLong(date))) }
/** Puts a heading before the first line of each day. */
function byDay(items, line) {
  let day = null
  return items.flatMap((i) => { const head = i.date !== day && dayHead(i.date); day = i.date; return [head, line(i)] })
}
function queueLines(one) {
  const all = entries.queue(matches), due = all.filter((p) => p.due)
  const free = (S.show_slots || one) && !U.filter.looks.length ? slotsShown().filter((s) => channelOf(s.channel) && !isPast(s.date, s.time) && (!one || s.kind === 'slot')) : []
  const items = [...all.filter((p) => !p.due), ...free.slice(0, freeShown)].sort((a, b) => a.at - b.at)
  if (!all.length && filterCount() > (one ? 1 : 0)) return noMatch()
  return [
    due.length > 0 && h('h2', {}, t('sched.due'), h('small', {}, comma(due.length))), due.map((p) => entry(p, { day: true })),
    !all.length && empty('calendar', t('sched.queue_empty'), t('sched.queue_empty_body'), btn(t('side.new_post'), newPost, 'accent', { icon: 'plus' })),
    byDay(items, (i) => i.kind && i.channel ? freeLine(i, one) : entry(i, { swap: !!one })),
    free.length > freeShown && h('div', { class: 'more-line' }, btn(t('common.more'), () => { freeShown += 10; draw() }, 'quiet small', { after: 'down', id: 'more-free' })),
  ]
}
function draftLines() {
  const all = entries.drafts(matches), late = all.filter((p) => p.overdue), none = all.filter((p) => !p.date)
  if (!all.length) return filterCount() ? noMatch() : empty('draft', t('sched.drafts_empty'), null, btn(t('side.new_post'), newPost, 'accent', { icon: 'plus' }))
  return [
    late.length > 0 && h('h2', {}, t('sched.late'), h('small', {}, comma(late.length))), late.map((p) => entry(p, { day: true })),
    byDay(all.filter((p) => p.date && !p.overdue), (p) => entry(p)),
    none.length > 0 && h('h2', {}, t('when.no_date'), h('small', {}, comma(none.length))), none.map((p) => entry(p)),
  ]
}
function postedLines() {
  const all = entries.posted(matches), shown = all.slice(0, Older.shown)
  const more = all.length > Older.shown || Older.more
  if (!all.length && !more) return filterCount() ? noMatch() : empty('check', t('sched.posted_empty'), t('sched.posted_empty_body'))
  let month = null
  return [shown.map((p) => { const m = p.date.slice(0, 7), head = m !== month && h('h2', {}, monthText(p.date)); month = m; return [head, entry(p, { day: true })] }),
    more && h('div', { class: 'more-line' }, btn(t('common.more'), (e) => { e.currentTarget.disabled = true; moreOlder(matches) }, '', { after: 'down', id: 'more-posted' }))]
}
/** Only the posts that were asked for: the ones made from an idea, or together. */
function drawThese(root) {
  const posts = U.ids.map(postOf).filter(Boolean).sort(early)
  root.append(h('div', { class: 'tools' }, svg('list'), h('b', {}, t('sched.only_these', { n: posts.length })), btn(t('sched.show_all'), () => show({ ids: null }), 'small')),
    h('div', { class: 'body' }, h('div', { class: 'lines' }, h('div', {}, posts.length ? posts.map((p) => entry(p, { day: true })) : empty('list', t('sched.no_match'))))))
}
function freeLine(s, one) {
  const c = channelOf(s.channel)
  return h('div', { class: 'entry open-slot', 'data-free': `${s.date} ${s.time}`, 'data-id': `slot-${s.channel}-${s.date}-${s.time}` }, h('div', { class: 'when' }, timeText(s.time)),
    h('button', { type: 'button', class: 'slot', 'aria-label': t('sched.slot', { channel: c.name, when: whenText(s.date, s.time) }), onclick: () => openCompose({ date: s.date, time: s.time, channels: [s.channel] }) },
      serviceIcon(c.service, 18), h('span', { class: 'cut' }, one ? t('sched.free_slot') : `${c.name} · ${t(s.kind === 'tip' ? 'sched.tip' : 'sched.free_slot')}`)))
}
/** `day`: the day stands with the time, because no heading says it. `swap`: the order can be changed by dragging. */
function entry(p, { day = false, swap = false } = {}) {
  const look = lookOf(p), names = p.channels.map((id) => channelOf(id)?.name).filter(Boolean)
  const open = (e) => openPost(e.currentTarget, p.id)
  const near = p.date && (relDay(p.date) ?? say_(p.date, { month: 'short', day: 'numeric' }))
  const el = h('div', { class: `entry ${look}${swap && !p.due ? ' lift' : ''}`, 'data-entry': p.id, 'data-id': `post-${p.id}` },
    h('div', { class: 'when' }, p.date && day && h('span', { class: 'hint' }, near), p.date && h('span', {}, timeText(p.time)), (look !== 'scheduled' || !day) && badge(look)),
    h('div', { class: 'slab' },
      h('div', { class: 'top', role: 'button', tabindex: '0', 'data-post': p.id, 'aria-label': `${names.join(', ')} ${p.text.trim().slice(0, 80) || t('post.empty_text')}`, onclick: open, onkeydown: (e) => { if (e.key === 'Enter') open(e) } },
        h('div', {}, h('div', { class: 'owner' }, p.channels.length ? channelIcons(p.channels, 30) : svg('file', 18), h('span', { class: names.length ? 'cut' : 'hint' }, names.join(', ') || t('sched.no_channel'))),
          wordsOn(p, 'three words'), p.tags.length > 0 && h('div', { class: 'tags' }, p.tags.map(tagPill))),
        pictureOn(p)),
      h('div', { class: 'foot' },
        h('span', { class: 'hint made-at' }, p.repeat ? [svg('repeat', 13), repeatMark(p)] : t('when.made', { when: relDay(p.created_date) ?? dayText(p.created_date) })), h('span', { class: 'gap' }),
        btn(t('post.copy'), (e) => copyPost(e.currentTarget, p), 'small', { icon: 'copy' }),
        p.status === 'draft' ? nextStep(p, { cls: 'small' })
          : p.status === 'scheduled' && btn(t('post.posted'), () => markPosted(p), `small${look === 'due' ? ' accent' : ''}`, { icon: 'check' }),
        icoBtn('edit', t('common.edit'), () => openCompose({ id: p.id }), { class: 'small', size: 15 }),
        icoBtn('dots', t('common.more'), (e) => postMenu(e.currentTarget, p), { class: 'small', size: 15 }))),
    h('button', { type: 'button', class: 'icon', 'aria-label': p.notes_n ? t('post.notes_n', { n: p.notes_n }) : t('post.notes'), title: t('post.notes'), onclick: (e) => openNotes(e.currentTarget, p.id) }, svg('note'), p.notes_n > 0 && h('span', { class: 'dot-n' }, comma(p.notes_n))))
  if (swap && !p.due) draggable(el, {
    over(x, y) {
      const at = under(x, y, '[data-entry], [data-free]')
      return at && at !== el && (at.dataset.free || at.classList.contains('lift')) && at.closest('.lines') ? at : null
    },
    async drop(at) {
      if (!(await steady(p))) return
      if (at.dataset.free) return movePost(p, ...at.dataset.free.split(' '))
      const r = await run(() => call('post.swap', { id: p.id, with: +at.dataset.entry }))
      if (r) sayUndo(t('sched.swapped'), r.undo)
    },
  })
  return el
}
/** One channel by itself: how the week is going, its times, and what can be done with it. */
function channelHead(c) {
  const short = c.goal > 0 && c.goal > c.per_week
  return h('div', { class: 'solo', 'data-fit': true },
    serviceIcon(c.service, 32), h('div', { class: 'one-name' }, h('b', { class: 'cut' }, c.name), h('span', { class: 'hint cut' }, serviceName(c.service))),
    c.paused && h('span', { class: 'badge due', title: t('channel.paused_mark') }, svg('pause', 12), t('side.paused')),
    c.goal > 0 && h('div', { class: 'one-goal', title: goalLine(c) }, h('span', { class: 'num' }, t('side.goal', { done: c.week.posted, goal: c.goal })), goalBar(c), h('span', { class: 'hint s2' }, goalLine(c))),
    h('span', { class: 'gap' }),
    short && btn(t('channel.fit', { n: c.goal - c.per_week }), async () => { const r = await run(() => call('channel.fit', { id: c.id })); if (r) say(t('common.saved')) }, 'small s3', { icon: 'plus', title: t('channel.fit_desc') }),
    btn(t('channel.times'), () => editChannel(c.id), 'small s1', { icon: 'clock', id: 'times', title: t('channel.times') }),
    icoBtn('dots', t('common.actions', { name: c.name }), (e) => channelMenu(e.currentTarget, c), { class: 'small', size: 16 }))
}

// ---------- board ----------
const Hidden = { far: false, old: false }
function drawBoard(root) {
  const by = U.group, posts = S.posts.filter(matches)
  const far = addDays(S.today, 30), old = addDays(S.today, -30)
  const isFar = (p) => p.status === 'scheduled' && p.date > far, isOld = (p) => p.status === 'posted' && p.date < old
  const hidden = { far: Hidden.far ? 0 : posts.filter(isFar).length, old: Hidden.old ? 0 : posts.filter(isOld).length }
  const shown = posts.filter((p) => (Hidden.far || !isFar(p)) && (Hidden.old || !isOld(p)))
  const reveal = (which) => hidden[which] > 0 && h('div', { class: 'more-line' }, h('span', { class: 'hint' }, t(`sched.hidden_${which}`)), btn(t('sched.hidden', { n: hidden[which] }), () => { Hidden[which] = true; draw() }, 'small', { id: `show-${which}` }))
  const newest = (list) => [...list.filter((p) => p.status !== 'posted').sort(early), ...list.filter((p) => p.status === 'posted').sort((a, b) => b.at - a.at)]
  const col = (key, name, list, extra) => h('section', { class: 'col post-col', 'data-col': key, 'data-id': key, 'aria-label': typeof name === 'string' ? name : null },
    h('header', {}, name, h('span', { class: 'count' }, comma(list.length))),
    h('div', { class: 'list' }, newest(list).map((p) => boardCard(p, by, key)), extra))
  const cols = by === 'look' ? [['draft', 'draft'], ['scheduled', 'scheduled', reveal('far')], ['due', 'due'], ['posted', 'posted', reveal('old')]].map(([look, key, extra]) => col(look, key === 'posted' ? t('sched.posted') : t(`look.${key}`), shown.filter((p) => stateOf(p) === look), extra))
    : by === 'tag' ? [...S.tags.filter((x) => !U.filter.tags.length || U.filter.tags.includes(x.id)).map((x) => col(`tag-${x.id}`, tagPill(x.id), shown.filter((p) => p.tags.includes(x.id)))), col('tag-0', t('filter.untagged'), shown.filter((p) => !p.tags.length))]
      : [...S.channels.filter((c) => !U.filter.channels.length || U.filter.channels.includes(c.id)).map((c) => col(`channel-${c.id}`, [serviceIcon(c.service, 22), h('span', { class: 'cut' }, c.name)], shown.filter((p) => p.channels.includes(c.id)))), col('channel-0', t('sched.no_channel'), shown.filter((p) => !p.channels.length))]
  const names = { look: 'by_look', tag: 'by_tag', channel: 'by_channel' }
  root.append(
    h('div', { class: 'tools', 'data-fit': true },
      btn(t('sched.group_by', { by: t(`sched.${names[by]}`) }), (e) => menu(e.currentTarget, Object.entries(names).map(([key, name]) => ({ label: t(`sched.${name}`), icon: { look: 'clock', tag: 'tag', channel: 'grid' }[key], on: key === by, act: () => show({ group: key }) }))), 'quiet s3', { icon: 'grid', after: 'down', id: 'group' }),
      by !== 'look' && (hidden.far + hidden.old > 0) && btn(t('sched.hidden', { n: hidden.far + hidden.old }), () => { Hidden.far = Hidden.old = true; draw() }, 'small', { title: `${t('sched.hidden_far')}. ${t('sched.hidden_old')}` }),
      h('span', { class: 'gap' }), filterButton(), zoneButton(), moreButton()),
    h('div', { class: 'body' }, posts.length || !filterCount() ? h('div', { class: 'board' }, cols) : h('div', { class: 'lines' }, noMatch())))
}
const stateOf = (p) => p.status === 'scheduled' && p.due ? 'due' : p.status
function boardCard(p, by, col) {
  const el = bigCard(p, { when: true, lift: false, col: `${col}-` })
  if (by !== 'look' || p.status === 'posted') return el
  draggable(el, {
    over(x, y) { const col = under(x, y, '[data-col]'); return col && col.dataset.col !== 'due' && col.dataset.col !== stateOf(p) && !(col.dataset.col === 'scheduled' && p.due) ? col : null },
    async drop(col) {
      if (!(await steady(p))) return
      const to = col.dataset.col
      if (to === 'posted') markPosted(p)
      else if (to === 'draft') returnToDraft(p)
      else putOnSchedule(p)
    },
  })
  return el
}

// ---------- one post ----------
/** What a draft waits for: a day, another day when its own has passed, or its place on the schedule. */
function nextStep(p, { cls, id, before = () => {} }) {
  if (p.date && !p.overdue) return btn(t('compose.schedule'), () => { before(); putOnSchedule(p) }, cls, { icon: 'calendar', id })
  return btn(t(p.date ? 'post.reschedule' : 'post.set_date'), (e) => { const at = e.currentTarget; before(); pickDay(besides(at, p), p) }, cls, { icon: 'calendar', id })
}
async function putOnSchedule(p) {
  if (!p.date || p.overdue || p.problem || !p.channels.length) return openCompose({ id: p.id })
  scheduleBy(p, { how: 'at', date: p.date, time: p.time })
}
async function scheduleBy(p, how) {
  const r = await run(() => call('post.schedule', { id: p.id, ...how }))
  if (r) sayUndo(r.posts?.length === 1 ? t('post.scheduled', { when: whenLong(r.posts[0].date, r.posts[0].time) }) : t('post.scheduled_n', { n: r.posts?.length ?? 0 }), r.undo)
}
async function returnToDraft(p) {
  const r = await run(() => call('post.draft', { id: p.id }))
  if (r) sayUndo([t('post.to_draft_done'), p.repeat && t('post.to_draft_repeat')].filter(Boolean).join('. '), r.undo)
}
const marking = new Set()
async function markPosted(p) {
  if (marking.has(p.id)) return
  marking.add(p.id)
  const r = await run(() => call('post.posted', { id: p.id }))
  marking.delete(p.id)
  if (r) sayUndo(r.next ? t('post.posted_next', { when: whenText(r.next.date, r.next.time) }) : t(r.ended ? 'post.repeat_ended' : 'post.posted_done'), r.undo)
}
/** Where a box about `p` opens when the button it was asked from is gone. */
const besides = (anchor, p) => anchor.isConnected ? anchor : document.querySelector(`[data-post="${p.id}"]`) ?? { x: innerWidth / 2 - 160, y: 120 }
const pickDay = (anchor, p) => pickWhen(anchor, { date: p.date, time: p.time, channels: p.channels, ok: (date, time) => movePost(p, date, time) })
async function removePosts(cards) {
  const body = [t('post.delete_body'), cards.some((p) => p.repeat) && t('post.delete_repeat')].filter(Boolean).join(' ')
  if (!(await confirmAsk(t('post.delete_title', { n: cards.length }), body, t('common.delete'), true))) return
  const r = await run(() => call('post.delete', { ids: cards.map((p) => p.id) }))
  if (r) say(t('common.deleted'))
}
function postMenu(anchor, p) {
  const step = (method, text) => async () => { const r = await run(() => call(method, { id: p.id })); if (r) sayUndo(text(r), r.undo) }
  const moved = (r) => r.post?.date ? t('sched.moved', { when: whenLong(r.post.date, r.post.time) }) : t('common.saved')
  const timed = p.channels.length > 0 && p.channels.every((id) => channelOf(id)?.per_week > 0)
  const draft = p.status === 'draft', scheduled = p.status === 'scheduled'
  menu(anchor, [
    { label: t('common.edit'), icon: 'edit', act: () => openCompose({ id: p.id }) },
    { label: t('post.duplicate'), icon: 'copy', act: async () => { const r = await run(() => call('post.duplicate', { id: p.id })); if (r) say(t('post.duplicated')) } },
    { label: t('post.notes'), icon: 'note', act: () => openNotes(besides(anchor, p), p.id) },
    '-',
    draft && { label: t('compose.schedule'), icon: 'calendar', act: () => putOnSchedule(p) },
    p.status !== 'posted' && { label: t(p.date && (p.overdue || p.due) ? 'post.reschedule' : 'post.set_date'), icon: 'clock', act: () => pickDay(besides(anchor, p), p) },
    timed && (draft || scheduled) && { label: t('post.next'), icon: 'next', off: draft && p.problem, act: draft ? () => scheduleBy(p, { how: 'next' }) : step('post.next', moved) },
    timed && scheduled && !p.due && { label: t('post.top'), icon: 'top', act: step('post.top', moved) },
    draft && p.date && { label: t('post.no_date'), icon: 'tray', act: () => movePost(p, null, null) },
    scheduled && { label: t('post.to_draft'), icon: 'draft', act: () => returnToDraft(p) },
    p.status !== 'posted' && { label: t(p.repeat ? 'post.repeat_edit' : 'post.repeat'), icon: 'repeat', act: () => openRepeat(p.id) },
    p.repeat && { label: t('post.repeat_stop'), icon: 'stop', act: () => stopRepeat(p) },
    p.status !== 'posted' && { label: t('post.posted'), icon: 'check', act: () => markPosted(p) },
    p.status === 'posted' && { label: t('post.posted_at'), icon: 'clock', act: () => fixPostedAt(p) },
    p.status === 'posted' && { label: t('post.unpost'), icon: 'undo', act: step('post.unpost', () => t('post.unposted')) },
    '-',
    { label: t('common.delete'), icon: 'trash', danger: true, act: () => removePosts([p]) },
  ].filter(Boolean), { inside: !!Near.box && Near.box.el.contains(anchor) })
}
async function stopRepeat(p) {
  if (!(await confirmAsk(t('repeat.stop_title'), t('repeat.stop_body'), t('repeat.stop'), true))) return
  const r = await run(() => call('post.repeat_stop', { id: p.id }))
  if (r) say(t('repeat.stopped'))
}
function fixPostedAt(p) {
  let { date, time } = p, why = null
  const late = () => date > S.today || (date === S.today && time > clock())
  const save = async (box) => {
    if (late()) { why = t('error.future'); return box.redraw() }
    try { await call('post.posted_at', { id: p.id, date, time }) } catch (e) { why = errorText(e); return box.redraw() }
    box.close(true)
    await load()
    say(t('common.saved'))
  }
  dialog((box) => ({
    head: [h('h2', {}, t('post.posted_at')), h('span', { class: 'gap' }), closeX(box)],
    body: [h('div', { class: 'two-fields' },
      labelled(t('csv.date'), h('input', { class: 'field', type: 'date', value: date, max: S.today, onchange: (e) => { date = e.target.value || date } })),
      labelled(t('csv.time'), h('input', { class: 'field', type: 'time', value: time, onchange: (e) => { time = e.target.value || time } }))),
      why && h('p', { class: 'why', role: 'alert' }, why)],
    foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => box.close()), btn(t('common.save'), () => save(box), 'accent')],
  }), { width: 400, label: t('post.posted_at') })
}

// ---------- copying ----------
async function copyWords(text, done = t('post.copied')) {
  let ok = false
  try { await navigator.clipboard.writeText(text); ok = true } catch {
    const el = h('textarea', { class: 'sr', value: text })
    const back = document.activeElement
    document.body.append(el)
    el.select()
    ok = document.execCommand('copy')
    el.remove()
    back?.focus?.({ preventScroll: true })
  }
  ok ? say(done) : say(t('error.failed'), { error: true })
}
async function copyPost(anchor, p) {
  try {
    const { post: full } = await call('post.get', { id: p.id })
    const words = (v) => v.parts.join('\n\n')
    if (new Set(full.variants.map(words)).size < 2) return copyWords(words(full.variants[0]))
    menu(anchor, full.variants.map((v) => ({ label: channelOf(v.channel)?.name ?? t('sched.no_channel'), dot: channelIcon(v.channel, 18), act: () => copyWords(words(v)) })))
  } catch (e) { sayError(e) }
}

// ---------- saved views ----------
const viewData = () => ({ sched: U.sched, span: U.span, list_tab: U.list_tab, group: U.group, filter: U.filter })
function askName({ title, label, value = '', ph, ok }) {
  let name = value, why = null
  const save = async (box) => {
    if (!name.trim()) { why = t('error.need_name'); return box.redraw() }
    try { await ok(name.trim()); box.close(true) } catch (e) { why = errorText(e); box.redraw() }
  }
  dialog((box) => ({
    head: [h('h2', {}, title), h('span', { class: 'gap' }), closeX(box)],
    body: labelled(label, h('input', { class: 'field', id: 'name-field', 'data-focus': true, value: name, placeholder: ph, maxlength: 60, oninput: (e) => { name = e.target.value }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); save(box) } } }), why),
    foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => box.close()), btn(t('common.save'), () => save(box), 'accent', { id: 'name-save' })],
  }), { width: 420, label: title })
}
function saveView() {
  if (S.views.length >= 25) return say(t('view.full'), { error: true })
  askName({ title: t('view.save'), label: t('view.name'), ph: t('view.name_ph'), ok: async (name) => { await call('view.save', { name, data: viewData() }); await load(); say(t('view.saved')) } })
}
function viewMenu(anchor, v) {
  menu(anchor, [
    { label: t('common.rename'), icon: 'edit', act: () => askName({ title: t('common.rename'), label: t('view.name'), value: v.name, ok: async (name) => { sameName(S.views.find((x) => x.id === v.id), v); await call('view.save', { id: v.id, name }); await load() } }) },
    U.area === 'schedule' && { label: t('view.update'), icon: 'refresh', act: async () => { if (await run(() => call('view.save', { id: v.id, name: v.name, data: viewData() }))) say(t('view.updated')) } },
    '-',
    { label: t('common.delete'), icon: 'trash', danger: true, act: async () => { if (await confirmAsk(t('view.delete_title', { name: v.name }), t('view.delete_body'), t('common.delete'), true)) run(() => call('view.delete', { id: v.id })) } },
  ].filter(Boolean))
}
