// The panel at the side: one thing to change, the aisles, things to pick from, or the text to copy by hand.
let P = null
/** `edited`: whether closing would lose something. `renew`: draws what depends on the saved state. `leave`: runs before it closes. */
function openPanel({ title, body, foot, submit, first, ...rest }) {
  P = { back: spot(document.activeElement), ...rest }
  const mine = P
  byId('app').inert = true
  put('panel', h('div', { class: 'scrim', onclick: closePanel }), h('div', { class: 'sheet', role: 'dialog', 'aria-modal': 'true', 'aria-label': title },
    h('header', {}, h('h2', {}, title), icoBtn('x', t('panel.close'), closePanel, { id: 'close' })),
    h('form', { novalidate: true, onsubmit: (e) => { e.preventDefault(); submit?.() } }, body, foot && h('footer', {}, foot))))
  const at = byId('panel').querySelector(first) ?? byId('close')
  at.focus()
  at.select?.()
  return mine
}
async function closePanel() {
  if (!P || P.asking) return
  const mine = P
  if (P.edited?.()) {
    P.asking = true
    const go = await confirmAsk(t('panel.leave_title'), t('panel.leave_body'), t('panel.leave'), true)
    if (P !== mine) return
    P.asking = false
    if (!go) return
  }
  shutPanel()
}
function shutPanel() {
  if (!P) return
  const { back, leave } = P
  leave?.()
  P = null
  byId('app').inert = false
  put('panel')
  const at = back && document.querySelector(back)
  ;(at || byId('pick-open') || box).focus({ preventScroll: true })
}
function once(work) {
  let busy = false
  return async (...args) => {
    if (busy) return
    busy = true
    try { await work(...args) } catch (e) { sayError(e) } finally { busy = false }
  }
}
const setBad = (control, slot, key, vars) => {
  slot.textContent = key ? t(key, vars) : ''
  slot.hidden = !key
  key ? control.setAttribute('aria-invalid', 'true') : control.removeAttribute('aria-invalid')
}

