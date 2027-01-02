# tting-task-manager-plugin

Plugins for tting-os, the desktop with an assistant, and for
[tting-task-manager](https://github.com/VMS-Holdings/tting-task-manager), the local-first AI work desktop app for Windows, macOS and Linux.
Every plugin says in `plugin.json` which of the two it is for (`apps`), and tting-os comes first.
Making one starts with [HARNESS.md](./HARNESS.md): the stages from an idea to maintaining it, and the commands for each.

This is the official plugin repository. From here, the apps install only the versions listed in a `registry.json`
signed with the key in [`registry/public-key.txt`](./registry/public-key.txt). To run plugins from a repository of your own,
public or private, see [Your own plugin repository](#your-own-plugin-repository).

## Seven languages or no release

Every plugin ships its UI text in all of these languages ([`languages.json`](./languages.json)):

`en` · `ja` · `zh-Hans` · `ko` · `es` · `fr` · `pt-BR`

The i18n gate checks every plugin on each pull request and again before each release. A plugin that misses a language,
a key, a placeholder or a plural form is not built, not tagged and not released, and it is delisted from the registry
until it is fixed. One open issue labelled `i18n-gate` lists what is missing.

## Where a plugin shows up

In tting-os:

- Dock and window: `app` in `plugin.json` gives the plugin its own icon in the Dock and its own window.
- Desktop: `app.widgets` are the summaries a person can put on the desktop.

In tting-task-manager:

- Menu: a plugin with `ui` and `menu` gets one item in the `Extensions` group of the app sidebar. `menu.section` does not
  choose where the item goes. `"menu.header": "own"` leaves out the app's title bar above the screen, for a plugin that
  draws its own header and side menu (`"app"` is the default).
- Views: `contributes.views` draws in one of six slots — `tasks.view` (Task), `today.view` (Today), `people.view` (People),
  `note.view` (Note), `graph.view` (Graph), `trigger.view` (Automations).

In both:

- List: the Plugins screen puts each plugin under one heading, `category` in `plugin.json`, and names the apps it runs in. Pick one:

  | For | `category` |
  |---|---|
  | A person | `money` · `schedule` (plans and notes) · `study` · `career` (jobs and side work) · `health` · `home` (family and home) · `leisure` · `content` (making content) |
  | A company | `common` (any industry) · `shipping` · `social_enterprise` (and cooperatives) · `manufacturing` · `public_sector` · `education` · `store` |

- Settings: on the app's Plugins screen, in the plugin's detail.

## Layout

```text
languages.json            required languages (same list as the tting-task-manager app)
plugins/<id>/             one plugin: plugin.json · locales/<lang>.json · bin/ · ui/ · skills/ · CHANGELOG.md · build.mjs (optional)
plugins/<id>/about/       the plugin's page in the app: about.json (what it shows) and <lang>.json (its texts)
plugins/hello/            the example every plugin starts from (Rust): storage, a screen, AI, tools with approval cards, tests
kit/                      what every plugin does the same way: a Rust crate for the server, core.js and place.js for the screen, the build
harness/                  data of the harness: role skills for each stage, evaluation questions, what older plugins still lack
registry/public-key.txt   minisign public key of registry.json
scripts/                  checks, i18n gate, packaging, publishing, registry, harness (Node 22, no dependencies)
.github/workflows/        verify · release · registry · secret-scan
```

## Releases

| Tag | Assets |
|---|---|
| `<id>-v<x.y.z>` | `<id>-<ver>-<platform>.tar.gz` and `.sha256` for each platform in `plugin.json` (`windows-x64`, `macos-arm64`, `macos-x64`, `linux-x64`, `linux-arm64`, or `any`) |
| `<id>-about-v<n>` | `<id>-about-<lang>.tar.gz` for each language: the texts and pictures of the plugin's page. `<id>-short-<lang>.mp4`: its video |
| `registry-v<n>` | `registry.json` and `registry.json.minisig` |

Only the signed registry release is marked Latest, because the app finds it that way. Plugin releases are not. Bump `version` in `plugin.json` to release a plugin; merging to `main` does the rest.

The text under `## <version>` in `CHANGELOG.md` becomes the notes of that GitHub release and travels inside `registry.json`,
where the app shows it on the plugin's page. `npm run check` fails when the version in `plugin.json` has no such text.

`registry.json` carries this repository's name on GitHub (`repo` and every bundle URL). An app takes a registry and its
bundles only when that name is the one in its `plugins.repo` setting.

## Your own plugin repository

The app takes plugins from any GitHub repository added under **Plugins → Add plugins** or **Settings → Plugins**. It needs
no registry and no signature; the app tells the person where the plugin comes from before installing it.

- Put `plugin.json` in the root or in any folder. Each folder with a `plugin.json` is one plugin.
- If the plugin runs as it is in the repository, that is enough: raise `version` in `plugin.json` to release an update.
- If it has to be built, attach `<id>-<x.y.z>-<platform>.tar.gz` (or `.tgz`, `.zip`) to a GitHub release, with the platforms
  in the table above. `npm run package` makes these files. The tag name does not matter. Drafts and pre-releases
  are ignored.
- A private repository is read with the GitHub account connected in the app. That account needs access to the repository.

The app also installs a `.zip`, a `.tar.gz` or a folder that holds a `plugin.json`, picked from the computer. Those get no
updates; pick the new file to replace the old one.

## The plugin's page

The app shows a page for each plugin: a short video, its screens, what it is good for, how to use it (kept as **Onboarding**
once it is installed) and how it works. The pictures and the video are the plugin itself, run on made-up sample data in all
seven languages. Pictures are taken in light and dark.

```bash
export TTM_APP=../tting-os/apps                  # a checkout of the app, for its color tokens and Playwright; needs cwebp, ffmpeg and claude
node scripts/about/make.mjs <id>                 # --lang ko,en for some languages, --keep to reuse the sample data
node scripts/about/make.mjs <id> --only video    # or pictures; --local takes plugins/<id> as it is now, before its release
node scripts/about/publish.mjs <id>              # releases <id>-about-v<n> and signs a new registry
```

The video is 1080 × 1920 without sound. It opens with `short.title` of `about.json` over the plugin's first screen, then does the
steps of the page one by one. `publish.mjs` refuses a page whose video is missing in any language. How to write the line and
what to look for before publishing is in the [`plugin-short`](./.claude/skills/plugin-short/SKILL.md) skill.

The list of plugins is made of these videos. `registry.json` carries what the app draws until a video arrives: its first line as
`headline` and its color as `tile`. Both are those of the video that is out, so a new `short.title` or `app.tile` is seen in the
list after the next `publish.mjs`.

On the page, `good` and `screens` follow each other as large pictures, then `steps`, then `flow`. The app crops a picture to
16:9, 4:3 or 16:10 and keeps its top left corner; pressing it shows all of it. `icon` is one of `ICONS` in
`scripts/lib.mjs`; `npm run check` refuses any other, because the app would show a puzzle piece.

`scripts/about/<id>.mjs` fills the plugin with `scripts/about/samples/<lang>.json` and takes the pictures `about.json` names.
A page can change without a new version of the plugin.

## Commands

```bash
npm test                         # script tests
npm run check                    # manifest checks, the contract and i18n gate for every plugin
npm run harness                  # new, dev, check, eval, drift: see HARNESS.md
npm run gate -- <id>             # i18n gate for one plugin
npm run package -- hello --platform macos-arm64   # plugins with build.mjs need their toolchain (hello: Rust)
npm run registry:dry-run         # needs gh signed in; writes dist/registry/registry.json without publishing
```

## Secrets

No credential belongs in this repository or in any plugin. Plugin secrets are declared as `"type": "secret"` settings, or
handed to the app with `host.set_secret` when the plugin's own screen asks for them; tting-task-manager stores the value and
hands it to the plugin at run time through `host.secret`. See [SECURITY.md](./SECURITY.md).

The design of the plugin system is maintained in the VMS-Holdings internal workspace.
