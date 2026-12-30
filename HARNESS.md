# Making plugins with the harness

The way from an idea to a plugin people use, and back again when they report something. Plugins look different from each
other and behave the same: the app's assistant can see and press every screen, reads and changes the same data as the
person, and asks before anything that cannot be taken back.

Plugins are made for **tting-os**, and tried and checked there. One whose screen is useful on its own runs in
**tting-task-manager** too. The two stay separate apps: tting-os has the desktop with widgets, windows and files,
tting-task-manager has the work with tasks. Which of them a plugin is for is decided [before it is built](#which-app).

What a manifest holds, how texts and permissions work and how plugins ask each other is in [CONTRIBUTING.md](./CONTRIBUTING.md).
Every command below is `npm run harness -- <command>`; without one it prints them all.

## Stages

A stage is over when what is in the last column is there. `harness/roles.json` names the role skills of the app that help at
each stage, and the ones that know the field of the plugin's `category`. Use them from the start, not only at the evaluation.

| Stage | Do | Over when |
|---|---|---|
| Plan | Write down who does which task today, the first case the plugin solves from start to end, and what it leaves out. Read [`plugins/CONNECTIONS.md`](./plugins/CONNECTIONS.md) for what other plugins already keep. Then decide [which app](#which-app) it is for, list what it stores, and [which widgets](#widgets) sum that up | Someone else can say from it what the first screen and each widget show |
| Build | `new <id> --apps … --name "…" --category …`, then replace the example part by part | `cargo test` passes, `check <id>` is quiet |
| Try in the app | `dev <id>`: work with the plugin attached to tting-os | The first case works by hand, and again by asking the assistant only. Each widget is on the desktop and right at every size |
| Evaluate | `check <id> --run`, `eval <id>`, then look at each `bad`, `part` and `person` mark yourself | Nothing is `bad`, and what stays `part` has its reason in the pull request |
| Release | The plugin's page with its video, the notes in `CHANGELOG.md`, `npm run check`, a pull request | A person has looked at it and merged. Merging releases |
| Maintain | See [Maintaining](#maintaining) | |

A plugin that takes its shape from an existing service starts with the `create-to-plugin` skill instead of `new`. It copies the
same example, so the contract and every other stage hold for it too.

## Which app

`new` asks for it with `--apps` and has no default:

| `--apps` | When |
|---|---|
| `tting-os` | It needs what only tting-os has: widgets, the desktop, windows, files. A service that is all widgets is one of these, and nothing has to be made for tting-task-manager |
| `tting-os,tting-task-manager` | Its screen does the whole work on its own, without a widget |

It is written in `plugin.json` as `apps`, with the lowest version of each app, and the apps show it where they list the plugin:

```json
"apps": { "tting-os": "0.1.0", "tting-task-manager": "0.1.150" },
"minAppVersion": "0.1.150"
```

tting-task-manager decides by `minAppVersion`, so it is the same version as in `apps`. In a plugin that is for tting-os only it is
`99.0.0`, and tting-task-manager does not install it.

## The contract

`"harness"` in `plugin.json` says which version of this contract a plugin keeps in full: `2` is what this document asks for, and
`new` writes it. A plugin with `1` is from before `apps`, widgets, `data` and the video. It is checked by the rules it was made with,
and `check` only tells what `2` asks for on top. The apps do not read the number: a plugin builds, installs and runs the same with
either.

### What the manifest says

- `apps` and `minAppVersion`: see [Which app](#which-app).
- `app` holds the plugin's icon, the size it needs and its widgets. In tting-os it gives the plugin an icon in the Dock, its own
  window and what a person can put on the desktop. tting-task-manager shows every plugin on a screen of its own and does not read it.

  ```json
  "app": {
    "icon": "notebook-pen", "tile": "teal", "dock": true, "window": { "width": 1080, "height": 720 },
    "widgets": [{ "id": "due", "title": "$t:widget.title", "entry": "ui/widget.html", "w": 2, "h": 1 }]
  }
  ```

  `icon` is one of `ICONS` in `scripts/lib.mjs`, `tile` one of `amber` `coral` `green` `blue` `teal` `rose` `slate` `ink`. Choose the
  window size at which the first screen fits without scrolling sideways.
- `permissions.app` names what the plugin reads and does in the app. `process:read`, `process.end` and `process.slow` are in
  tting-task-manager only: a plugin that names one of them does not start in tting-os.

### Widgets

A widget sums up what the plugin keeps, on the desktop of tting-os. How many there are follows from the data: go through what the
plugin stores, and for each part write the question a person asks several times a day without wanting to open anything. "What is due
today?" and "How much is left this month?" are two widgets. A part nobody asks about gets none. Most plugins have one to three;
the app takes 8.

- `w` and `h` are cells, 1 to 4. The widget gets `148 × w − 20` by `148 × h − 62` pixels under its title, and the person can change
  the size: draw as many lines as fit, and never a scrollbar.
- `init` comes with `route: { widget, compact }`. `compact` is the size of one cell: show the one number or word that answers.
- The app draws the card and the title. Leave `html` and `body` transparent.
- Pressing something opens the plugin: `post({ kind: 'go', route: { screen: 'plugin', key: '<id>' } })`.
- Say what an empty storage means, and give `start` a `reload`, so that it follows what the person and the assistant change.

`ui/widget.*` of `plugins/hello` is one to start from.

### What the server tells the app

The answer to `activate` has, next to `methods` and `tools`:

| Field | Holds |
|---|---|
| `asks` | The methods a person must allow each time the assistant presses for them on the screen: what cannot be taken back or leaves the computer. `[]` when there are none |
| `covers`, in each tool | The methods the tool does the work of |
| `left_out` | `{ "<method>": "<why there is no tool for it>" }` |
| `data` | `{ "<table>": { "reads": ["<tool>"], "changes": ["<tool>"], "why": "" } }`, every table of the storage |

Every method is in the `covers` of a tool or in `left_out`. A call another plugin asks for (`provides`) needs neither. With
`kit/rust` you declare `covers` and `asks` where the tool is written, and the answer is put together from that:

```rust
Act { name: "delete", does: "Removes 1 to 100 greetings.", needs: &["ids"], asks: true, covers: &["delete"] },
```

An action with `asks` shows a card with exactly what will change, and runs only if that is still the same when the person says yes.

### Everything it keeps, through MCP

A plugin keeps its data in its own SQLite file. Nobody else opens that file: the app, its assistant, assistants outside the app and
other plugins all go through the plugin's MCP tools. So the tools have to reach all of it. For each table `data` names the tools
that read it and the ones that change it, and `check --run` holds that against the tables there are:

```rust
fn data(&self) -> &'static [Table] {
    &[
        Table { name: "greetings", reads: &["hello_greetings"], changes: &["hello_greet", "hello_edit"], why: "" },
        Table { name: "seen", reads: &["hello_greetings"], changes: &[], why: "Counted by the plugin itself when a list is opened." },
    ]
}
```

`why` is for a table that no tool reads or changes, and has to be true: a cache, a counter, what a model must not see. "Only on the
screen" is no reason.

Other plugins get tools as well. Name one that only reads in `gives()` of the server and in `provides` of `plugin.json`
([Connecting plugins](./CONTRIBUTING.md#connecting-plugins)).

### What the screen shows the assistant

The app puts a reader into the frame. It sees what a person using a screen reader gets, so there is no API to call:

- Everything that can be pressed is a `<button>`, a link or a field, and has a name: its text, `aria-label` or `title`.
- What is chosen says so with `aria-selected`, `aria-pressed`, `aria-current` or `aria-checked`, not only with a class.
- `data-tting-private` on an element keeps everything in it from the assistant. Put it on secrets.
- What a tool changes shows on the open screen at once. The app says so to the screen, and `ui/core.js` calls the `reload` you give
  to `start`: it reads the data and returns the function that draws it. What the person is typing, the cursor and the scroll position stay.
- What cannot be taken back asks first with `confirmAsk`, and its method is in `asks`. When the person has just said yes there, the
  app does not ask a second time.

### Where the person is

The app's back and forward buttons go through the places inside a plugin as well. A plugin with more than one screen has
`<script src="place.js"></script>` after `core.js`, and `sync` puts the file there:

```js
// Where the screen is drawn: which place it shows.
markPlace(U.item ? `items/${U.item}` : U.tab)

// Before `start`: the app went back or forward, or opens the plugin at a place. '' is the first screen.
onPlace((at) => {
  const [tab, item] = at.split('/')
  Object.assign(U, { tab: TABS.includes(tab) ? tab : TABS[0], item: item ?? null })
  if (S) draw()
})

start({ init(m) { placeFrom(m); load() }, route: placeFrom })
```

- A place is what a person would call another screen: a tab, a page, an opened item, also when it opens beside its list. A filter, a
  sort order, a dialog, a menu and a row that is only marked are none.
- What opens from a place has it as its beginning: `items`, then `items/42`. The plugin's own back button goes to `items` as always,
  and the app takes that as its way back.
- Names of screens and ids go in, never what a person wrote. What is not saved yet has `new` for its id. `items/42` then takes the
  place of `items/new`, and the way back does not lead to an empty form.
- A place that is over, such as the questions of a test once its result is shown, gives way with `markPlace(at, true)`.
- When something not saved stands in the way, ask as the plugin's own buttons do. If the person stays, call `markPlace` again with the
  place that is still open. An open dialog closes first.
- In an app that does not know places the plugin moves by itself, as before.

### What every plugin has in common

`kit/` holds it once. `kit/rust` is a crate the server depends on by path: the connection to the app, `host.*`, storage, texts,
tools with their cards, and the MCP server for assistants outside the app. `kit/ui/core.js` is copied into `ui/` unchanged,
because a bundle holds all its files; keep your own helpers in another file. `kit/ui/place.js` is copied the same way into a plugin
with more than one screen. `kit/build.mjs` compiles for each platform.

A change to the kit reaches people only with the next version of each plugin. After one, run `sync` on the plugins that use it,
and `check --run` on them. When three plugins needed the same helper, move it into the kit.

### The checks

`check` reads the files, `check --run` also runs the plugin on an empty storage, without a model and with a browser that opens its
screen. Pull requests run both, and `npm run check` runs the first on every plugin.

| Seen in | Rules |
|---|---|
| The files | `no_app` · `no_apps` · `no_widget` · `no_short` · `unnamed` · `unseen` (pressed, but not a button) · `unmarked` (chosen by its class only) · `open_secret` · `kit_core` · `kit_place` · `example_left` |
| The process | `no_start` · `no_tools` · `bad_tool` · `no_asks` · `uncovered` · `stray` · `unasked` · `undeclared_call` · `mcp_asks` · `mcp_down` · `takes_unknown` · `sample_fails` · `runs_unasked` · `deaf` · `stays` · `noise` · `unreached` (a table without tools) · `not_a_tool` (given to other plugins) |
| The screen | `screen_blank` · `screen_error` · `screen_key` · `stale` · `no_place` · `no_return` · `unnamed_live` · `open_secret_live` · `widget_cut` |

`no_apps`, `no_widget`, `no_short`, `unreached`, `not_a_tool` and `widget_cut` came with version 2 of the contract.

With `--run` the check goes to each tab, presses one button of each kind there, and lets the app lead back and forward each time the
plugin has told another place. It lists the ways it went under `[places]`, with the presses that changed most of the screen and told
no place: read them, since only you know which of them is another screen. Each widget is drawn at its size in all seven languages,
empty and with the sample data.

Each finding says how to correct it. A finding that is wrong is a bug of the harness: correct the rule in `scripts/harness/`
and add the case to `scripts/test/harness.test.mjs`.

Plugins from before the contract are in `harness/debt.json` with what they lack, as a number for each rule. The checks stop a
change that makes a number larger. After making one smaller, run `debt <id>`. When none is left, add `"harness": 1`, or `2` when it
keeps the rest too: from then on the plugin has no debt. `drift` shows how far the common files of each plugin are from the kit.

## Attached to the app

`dev` builds for your computer only, copies the plugin into `.cache/dev/<id>` laid out like its bundle, and names that folder in
`<home>/plugins/dev.json`:

```json
{ "dirs": ["/absolute/path/to/.cache/dev/work_notes"] }
```

The app reads the file while it runs, attaches and detaches the folders, and starts a plugin again when its files change. `<home>`
is `TTING_HOME`, or `~/.tting-os`, where tting-os keeps its data. Work on a home of its own (`--home`) when your real data should
stay out of it. `--home ~/.tting` attaches it to tting-task-manager instead, for a plugin that is for both.

Try both ways in: press through the first case, then ask the assistant for the same thing, once with the plugin's screen open and
once from another screen. Put each widget on the desktop, make it small and large, and change something in the plugin while you look
at it. What the assistant could not find on the screen has no name; what it could not do has no tool.

## Evaluation

`eval <id>` asks the questions in `harness/criteria.json` with the role skills as the measure: five skills for every plugin, and
the ones of its category. A model marks each question `good`, `part` or `bad` and quotes the place that decides it. Code looks up
the quote and counts the score. A mark whose quote is not there, and a question the evidence cannot settle, becomes `person`.

It needs `claude` signed in and a checkout of the app next to this repository (or `--skills <its apps/skills>`). It spends 3 dollars
at most; set `--budget` and `--model` to change that.

The result is `plugins/<id>/EVAL.json`: version, score, and for each question the mark, the place and the reason. Commit it. It
stays out of the bundle. A model's marks are a list of places to look at, not a measured quality: go through them, write your own
mark into `"person"` where you see it differently, and count again with `eval <id> --recount`. Scores of two versions of the
criteria are not compared. A low score does not stop a pull request; the person who merges reads it.

## Publishing

**As an official plugin.** Open a pull request here. After the merge it is built, signed and listed for everyone, with the apps it
is for. Its page opens with a short video of the first case: `scripts/about/make.mjs` films it from the `steps` of the page, and
the `plugin-short` skill says what makes it worth watching.

**From your own repository.** Fork this one, or make one with the same layout, and add its GitHub address in the app. It may be
private, and it needs no signature. The app shows where a plugin comes from before it installs it, and keeps one installation for an
id, so choose an id no official plugin has. A zip or a folder can be installed directly too. All of it is under **Settings →
Plugins** in the app.

## Maintaining

1. **Report.** A person tells the app's assistant what went wrong. In tting-task-manager it first looks through the issues and pull
   requests of the repository the plugin came from, and says so when the same thing is already being corrected or a newer version has
   it. Otherwise the report goes to the team's Slack with `Plugin: <id> <version>` as its first line. Make an issue here from it, with
   that line and without the person's own data. For a plugin from a folder, a file or another repository nothing is sent: the
   assistant says where to correct it.
2. **Reproduce** it with made-up data: `dev <id>` on a home of its own.
3. **Add a test that fails** for that reason, in `src/tests.rs` or `scripts/test/<id>.test.mjs`.
4. **Correct** the cause. Look for the same cause in other plugins; when it is in the common part, correct `kit/`.
5. **Check and evaluate again**: `cargo test`, `check <id> --run`, `eval <id>`. No mark goes down.
6. **Open the pull request with `Closes #<issue>` in its text**, so that the merge closes the issue and
   the assistant finds the correction when someone else reports the same.
7. **A person looks** at the change in the app and merges. The app takes the new version by itself and shows its notes, so write in
   them what changed for the one who reported it.

A mistake that could happen in any plugin becomes a rule of `check` or a question of `harness/criteria.json`, so that it is found
without a report the next time.