// ---------- one thing ----------
const FIELDS = ['name', 'qty', 'note', 'mark', 'aisle']
const openItem = once(async (id) => {
  let got
  try { got = await call('item', { id }) } catch (e) { sayError(e); return load() }
  if (P) return
  /** `base`: the thing as the fields were filled from it. `seen`: the last change of it that was looked at. */
  let base = got.item, seen = base.rev, dead = false
  const F = {
    name: h('input', { type: 'text', id: 'f-name', maxlength: '40', autocomplete: 'off' }),
    qty: h('input', { type: 'text', id: 'f-qty', maxlength: '60', autocomplete: 'off' }),
    note: h('input', { type: 'text', id: 'f-note', maxlength: '60', autocomplete: 'off', placeholder: t('panel.note_hint') }),
    mark: select('', markOpts(), () => {}, { id: 'f-mark' }),
    aisle: h('select', { id: 'f-aisle' }),
  }
  const bad = {}, notice = h('div', { class: 'notice', role: 'alert', hidden: true })
  const fill = () => {
    for (const k of FIELDS) if (k !== 'aisle') F[k].value = base[k]
    fillAisles(F.aisle, base.aisle)
  }
  const field = (k, hint) => {
    bad[k] = h('span', { class: 'bad', role: 'alert', hidden: true })
    F[k].addEventListener('input', () => setBad(F[k], bad[k]))
    return h('div', { class: 'field' }, h('label', { class: 'label', for: 'f-' + k }, t('panel.' + k)), F[k], bad[k], hint && h('span', { class: 'hint' }, hint))
  }
  const mine = () => Object.fromEntries(FIELDS.filter((k) => F[k].value !== base[k]).map((k) => [k, F[k].value]))
  const tellNow = (...parts) => { notice.replaceChildren(...parts); notice.hidden = !parts.length }
  /** The thing itself is gone. What was typed stays to be read. */
  const over = (key) => {
    dead = true
    tellNow(h('p', {}, t(key)))
    byId('keep').disabled = byId('drop').disabled = true
  }
  const showChanged = (item) => {
    const now = [what(item), item.note, item.mark && t('mark.' + item.mark), aisleName(item.aisle)].filter(Boolean).join(' · ')
    tellNow(h('p', {}, h('b', {}, t('panel.changed'))), h('p', {}, t('panel.changed_to', { now })), h('div', { class: 'bar' },
      btn(t('panel.keep_mine'), () => save({ force: true }), 'small', { id: 'keep-mine' }),
      btn(t('panel.take_theirs'), () => { base = item; seen = item.rev; fill(); tellNow(); F.name.focus() }, 'small', { id: 'take-theirs' })))
  }
  /** What changed elsewhere goes into the fields the person has not touched. Where both changed the same one, the person decides. */
  const follow = () => {
    if (dead) return
    const now = S.to_buy.find((x) => x.id === id), edits = mine()
    if (!now) return over(S.bought.some((x) => x.id === id) ? 'error.bought' : 'error.gone')
    fillAisles(F.aisle, F.aisle.value)
    if (now.rev === seen) return
    seen = now.rev
    const clash = !notice.hidden || Object.keys(edits).some((k) => now[k] !== base[k] && now[k] !== edits[k])
    for (const k of FIELDS) if (!(k in edits)) F[k].value = now[k]
    // The old `rev` stays while the person has not decided, so that saving asks again.
    base = { ...now, rev: clash ? base.rev : now.rev }
    if (clash) showChanged(now)
  }
  const save = once(async (how = {}) => {
    const change = mine()
    if (dead || !Object.keys(change).length) return shutPanel()
    const send = (more) => call('edit', { id, rev: base.rev, ...change, ...how, ...more })
    let r = await send()
    if (P !== panel) return
    if (r.same) {
      const { name, after } = r.same
      if (!await confirmAsk(t('panel.merge_title', { name }), after ? t('panel.merge_body', { after }) : t('panel.merge_body_plain'), t('panel.merge')) || P !== panel) return
      r = await send({ merge: true })
      if (P !== panel || r.same) return
    }
    if (r.bad) {
      for (const k of FIELDS) setBad(F[k], bad[k], r.bad[k])
      return FIELDS.map((k) => r.bad[k] && F[k]).find(Boolean)?.focus()
    }
    if (r.gone || r.bought) { over(r.gone ? 'error.gone' : 'error.bought'); return load() }
    if (r.changed) { showChanged(r.changed); byId('keep-mine').focus(); return load() }
    U.moved.delete(id)
    shutPanel()
    sayDone([t('said.saved')], r.undo)
    await load()
  })
  const drop = once(async () => {
    const r = await call('remove', { ids: [id] })
    U.focus = neighbor(byId('list').querySelector(`[data-id="${id}"]`), '.done')
    shutPanel()
    if (r.n) sayDone([t('said.removed', { name: r.name })], r.undo)
    await load()
  })
  fill()
  const days = got.days ?? []
  const panel = openPanel({
    title: t('panel.item'), first: '#f-name', submit: () => save(),
    edited: () => !dead && Object.keys(mine()).length > 0,
    renew: follow,
    body: [notice, base.dish && h('p', { class: 'hint' }, t('panel.for_dish', { dish: base.dish })),
      field('name'), field('qty', t('panel.qty_hint')), field('note'),
      h('div', { class: 'two' }, field('mark'), field('aisle')),
      days.length > 0 && h('div', { class: 'days' }, h('p', {}, t('panel.days', { days: days.map(dayText).join(/^(ja|zh)/.test(lang) ? '、' : ', ') })), got.gap != null && h('p', {}, t('panel.gap', { n: got.gap })))],
    foot: [btn(t('panel.remove'), drop, 'quiet danger', { id: 'drop' }), h('span', { class: 'gap' }), btn(t('panel.cancel'), closePanel, 'quiet', { id: 'cancel' }), h('button', { class: 'btn accent', type: 'submit', id: 'keep' }, t('panel.save'))],
  })
})

