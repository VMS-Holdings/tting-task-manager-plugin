// Elements that are changed in place instead of being made anew.
/** One listener for each kind of event: drawing again only changes what it does. */
function listen(node, type, work) {
  node.work ??= {}
  if (!(type in node.work)) node.addEventListener(type, (e) => node.work[type]?.(e))
  node.work[type] = work
}
/** Nodes that stay themselves through every drawing. */
const KEPT = new Set()
/** Holds the place of one while a drawing is made: taking the node itself out of the page would lose its cursor. */
const standIn = (node) => Object.assign(document.createComment(''), { real: node })
function seat(node) {
  const walk = document.createTreeWalker(node, NodeFilter.SHOW_COMMENT), found = []
  while (walk.nextNode()) found.push(walk.currentNode)
  for (const c of found) c.replaceWith(c.real)
  return node
}
/** Stands in for the `h` of core.js: `morph` has to know the listeners and the value an element was made with. */
function h(tag, props = {}, ...children) {
  const node = document.createElement(tag)
  const { value, checked, ...rest } = props ?? {}
  // WebKit on a Mac passes over buttons, lists and check boxes with Tab unless they ask for it.
  if (['button', 'select', 'input'].includes(tag)) node.tabIndex = 0
  for (const [k, v] of Object.entries(rest)) {
    if (v == null || v === false) continue
    if (k === 'class') node.className = v
    else if (k.startsWith('on')) listen(node, k.slice(2), v)
    else node.setAttribute(k, v === true ? '' : v)
  }
  for (const c of children.flat(Infinity)) if (c != null && c !== false) node.append(KEPT.has(c) ? standIn(c) : c instanceof Node ? c : String(c))
  if (checked != null) node.checked = !!checked
  if (value !== undefined) node.value = node.was = value ?? ''
  return node
}
const KEYS = ['id', 'data-id', 'data-k', 'data-cell', 'data-day']
const keyOf = (el) => { const k = KEYS.find((name) => el?.getAttribute?.(name)); return k ? `[${k}="${CSS.escape(el.getAttribute(k))}"]` : '' }
const same = (a, b) => a.nodeName === b.nodeName && keyOf(a) === keyOf(b)
function morph(old, next) {
  if (old.nodeType === Node.TEXT_NODE) { if (old.data !== next.data) old.data = next.data; return old }
  // A textarea is stretched by hand and by `grow`.
  const own = (name) => name === 'style' && old.nodeName === 'TEXTAREA'
  for (const { name } of [...old.attributes]) if (!next.hasAttribute(name) && !own(name)) old.removeAttribute(name)
  for (const { name, value } of next.attributes) if (old.getAttribute(name) !== value) old.setAttribute(name, value)
  for (const type of Object.keys(old.work ?? {})) if (!next.work?.[type]) old.work[type] = null
  for (const [type, work] of Object.entries(next.work ?? {})) listen(old, type, work)
  if (old.nodeName !== 'TEXTAREA') fill(old, [...next.childNodes])
  if ('checked' in next && old.checked !== next.checked) old.checked = next.checked
  if (next.was !== undefined) {
    if (old.value !== next.was && (next.was !== old.was || old !== document.activeElement)) old.value = next.was
    old.was = next.was
  }
  return old
}
/** Draws `kids` in `el` by changing what is there. A press, a cursor and letters being composed live through it. */
function fill(el, kids) {
  const olds = [...el.childNodes], used = new Set()
  const now = kids.map((kid) => kid.real ?? kid).map((kid) => {
    const old = KEPT.has(kid) ? kid : olds.find((o) => !used.has(o) && !KEPT.has(o) && same(o, kid))
    if (!old) return seat(kid)
    used.add(old)
    return old === kid ? kid : morph(old, kid)
  })
  for (const old of olds) if (!used.has(old)) old.remove()
  let at = el.firstChild
  for (const node of now) node === at ? at = at.nextSibling : el.insertBefore(node, at)
}
const paint = (id, ...children) => fill(byId(id), children.flat(Infinity).filter((c) => c != null && c !== false).map((c) => c instanceof Node ? c : document.createTextNode(c)))
