// What the person sets once: the head of the order, the currency, the approval. Everything saves by itself.

function openSettings() {
  const own = { ...S.own }
  const save = async (key, value, node, why) => {
    try {
      const answer = await call('settings.set', { key, value })
      Object.assign(own, answer.own)
      why.textContent = ''
      node.removeAttribute('aria-invalid')
      await reload()
      return true
    } catch (e) { why.textContent = errorText(e); node.setAttribute('aria-invalid', 'true') }
  }
  const row = (key, node, hint) => { const why = h('p', { class: 'why', role: 'alert' }); node.id = `set-${key}`; node.setAttribute('aria-label', t(`setup.${key}`)); return [labelled(t(`setup.${key}`), node, hint && h('span', { class: 'hint' }, hint), why), why] }
  const typed = (key, kind = 'text', hint = null, empties = false) => {
    const k = KINDS[kind]
    const node = h('input', { type: 'text', class: k.number ? 'num' : '', inputmode: k.number ? 'decimal' : null, autocomplete: 'off', maxlength: 300, value: k.write(own[key]), onchange: async () => {
      let value = k.read(node.value)
      if (Number.isNaN(value)) { why.textContent = t('error.number'); return node.setAttribute('aria-invalid', 'true') }
      if (value === null && !empties) value = 0
      if (await save(key, value, node, why)) node.value = k.write(own[key])
    } })
    const [field, why] = row(key, node, hint)
    return field
  }
  const check = (key) => {
    const why = h('p', { class: 'why', role: 'alert' })
    const node = h('input', { type: 'checkbox', id: `set-${key}`, checked: own[key], onchange: async () => { if (!await save(key, node.checked, node, why)) node.checked = !!own[key] } })
    return h('div', {}, h('label', { class: 'pair' }, node, t(`setup.${key}`)), why)
  }
  const money = h('select', { disabled: S.currency_locked, onchange: async () => { if (!await save('currency', money.value, money, moneyWhy)) money.value = own.currency } }, S.currencies.map((c) => h('option', { value: c, selected: c === own.currency }, `${c} · ${new Intl.DisplayNames(lang, { type: 'currency' }).of(c)}`)))
  const [moneyField, moneyWhy] = row('currency', money, S.currency_locked ? t('setup.currency_locked') : null)
  dialog({
    title: t('settings.title'), asks: () => { document.activeElement?.blur(); return false }, onclose: () => byId('open-settings')?.focus(),
    body: [h('h3', {}, t('setup.company_part')), h('div', { class: 'cols' }, typed('company'), typed('tax_id'), typed('phone'), typed('address'), typed('ship_to'), typed('me', 'text', t('setup.me_hint'))),
      h('h3', {}, t('setup.money_part')), h('div', { class: 'cols' }, moneyField, typed('tax', 'rate'), typed('approve_from', 'amount', t('setup.approve_hint'), true)),
      h('h3', {}, t('setup.work_part')), check('lock'), check('notify'), h('p', { class: 'hint' }, t('setup.model_hint')),
      (S.sample || S.empty) && h('div', { class: 'pair' }, S.empty ? btn(t('sample.load'), async (e) => { await loadSample(e.currentTarget); closeOver?.() }, 'small') : btn(t('sample.clear'), (e) => { closeOver?.(); clearSample(e) }, 'small danger'))],
    foot: [btn(t('close'), () => byId('dialog-close').click(), 'fill', { id: 'dialog-ok' }), h('span', { class: 'hint' }, t('setup.saves'))],
  })
}
/** Files the person let fall on the window: the app has put them into the folder of the plugin. */
async function takeFiles(items) {
  const [item] = items ?? []
  if (!item) return
  closeOver?.()
  await readFile(item.name, () => call('file.take', { path: item.path, name: item.name }))
  if (items.length > 1) say(t('read.one_file'))
}