// ---------- the aisles ----------
/** Orders go one after another, and what is read in between is not drawn: it would move the rows back for a moment. */
let ordering = 0
async function orderAisles(ids) {
  S.aisles = ids.map((id) => S.aisles.find((a) => a.id === id))
  redraw(drawList)
  P?.renew?.()
  ordering++
  try { await inLine(() => call('aisles.order', { ids })) } catch (e) { sayError(e) }
  if (!--ordering) await load()
}
function openAisles() {
  const rows = new Map(), list = h('ul', { class: 'aisles' })
  const fresh = h('input', { type: 'text', id: 'aisle-new', maxlength: '20', autocomplete: 'off', placeholder: t('aisles.new_hint') })
  const freshBad = h('span', { class: 'bad', role: 'alert', hidden: true })
  const made = h('div', { class: 'made', role: 'status', hidden: true })
  let last = null, drag = null

  const ids = () => S.aisles.map((a) => a.id)
  const moveTo = (id, to) => {
    const all = ids().filter((x) => x !== id)
    all.splice(Math.max(0, Math.min(to, all.length - 1)), 0, id)
    if (all.join() !== ids().join()) orderAisles(all)
  }
  const move = (id, by) => moveTo(id, ids().indexOf(id) + by)

  function makeAisle(id) {
    const now = () => S.aisles.find((a) => a.id === id)
    if (id === 'other') {
      const name = h('span', { class: 'what' })
      return { el: h('li', { class: 'fixed', 'data-id': id }, name, h('span', { class: 'hint' }, t('aisles.fixed'))), show: (a) => { name.textContent = a.name } }
    }
    const input = h('input', { type: 'text', class: 'rename', maxlength: '20', autocomplete: 'off' }), bad = h('span', { class: 'bad', role: 'alert', hidden: true })
    const act = (cls, icon, onclick) => h('button', { class: cls + ' icon', type: 'button', onclick }, svg(icon))
    const grip = act('grip', 'grip'), up = act('up', 'up', () => move(id, -1)), down = act('down', 'down', () => move(id, 1)), del = act('delete', 'trash', () => remove(id))
    /** `base`: the name the field was filled with. `clash`: it got another name elsewhere while the person was typing. */
    let sent = null, base = null, clash = false
    const fill = (name) => { input.value = base = name; clash = false; setBad(input, bad) }
    const commit = async (decided = false) => {
      const name = input.value.trim()
      if (!now()) return
      if (name === now().name) return fill(name)
      if (name === sent || (clash && !decided)) return
      sent = name
      try {
        const { changed } = await call('aisles.rename', { id, name, was: now().name })
        if (!changed) fill(name)
        await load()
      } catch (e) {
        const key = /error\.\w+/.exec(e.message)?.[0]
        key ? setBad(input, bad, key) : sayError(e)
      }
      sent = null
    }
    input.addEventListener('blur', () => commit())
    input.addEventListener('input', () => { if (!clash) setBad(input, bad) })
    input.addEventListener('keydown', (e) => {
      if (e.isComposing || e.keyCode === 229) return
      if (e.key === 'Enter') { e.preventDefault(); commit(true) }
      if (e.key === 'Escape' && input.value !== now()?.name) { e.stopPropagation(); fill(now()?.name ?? '') }
    })
    grip.addEventListener('keydown', (e) => {
      const by = { ArrowUp: -1, ArrowDown: 1 }[e.key]
      if (by) { e.preventDefault(); move(id, by) }
    })
    grip.addEventListener('pointerdown', (e) => startDrag(e, id))
    return {
      el: h('li', { 'data-id': id }, grip, h('span', { class: 'cell' }, input, bad), up, down, del), commit,
      show(a, i, n) {
        if (input.value === (base ?? '') || input.value.trim() === a.name) fill(a.name)
        else if (a.name !== base) {
          [base, clash] = [a.name, true]
          setBad(input, bad, 'aisles.renamed', { name: a.name })
        }
        for (const [el, key] of [[input, 'name_of'], [grip, 'drag'], [up, 'up'], [down, 'down'], [del, 'delete']]) el.setAttribute('aria-label', t('aisles.' + key, { name: a.name }))
        up.disabled = i === 0
        down.disabled = i === n - 2
      },
    }
  }
  function renew() {
    if (drag) return
    for (const a of S.aisles) if (!rows.has(a.id)) rows.set(a.id, makeAisle(a.id))
    for (const id of rows.keys()) if (!S.aisles.some((a) => a.id === id)) rows.delete(id)
    const at = document.activeElement, els = S.aisles.map((a) => rows.get(a.id).el)
    if (els.length !== list.children.length || els.some((el, i) => list.children[i] !== el)) list.replaceChildren(...els)
    S.aisles.forEach((a, i) => rows.get(a.id).show(a, i, S.aisles.length))
    // A button at the end of its way is turned off, and would lose the focus with it.
    if (list.contains(at) && (at !== document.activeElement || at.disabled)) (at.disabled ? at.parentNode.querySelector(at.classList.contains('up') ? '.down' : '.up') : at).focus()
    drawMade()
  }
  function drawMade() {
    made.hidden = !last || !S.aisles.some((a) => a.id === last.id)
    if (made.hidden) return
    made.replaceChildren(...[h('p', {}, t('aisles.added', { name: last.name })),
      ...(U.finding ? [h('span', { class: 'hint working' }, spin(), t('list.finding')), btn(t('write.stop'), stopFinding, 'small', { id: 'aisle-find-stop' })]
        : S.loose > 0 ? [btn(t('aisles.find'), () => findAisles(last.id), 'small', { id: 'aisle-find' }), h('p', { class: 'hint' }, t('list.sent_to_ai'))] : [])])
  }
  const remove = once(async (id) => {
    if (!ids().includes(id)) return
    const a = S.aisles.find((x) => x.id === id), n = S.to_buy.filter((x) => x.aisle === id).length
    if (!await confirmAsk(t('aisles.delete_title', { name: a.name }), t('aisles.delete_body', { n }), t('aisles.delete_ok'), true)) return
    const next = ids()[ids().indexOf(id) + 1]
    await run(async () => {
      const r = await call('aisles.delete', { id })
      say(t('aisles.deleted', { name: r.name }))
    })
    ;(rows.get(next)?.el.querySelector('.delete') ?? fresh).focus()
  })
  const add = once(async () => {
    try {
      last = await call('aisles.add', { name: fresh.value })
      fresh.value = ''
      setBad(fresh, freshBad)
      await load()
      made.scrollIntoView({ block: 'nearest' })
      ;(byId('aisle-find') ?? fresh).focus()
    } catch (e) {
      const key = /error\.\w+/.exec(e.message)?.[0]
      if (!key) throw e
      setBad(fresh, freshBad, key)
      fresh.focus()
    }
  })
  const reset = async () => {
    if (!await confirmAsk(t('aisles.reset_title'), t('aisles.reset_body'), t('aisles.reset'), true)) return
    await run(async () => { await call('aisles.reset'); say(t('aisles.reset_done')) })
  }

  /** The held row follows the pointer and the others make room. The order changes when it is let go. */
  function startDrag(e, id) {
    if (e.button || drag) return
    e.preventDefault()
    const el = rows.get(id).el, scroller = list.closest('form')
    const others = [...list.children].filter((x) => !x.classList.contains('fixed')), from = others.indexOf(el), tall = others.map((x) => x.offsetTop)
    const top = scroller.scrollTop
    drag = { y: e.clientY, now: e.clientY, to: from }
    el.classList.add('held')
    const place = () => {
      const by = drag.now - drag.y + scroller.scrollTop - top
      el.style.transform = `translateY(${by}px)`
      const mid = tall[from] + by + el.offsetHeight / 2
      drag.to = others.reduce((n, x, i) => i !== from && mid > tall[i] + x.offsetHeight / 2 ? n + 1 : n, 0)
      others.forEach((x, i) => { if (x !== el) x.style.transform = i > from && i <= drag.to ? `translateY(${-el.offsetHeight}px)` : i < from && i >= drag.to ? `translateY(${el.offsetHeight}px)` : '' })
    }
    const slide = () => {
      if (!drag) return
      const r = scroller.getBoundingClientRect(), edge = 48
      const by = drag.now < r.top + edge ? -8 : drag.now > r.bottom - edge ? 8 : 0
      if (by) { scroller.scrollTop += by; place() }
      requestAnimationFrame(slide)
    }
    const moved = (m) => { if (m.pointerId === e.pointerId) { drag.now = m.clientY; place() } }
    const end = (m) => {
      if (m.pointerId !== e.pointerId) return
      for (const [k, f] of [['pointermove', moved], ['pointerup', end], ['pointercancel', end]]) removeEventListener(k, f)
      const { to } = drag
      drag = null
      el.classList.remove('held')
      for (const x of others) x.style.transform = ''
      m.type === 'pointerup' && to !== from ? moveTo(id, to) : renew()
    }
    e.currentTarget.setPointerCapture(e.pointerId)
    addEventListener('pointermove', moved)
    addEventListener('pointerup', end)
    addEventListener('pointercancel', end)
    requestAnimationFrame(slide)
  }

  fresh.addEventListener('input', () => setBad(fresh, freshBad))
  openPanel({
    title: t('aisles.title'), first: '#close', submit: add, renew, leave: () => { for (const r of rows.values()) r.commit?.() },
    body: [h('p', { class: 'hint' }, t('aisles.hint')), list,
      h('div', { class: 'field' }, h('label', { class: 'label', for: 'aisle-new' }, t('aisles.new')), h('div', { class: 'pair' }, fresh, h('button', { class: 'btn', type: 'submit', id: 'aisle-add' }, t('aisles.add'))), freshBad), made],
    foot: [btn(t('aisles.reset'), reset, 'quiet', { id: 'aisle-reset' })],
  })
  renew()
}

