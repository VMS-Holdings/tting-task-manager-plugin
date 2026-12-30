// The settings window: how the board looks. Each choice is a small board drawn with its own skin.
const SAMPLE = { wide: 6, high: 4, cells: '##F100##2100##1000##1000' }
function sample(skin) {
  const nodes = [...SAMPLE.cells].map((c, i) => {
    const node = h('span', { class: `cell${isOdd(i, SAMPLE.wide) ? ' odd' : ''}`, style: placeOf(i, SAMPLE.wide, SAMPLE.high) })
    fill(node, c, skin)
    return node
  })
  roundOff(nodes, SAMPLE.cells, SAMPLE.wide)
  return h('span', { class: 'sample', 'data-skin': skin, 'aria-hidden': 'true' }, h('span', { class: 'well' }, h('span', { class: 'field', style: `--wide:${SAMPLE.wide}` }, nodes)))
}
/** `on.choose(skin)` · `on.moved()` when the window opens or closes. */
function openSetup(now, on) {
  const box = byId('setup')
  box.setAttribute('aria-labelledby', 'setup-title')
  put('setup',
    h('div', { class: 'setup-top' }, h('h2', { id: 'setup-title' }, t('setup.title')), btn([line('close', 18)], () => box.close(), 'bare', { 'aria-label': t('setup.close'), title: t('setup.close') })),
    h('fieldset', {}, h('legend', {}, t('setup.skin')), h('div', { class: 'skins' }, Object.keys(ART).map((skin) =>
      h('label', { class: 'skin' },
        h('input', { type: 'radio', name: 'skin', value: skin, checked: skin === now, onchange: () => on.choose(skin) }),
        sample(skin), h('span', { class: 'skin-name' }, t(`skin.${skin}`)))))))
  // The button that opened it may have been drawn anew since.
  box.onclose = () => { on.moved(); byId('setup-open').focus() }
  box.onclick = (e) => { if (e.target === box) box.close() }
  box.showModal()
  box.querySelector('input:checked')?.focus()
  on.moved()
}
