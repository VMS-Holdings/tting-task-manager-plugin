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
  example_left: { seen: 'files', fix: 'replace it with your own' },
  no_apps: { seen: 'files', since: 2, fix: 'add "apps" with the lowest version of each app it is made for: { "tting-os": "0.1.0" }, and "tting-task-manager" when it works there too' },
  no_widget: { seen: 'files', since: 2, fix: 'add "widgets" to "app": one for each question the data answers at a glance, as plugins/hello does' },
  no_short: { seen: 'files', since: 2, fix: 'give about/about.json its "steps" and "short": { "title": "$t:short.title" }: the video of the page is filmed from them' },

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
  stays: { seen: 'process', fix: 'end when dispose comes' },
  noise: { seen: 'process', fix: 'write logs to stderr: stdout is the connection to the app' },
  unreached: { seen: 'process', since: 2, fix: 'name the tools that read and change it under `data` in the answer to activate, or give the reason in `why`' },
  not_a_tool: { seen: 'process', since: 2, fix: 'give other plugins a tool that only reads, by its name' },

  screen_blank: { seen: 'screen', fix: 'draw after `init`, also when the storage is empty' },
  screen_error: { seen: 'screen', fix: 'correct the error in the screen' },
  screen_key: { seen: 'screen', fix: 'add the text to locales/, or correct the key' },
  stale: { seen: 'screen', fix: 'give `start` of ui/core.js a `reload` that reads the data and returns the function that draws it' },
  no_place: { seen: 'screen', fix: 'call `markPlace` of ui/place.js where the screen is drawn, with the place it shows' },
  no_return: { seen: 'screen', fix: 'draw the place `onPlace` of ui/place.js is given, also when it comes with `init`' },
  unnamed_live: { seen: 'screen', fix: 'give it a text, or aria-label with a $t text' },
  open_secret_live: { seen: 'screen', fix: 'put data-tting-private on it or around it' },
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