// ---------- things to pick from ----------
const openPick = once(async () => {
  let { groups } = await call('goods')
  if (P) return
  /** What went on the list from this panel, by name: only that is taken off again. */
  const taken = new Map(), busy = new Set()
  const find = h('input', { type: 'search', id: 'good-search', maxlength: '40', autocomplete: 'off', placeholder: t('pick.search'), 'aria-label': t('pick.search'), oninput: () => draw() })
  const list = h('div', { class: 'goods' })
  const plain = (s) => s.toLowerCase().normalize('NFKC').replace(/[^\p{L}\p{N}]/gu, '')
  const draw = () => {
    const q = plain(find.value), at = document.activeElement?.closest?.('.good')?.dataset.id
    const some = groups.map((g) => ({ ...g, items: g.items.filter((x) => !q || [x.name, ...x.words].some((w) => plain(w).includes(q))) })).filter((g) => g.items.length)
    list.replaceChildren(...(some.length ? some.map((g) => h('section', {}, h('h3', {}, aisleName(g.aisle)), h('div', { class: 'chips' }, g.items.map((x) =>
      h('button', { class: 'good', type: 'button', 'data-id': x.name, 'aria-pressed': String(x.in_list), onclick: () => press(x) }, h('span', { class: 'what' }, x.name), x.in_list && h('span', { class: 'in' }, svg('check', 12), t('pick.in_list'))))))) :
      [h('div', { class: 'empty' }, h('p', {}, t('pick.none')), find.value.trim() && btn(t('pick.as_written'), asWritten, '', { id: 'good-new' }))]))
    if (at && !document.activeElement?.closest('.good')) [...list.querySelectorAll('.good')].find((el) => el.dataset.id === at)?.focus({ preventScroll: true })
  }
  const again = async () => {
    const r = await call('goods')
    if (P !== panel) return
    groups = r.groups
    draw()
  }
  const press = async (x) => {
    if (busy.has(x.name)) return
    if (x.in_list && !taken.has(x.name)) return say(t('pick.there', { name: x.name }))
    busy.add(x.name)
    await run(async () => {
      if (x.in_list) {
        const { kept } = await call('undo', { batch: taken.get(x.name) })
        taken.delete(x.name)
        say(kept ? t('said.kept', { n: kept }) : t('pick.taken_back', { name: x.name }))
      } else {
        const r = await call('add.items', { items: [{ name: x.name }] })
        if (r.undo) taken.set(x.name, r.undo)
        mark(r)
      }
    })
    busy.delete(x.name)
  }
  const asWritten = once(async () => {
    const name = find.value.trim()
    const r = await call('add.items', { items: [{ name }] })
    find.value = ''
    find.focus()
    await showPut(r)
  })
  const panel = openPanel({ title: t('pick.title'), first: '#good-search', renew: () => again().catch(sayError), body: [find, list], submit: () => byId('good-new')?.click() })
  draw()
})

// ---------- the text to copy ----------
function openCopy(text) {
  openPanel({ title: t('list.copy_title'), first: '#copy-text', body: [h('p', {}, t('list.copy_by_hand')), h('textarea', { id: 'copy-text', readOnly: true, value: text, 'aria-label': t('list.copy_title') })] })
}
