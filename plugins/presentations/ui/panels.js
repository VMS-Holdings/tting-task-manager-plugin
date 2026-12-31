// What opens beside or over the slides: theme, layouts, background, pictures, charts, header and footer, asking the model, files.
// lucide (ISC)
Object.assign(ICONS, Object.fromEntries(Object.entries({
  star: ICONS.star, heart: '<path d="M12 20S4 15 4 9.500A4.500 4.500 0 0 1 12 7a4.500 4.500 0 0 1 8 2.500C20 15 12 20 12 20z"/>', bulb: ICONS.bulb, check: ICONS.check,
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>', calendar: '<rect x="4" y="5" width="16" height="16" rx="2"/><path d="M8 3v4M16 3v4M4 10h16"/>',
  people: '<circle cx="9" cy="8" r="4"/><path d="M2 21v-1a6 6 0 0 1 6-6h2a6 6 0 0 1 6 6v1M16 4.200a4 4 0 0 1 0 7.600M19 14.500a6 6 0 0 1 3 5.500v1"/>', person: '<circle cx="12" cy="8" r="4"/><path d="M5 21v-1a6 6 0 0 1 6-6h2a6 6 0 0 1 6 6v1"/>',
  money: '<rect x="2" y="6" width="20" height="12" rx="2"/><circle cx="12" cy="12" r="2.500"/><path d="M6 12h.010M18 12h.010"/>', chart: ICONS.chart, target: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="5"/><circle cx="12" cy="12" r="1"/>',
  flag: '<path d="M5 21V4s1-1 4-1 5 2 8 2 3-1 3-1v11s-1 1-3 1-5-2-8-2-4 1-4 1"/>', home: '<path d="m3 11 9-8 9 8M5 9.500V20h14V9.500M10 20v-6h4v6"/>', store: '<path d="M4 10v10h16V10M3 9l2-5h14l2 5a3 3 0 0 1-6 0 3 3 0 0 1-6 0 3 3 0 0 1-6 0zM10 20v-5h4v5"/>',
  book: '<path d="M12 7v13M12 7c-2-2-5-3-9-3v13c4 0 7 1 9 3 2-2 5-3 9-3V4c-4 0-7 1-9 3z"/>', phone: '<rect x="7" y="2" width="10" height="20" rx="2"/><path d="M11 18h2"/>', mail: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m3 7 9 6 9-6"/>', globe: ICONS.web,
  shield: '<path d="M12 3 4 6v6c0 5 4 8 8 9 4-1 8-4 8-9V6z"/>', tool: '<path d="M14.700 6.300a1 1 0 0 0 0 1.400l1.600 1.600a1 1 0 0 0 1.400 0l3.770-3.770a6 6 0 0 1-7.940 7.940l-6.910 6.910a2.120 2.120 0 0 1-3-3l6.910-6.910a6 6 0 0 1 7.940-7.940z"/>',
  leaf: '<path d="M11 20A7 7 0 0 1 9.800 6.100C15.500 5 17 4.500 19 2c1 2 2 4.200 2 8 0 5.500-4.800 10-10 10zM2 21c0-3 1.900-5.400 5.100-6 2.400-.5 4.900-2 5.900-3"/>', bolt: '<path d="M13 2 4 14h7l-1 8 9-12h-7z"/>', chat: '<path d="M21 15a2 2 0 0 1-2 2H8l-5 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>',
  gift: '<rect x="3" y="8" width="18" height="4" rx="1"/><path d="M5 12v9h14v-9M12 8v13M12 8c-1-3-5-6-6-3-.5 2 2 3 6 3zM12 8c1-3 5-6 6-3 .5 2-2 3-6 3z"/>',
}).map(([k, v]) => [`i_${k}`, v])))

