# Contributing a plugin

What a plugin is made of. In which order to work, how to try it in the app, the contract every plugin keeps and what makes one good
(design, use, code, speed, its page) are in [HARNESS.md](./HARNESS.md).

1. `npm run harness -- new <id> --apps tting-os` makes `plugins/<id>` from `plugins/hello`, which is written in Rust, and lists what is still
   the example. The folder name equals `id` (`^[a-z][a-z0-9_]{1,40}$`). What to keep and what to replace in it:

   | File | In your plugin |
   |---|---|
   | `src/app.rs` | keep the frame, replace the methods, `call` and `left_out`. The app's protocol, texts, storage and cards come from `kit/rust` |
   | `src/greet.rs` · `migrations/` | replace with your own data. Your first migration is `0001`: hello has more because it was released before |
   | `src/reader.rs` | replace the instructions and the checks. Keep the order: ask the model, check what it said, go on by rules without it |
   | `src/tools.rs` | replace the tools: one that reads and one that changes for [each kind of thing](./HARNESS.md#one-tool-for-one-kind-of-thing), each action with the methods it `covers`. What cannot be taken back keeps `asks: true` and its card. `DATA` names the tools of every table |
   | `ui/core.js` | keep unchanged: messages, texts and elements, the same in every plugin |
   | `ui/place.js` | with more than one screen: the app's back and forward go through them (see [HARNESS.md](./HARNESS.md#where-the-person-is)) |
   | `ui/parts.js` | your own helpers and icons |
   | `ui/widget.*` | replace with the widgets your data asks for (see [HARNESS.md](./HARNESS.md#widgets)) |
   | `ui/main.js` · `ui/style.css` | replace with your own screen and look. Do not start from another plugin's screen. Use the app's color variables for the base and add your plugin's own colors and inline SVG pictures, each with a light and a dark value (see [HARNESS.md](./HARNESS.md#design)) |
2. Every text a person reads is a `$t:<key>` reference: `name`, `description`, `menu.label`, each setting's `label`,
   `description` and `optionLabels`. Put the text in `locales/<lang>.json` for all seven languages.
   Messages use ICU MessageFormat, for example `{count, plural, one {# file} other {# files}}`.
   Japanese, Chinese and Korean need only `other`; Spanish, French and Portuguese need `one` and `other`
   (`many` is recommended and reported as a warning).
3. Brand names that stay the same in every language go in `locales/_untranslated.json` as a list of keys.
4. A UI (`ui/`) renders all text from the locale files it receives in the `init` message. Static HTML text fails the gate.
   In tting-os, `app` gives the plugin an icon in the Dock, its own window and its widgets (see
   [HARNESS.md](./HARNESS.md#what-the-manifest-says)). In tting-task-manager a plugin with `ui` and `menu` gets one item in the
   `Extensions` group of the app sidebar, labelled `menu.label`. A plugin with widgets has both, also when it is all widgets.
   `menu.section` must be a string (`"tools"`), but it does not choose where the item goes.
5. If the plugin compiles, add `build.mjs`. It is called as `node build.mjs --platform <platform> --out <dir>` and must
   write `bin/` into `<dir>`. Without it, the plugin's own `bin/` is bundled and `platforms` should be `["any"]`.
6. Declare what the plugin touches in `permissions` (`network` hosts, `filesystem`, `run` executables) and other plugins
   or MCP servers it needs in `requires` (see [Connecting plugins](#connecting-plugins)). `network` names every host the code
   knows; `*` is only for addresses a person gives, and the known hosts stand beside it. What a plugin may send and how it
   keeps what comes in from doing harm is in [HARNESS.md](./HARNESS.md#security). Never add OAuth client secrets: third-party MCP connections are made by the app.
7. Keep the plugin's data in its own SQLite file, whose path is in `TTING_TASK_MANAGER_PLUGIN_DB` (also `host.db_path`).
   tting-os passes the same variables as `TTING_OS_*`, so read both names. `plugin_kit::app_env` does.
   Put schema changes in `migrations/NNNN_<name>.sql` (numbered 1, 2, 3 …, add-only): the app applies them to that
   file only, in one transaction, and records the number in `PRAGMA user_version`. App data comes only through `host.*`,
   and what the plugin keeps goes out only through its MCP tools (see
   [HARNESS.md](./HARNESS.md#everything-it-keeps-through-mcp)).
   The plugin runs in an OS sandbox: it can read its bundle, read and write its data folder (`TTING_TASK_MANAGER_PLUGIN_DATA`,
   temporary files go in its `tmp/`) and the vaults its `filesystem` permission names, and reach the network only when
   `permissions.network` is not empty. It cannot start programs itself; `host.run` runs the `permissions.run` ones
   outside the sandbox. Its screen loads and sends only to its own files and the hosts of `permissions.network`.
8. A plugin that is for tting-task-manager too can draw a view in a slot of an app screen with `contributes.views`
   (`{ "slot", "id", "label": "$t:…", "icon", "entry": "ui/…", "order", "replaces"? }`; `entry` lives in the UI folder).
   The app has six slots:

   | Slot | Screen |
   |---|---|
   | `tasks.view` | Task |
   | `today.view` | Today |
   | `people.view` | People |
   | `note.view` | Note |
   | `graph.view` | Graph |
   | `trigger.view` | Automations |

   App data the plugin reads or changes is declared in `permissions.app`, with an optional `permissions.reasons` entry
   per scope:

   - scopes: `tasks:read`, `tasks:write`, `today:read`, `runs:read`, `chat:read`, `chat:write`, `notes:read`,
     `notes:write`, `memory:read`, `memory:write`, `people:read`, `people:write`, `models:read`, `automations:read`,
     `automations:write`
   - person-only actions: `app.finish`, `app.delete`, `runs.start`, `outputs.release`, `chat.send`, `note.purge`,
     `note.empty_trash`, `schedules.save`, `jobs.save`, `jobs.run_now`, `runs.start_many`, `settings.set_loop`
   - from tting-task-manager 0.1.158 and tting-os 0.1.8: `process:read`, and the person-only `process.end` and `process.slow`

   The server calls the app with `host.call { method, args }`, the view with a `host` message; person-only actions pass
   only from the view. `process.end` and `process.slow` also pass once from the server, while a tool call the person
   approved on its card runs. The app's own screens fill the same six slots: see
   [`apps/src/plugins/window/plugin.json`](https://github.com/VMS-Holdings/tting-task-manager/blob/main/apps/src/plugins/window/plugin.json)
   in the tting-task-manager repository.
9. Give the plugin its page in the app: `about/about.json` lists `screens`, `good`, `steps` and `flow`, with every text as
   `$t:<key>` from `about/<lang>.json`. `short.title` is the line the video of the page opens with, and the video shows the `steps`.
   Name every program, account or key a person needs first, and what works without it. Sample data must be made up: no real company, person or article. See
   "The plugin's page" in the [README](./README.md) for the commands.
10. Bump `version` and write what changed for the person using the plugin under `## <version>` in `CHANGELOG.md`. The app
    shows that text before the person updates. Then run `npm run check`, `npm test` and `npm run harness -- check <id> --run`.

A plugin in another language than Rust can stay out of `kit/rust`: replace `Cargo.toml` and `build.mjs`, and answer the same
messages. The contract and its checks are the same.

Bundles may contain only `plugin.json`, `bin/`, `ui/`, `skills/`, `locales/`, `scripts/`, `migrations/` and license files.
Key files and `.env` files are rejected.

## Connecting plugins

Each plugin keeps its own SQLite file and cannot open another one's. A plugin that needs something another plugin already
has asks for it, and what answers is an MCP tool of the other plugin. When you plan or change a plugin, run `npm run connections`, which lists
every call plugins give each other, and ask two things: does the person type in something another plugin already keeps,
and does this plugin keep something others would ask for?

To give something, name a tool of the plugin that only reads in `gives()` of the server, and in `provides`:

```json
"provides": [{ "method": "budget_month_total", "about": "Income and spending of one `month` (YYYY-MM): ..." }]
```

The assistant and the other plugin then get the same answer from the same tool. Calls named `share.*` and `state` in the list are
from before that. They stay as they are until their plugin moves to version 2 of the contract.

To ask, name the plugin, the versions and the calls in `requires.plugins`, then call `host.plugins.call { id, method, args }`:

```json
"requires": { "plugins": [{ "id": "household_budget", "range": "^0.1", "methods": ["budget_month_total"] }], "mcp": [] }
```

`about` says what the arguments are and what comes back, since it is all another author sees. `npm run check`
fails when the two sides do not fit.

The plugin that gives:

- Give a tool that returns only what is asked for. Do not hand over the `state` of the screen: it changes with the screen.
- Only read in it. A tool that adds, changes or deletes never goes into `provides`.
- Leave sample data out. Send the currency with every amount, in its smallest unit.
- Leave out what the other side has no use for, above all what is private: a total instead of single entries or one person's pay.
- What a released tool returns only grows. Changing or removing a field needs a new name.

The plugin that asks:

- Show what came as a suggestion or a view, and say which plugin it came from. It is saved only when the person presses for it.
- When single rows are taken over, keep the other plugin's id and the row's id, so that the same row is not offered or counted twice.
- Work without the other plugin. Not installed, turned off or too old is no error: show nothing.
- Wait 5 seconds at most and never hold up the screen. When no answer comes, show the last one with its date.
- Do not add up amounts in different currencies.
- Asking for a new plugin or call changes `requires`, so the app asks the person to agree again at the update. Put a plugin's new connections into one version.

To copy from: `src/budget.rs` of `savings_goals` for one value that is suggested, `household_budget_month_total` in `src/tools.rs` of
`household_budget` for the side that gives, and `src/others.rs` of `calendar` for many places at once.
Test the answer, no answer, and each way the other plugin can be missing.
