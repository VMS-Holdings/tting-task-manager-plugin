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
let choosing = 0
function drawSetup(now, choose) {
  const choice = (skin) => async (e) => {
    // WebKit does not focus a radio button that is clicked, and the arrow keys start from the focus.
    e.target.focus()
    choosing++
    await choose(skin)
    choosing--
    markSkin()
  }
  byId('setup').dataset.lang = lang
  put('setup-in',
    h('div', { class: 'setup-top' }, h('h2', { id: 'setup-title' }, t('setup.title')), btn([line('close', 18)], () => byId('setup').close(), 'bare', { 'aria-label': t('setup.close'), title: t('setup.close') })),
    h('fieldset', {}, h('legend', {}, t('setup.skin')), h('div', { class: 'skins' }, Object.keys(ART).map((skin) =>
      h('label', { class: 'skin' },
        h('input', { type: 'radio', name: 'skin', value: skin, checked: skin === now, onchange: choice(skin) }),
        sample(skin), h('span', { class: 'skin-name' }, t(`skin.${skin}`)))))))
}
/** The choice follows the board: an assistant can change the skin too, and a choice that was not kept goes back. */
function markSkin() {
  const box = byId('setup')
  if (!box.open || choosing) return
  if (box.dataset.lang !== lang) {
    drawSetup(S.skin, chooseSkin)
    box.querySelector('input:checked').focus()
  }
  for (const input of box.querySelectorAll('input')) input.checked = input.value === S.skin
}
function openSetup() {
  drawSetup(S.skin, chooseSkin)
  byId('setup').showModal()
  byId('setup').querySelector('input:checked').focus()
  inUse({})
}
{
  const box = byId('setup')
  let outside = false
  box.addEventListener('pointerdown', (e) => { outside = e.target === box })
  box.addEventListener('click', (e) => { if (outside && e.target === box) box.close() })
  box.addEventListener('close', () => {
    document.body.append(byId('say'))
    inUse({})
    // The button that opened it may have been drawn anew since.
    byId('setup-open').focus()
  })
}
