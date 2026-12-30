// The last tab: what can be added to the free one.
const FEATURES = { register: 'package', page: 'layout-template', sell: 'chart-column' }
let OFFER = null
/** Shows one feature. `after` runs once it is added, `back` where the reader came from. */
function openOffer(id, after = null, back = null) { OFFER = { id, after, back }; go('add', 'offer') }
async function setFeature(id, on) {
  if (!on && !await confirmAsk(t('add.off_title', { name: t(`feature.${id}.name`) }), t('add.off_body'), t('add.off_go'))) return
  try { await call('features.set', { id, on }) } catch (e) { return toast(errorText(e), 'error') }
  await load()
  if (!on) return draw()
  toast(t('add.opened', { name: t(`feature.${id}.name`) }))
  const after = OFFER?.id === id && OFFER.after
  after ? after() : go(id)
}
const priceMark = (f) => f.state === 'on' ? mark('ok', t('feature.on')) : h('span', { class: 'sub' }, t('feature.off'))
const addList = () => [
  head(t(addName())),
  h('div', { class: 'body' }, h('p', { class: 'sub lead' }, t('add.lead')),
    h('ul', { class: 'subs' }, STATE.features.map((f) => h('li', {}, h('span', { class: 'gi', 'aria-hidden': 'true' }, svg(FEATURES[f.id])),
      h('span', { class: 'who' }, h('button', { class: 'link', type: 'button', onclick: () => openOffer(f.id) }, t(`feature.${f.id}.name`)), h('span', { class: 'sub' }, t(`feature.${f.id}.body`))),
      priceMark(f), f.state === 'on' ? btn(t('add.off'), () => setFeature(f.id, false), 'ghost', { 'data-k': 'f-' + f.id }) : btn(t('add.on'), () => setFeature(f.id, true), 'primary', { 'data-k': 'f-' + f.id })))),
    h('p', { class: 'sub after' }, t('add.free'))),
]
function addOffer() {
  const f = STATE.features.find((x) => x.id === OFFER.id), name = t(`feature.${f.id}.name`)
  return [head(name, { back: OFFER.back ?? (() => go('add')) }), h('div', { class: 'body' }, h('div', { class: 'say' }, h('h3', {}, t(`feature.${f.id}.body`)), h('ul', {}, [1, 2, 3].map((n) => h('li', {}, svg('check'), t(`feature.${f.id}.can_${n}`)))), h('p', { class: 'sub' }, t(`feature.${f.id}.need`)),
    h('div', { class: 'buy' }, f.state === 'on' && priceMark(f), f.state === 'on' ? bigBtn(t('add.open', { name }), () => go(f.id)) : bigBtn(t('add.on'), () => setFeature(f.id, true)), h('p', { class: 'sub' }, t('add.free'))),
    OFFER.back && h('p', { class: 'sub going' }, svg('circle-check'), t('add.kept'))))]
}
const addName = () => STATE.features.every((f) => f.state === 'on') ? 'tab.manage' : 'tab.add'
const addTab = () => UI.view === 'offer' && OFFER ? addOffer() : addList()
