// The board: one button for each cell. Only what changed is drawn, so that the focus and the press under the finger stay.
const NAMES = { '#': 'covered', F: 'flag', 0: 'empty', '*': 'mine', X: 'boom', W: 'wrong' }
const GRID = { game: null, lang: null, skin: null, wide: 0, cells: '', nodes: [], at: 0, state: null }
const LARGEST = 54
const SMALLEST = 22

function cellName(c, i) {
  const place = { row: Math.floor(i / GRID.wide) + 1, col: (i % GRID.wide) + 1 }
  return isNumber(c) ? t('cell.number', { ...place, n: Number(c) }) : t(`cell.${NAMES[c]}`, place)
}

/** `from`: the cell that was pressed. What opens spreads from there. */
function drawBoard(game, skin, from = null) {
  const box = byId('board')
  const fresh = GRID.game !== game.id || GRID.lang !== lang || GRID.skin !== skin
  if (fresh) {
    if (GRID.game !== game.id) GRID.at = Math.floor(game.high / 2) * game.wide + Math.floor(game.wide / 2)
    Object.assign(GRID, { game: game.id, lang, skin, wide: game.wide, cells: '' })
    GRID.nodes = [...game.cells].map((_, i) => h('button', { type: 'button', class: `cell${isOdd(i, game.wide) ? ' odd' : ''}`, 'data-at': i, tabindex: i === GRID.at ? 0 : -1, style: placeOf(i, game.wide, game.high) }))
    box.style.setProperty('--wide', game.wide)
    box.style.setProperty('--ghost', ghost(skin))
    box.replaceChildren(...GRID.nodes)
    fit()
  }
  box.setAttribute('aria-label', t('board.label', { wide: game.wide, high: game.high }))
  // Only a game that ends before the eyes of the person is celebrated, not one that is opened again.
  const ended = !fresh && GRID.state !== game.state && (game.state === 'won' || game.state === 'lost')
  box.classList.toggle('ended', ended || (!fresh && box.classList.contains('ended')))
  GRID.state = game.state
  box.dataset.state = game.state
  const origin = from ?? GRID.at
  const [r0, c0] = [Math.floor(origin / game.wide), origin % game.wide]
  for (let i = 0; i < game.cells.length; i++) {
    const c = game.cells[i]
    if (c === GRID.cells[i]) continue
    const node = GRID.nodes[i]
    node.setAttribute('aria-label', cellName(c, i))
    fill(node, c, skin)
    node.classList.remove('pop', 'refuse')
    if (!fresh && c !== '#') {
      const far = Math.hypot(Math.floor(i / game.wide) - r0, (i % game.wide) - c0)
      node.style.setProperty('--wait', `${Math.min(Math.round(far * (game.state === 'lost' ? 28 : 14)), 420)}ms`)
      void node.offsetWidth
      node.classList.add('pop')
    }
  }
  GRID.cells = game.cells
  roundOff(GRID.nodes, game.cells, game.wide)
  GRID.nodes.forEach((node, i) => node.classList.toggle('pressed', i === game.lost_by))
}

/** Cells as large as the window allows. Below the smallest size the board scrolls. */
function fit() {
  if (!GRID.wide) return
  const app = byId('app')
  const inside = (node) => {
    const { paddingTop, paddingBottom, paddingLeft, paddingRight, rowGap } = getComputedStyle(node)
    return { x: parseFloat(paddingLeft) + parseFloat(paddingRight), y: parseFloat(paddingTop) + parseFloat(paddingBottom), gap: parseFloat(rowGap) || 0 }
  }
  const [out, panel, area] = ['app', 'panel', 'area'].map((id) => inside(byId(id)))
  const tall = (id) => byId(id).offsetHeight
  const wide = app.clientWidth - out.x - panel.x - area.x
  const high = app.clientHeight - out.y - 2 * out.gap - tall('top') - tall('foot') - panel.y - panel.gap - tall('bar') - area.y
  const cell = Math.max(SMALLEST, Math.min(LARGEST, Math.floor(Math.min(wide / GRID.wide, high / (GRID.nodes.length / GRID.wide)))))
  app.style.setProperty('--cell', `${cell}px`)
  // What stands around the board is as wide as the board, or as its own buttons need on one line.
  const row = [...byId('top').children].reduce((sum, node) => sum + node.offsetWidth + 12, 0)
  app.style.setProperty('--field', `${Math.max(row, cell * GRID.wide + panel.x + area.x)}px`)
}
// In the next frame: what fit() sets can change the size of what is watched.
const sizes = new ResizeObserver(() => requestAnimationFrame(fit))
for (const id of ['app', 'top', 'foot']) sizes.observe(byId(id))

