// Attributes, partners, and what was deleted.
;(() => {
  // ---------- attributes ----------
  const KINDS_OF = ['text', 'number', 'date', 'barcode', 'file']
  let dragging = false
  function openAttr(attr) {
    const name = h('input', { id: 'attr-name', autocomplete: 'off', value: attr?.name ?? '', oninput: () => Goods.fault(node, 'name', null) })
    let kind = attr?.kind ?? 'text', seen = attr?.name
    const pick = select(kind, KINDS_OF.map((k) => [k, t(`attr.kind_${k}`)]), (k) => { kind = k }, { id: 'attr-kind', disabled: !!attr })
    const node = h('div', { class: 'gform', onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && e.target === name) { e.preventDefault(); submit() } } },
      Goods.field('name', t('attr.name'), name, { id: 'attr-name', must: true }), Goods.field('kind', t('field.kind'), pick, { id: 'attr-kind' }), h('p', { class: 'sub goods-hint' }, t('attr.kind_fixed')))
    const submit = Goods.once(async () => {
      const text = name.value.trim()
      const wrong = !text ? 'bad.attr_empty' : text.length > 50 ? 'bad.attr_long' : null
      if (wrong) return Goods.faults(node, { name: wrong })
      const send = (extra) => call('attrs.save', { ...(attr && { id: attr.id, seen }), name: text, kind, ...extra }).catch((e) => {
        const key = /\bbad\.attr_[a-z_]+/.exec(String(e.message))?.[0]
        if (!key) throw e
        return { errors: { name: key } }
      })
      const out = await Goods.settle(send, node)
      if (!out) return
      if (out.theirs) { await load(); seen = attrOf(attr.id)?.name; if (seen == null) d.close(); else name.value = seen; return }
      d.close()
      await load()
      say(t('act.saved'))
    })
    const d = dialog({ title: attr ? attr.name : t('attr.add'), body: [node], keep: () => name.value.trim() === (seen ?? '') || Goods.askLeave(), foot: [btn(t('act.cancel'), () => d.leave()), btn(t('act.save'), submit, { cls: 'main', id: 'save-attr' })] })
  }
  async function removeAttr(attr) {
    if (!await confirmAsk(t('attr.delete_title', { name: attr.name }), attr.used > 0 ? t('attr.delete_body', { n: attr.used }) : '', t('act.delete'), true)) return
    await run(() => call('attrs.delete', { id: attr.id }))
  }
  let ordering = Promise.resolve()
  /** Saves the order that is on the screen. One after another, so the last one stays. */
  function saveOrder(list) {
    const ids = [...list.children].map((x) => Number(x.dataset.attr))
    S.attrs.sort((a, b) => ids.indexOf(a.id) - ids.indexOf(b.id))
    ordering = ordering.then(() => call('attrs.order', { ids })).catch(async (e) => { sayError(e); await load() })
  }
  function drag(e, row, list) {
    if (e.button) return
    e.preventDefault()
    e.currentTarget.focus()
    dragging = true
    row.classList.add('held')
    const before = [...list.children]
    const move = (m) => {
      const next = [...list.children].find((x) => x !== row && m.clientY < x.getBoundingClientRect().top + x.offsetHeight / 2)
      if ((next ?? null) !== row.nextElementSibling) list.insertBefore(row, next ?? null)
    }
    const end = (back) => {
      removeEventListener('pointermove', move)
      removeEventListener('pointerup', drop)
      removeEventListener('pointercancel', cancel)
      removeEventListener('keydown', esc, true)
      dragging = false
      row.classList.remove('held')
      if (back) list.append(...before)
      else if (before.some((x, i) => x !== list.children[i])) saveOrder(list)
    }
    const drop = () => end(false), cancel = () => end(true)
    const esc = (k) => { if (k.key === 'Escape') { k.stopPropagation(); end(true) } }
    addEventListener('pointermove', move)
    addEventListener('pointerup', drop)
    addEventListener('pointercancel', cancel)
    addEventListener('keydown', esc, true)
  }
  PAGES.attrs = {
    draw(root) {
      const list = h('div', { class: 'goods-attrs' })
      const row = (a) => {
        const line = h('div', { class: 'goods-attr', 'data-attr': a.id, 'data-id': a.id }, h('button', { class: 'icon goods-grip', type: 'button', 'data-move': a.id, 'aria-label': t('attr.move', { name: a.name }), title: t('attr.move', { name: a.name }), onpointerdown: (e) => drag(e, line, list), onkeydown: (e) => {
          const to = { ArrowUp: line.previousElementSibling, ArrowDown: line.nextElementSibling }[e.key]
          if (!['ArrowUp', 'ArrowDown'].includes(e.key)) return
          e.preventDefault()
          if (!to) return
          e.key === 'ArrowUp' ? line.after(to) : line.before(to)
          line.scrollIntoView({ block: 'nearest' })
          saveOrder(list)
        } }, svg('grip', 18)), h('button', { class: 'goods-open cut', type: 'button', 'data-edit': a.id, onclick: () => openAttr(a) }, a.name), h('span', { class: 'goods-kind' }, t(`attr.kind_${a.kind}`)),
        icoBtn('edit', `${t('act.edit')}: ${a.name}`, () => openAttr(a), { size: 17 }), btn(t('act.delete'), Goods.once(() => removeAttr(a)), { cls: 'small', 'aria-label': `${t('act.delete')}: ${a.name}` }))
        return line
      }
      refill(list, S.attrs.map(row))
      refill(root, h('p', { class: 'crumb' }, t('nav.data')), heading(t('attr.title')), h('p', { class: 'sub goods-lead' }, t('attr.lead')),
        S.attrs.length > 0 && h('div', { class: 'goods-attr hd' }, h('span'), h('span', {}, t('field.name')), h('span', {}, t('field.kind'))), S.attrs.length > 0 && list, !S.attrs.length && h('p', { class: 'empty' }, t('attr.empty')),
        h('button', { class: 'goods-addline', type: 'button', id: 'add-attr', onclick: () => openAttr(null) }, svg('plus', 17), t('attr.add')))
    },
    refresh(root) { if (!dragging) Goods.keep(root, () => this.draw(root)) },
  }

  // ---------- partners ----------
  const P = { find: '', sort: { key: 'name', down: false }, shown: 0 }
  const FIELDS = ['phone', 'email', 'address', 'memo']
  let box = null
  function partnersNow() {
    const all = words(P.find), way = P.sort.down ? -1 : 1
    const worth = (p) => (P.sort.key === 'kind' ? t(`partner.${p.kind}`) : p[P.sort.key])
    return S.partners.filter((p) => !p.deleted_at && all.every((w) => [p.name, ...FIELDS.map((f) => p[f])].join('\n').toLowerCase().includes(w)))
      .sort((a, b) => (worth(a) === '') - (worth(b) === '') || way * worth(a).localeCompare(worth(b), lang, { numeric: true }) || byName(a, b))
  }
  /** True when it was deleted. */
  async function removePartner(p) {
    if (!await confirmAsk(t('partner.delete_title', { name: p.name }), t('partner.delete_body'), t('act.delete'), true)) return false
    const out = await run(() => call('partners.delete', { ids: [p.id] }))
    if (out) say(t('partner.deleted'), { act: [t('act.undo'), () => run(() => call('partners.restore', { ids: [p.id] }))], ms: 7000 })
    return !!out
  }
  function fill() {
    if (!box?.isConnected) return
    const rows = partnersNow()
    const head = (key, label, cls) => Goods.sortCell(key, label, P.sort, fill, cls)
    Goods.keep(box, () => {
      if (!rows.length) return refill(box, emptyView(null, t('find.none_for', { text: P.find.trim() }), [btn(t('find.clear'), () => { P.find = ''; again(); byId('find').focus() })], { art: false }))
      const body = h('tbody')
      refill(box, h('div', { class: 'scroll goods-table', id: 'table-scroll' }, h('table', {}, h('thead', {}, h('tr', {}, head('name', t('field.name'), 'pin goods-name'), head('kind', t('field.kind'), 'goods-stay'), FIELDS.map((f) => head(f, t(`field.${f}`))), h('th', {}))), body)))
      refill(body, rows.map((p) => h('tr', { 'data-id': p.id }, h('td', { class: 'pin goods-name' }, h('button', { class: 'goods-open cut', type: 'button', 'data-partner': p.id, title: p.name, onclick: () => openPartnerForm({ id: p.id }) }, p.name)), h('td', { class: 'goods-stay' }, h('span', { class: 'pill' }, t(`partner.${p.kind}`))),
        FIELDS.map((f) => h('td', {}, h('span', { class: `cut${p[f] ? '' : ' sub'}`, title: p[f] }, p[f] || '-'))), h('td', { class: 'num' }, icoBtn('trash', `${t('act.delete')}: ${p.name}`, Goods.once(() => removePartner(p)), { size: 17 })))))
    })
  }
  const again = () => { const root = byId('page').firstElementChild; refill(root); PAGES.partners.draw(root) }
  PAGES.partners = {
    fixed: true,
    draw(root) {
      const some = S.partners.some((p) => !p.deleted_at)
      box = some ? h('div', { class: 'goods-tablebox' }) : null
      const add = () => btn(t('partner.add'), () => openPartnerForm({}), { icon: 'plus', cls: 'main', id: 'add-partner' })
      refill(root, h('p', { class: 'crumb' }, t('nav.data')), heading(t('partner.title'), some && btn(t('act.excel'), () => keepFile(() => call('export', { what: 'partners' })), { icon: 'download' }), some && add(),
        btn('', (e) => menu(e.currentTarget, [{ text: t('partner.trash'), icon: 'trash', run: openPartnerTrash }], { right: true }), { icon: 'more', cls: 'square', id: 'partner-more', 'aria-label': t('act.more'), 'aria-haspopup': 'menu' })),
        some && h('div', { class: 'tools' }, finder({ value: P.find, hint: t('partner.find'), oninput: (text) => { P.find = text; fill() } })), box ?? emptyView(t('partner.empty_title'), t('partner.empty_body'), [add()]))
      fill()
    },
    refresh(root) {
      if (!box || !S.partners.some((p) => !p.deleted_at)) { refill(root); this.draw(root) } else fill()
    },
  }

  /** `kind` fixes what is added, `id` edits one. `done(id)` comes after it is saved. */
  Goods.partnerWindow = ({ kind = null, name = '', id = null }, done) => {
    let v, was, node, d
    const make = () => {
      const p = id ? partnerOf(id) : null
      v = p ? { kind: p.kind, name: p.name, phone: p.phone, email: p.email, address: p.address, memo: p.memo } : { kind: kind ?? 'supplier', name, phone: '', email: '', address: '', memo: '' }
      was = JSON.stringify(v)
      const rev = p?.rev
      const text = (key, extra = {}) => { const el = h(key === 'memo' ? 'textarea' : 'input', { id: `p-${key}`, value: v[key], autocomplete: 'off', rows: key === 'memo' ? 2 : null, oninput: () => { v[key] = el.value; Goods.fault(node, key, null) }, ...extra }); return Goods.field(key, t(`field.${key}`), el, { id: `p-${key}`, must: key === 'name' }) }
      const kinds = h('div', { class: 'seg', role: 'group', 'aria-label': t('field.kind') }, ['supplier', 'customer'].map((k) => h('button', { type: 'button', 'data-kind': k, 'aria-pressed': String(v.kind === k), onclick: () => { v.kind = k; for (const b of kinds.children) b.setAttribute('aria-pressed', String(b.dataset.kind === k)) } }, t(`partner.${k}`))))
      node = h('div', { class: 'gform', onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && e.target.tagName === 'INPUT') { e.preventDefault(); submit() } } },
        Goods.field('kind', t('field.kind'), kind && !id ? h('span', {}, t(`partner.${kind}`)) : kinds), text('name'), text('phone', { inputmode: 'tel' }), text('email', { inputmode: 'email' }), text('address'), text('memo'))
      node.rev = rev
    }
    const submit = Goods.once(async () => {
      const data = Object.fromEntries(Object.entries(v).map(([k, x]) => [k, x.trim()]))
      Goods.faults(node, data.name ? {} : { name: 'bad.partner_empty' })
      if (!data.name) return
      const r = await Goods.settle((extra) => call('partner.save', { ...(id && { id, rev: node.rev }), ...data, ...extra }), node, () => confirmAsk(t('partner.dup_title'), t('partner.dup_body'), t('item.dup_go')))
      if (!r) return
      if (r.theirs) await load()
      if (r.gone || (r.theirs && (!partnerOf(id) || partnerOf(id).deleted_at))) { d.close(); if (r.gone) await load(); return say(t('partner.gone'), { error: true }) }
      if (r.theirs) { make(); return d.draw([node]) }
      d.close()
      await load()
      say(t('act.saved'))
      done?.(r.id)
    })
    make()
    d = dialog({ title: t(id ? 'partner.edit' : 'partner.add'), focus: '#p-name', keep: () => JSON.stringify(v) === was || Goods.askLeave(), body: [node],
      foot: [id && btn(t('act.delete'), Goods.once(async () => { if (await removePartner(partnerOf(id))) d.close() }), { cls: 'text c-low' }), h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.leave()), btn(t('act.save'), submit, { cls: 'main', id: 'save-partner' })] })
  }

  // ---------- what was deleted ----------
  const trashLine = (id, content, at, restore) => h('div', { class: 'goods-gone', 'data-id': id }, content, h('span', { class: 'sub num' }, t('item.deleted_at', { at: ymd(at) })), btn(t('act.restore'), Goods.once(restore), { icon: 'undo', cls: 'small' }))
  function openPartnerTrash() {
    const draw = () => {
      const list = S.partners.filter((p) => p.deleted_at).sort((a, b) => b.deleted_at - a.deleted_at)
      d.draw(list.length ? list.map((p) => trashLine(p.id, h('span', { class: 'who' }, h('span', { class: 'cut' }, p.name), h('span', { class: 'sub' }, t(`partner.${p.kind}`))), p.deleted_at, async () => { if (await run(() => call('partners.restore', { ids: [p.id] }))) { say(t('act.saved')); draw() } })) : [h('p', { class: 'empty' }, t('partner.trash_empty'))])
    }
    const d = dialog({ title: t('partner.trash'), cls: 'mid' })
    draw()
  }
  Goods.trash = async () => {
    const d = dialog({ title: t('item.trash'), cls: 'mid', body: [h('p', { class: 'goods-wait' }, spin())] })
    const draw = async () => {
      try {
        const { items } = await call('items.deleted')
        const list = h('div')
        d.draw([items.length ? list : h('p', { class: 'empty' }, t('item.trash_empty'))])
        Goods.grow(list, items, (i) => trashLine(i.id, h('span', { class: 'goods-who' }, thing({ ...i, deleted_at: null })), i.deleted_at, async () => { if (await Goods.restore([i.id])) await draw() }), {})
      } catch (e) { d.draw([h('p', { class: 'err' }, errorText(e))]) }
    }
    await draw()
  }
})()
window.openPartnerForm = (start, done) => Goods.partnerWindow(start ?? {}, done)
window.openTrash = () => Goods.trash()
