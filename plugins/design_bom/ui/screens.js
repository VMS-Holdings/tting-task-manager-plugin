// What every screen file needs before the frame starts: the state, and the list of screens.
let S = null
const SCREENS = {}
/**
 * nav: the menu entry it belongs to. load(args): reads what it needs. draw(data): fills #main.
 * dirty(): something typed is not saved. leave(): forgets it.
 */
const screen = (name, parts) => { SCREENS[name] = parts }
const NOW = { name: 'home', args: {}, data: null, past: [] }