const around = (i) => GRID.nodes.map((_, j) => j).filter((j) => j !== i && Math.abs(Math.floor(j / GRID.wide) - Math.floor(i / GRID.wide)) <= 1 && Math.abs((j % GRID.wide) - (i % GRID.wide)) <= 1)
const near = (i) => around(i).map((j) => GRID.nodes[j])
/** Shows which covered cells a number speaks of. */
let shown = []
function showNear(i = null) {
  for (const node of shown) node.classList.remove('near')
  shown = i !== null && isNumber(GRID.cells[i]) ? near(i).filter((node) => node.dataset.c === '#') : []
  for (const node of shown) node.classList.add('near')
}
/** A number that does not have all its flags yet opens nothing. It says so instead of staying still. */
function refuse(i) {
  if (!isNumber(GRID.cells[i])) return
  const beside = near(i)
  if (!beside.some((n) => n.dataset.c === '#') || beside.filter((n) => n.dataset.c === 'F').length === Number(GRID.cells[i])) return
  for (const node of [GRID.nodes[i], ...beside.filter((n) => n.dataset.c === '#')]) {
    node.classList.remove('pop', 'refuse')
    void node.offsetWidth
    node.classList.add('refuse')
  }
}

function focusCell(i) {
  GRID.nodes[GRID.at]?.setAttribute('tabindex', '-1')
  GRID.at = i
  GRID.nodes[i].setAttribute('tabindex', '0')
  GRID.nodes[i].focus({ preventScroll: false })
}

/** `on.press(at, trusted)` and `on.flag(at, trusted)`. A press that did not come from the person has `trusted` false. */
function listenBoard(on) {
  const box = byId('board')
  const at = (e) => { const cell = e.target.closest?.('.cell'); return cell ? Number(cell.dataset.at) : null }
  box.addEventListener('click', (e) => {
    const i = at(e)
    // A click with Control is the right click of a Mac.
    if (i === null || (e.ctrlKey && /Mac/.test(navigator.platform))) return
    // WebKit does not focus a button that is clicked. A press of the assistant leaves the focus where the person is.
    if (e.isTrusted) focusCell(i)
    if (GRID.state === 'playing') refuse(i)
    on.press(i, e.isTrusted)
  })
  box.addEventListener('pointerdown', (e) => { if (e.button === 0 && GRID.state === 'playing') showNear(at(e)) })
  for (const end of ['pointerup', 'pointercancel', 'blur']) addEventListener(end, () => showNear())
  box.addEventListener('contextmenu', (e) => {
    e.preventDefault()
    const i = at(e)
    if (i !== null) on.flag(i, e.isTrusted)
  })
  box.addEventListener('keydown', (e) => {
    const i = at(e)
    if (i === null || e.metaKey || e.ctrlKey || e.altKey) return
    const [row, col, high] = [Math.floor(i / GRID.wide), i % GRID.wide, GRID.nodes.length / GRID.wide]
    const to = { ArrowLeft: col > 0 && i - 1, ArrowRight: col < GRID.wide - 1 && i + 1, ArrowUp: row > 0 && i - GRID.wide, ArrowDown: row < high - 1 && i + GRID.wide }[e.key]
    if (to !== undefined) {
      e.preventDefault()
      if (to !== false) focusCell(to)
    } else if (e.code === 'KeyF' && !e.repeat) {
      e.preventDefault()
      on.flag(i, e.isTrusted)
    }
  })
}
