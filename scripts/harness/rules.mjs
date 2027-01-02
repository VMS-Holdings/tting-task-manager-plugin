// Every rule of the contract, by the name the checks and harness/debt.json use. `seen`: what is needed to see it.
// `since`: the version of the contract that asks for it, 1 without one. `fix` is what the author reads under a finding.
// HARNESS.md explains the contract itself.
export const RULES = {
  no_app: { seen: 'files', fix: 'add "app": { "icon", "tile", "dock", "window": { "width", "height" } } to plugin.json, as plugins/hello does' },
  unnamed: { seen: 'files', fix: 'give it a text, or aria-label with a $t text' },
  unseen: { seen: 'files', fix: 'make it a <button>, or give it a role and a key handler' },
  unmarked: { seen: 'files', fix: 'say it with aria-selected, aria-pressed, aria-current or aria-checked too' },
  open_secret: { seen: 'files', fix: 'put data-tting-private on it' },
  kit_core: { seen: 'files', fix: 'npm run harness -- sync <id>' },
  kit_place: { seen: 'files', fix: 'npm run harness -- sync <id>' },
  browser_dialog: { seen: 'files', fix: 'ask with confirmAsk of ui/core.js, and say what happened on the screen' },
  moves_all: { seen: 'files', fix: 'name the property that changes, such as `transition: background-color .15s`' },
  moves_on: { seen: 'files', fix: 'switch it off in `@media (prefers-reduced-motion: reduce)`' },
  no_page: { seen: 'files', fix: 'make about/ as plugins/hello has it: "The plugin\'s page" in README.md' },
  untold: { seen: 'files', fix: 'name it on the page in the step where it is needed, with what works without it' },
  no_tests: { seen: 'files', fix: 'test the calculation, the dates or the approval the plugin stands on, in src/tests.rs' },
  example_left: { seen: 'files', fix: 'replace it with your own' },
  no_apps: { seen: 'files', since: 2, fix: 'add "apps" with the lowest version of each app it is made for: { "tting-os": "0.1.0" }, and "tting-task-manager" when it works there too' },
  no_widget: { seen: 'files', since: 2, fix: 'add "widgets" to "app": one for each question the data answers at a glance, as plugins/hello does' },
  no_short: { seen: 'files', since: 2, fix: 'give about/about.json its "steps" and "short": { "title": "$t:short.title" }: the video of the page is filmed from them' },

  runs_text: { seen: 'files', fix: 'build elements with h() of ui/core.js and keep code in files: a text from a mail or a file must never become code' },
  loads_outside: { seen: 'files', fix: 'put the file into ui/: what is loaded from another address can change after the plugin was looked at, and tells that address who uses it' },
  open_frame: { seen: 'files', fix: 'give the frame `sandbox: ""`, or "allow-scripts" when it has to run, and never together with allow-same-origin' },
  unnamed_host: { seen: 'files', fix: 'name the host in `permissions.network`: the person reads there where their data can go. An address that is only opened in the browser or written into a text has `// only a link` on its line' },
  to_tting: { seen: 'files', fix: 'take it out: what a plugin keeps stays on the computer, and what needs the account of the person goes through `host.*`' },
  weak_line: { seen: 'files', fix: 'use https and leave the check of the certificate on' },

  test_fails: { seen: 'code', fix: 'see it with `cargo test` in the folder of the plugin' },
  lint: { seen: 'code', fix: 'see it with `cargo clippy --all-targets` in the folder of the plugin, and correct it rather than allow it' },

  no_start: { seen: 'process', fix: 'see what it writes to stderr: npm run harness -- check <id> --run' },
  no_tools: { seen: 'process', fix: 'list the tools of the plugin under `tools` in the answer to activate' },
  bad_tool: { seen: 'process', fix: 'the app drops this tool: correct its declaration' },
  no_asks: { seen: 'process', fix: 'add `asks`: the methods a person must allow each time, [] when there are none' },
  uncovered: { seen: 'process', fix: 'name the method in `covers` of the tool that does the same, or in `left_out` with the reason' },
  stray: { seen: 'process', fix: 'correct the name or remove it' },
  unasked: { seen: 'process', fix: 'add it to `asks`' },
  undeclared_call: { seen: 'process', fix: 'add the method to `methods`, or remove the call' },
  mcp_asks: { seen: 'process', fix: 'leave the action out of the list the MCP server gives' },
  mcp_down: { seen: 'process', fix: 'answer initialize and tools/list on stdio' },
  takes_unknown: { seen: 'process', fix: 'answer with an error' },
  sample_fails: { seen: 'process', fix: 'make the sample load into an empty storage' },
  runs_unasked: { seen: 'process', fix: 'run it only with the `approved` of its card' },
  deaf: { seen: 'process', fix: 'answer the message, also when there is nothing to do' },
  slow_start: { seen: 'process', fix: 'answer first and do the work after it: the app waits for every plugin when it starts' },
  stays: { seen: 'process', fix: 'end when dispose comes' },
  noise: { seen: 'process', fix: 'write logs to stderr: stdout is the connection to the app' },
  unreached: { seen: 'process', since: 2, fix: 'name the tools that read and change it under `data` in the answer to activate, or give the reason in `why`' },
  not_a_tool: { seen: 'process', since: 2, fix: 'give other plugins a tool that only reads, by its name' },

  sql_breaks: { seen: 'process', fix: 'give the value to SQLite as a parameter (?1). The name of a column or an order comes from a list in the code, and the words of a search go to FTS5 in double quotes, with each quote in them doubled' },
  secret_out: { seen: 'process', fix: 'read a secret with host.secret where it is used. Say only whether there is one, and never write it into an answer, the storage, a file or a log' },

  screen_blank: { seen: 'screen', fix: 'draw after `init`, also when the storage is empty' },
  screen_error: { seen: 'screen', fix: 'correct the error in the screen' },
  screen_key: { seen: 'screen', fix: 'add the text to locales/, or correct the key' },
  stale: { seen: 'screen', fix: 'give `start` of ui/core.js a `reload` that reads the data and returns the function that draws it' },
  no_place: { seen: 'screen', fix: 'call `markPlace` of ui/place.js where the screen is drawn, with the place it shows' },
  no_return: { seen: 'screen', fix: 'draw the place `onPlace` of ui/place.js is given, also when it comes with `init`' },
  unnamed_live: { seen: 'screen', fix: 'give it a text, or aria-label with a $t text' },
  faint: { seen: 'screen', fix: 'take the color of the text and of what is behind it from the same tokens, and look at both themes' },
  sideways: { seen: 'screen', fix: 'let rows wrap or stack (`min-width: 0`, `flex-wrap`, a media query), and let only a table or a board scroll in its own box' },
  small: { seen: 'screen', fix: 'make it at least 24 px on each side with padding, or move it away from the next one' },
  no_focus: { seen: 'screen', fix: 'keep the outline of the browser, or draw one with :focus-visible' },
  raw_value: { seen: 'screen', fix: 'write it as a person reads it: a date in their language, a word for a state, an empty value as a text' },
  slow_call: { seen: 'screen', fix: 'read less at once (a limit, an index), or do it in the background and show how far it is' },
  slow_screen: { seen: 'screen', fix: 'draw what is on the disk first, and bring the rest in after it' },
  restless: { seen: 'screen', fix: 'draw when the app says that something changed, and look at the server only while something runs' },
  open_secret_live: { seen: 'screen', fix: 'put data-tting-private on it or around it' },
  screen_stopped: { seen: 'screen', fix: 'the app does not let a screen do this: keep scripts in files of ui/, and name a host the screen needs in `permissions.network`' },
  text_runs: { seen: 'screen', fix: 'draw the text with h() or textContent. Where the server makes HTML, it escapes & < > " and \' in every value' },
  widget_cut: { seen: 'screen', since: 2, fix: 'show less in the widget, or declare a larger one' },
}

/** The rules a plugin that keeps version `harness` of the contract has to follow. */
export const asked = (harness, rule) => (RULES[rule].since ?? 1) <= (harness ?? 1)

/** `{ rule: how many }` */
export function count(findings) {
  const out = {}
  for (const rule of Object.keys(RULES)) { const n = findings.filter((f) => f.rule === rule).length; if (n) out[rule] = n }
  return out
}
