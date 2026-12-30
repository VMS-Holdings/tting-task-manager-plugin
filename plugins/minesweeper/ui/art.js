// What stands on the board in each skin. Drawn for this plugin on a 40 by 40 field.
const mineArt = (star = '') => `${star}<g fill="var(--mine2)"><circle cx="20" cy="4.5" r="3"/><circle cx="20" cy="35.5" r="3"/><circle cx="4.5" cy="20" r="3"/><circle cx="35.5" cy="20" r="3"/><circle cx="9" cy="9" r="3"/><circle cx="31" cy="9" r="3"/><circle cx="9" cy="31" r="3"/><circle cx="31" cy="31" r="3"/></g><circle cx="20" cy="20" r="12.5" fill="var(--mine)"/><path d="M8.2 23.5a12.5 12.5 0 0 0 23.6 0 16 16 0 0 1-23.6 0z" fill="#0003"/><ellipse cx="15.5" cy="14.5" rx="4" ry="2.6" transform="rotate(-32 15.5 14.5)" fill="#ffffffc0"/>`
const ART = {
  sea: {
    mine: mineArt(),
    flag: '<ellipse cx="20" cy="33.5" rx="14" ry="3.6" fill="#ffffff80"/><path d="M19 4h2.6v20H19z" fill="#fff"/><path d="M21.6 4.5c4 0 5 2.5 11 2-1.5 2.5-1.5 4 0 6.5-6 .5-7-2-11-2z" fill="#ffd34d"/><path d="M9.5 28.5a10.5 9 0 0 1 21 0c0 3-4.7 5-10.5 5s-10.5-2-10.5-5z" fill="#ff5a36"/><path d="M15.5 20.8a10.5 9 0 0 1 9 0l1.8 12c-3.9.9-8.7.9-12.6 0z" fill="#fff"/>',
  },
  sky: {
    mine: '<path d="M20 1l4 11 11-5-5 11 9 2-9 3 5 11-11-5-4 10-4-10-11 5 5-11-9-3 9-2-5-11 11 5z" fill="#ffcf70"/><circle cx="20" cy="20" r="7.5" fill="#fff4cf"/>',
    flag: '<path d="M20 5c6 4 8 10 8 16l-3 7H15l-3-7c0-6 2-12 8-16z" fill="#fff"/><path d="M12 20l-5 7 1 6 7-5zM28 20l5 7-1 6-7-5z" fill="#ff7a9c"/><circle cx="20" cy="16" r="3.6" fill="#5a6bff"/><path d="M16.5 29h7L20 38z" fill="#ffc24d"/>',
  },
  jelly: {
    mine: mineArt(),
    flag: '<path d="M20 35C8 26 4 20 4 14a8 8 0 0 1 16-2 8 8 0 0 1 16 2c0 6-4 12-16 21z" fill="#fff"/><path d="M20 30.5C10.5 23 8 18.5 8 14.3a4.6 4.6 0 0 1 9.2 0h5.6a4.6 4.6 0 0 1 9.2 0c0 4.2-2.5 8.7-12 16.2z" fill="#ff3d77"/>',
  },
  classic: {
    mine: mineArt(),
    flag: '<g shape-rendering="crispEdges"><path d="M20 6h4v24h-4z" fill="#111"/><path d="M8 13h4v-3h4V7h6v13h-6v-2h-4v-3H8z" fill="#d00000"/><path d="M12 30h18v4H12zM8 33h26v3H8z" fill="#111"/></g>',
  },
}
const WRONG = '<circle cx="29" cy="29" r="10.5" fill="#fff"/><circle cx="29" cy="29" r="8.8" fill="#c8102e"/><path d="m25.4 25.4 7.2 7.2m0-7.2-7.2 7.2" stroke="#fff" stroke-width="2.8" stroke-linecap="round"/>'
const inked = 'stroke="#111" stroke-width="2" fill="none"'
const MOODS = {
  lost: `<path d="m8 10 5 5m0-5-5 5m11-5 5 5m0-5-5 5M10 24c3-4 9-4 12 0" ${inked}/>`,
  won: `<path d="M5 11h22v3c0 3-8 4-9 0h-4c-1 4-9 3-9 0z" fill="#111"/><path d="M10 21c3 4 9 4 12 0" ${inked}/>`,
  on: `<g class="calm"><circle cx="11" cy="13" r="2" fill="#111"/><circle cx="21" cy="13" r="2" fill="#111"/><path d="M9 19c3 6 11 6 14 0" ${inked}/></g><g class="tense"><circle cx="11" cy="12" r="2.5" fill="#111"/><circle cx="21" cy="12" r="2.5" fill="#111"/><circle cx="16" cy="21.5" r="3.5" ${inked}/></g>`,
}
const art = (inside, size = 40) => {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg viewBox="0 0 ${size} ${size}" fill="none">${inside}</svg>`
  return span
}
const shape = (skin, name) => art(name === 'wrong' ? ART[skin].flag + WRONG : ART[skin][name])
const face = (state) => art(`<circle cx="16" cy="16" r="14" fill="#ffd91f" stroke="#111" stroke-width="2"/>${MOODS[state] ?? MOODS.on}`, 32)
/** The flag as a picture for CSS: the cell under the pointer shows it while flags are on. */
const ghost = (skin) => `url("data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40">${ART[skin].flag}</svg>`)}")`

const isNumber = (c) => c >= '1' && c <= '8'
const isUp = (c) => c === '#' || c === 'F'
/** Where a cell lies, for the colors that change over the board. */
const placeOf = (i, wide, high) => {
  const [row, col] = [Math.floor(i / wide), i % wide]
  return `--down:${(row / (high - 1)).toFixed(3)};--over:${(col / (wide - 1)).toFixed(3)};--far:${((row + col) / (wide + high)).toFixed(3)};--any:${((i * 37) % 11) / 11}`
}
const isOdd = (i, wide) => (Math.floor(i / wide) + (i % wide)) % 2 === 1
function fill(node, c, skin) {
  node.dataset.c = c
  node.classList.toggle('up', isUp(c))
  const drawn = { F: 'flag', W: 'wrong', '*': 'mine', X: 'mine' }[c]
  node.replaceChildren(...(isNumber(c) ? [c] : drawn ? [shape(skin, drawn)] : []))
}
/** A covered cell is round where the two cells beside a corner are open, so that what is still covered has a shore. */
function roundOff(nodes, cells, wide) {
  const up = (row, col) => col >= 0 && col < wide && isUp(cells[row * wide + col])
  nodes.forEach((node, i) => {
    if (!isUp(cells[i])) return
    const [row, col] = [Math.floor(i / wide), i % wide]
    const [n, s, w, e] = [up(row - 1, col), up(row + 1, col), up(row, col - 1), up(row, col + 1)]
    const round = [!n && !w, !n && !e, !s && !e, !s && !w].map(Number).join('')
    if (node.dataset.round === round) return
    node.dataset.round = round
    ;['--tl', '--tr', '--br', '--bl'].forEach((name, k) => node.style.setProperty(name, round[k]))
  })
}