const PANELS = (() => {
  /** `draw()` gives what is in it. Gives its close. */
  function pop(anchor, label, draw, { back, wide = false } = {}) {
    const node = h('div', { class: 'pop' + (wide ? ' wide' : ''), role: 'dialog', 'aria-label': label }, draw())
    const away = (e) => { if (!node.contains(e.target) && !e.target.closest?.('.menu') && !anchor.contains(e.target)) one.close() }
    const one = layer(node, anchor, () => { document.removeEventListener('pointerdown', away, true); back?.() })
    document.addEventListener('pointerdown', away, true)
    WRITE.placeBy(node, anchor.getBoundingClientRect())
    ;(node.querySelector('[autofocus]') ?? node.querySelector('textarea, input, [aria-pressed="true"], button'))?.focus({ preventScroll: true })
    return one.close
  }

  let A = null
  /** `draw()` gives what stands in the panel. It stays open while the slides are used. */
  function aside({ name, title, slide = 0, draw, foot, onclose }) {
    const from = document.activeElement, back = from && from !== document.body ? again(from.closest('.writing, .ribbon') ?? from) : () => null
    closeAside(true)
    WRITE.close()
    const inside = h('div', { class: 'in' })
    A = { name, slide, onclose, back, rev: DECK.view(slide)?.slide.rev, redraw: () => drawAround(() => inside.replaceChildren(...[draw()].flat(Infinity).filter((c) => c != null && c !== false))) }
    A.node = h('aside', { class: 'side beside', id: 'aside', 'aria-label': title, tabindex: -1 }, h('header', {}, h('h2', { class: 'line1' }, title), icoBtn('x', t('common.close'), () => closeAside())), inside, foot && h('footer', {}, foot()))
    document.querySelector('.work').append(A.node)
    A.redraw()
    ;(A.node.querySelector('.in [autofocus], .in [aria-pressed="true"]') ?? A.node.querySelector('.in button, .in input') ?? A.node).focus({ preventScroll: true })
    if (slide) requestAnimationFrame(() => { const l = DECK.leaf(slide)?.getBoundingClientRect(), s = byId('stage')?.getBoundingClientRect(); if (l && s && (l.top > s.bottom - 200 || l.bottom < s.top + 200)) DECK.go(slide) })
  }
  function closeAside(silent = false) {
    if (!A) return false
    const a = A
    A = null
    a.node.remove()
    a.onclose?.()
    if (!silent) a.back()?.focus?.({ preventScroll: true })
    return true
  }
  /** The slide was drawn anew: the panel shows what is true now, unless the person is in one of its fields. */
  function follow(id) {
    if (!A || A.slide !== id) return
    const v = DECK.view(id)
    if (!v) return closeAside(true)
    if (A.follow) return A.follow(v)
    if (A.rev === v.slide.rev) return
    A.rev = v.slide.rev
    if (!A.node.contains(document.activeElement) || !document.activeElement.matches('input:not([type="range"]), textarea')) A.redraw()
  }
  const group = (label, ...inside) => h('div', { class: 'group' }, h('span', { class: 'label' }, label), inside)

  function theme() {
    const now = DECK.info.theme
    let pick = now, more = START.themes.findIndex((x) => x.id === now) > 5
    aside({
      name: 'theme', title: t('deck.theme'), onclose: () => DECK.preview(null),
      draw: () => [h('div', { class: 'themes one' }, START.themes.slice(0, more ? 12 : 6).map((th) => themeCard(th, th.id === pick, () => { pick = th.id; DECK.preview(pick === now ? null : { theme: pick }); A.redraw() }))),
        !more && btn(t('common.more'), () => { more = true; A.redraw() }, 'quiet')],
      foot: () => [btn(t('common.cancel'), () => closeAside(), 'quiet'), btn(t('panels.use'), async () => {
        if (pick === now) return closeAside()
        if (await DECK.change('deck.set', { id: DECK.info.id, theme: pick })) { closeAside(); say(t('panels.theme_set', { name: t(`theme.${pick}`) }), { act: [t('common.undo'), () => DECK.undo('undo')] }) }
      }, 'accent', { id: 'theme-use' })],
    })
  }

  async function layout(id) {
    let rows = null
    const load = async () => { try { rows = (await call('slide.layouts', { deck: DECK.info.id, slide: id })).layouts } catch (e) { sayError(e) } }
    aside({ name: 'layout', title: t('deck.layout'), slide: id, draw: () => {
      const v = DECK.view(id), now = v?.slide.layout
      if (!rows) return h('p', { class: 'loading' }, spin())
      return h('div', { class: 'layouts' }, rows.map((x) => h('button', { type: 'button', class: 'choice', 'data-layout': x.id, 'aria-label': t(`layout.${x.id}`), 'aria-pressed': x.id === now, disabled: !x.ok, title: x.ok ? null : t(x.why), onclick: () => choose(x.id) },
        paperOf({ w: v.scene.w, h: v.scene.h, svg: x.svg }, { small: true }), h('span', { class: 'line2' }, t(`layout.${x.id}`)), !x.ok && h('span', { class: 'hint' }, t(x.why)))))
    } })
    const mine = A
    const choose = async (x) => { if (await DECK.change('slide.layout', { deck: DECK.info.id, slide: id, layout: x })) { await load(); if (A === mine) A.redraw() } }
    await load()
    if (A === mine) { A.redraw(); A.node.querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: 'nearest' }) }
  }

  function ground(id) {
    const set = (x) => DECK.setSlides([id], x)
    let choosing = false
    aside({ name: 'ground', title: t('deck.ground'), slide: id, draw: () => {
      const { ground: g, accent, valign } = DECK.view(id).slide, palette = DECK.palette()
      const color = (value, name, look) => h('button', { type: 'button', class: 'swatch', 'aria-pressed': g.color === value, 'aria-label': name, title: name, onclick: () => set({ ground: { ...g, color: value } }) }, h('span', { class: 'dot' + (look ? '' : ' plain'), style: look ? `background:${look}` : null }))
      const own = h('input', { type: 'color', value: /^#/.test(g.color) ? g.color : '#ffffff', 'aria-label': t('panels.own_color'), title: t('panels.own_color'), onchange: (e) => set({ ground: { ...DECK.view(id).slide.ground, color: e.target.value } }) })
      return [
        group(t('panels.color'), h('div', { class: 'swatches' }, color('', t('panels.of_theme')), [1, 2, 3, 4, 5].map((n) => color(String(n), t(`write.color_${n}`), palette[n])), own)),
        group(t('panels.ground_picture'), choosing ? picker({ slide: id, part: 'ground' }, async (pic) => { if (pic) { await set({ ground: { ...DECK.view(id).slide.ground, pic } }) } choosing = false; A?.redraw() })
          : h('div', { class: 'acts' }, btn([svg('image'), t(g.pic ? 'panels.replace' : 'deck.put_picture')], () => { choosing = true; A.redraw() }), g.pic > 0 && btn(t('panels.take_out'), () => set({ ground: { ...g, pic: 0 } }), 'quiet')),
        g.pic > 0 && !choosing && range(t('panels.dim'), g.dim, (dim) => set({ ground: { ...DECK.view(id).slide.ground, dim } }))),
        group(t('panels.accent'), segment(t('panels.accent'), ['none', 'left', 'right', 'top'].map((x) => [x, t(`panels.at.${x}`)]), accent.at, (at) => set({ accent: { ...DECK.view(id).slide.accent, at } }), { wide: true })),
        group(t('panels.valign'), segment(t('panels.valign'), ['top', 'middle', 'bottom'].map((x) => [x, t(`panels.at.${x}`)]), valign || null, (x) => set({ valign: x }), { wide: true })),
      ]
    } })
  }
  function range(label, value, done, unit = '%', [min, max] = [0, 100]) {
    const shown = h('span', { class: 'num hint' }, value + unit)
    return h('label', { class: 'range' }, h('span', {}, label), shown, h('input', { type: 'range', min, max, step: 5, value, 'aria-label': label, oninput: (e) => { shown.textContent = e.target.value + unit }, onchange: (e) => done(+e.target.value) }))
  }

  /** The place of a picture: `accent`, a picture block, or an item of a group. */
  function placeOf(slide, part) {
    const s = DECK.view(slide)?.slide, at = WRITE.where(part), b = s?.blocks.find((x) => x.id === at.id)
    const setBlock = (x) => DECK.change('slide.block', { slide, op: 'set', block: x, seen: DECK.view(slide).slide.rev })
    if (part === 'accent') return { now: s.accent, set: (x) => DECK.setSlides([slide], { accent: { ...DECK.view(slide).slide.accent, ...x } }), full: true }
    if (at.item != null) return b && { now: { pic: b.items[at.item]?.pic ?? 0 }, set: (x) => { const c = structuredClone(DECK.view(slide).slide.blocks.find((y) => y.id === at.id)); c.items[at.item].pic = x.pic; return setBlock(c) } }
    return b && { now: b, set: (x) => setBlock({ ...DECK.view(slide).slide.blocks.find((y) => y.id === at.id), ...x }), full: true, block: b.id }
  }
  const infos = new Map()
  const infoFor = (id) => { if (!infos.has(id)) infos.set(id, call('picture.info', { ids: [id] }).then((r) => r.pictures[id], (e) => { infos.delete(id); console.error(e) })); return infos.get(id) }
  /** Who made a found photo and under which license, over the photo while the pointer or the focus is on it. */
  async function credit(spot, id) {
    const info = await infoFor(id)
    if (!info?.license || !spot.isConnected || spot.querySelector('.credit')) return
    spot.append(h('span', { class: 'credit' }, info.author && h('span', { class: 'line1' }, info.author), h('span', {}, info.license)))
  }
  function picture(slide, part) {
    let choosing = !placeOf(slide, part)?.now.pic, info = null, infoOf = 0
    aside({ name: 'picture', title: t(part === 'accent' ? 'deck.part.accent' : 'deck.part.picture'), slide, draw: () => {
      const p = placeOf(slide, part)
      if (!p) { queueMicrotask(() => closeAside(true)); return null }
      const { now, set } = p
      if (now.pic && infoOf !== now.pic) { const id = infoOf = now.pic; info = null; infoFor(id).then((x) => { if (id !== infoOf) return; info = x; if (A?.slide === slide && A.name === 'picture') A.redraw() }) }
      if (!now.pic || choosing) return [
        now.pic > 0 && btn([svg('back'), t('common.back')], () => { choosing = false; A.redraw() }, 'quiet'),
        picker({ slide, part }, async (pic) => { choosing = false; if (pic) await set({ pic, ...(p.full ? { fit: 'cover', cx: 50, cy: 50, alt: '' } : {}) }); if (A) A.redraw() }),
        h('div', { class: 'group' }, btn([svg('trash'), t(part === 'accent' ? 'panels.no_place' : 'panels.delete_place')], async () => { closeAside(); if (part === 'accent') DECK.setSlides([slide], { accent: { ...DECK.view(slide).slide.accent, at: 'none' } }); else if (p.block) WRITE.removeBlock(slide, p.block) }, 'quiet', { disabled: part !== 'accent' && !p.block })),
      ]
      const img = h('img', { alt: now.alt ?? '', class: 'seen' })
      picUrl(now.pic, true).then((u) => { if (u) img.src = u })
      return [
        img,
        info?.author && h('p', { class: 'hint' }, t('panels.by', { author: info.author, license: info.license }), ' ', info.page && h('button', { type: 'button', class: 'link', onclick: () => openUrl(info.page) }, t('panels.page'))),
        h('div', { class: 'acts' }, btn([svg('refresh'), t('panels.replace')], () => { choosing = true; A.redraw() }), btn([svg('trash'), t('panels.take_out')], () => { choosing = true; set({ pic: 0 }) }, 'quiet')),
        p.block && group(t('panels.size'), range(t('panels.width'), now.width, (width) => set({ width }), '%', [25, 100])),
        p.block && group(t('write.align'), segment(t('write.align'), ['left', 'center', 'right'].map((a) => [a, svg({ left: 'alignl', center: 'alignc', right: 'alignr' }[a]), t(`write.align_${a}`)]), now.align || 'left', (align) => set({ align }), { wide: true })),
        p.full && group(t('panels.fit'), segment(t('panels.fit'), [['cover', t('panels.cover')], ['contain', t('panels.contain')]], now.fit, (fit) => set({ fit }), { wide: true }),
          now.fit === 'cover' && [range(t('panels.cx'), now.cx, (cx) => set({ cx })), range(t('panels.cy'), now.cy, (cy) => set({ cy }))]),
        p.full && h('label', { class: 'group' }, h('span', { class: 'label' }, t('panels.alt')), h('input', { class: 'field', value: now.alt, maxlength: START.limits.alt, placeholder: t('panels.alt_hint'), onchange: (e) => set({ alt: e.target.value.trim() }) })),
      ]
    } })
  }
  /** Where a new picture comes from. `done(id)` when there is one. */
  let way = 'own'
  function picker(target, done) {
    const v = DECK.view(target.slide), draws = target.part !== 'ground', box = h('div', { class: 'picker' })
    const work = async (button, run) => {
      if (button.disabled) return
      const was = [...button.childNodes]
      button.disabled = true
      button.replaceChildren(spin(), t('common.working'))
      try { await run() } catch (e) { why.textContent = errorText(e); why.hidden = false }
      button.disabled = false
      button.replaceChildren(...was)
    }
    const why = h('p', { class: 'bad', role: 'alert', hidden: true })
    const from = () => {
      why.hidden = true
      if (way === 'own') {
        const file = h('input', { type: 'file', accept: 'image/jpeg,image/png,image/webp,image/gif', hidden: true, 'aria-label': t('panels.own'), onchange: (e) => e.target.files[0] && work(b, async () => done(await sent(e.target.files[0]))) })
        const b = btn([svg('in'), t('panels.pick_file')], () => file.click(), 'accent')
        return [file, b, h('p', { class: 'hint' }, t('panels.own_hint'))]
      }
      if (way === 'url') {
        const field = h('input', { class: 'field', type: 'url', placeholder: 'https://', 'aria-label': t('panels.url'), onkeydown: (e) => { if (entered(e)) b.click() } })
        const b = btn(t('panels.fetch'), () => work(b, async () => { if (!/^https?:\/\/\S+$/i.test(field.value.trim())) { field.setAttribute('aria-invalid', 'true'); throw new Error('error.url_bad') } done((await call('picture.from_url', { url: field.value.trim() })).picture) }), 'accent')
        return [h('div', { class: 'line' }, field, b), h('p', { class: 'hint' }, t('panels.url_hint'))]
      }
      if (way === 'photo') {
        const field = h('input', { class: 'field', id: 'photo-words', value: v.slide.picture, 'aria-label': t('panels.photo_words'), placeholder: t('panels.photo_words'), onkeydown: (e) => { if (entered(e)) b.click() } }), list = h('div', { class: 'photos' })
        const b = btn(t('panels.search'), () => field.value.trim() && work(b, async () => {
          why.hidden = true
          const { photos } = await call('picture.search', { words: field.value.trim() })
          list.replaceChildren(...(photos.length ? photos.map((p) => h('button', { type: 'button', class: 'photo', 'aria-label': `${p.title}, ${p.author}, ${p.license}`, title: `${p.title}\n${p.author} · ${p.license}`, onclick: async (e) => {
            const one = e.currentTarget
            if (list.querySelector('.busy')) return
            one.classList.add('busy')
            one.append(spin())
            try { done((await call('picture.take', { photo: p })).picture) } catch (x) { sayError(x); one.classList.remove('busy'); one.lastChild.remove() }
          } }, h('img', { src: p.small, alt: '', loading: 'lazy' }))) : [h('p', { class: 'hint' }, t('panels.no_photo'))]))
        }), 'accent')
        return [h('div', { class: 'line' }, field, b), h('p', { class: 'hint' }, t('picture.photo_desc')), list]
      }
      const field = h('textarea', { class: 'field', rows: 2, value: v.slide.picture, 'aria-label': t('panels.draw_words'), placeholder: t('panels.draw_words') })
      const b = btn([svg('spark'), t('panels.draw')], () => work(b, async () => {
        const { job } = await call('picture.draw', { deck: DECK.info.id, slide: target.slide, part: target.part, words: field.value.trim() })
        const end = await new Promise((ok) => watchJob(job.key ?? `draw:${target.slide}`, (j) => { if (j?.state !== 'running') ok(j) }))
        if (end?.state === 'failed') throw new Error(end.error)
        await refresh()
        if (end?.state === 'done') done(0)
      }), 'accent')
      return [field, b, h('p', { class: 'hint' }, t('picture.ai_desc'), '. ', t('panels.draw_hint'))]
    }
    const fill = () => box.replaceChildren(h('div', { class: 'ways4', role: 'group', 'aria-label': t('panels.from') }, [['own', 'in'], ['url', 'link'], ['photo', 'search'], draws && ['ai', 'spark']].filter(Boolean).map(([k, icon]) => btn([svg(icon), t(k === 'photo' || k === 'ai' ? `picture.${k}` : `panels.${k}`)], () => { way = k; fill(); (box.querySelector('input:not([type="file"]), textarea') ?? box.querySelector(`[data-way="${k}"]`)).focus() }, '', { 'aria-pressed': way === k, 'data-way': k }))), ...from(), why)
    if (!draws && way === 'ai') way = 'own'
    fill()
    return box
  }
  async function sent(file) {
    if (file.size > START.limits.file) throw new Error('error.picture_size')
    return (await call('picture.add', { ...(file instanceof File ? await sendFile(file) : { path: file.path }), alt: '' })).picture
  }
  /** Files dropped or pasted: into the empty place that is open or pressed, else as pictures of their own on the slide. */
  async function dropped(files, part) {
    const slide = DECK.cur, pics = [...files].filter((f) => /\.(jpe?g|png|webp|gif)$/i.test(f.name) || f.type?.startsWith('image/'))
    if (!pics.length) return say(t('panels.only_pictures'))
    if (!slide) return
    try {
      for (const f of pics) {
        const pic = await sent(f), v = DECK.view(slide), place = part ?? emptyPlace(v)
        part = undefined
        const p = place && placeOf(slide, place)
        if (p) await p.set({ pic })
        else await DECK.change('slide.block', { slide, op: 'add', block: { id: 0, t: 'picture', pic, fit: 'contain', cx: 50, cy: 50, alt: '', width: 100 }, after: v.slide.blocks.at(-1)?.id ?? 0, seen: v.slide.rev })
      }
    } catch (e) { sayError(e) }
  }
  const emptyPlace = (v) => v.scene.parts.find((p) => (p.kind === 'picture' || p.kind === 'accent') && !placeOf(v.slide.id, p.part)?.now.pic)?.part
  async function useSpare(slide, pic) {
    const v = DECK.view(slide), place = emptyPlace(v)
    if (place) return placeOf(slide, place).set({ pic })
    if (v.slide.accent.at === 'none') return DECK.setSlides([slide], { accent: { ...v.slide.accent, at: 'right', pic } })
    DECK.change('slide.block', { slide, op: 'add', block: { id: 0, t: 'picture', pic, fit: 'cover', cx: 50, cy: 50, alt: '', width: 100 }, after: v.slide.blocks.at(-1)?.id ?? 0, seen: v.slide.rev })
  }

  const number = (text) => { const s = String(text).replace(/[\s,%₩$€£¥]|원|개|명/g, '').replace('−', '-'); return s === '' ? null : /^-?(\d+\.?\d*|\.\d+)$/.test(s) ? Number(s) : NaN }
  /** Tables with something not saved yet, by slide and block. They stay when the panel closes. */
  const tables = new Map()
  const blockAt = (c) => DECK.view(c.slide)?.slide.blocks.find((b) => b.id === c.id)
  const written = (c) => JSON.stringify([c.rows, c.kind])
  function tableOf(slide, id) {
    const key = `${slide}:${id}`, old = tables.get(key)
    if (old && (old.dirty || old.saving || A?.table === old)) return old
    const v = DECK.view(slide), whole = structuredClone(v.slide.blocks.find((b) => b.id === id))
    const c = { what: 'chart', slide, id, whole, rows: structuredClone(whole.rows), kind: whole.kind, seen: v.slide.rev, dirty: false, stuck: null, timer: 0, saving: null,
      store: (force) => store(c, force), toss() { clearTimeout(c.timer); c.dirty = false; tables.delete(key) }, words: () => c.rows.map((r) => r.join('\t')).join('\n') }
    c.base = written(c)
    tables.set(key, c)
    return c
  }
  async function store(c, force = false) {
    clearTimeout(c.timer)
    if (c.saving) await c.saving
    if (!c.dirty) return true
    if (DECK.needsAnswer(c) && !force) return false
    const sent = written(c), b = blockAt(c), mine = DECK.D, v = DECK.view(c.slide)
    const field = document.activeElement, typed = field?.value
    c.saving = (async () => {
      try {
        // The chart itself is gone: it is put back with the person's table.
        if (force && !b) { await DECK.send('slide.block', { slide: c.slide, op: 'add', block: { ...c.whole, id: 0, rows: c.rows, kind: c.kind }, after: v.slide.blocks.at(-1)?.id ?? 0, seen: v.slide.rev }); return c.toss() }
        await DECK.send('slide.block', { slide: c.slide, op: 'set', block: { ...(b ?? c.whole), rows: c.rows, kind: c.kind }, seen: c.seen, force })
        Object.assign(c, { stuck: null, base: sent, seen: DECK.view(c.slide)?.slide.rev ?? c.seen })
        if (written(c) !== sent) return
        c.dirty = false
        if (field?.closest?.('#aside')) TYPED.saved(field, typed)
      } catch (e) { if (mine === DECK.D) DECK.fail(e, c) } finally { c.saving = null }
    })()
    await c.saving
    return !c.dirty
  }
  /** What stands in the way of saving a table is said at the table too. */
  function told(u) { if (u.what === 'chart' && A?.name === 'chart' && A.slide === u.slide) A.redraw() }
  function chart(slide, id) {
    let c = tableOf(slide, id), recheck = () => {}
    const typed = () => { c.dirty = true; clearTimeout(c.timer); if (!DECK.needsAnswer(c)) c.timer = setTimeout(c.store, 600) }
    const structure = (work) => { work(); typed(); A.redraw(); c.store() }
    aside({ name: 'chart', title: t('layout.chart'), slide, onclose: () => { const last = c; last.store().then((ok) => { if (ok && A?.table !== last) last.toss() }) }, draw: () => {
      c = A.table = tableOf(slide, id)
      const { rows } = c, bad = h('p', { class: 'bad', role: 'status' }), less = h('p', { class: 'hint' })
      const check = recheck = () => {
        let wrong = 0
        for (const f of grid.querySelectorAll('[data-value]')) { const n = number(f.value); f.setAttribute('aria-invalid', Number.isNaN(n)); if (Number.isNaN(n)) wrong++ }
        const note = DECK.view(slide)?.scene.parts.find((p) => p.part === `b${id}`)?.note
        bad.textContent = wrong ? t('panels.chart.not_number') : ''
        less.textContent = note === 'minus' ? t('panels.chart.below') : note === 'empty' ? t('panels.chart.empty') : ''
      }
      const cell = (r, col) => h('input', { class: 'field', value: rows[r][col] ?? '', 'data-value': r > 0 && col > 0, 'aria-label': r ? col ? t('panels.chart.cell', { name: rows[r][0] || r, series: rows[0][col] || col }) : t('panels.chart.name', { n: r }) : t('panels.chart.series', { n: col }), placeholder: r ? '' : t('panels.chart.value'),
        oninput: (e) => { if (rows[r][col] === e.target.value) return; rows[r][col] = e.target.value; check(); typed() }, onpaste: (e) => {
          const text = e.clipboardData.getData('text/plain')
          if (!/[\t\n]/.test(text.trim())) return
          e.preventDefault()
          const data = text.replace(/\r/g, '').trim().split('\n').map((x) => x.split('\t'))
          structure(() => { const wide = Math.min(5, Math.max(rows[0].length, col + Math.max(...data.map((x) => x.length)))), high = Math.min(13, Math.max(rows.length, r + data.length)); c.rows = Array.from({ length: high }, (_, y) => Array.from({ length: wide }, (_, x) => data[y - r]?.[x - col] ?? rows[y]?.[x] ?? '')) })
        } })
      const grid = h('div', { class: 'grid', style: `grid-template-columns: 1.4fr repeat(${rows[0].length - 1}, 1fr) 28px` },
        rows.map((row, r) => [r === 0 ? h('span') : cell(r, 0), row.slice(1).map((_, x) => cell(r, x + 1)), r ? icoBtn('x', t('panels.chart.row_delete', { name: row[0] || r }), () => structure(() => rows.splice(r, 1)), { class: 'small', disabled: rows.length < 3 }) : h('span')]))
      queueMicrotask(check)
      return [
        c.stuck === 'changed_elsewhere' && h('div', { class: 'overs', role: 'alert' }, h('p', {}, svg('warn'), t('deck.chart_elsewhere')), h('div', { class: 'acts' }, btn(t('deck.save_mine'), async () => { if (await c.store(true) && A) { DECK.refill(slide); A.redraw() } }, 'accent'), btn(t('deck.use_theirs'), () => { c.toss(); DECK.refill(slide); if (blockAt(c)) A.redraw(); else closeAside() }))),
        segment(t('panels.chart.kind'), ['column', 'bar', 'line', 'pie', 'donut'].map((k) => [k, t(`panels.chart.${k}_short`)]), c.kind, (kind) => { c.kind = kind; typed(); c.store() }, { wide: true }),
        grid, bad, less,
        h('div', { class: 'acts' }, btn([svg('plus'), t('panels.chart.row_add')], () => structure(() => rows.push(rows[0].map(() => ''))), '', { disabled: rows.length > 12 }), btn([svg('plus'), t('panels.chart.col_add')], () => structure(() => rows.forEach((r) => r.push(''))), '', { disabled: rows[0].length > 4 }),
          rows[0].length > 2 && btn(t('panels.chart.col_delete'), () => structure(() => rows.forEach((r) => r.pop())), 'quiet')),
        blockAt(c) && h('div', { class: 'acts' }, ...WRITE.blockMenu(slide, id).filter(Boolean).map((x) => icoBtn(x.icon, x.text, () => { if (x.danger) closeAside(); x.run() }, { disabled: x.off }))),
      ]
    } })
    /** Another table came from elsewhere: it is shown, unless the person has changed this one. */
    A.follow = (v) => {
      const b = blockAt(c)
      if (c.dirty || c.saving) return recheck()
      if (!b) return closeAside(true)
      c.seen = v.slide.rev
      if (JSON.stringify([b.rows, b.kind]) === c.base) return recheck()
      Object.assign(c, { whole: structuredClone(b), rows: structuredClone(b.rows), kind: b.kind })
      c.base = written(c)
      A.redraw()
    }
  }

  function header() {
    WRITE.close()
    const H = structuredClone(DECK.info.header), slide = DECK.cur, places = ['tl', 'tc', 'tr', 'bl', 'bc', 'br']
    let at = places.find((p) => H[p].kind) ?? 'br', off = !!DECK.view(slide)?.slide.no_header, shown = null, turn = 0, timer
    const wasOff = off
    const preview = h('div', { class: 'six' })
    const look = async () => {
      const mine = ++turn
      try { const { slides } = await call('deck.look', { id: DECK.info.id, header: H, ids: [slide] }); if (mine === turn) { shown = slides.find((v) => v.slide.id === slide); fillPreview() } } catch (e) { sayError(e) }
    }
    const soon = () => { clearTimeout(timer); timer = setTimeout(look, 250) }
    const fillPreview = () => {
      const v = shown ?? DECK.view(slide)
      preview.replaceChildren(...[v && paperOf(v.scene), ...places.map((p) => h('button', { type: 'button', class: `corner ${p}`, 'aria-pressed': p === at, 'aria-label': t(`panels.place.${p}`), title: t(`panels.place.${p}`), onclick: () => { at = p; fillPreview(); close.draw() } }, svg(H[p].kind ? 'pen' : 'plus', 14)))].filter(Boolean))
    }
    const change = (x) => { Object.assign(H[at], x); if (H[at].kind === 'picture' && !H[at].size) H[at].size = 2; fillPreview(); soon() }
    const check = (label, on, run, extra = {}) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: on, onchange: (e) => { run(e.target.checked); soon() }, ...extra }), label)
    const close = veil((shut) => {
      const c = H[at]
      const file = h('input', { type: 'file', accept: 'image/jpeg,image/png,image/webp', hidden: true, 'aria-label': t('panels.own'), onchange: async (e) => { if (!e.target.files[0]) return; try { change({ pic: await sent(e.target.files[0]) }); close.draw() } catch (x) { sayError(x) } } })
      return [h('header', {}, h('h2', {}, t('deck.header')), icoBtn('x', t('common.close'), shut)),
        h('div', { class: 'in' }, preview,
          group(t(`panels.place.${at}`), segment(t(`panels.place.${at}`), [['', t('picture.none')], ['text', t('panels.words')], ['picture', t('write.picture')], ['number', t('panels.number')]], c.kind, (kind) => { change({ kind }); close.draw() }, { wide: true }),
            c.kind === 'text' && h('input', { class: 'field', maxlength: 100, value: c.text, 'aria-label': t('panels.words'), placeholder: t('panels.words_hint'), oninput: (e) => change({ text: e.target.value }) }),
            c.kind === 'picture' && h('div', { class: 'acts' }, file, btn([svg('in'), t(c.pic ? 'panels.replace' : 'panels.pick_file')], () => file.click()), segment(t('panels.size'), [1, 2, 3, 4].map((n) => [n, t(`panels.size_${n}`)]), c.size || 2, (size) => change({ size }))),
            c.kind === 'number' && h('label', { class: 'line' }, h('span', {}, t('panels.from_number')), h('input', { class: 'field short num', type: 'number', min: 0, max: 9999, value: H.from, oninput: (e) => { H.from = Math.max(0, Math.min(9999, Math.trunc(+e.target.value) || 0)); soon() } }))),
          h('div', { class: 'group checks' }, check(t('panels.skip_first'), H.skip_first, (x) => { H.skip_first = x }), check(t('panels.skip_last'), H.skip_last, (x) => { H.skip_last = x }), slide > 0 && check(t('panels.skip_this'), off, (x) => { off = x }))),
        h('footer', {}, btn(t('common.cancel'), shut, 'quiet'), btn(t('panels.use'), async () => {
          if (JSON.stringify(H) !== JSON.stringify(DECK.info.header) && !(await DECK.change('deck.set', { id: DECK.info.id, header: H }))) return
          if (off !== wasOff) await DECK.setSlides([slide], { no_header: off })
          shut()
        }, 'accent'))]
    }, { mid: true, label: t('deck.header') })
    fillPreview()
    close.draw()
  }

  let kept = ''
  const QUICK = [['improve', 'pen'], ['spelling', 'check'], ['translate', 'web'], ['longer', 'alignl'], ['shorter', 'alignc'], ['simpler', 'bulb']]
  /** `ids` empty: every slide. `after`: new slides behind this one. */
  function ask(anchor, { ids = [], after = null }) {
    WRITE.close()
    const add = after !== null, all = !ids.length
    let count = 1
    const go = async (more) => {
      const words = field.value.trim()
      if (!more.quick && !words) return field.focus()
      kept = words
      for (const b of [send, ...shutters]) b.disabled = true
      if (await DECK.ask({ ids, add_after: after, count, words, ...more })) { kept = ''; shut() } else for (const b of [send, ...shutters]) b.disabled = false
    }
    const field = h('textarea', { class: 'field', id: 'ask-words', rows: 2, maxlength: 1000, value: kept, 'aria-label': t(add ? 'panels.add_words' : 'panels.ask_words'), placeholder: t(add ? 'panels.add_hint' : 'panels.ask_hint'), oninput: () => { kept = field.value }, onkeydown: (e) => { if (entered(e) && !e.shiftKey) { e.preventDefault(); go({}) } } })
    const send = btn([svg('spark'), t(add ? 'panels.add_go' : 'panels.ask_go')], () => go({}), 'accent', { id: 'ask-go' })
    const shutters = add ? [] : QUICK.map(([quick, icon]) => h('button', { type: 'button', class: 'quick', 'data-quick': quick, onclick: (e) => quick === 'translate' ? menu(e.currentTarget, START.langs.map((l) => ({ text: t(`lang.${l}`), run: () => go({ quick, lang: l, words: '' }) }))) : go({ quick, words: '' }) }, svg(icon), t(`panels.quick.${quick}`)))
    const n = all ? DECK.info.order.length : ids.length
    const shown = h('b', { class: 'num' }, count)
    const step = (by) => { count = Math.max(1, Math.min(5, count + by)); shown.textContent = count }
    const shut = pop(anchor, t(add ? 'deck.add_ask' : 'deck.ask'), () => [
      h('p', { class: 'pop-title' }, add ? t('deck.add_ask') : all ? t('panels.ask_all', { n }) : n > 1 ? t('panels.ask_some', { n }) : t('panels.ask_one', { n: DECK.position(ids[0]) })),
      field,
      h('div', { class: 'line' }, add && h('span', { class: 'stepper' }, icoBtn('minus', t('panels.fewer'), () => step(-1), { class: 'small' }), shown, h('span', {}, t('panels.count_unit')), icoBtn('plus', t('panels.morer'), () => step(1), { class: 'small' })), h('span', { class: 'gap' }), send),
      !add && h('div', { class: 'quicks' }, shutters),
      h('p', { class: 'hint' }, t('panels.ask_sends')),
    ], { wide: true })
  }

  const EX = { format: 'pdf', quality: 2 }
  function exports(only = null) {
    WRITE.close()
    const pickedRows = () => { const at = DECK.picked.map((x) => DECK.position(x)), out = []; for (const n of at) { const last = out.at(-1); if (last && last[1] === n - 1) last[1] = n; else out.push([n, n]) } return out.map(([a, b]) => a === b ? a : `${a}-${b}`).join(', ') }
    let some = !!only || DECK.picked.length > 1, text = some ? pickedRows() : '', state = null, turn = 0, timer, job = null, stop = null, failed = ''
    const slides = () => some ? text : null
    const check = async () => {
      const mine = ++turn
      if (some && !text.trim()) { state = { count: 0, over: [], bad: 'error.range_empty' }; return close.draw() }
      try { const r = await call('export.check', { deck: DECK.info.id, slides: slides(), format: EX.format }); if (mine === turn) { state = r; close.draw() } } catch (e) { if (mine === turn) { state = { count: 0, over: [], bad: /error\.[a-z_]+/.exec(String(e?.message))?.[0] ?? 'error.failed' }; close.draw() } }
    }
    const make = async () => {
      if (job) return
      failed = ''
      job = { done: 0, total: state?.count ?? 0 }
      close.draw()
      if (!(await DECK.settle())) { job = null; return close() }
      try {
        const r = await call('export', { deck: DECK.info.id, format: EX.format, slides: slides(), quality: EX.quality })
        job = r.job ?? { ...job, key: r.key }
        close.draw()
        stop = watchJob(job.key, async (j) => {
          job = j?.state === 'running' ? j : null
          if (j?.state === 'failed') failed = errorText(j.error)
          if (j?.state !== 'done') return close.draw()
          try { const got = await saveFile(j.result.file); shut(); say(t('common.saved_file', { name: got?.name ?? j.result.name })) } catch (e) { failed = errorText(e); close.draw() }
        })
      } catch (e) { job = null; failed = errorText(e); close.draw() }
    }
    const kind = (f) => h('button', { type: 'button', class: 'format', role: 'radio', 'aria-checked': EX.format === f, disabled: !!job, 'data-format': f, onclick: () => { EX.format = f; close.draw(); check() } }, h('b', {}, f.toUpperCase()), h('span', { class: 'hint' }, t(`panels.format.${f}`)))
    const close = veil((shut1) => {
      const bad = state?.bad, over = state?.over ?? []
      return [h('header', {}, h('h2', {}, t('deck.export')), icoBtn('x', t('common.close'), shut1)),
        h('div', { class: 'in' },
          h('div', { class: 'formats', role: 'radiogroup', 'aria-label': t('panels.format.label') }, ['pdf', 'pptx', 'png'].map(kind)),
          group(t('panels.which'), segment(t('panels.which'), [[false, t('panels.all', { n: DECK.info.order.length })], [true, t('panels.some')]], some, (x) => { some = x; if (x && !text) text = pickedRows(); check(); close.draw(); if (x) byId('export-slides')?.select() }, { wide: true }),
            some && h('input', { class: 'field', id: 'export-slides', value: text, placeholder: '1-3, 5', 'aria-label': t('panels.some'), 'aria-invalid': !!bad, oninput: (e) => { text = e.target.value; clearTimeout(timer); timer = setTimeout(check, 250) } }),
            bad && h('p', { class: 'bad', role: 'alert' }, t(bad)),
            !some && state?.hidden > 0 && EX.format !== 'pptx' && h('p', { class: 'hint' }, t('panels.hidden_out', { n: state.hidden }))),
          group(t('panels.quality'), segment(t('panels.quality'), [1, 2, 3].map((n) => [n, t(`panels.quality_${EX.format === 'png' ? 'png' : 'in'}_${n}`)]), EX.quality, (n) => { EX.quality = n }, { wide: true })),
          over.length > 0 && h('div', { class: 'group overs' }, h('p', {}, svg('warn'), t('panels.over', { n: over.length })), h('div', { class: 'acts' }, over.slice(0, 12).map((id) => btn(t('deck.slide_n', { n: DECK.position(id) }), () => { shut1(); DECK.go(id) }, '', { title: t('panels.go_there') })))),
          state && !over.length && DECK.D.fitted && h('p', { class: 'fits', role: 'status' }, svg('check'), t('deck.all_fit')),
          failed && h('p', { class: 'bad', role: 'alert' }, failed)),
        h('footer', {}, job ? [spin(), h('span', { class: 'num', role: 'status' }, t('panels.export_done', { n: job.total || state?.count || 0, done: job.done })), h('span', { class: 'gap' }), btn([svg('stop'), t('common.stop')], async () => { if (job?.key) try { await call('job.stop', { key: job.key }) } catch (e) { sayError(e) } })]
          : btn(t(failed ? 'common.retry' : 'panels.save_as', { format: EX.format.toUpperCase() }), make, 'accent', { id: 'export-go', disabled: !state || !!bad || !state.count }))]
    }, { mid: true, label: t('deck.export'), onclose: () => { turn++; clearTimeout(timer); stop?.(); if (job?.key) call('job.stop', { key: job.key }).catch(sayError) } })
    const shut = () => { job = null; close() }
    check()
  }

  return { pop, theme, layout, ground, picture, chart, header, ask, exports, dropped, useSpare, follow, closeAside, credit, told, tables: () => [...tables.values()].filter((c) => c.dirty || c.saving), escape: () => closeAside() }
})()
