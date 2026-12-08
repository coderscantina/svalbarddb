# SvalbardDB app design

Visual and interaction rules for `svalbard-app`, the gpui desktop app of [milestone 12](milestones/12-gpui-app.md). Mike's `app-design` skill supplies the defaults; this file wins wherever it decides something. When Mike approves a screen, record its rule here.

Status: draft of 2026-12-08, written before any app code and before the design-variants pass. Every screen below is a proposal until that pass rates it. The open questions at the end need Mike.

## Audience and job

Two groups use the app:

- **Non-developers** who bought a prebuilt drive or want to build one, and never open a terminal. They need to see what is on the drive, start a chat or Wikipedia on the machine in front of them, check that nothing rotted, update the drive once in a while and move a license to a new laptop. They do not know what a GGUF, a runner or a sha256 is, and they should not have to.
- **Technical users** who already use the CLI and TUI. They want the same plan in less time, a view of long syncs that survives a closed laptop lid, and the CLI command for anything they want to script.

The app does what the TUI wizard does, plus launch, license status and freeing a lost device, which today need the CLI. It is a second face on `svalbard-core`, never a second engine: the app holds view state and calls core, and any rule it needs that lives in `svalbard-cli` today moves to core first (see [requests to core](#requests-to-svalbard-core)).

## Direction

Calm, sturdy and quiet, like a well-made tool case: neutral greys, one cold accent, big readable values, nothing moving unless something is happening. A healthy kit looks boring on purpose. Color and motion are for a sync in progress, a file that failed, a license that is revoked.

The sibling app gh0st (its `docs/DESIGN.md`; the repo is pinned in [sources/manifest.json](../sources/manifest.json)) settled the gpui shell, the theme module, Geist, Hugeicons, tables and summary cells. SvalbardDB reuses those patterns and changes four things for its audience:

| gh0st | SvalbardDB | Why |
| --- | --- | --- |
| 13px body | 15px body | Non-developers, often on a laptop at arm's length, sometimes in a stressful moment |
| Small uppercase section labels | Sentence case labels at body size in quiet ink | Uppercase labels read as developer tooling, and gpui can't letter-space them |
| Outlined buttons with accent text | Filled primary button in the accent, filled grey secondary | A non-developer has to find the one thing to press |
| Light canvas #F7F7F7 | Light canvas #ECEDF0, cards pure white | Keeps light mode clearly grey under white cards, not off-white |

## Window and navigation

One main window, minimum 960 x 640, checked at 1440 x 900 and 1024 x 700. A 220px sidebar on the frame color, a 38px title bar, and the page on the canvas.

```
+---------------------------------------------------------------------------------+
| (traffic lights)                  SvalbardDB                                     |  title bar 38
+--------------------+------------------------------------------------------------+
| Kits               |  Field kit                                      [Launch]   |
|  > Field kit    ✓  |  /Volumes/SVALBARD . 1 TB drive                            |
|    Travel SSD   !  |                                                            |
|    Old 256 GB      |  Overview   Launch   Update                                |  segmented
|                    |  +------------------------------------------------------+  |
| Drives             |  |  page content: cards with hairlines on the canvas    |  |
|    Untitled 2 TB   |  |                                                      |  |
|                    |  +------------------------------------------------------+  |
| + New kit          |                                                            |
|                    |                                                            |
| License   Pro      |                                                            |
| Settings           |                                                            |
+--------------------+------------------------------------------------------------+
```

- **Sidebar.** "Kits" lists the kits this machine knows, newest first, each with its name and one glyph: nothing when the kit is complete and verified, a progress ring while it fills, a warn dot when it needs the user (pending files, a failed verify, an update waiting to apply). "Drives" lists removable volumes without a kit, so a fresh drive shows up the moment it is plugged in. A kit whose drive is not mounted stays in the list in faint ink with "Not connected" on hover.
- **Bottom of the sidebar.** "License" with the tier in words ("Pro", "Free", "Revoked" in bad). "Settings" opens the settings window.
- **Kit pages.** A selected kit has three pages in a segmented control: Overview, Launch, Update. Verify and continue-sync are actions on Overview, not pages. The kit's name and path sit above the control; the path is selectable text.
- **New kit** opens the build flow in the page area, with the sidebar still visible, so a user can glance at another kit and come back to their unfinished plan.
- Navigation's active row is the raised grey with full ink. Hover only tints.

## Screens

### Start

Shown when no kit is selected, which on first launch is always.

- With no known kits: one centered column, 560px. The headline "An offline AI kit on a drive", one sentence on what a kit is, then two buttons: "Build a new kit" (primary) and "Open a kit folder…" (secondary). Under them, the removable drives found, each as a row with name, size and free space, and "Use this drive" on hover.
- With known kits: the first kit opens instead. Start is never a dashboard of empty cards.
- Plugging in a drive that holds a `svalbard.lock.json` adds it to Kits and selects it.

### Build a new kit

Four steps in the page, with the step names in a plain bar at the top: Machines, Drive, Contents, Review. The current step is ink at semibold, done steps are ink-2 and clickable, later steps are quiet. No numbers, no circles. Back and Next sit at the bottom right of every step, always in the same place. Nothing is written to disk before "Build kit" on Review, as in the TUI.

**Machines.** "Which computers should this kit run on?"

- "This computer" first, checked by default, with its platform, RAM and GPU memory written out ("Mac with Apple silicon, 32 GB unified memory"). When detection fails, the row says what is missing in words and offers the templates instead.
- "Other computers" lists the catalog templates as checkbox rows with their label ("Windows PC with an RTX card, 16 GB VRAM and 32 GB RAM") and the same written-out specs in quiet ink.
- "Also add the svalbard app for" lists the four platforms as checkboxes, for machines the user doesn't know yet. A platform a chosen machine already covers shows "Included" in quiet and is checked and disabled.
- Two machines with the same id block Next with the reason under the list, as the TUI's notice does today.

**Drive.** "Where should the kit go?"

- The removable drives as cards: name, mount point, free of total, with a "Removable" or file system note in quiet. Picking a card fills the folder. "Choose a folder…" opens the OS folder picker for a kit built elsewhere or in a subfolder.
- Under "More options", collapsed by default: Capacity (empty means the drive's own size, unit suffix inside the field: "1 TB"), Reserve (default 2% of capacity, shown as the computed size in the field's placeholder) and Kit languages (chips with the locale's language and English, add with a picker of language names, not codes).
- Picking a folder that already holds a kit opens that kit instead, as the TUI does.

**Contents.** The core of the flow. "What should the kit hold?"

```
+--------------------------------------------------------------------------------+
| Machines   Drive   Contents   Review                                            |
|                                                                                |
| What should the kit hold?                                                      |
|                                                                                |
| [====================================.................]  612 GB of 980 GB     |
|                                                                                |
| Chat and code                                         This Mac   RTX PC   Adds |
| [x] Qwen3 32B          Strong general chat and code   Q4_K_M     Q5_K_M  24 GB |
| [ ] Llama 3.3 70B      Larger, slower, more knowledge  -         Q3_K_M  38 GB |
| Library                                                                        |
| [x] Wikipedia English  Every article, no pictures      nopic     nopic   58 GB |
| [ ] Wikipedia English  Every article with pictures              Does not fit   |
| Images                                                                         |
| [ ] FLUX.1 schnell     Text to image                  Q8         fp16    23 GB |
|                                                                                |
| +-- Llama 3.3 70B ---------------------------------------------------------+   |
| | Needs 38 GB, 31 GB left: 7 GB short.                                     |   |
| | A smaller variant fits: Q2_K on every machine, 26 GB.   [Use Q2_K]      |   |
| | Dropping FLUX.1 schnell frees 23 GB.                                     |   |
| +--------------------------------------------------------------------------+   |
|                                                          [Back]  [Next]        |
+--------------------------------------------------------------------------------+
```

- The drive meter sits at the top and stays put while the list scrolls. It shows used of budget in grey with the selection's share in ink; a plan over budget turns the overflow bad and writes "7 GB over" at the right.
- Entries are grouped by slot under slot names in words ("Chat and code", "Speech to text"), one row each: checkbox, name at medium weight, summary in quiet, the variant each machine gets in its own column, and the size it adds, right-aligned on tabular figures. Unpicked rows show what picking would add, as the TUI's what-if plan does.
- A row that can't go on the kit says why in its last column, in words: "Does not fit", "Needs Pro", "Not in a kit language", "No variant fits these machines". "Needs Pro" carries a quiet "Activate" link that opens License and returns here.
- The focused row's detail card sits under the table: the summary, which variant each machine gets and with which runner, and the planner's reasons and suggestions as sentences. A suggestion that the planner can act on is a button: "Use Q2_K" pins the smaller variant (the TUI's `v`), "Remove FLUX.1 schnell" drops the other entry. "A 2 TB drive holds all of it" closes the card when the planner gives a needed capacity.
- A pinned variant shows as the variant name with a small pin glyph in that machine's column, and the detail card says which machines don't get the pin and why.
- Next stays enabled; pressing it with an entry that isn't on the kit shows the reason under the button, as the TUI does, and moves focus to that row.

**Review.** "Check the kit before it is written."

- Summary cells across the top: Size on the drive, Files, Machines, Platforms. Then a card per slot with the entries and the variant per machine, so the user reads the kit, not a flag list.
- "Same kit from the command line" is a collapsed disclosure for technical users, holding the commands the TUI's review prints, selectable, with "Copy".
- The primary button reads "Build kit" with the download size: "Build kit, download 612 GB". It writes the lock and the catalog to the folder, adds the kit to Kits and opens its Overview, where the sync runs.

### Kit overview

The home of one kit. Three shapes, by the kit's state.

**Filling** (a sync runs):

```
+--------------------------------------------------------------------------------+
| Field kit                                                         [Pause]      |
| /Volumes/SVALBARD . 1 TB drive                                                 |
| Overview   Launch   Update                                                     |
|                                                                                |
| Downloading                                                                    |
| 214 GB of 612 GB                       38 MB/s        About 3 h left           |
| [===================..........................................]               |
| 41 of 112 files . 2 retries                                                    |
|                                                                                |
| +-- Now -----------------------------------------------------------------+    |
| | wikipedia_en_all_nopic_2026-11.zim                  31 of 58 GB  [====] |    |
| | qwen3-32b-q4_k_m.gguf                               12 of 19 GB  [===.] |    |
| +------------------------------------------------------------------------+    |
|                                                                                |
| Keep the drive connected and this computer awake. The app keeps it awake       |
| while the sync runs. A stopped sync goes on where it left off.                 |
+--------------------------------------------------------------------------------+
```

- One headline figure (bytes received of total) at figure size, then rate and time left in quiet, then the bar, then files done and retries. Time left is an estimate from the last minute's rate, rounded to readable steps ("About 3 h left", "About 20 min left"), and reads "Estimating" for the first 30 seconds.
- "Now" lists the downloads in flight, one row each with name, bytes of size and a thin bar. Paths show their file name; the full path is in the tooltip.
- Retries and failures each get a card under "Now" only when they exist, with the latest four rows and "Show all" for the rest. A failure row says the reason in words ("The server answered 404", "The file did not match its checksum and was removed").
- "Pause" stops the downloads; partial files stay in `.svalbard/partial` and the button becomes "Resume". Closing the window or quitting during a sync asks "Stop the sync? It goes on where it left off next time." with "Keep syncing" as the default.
- When the downloads end, the same card turns into the verify progress ("Checking 112 files, 380 GB of 612 GB"), then into the complete shape.

**Complete** (lock fully present and the last verify passed):

- Summary cells: Size on the drive, Entries, Machines, Catalog (date of the revision in words, "November 2026"). Under them, a card per slot listing the entries with their variant per machine and the license name in quiet.
- One quiet line under the cells: "Checked 3 days ago" with a check glyph. Nothing else. No "Your kit is healthy" banner.
- Actions in the header row: "Check for updates" and, in the overflow menu, "Check every file", "Open in Finder" (Explorer, Files), "Remove kept files…" when the lock holds kept files, and "Forget this kit".

**Needs attention** (pending files, failed verify, an earlier sync stopped):

- A tinted status block at the top, worded as a sentence with the action: "18 files are not on the drive yet, 140 GB. [Continue]" or "3 files are damaged or missing. [Repair]". The tint is the warn or bad tone at 8% with a 30% hairline, flat.
- "Check every file" shows its result in the same block: missing and corrupt files listed with their reason in words ("Size differs: 4.1 GB instead of 4.3 GB", "Content differs from the lock"), extra files listed in quiet as "Not part of the kit, left alone".

"Checked 3 days ago" needs the time of the last verify, which nothing stores today; see the requests.

### Launch

Everything on the kit that starts on this computer, grouped by slot.

- One row per entry: name, the runner and variant in quiet ("llama.cpp, Q4_K_M"), and one button. Web runners say "Open" and open the browser once the runner answers. Tools with their own window say "Start". Entries that run in a terminal say "Run in Terminal" and show the `svalbard launch` command under the row on hover, with Copy.
- A first start unpacks the runner into this machine's cache. The row then shows "Preparing llama.cpp, first start only" with a progress bar, then "Starting", then "Running at 127.0.0.1:8080" with "Open again" and "Stop".
- A runner that doesn't answer within two minutes reads "llama.cpp did not answer yet. Open 127.0.0.1:8080 by hand once it is up." in warn, and keeps running.
- Entries whose files aren't on the kit or that have no build for this platform are left out, with one quiet line at the end: "4 entries don't run on this Mac" and the reasons in a disclosure.
- Quitting the app with runners running asks once and lists them: "Stop llama.cpp and Kiwix?" The runners are children of the app; they never outlive it silently.

### Update

Opens from "Check for updates" on Overview or the Update page. Checking needs the internet; the page says so when it is offline (see [states](#states)).

```
+--------------------------------------------------------------------------------+
| Update                                                                         |
| Catalog November 2026 to December 2026                                         |
|                                                                                |
|  Download        Added          Changed         Kept           Unchanged       |
|  31 GB           2 entries      1 entry         1 entry        14 entries      |
|                                                                                |
| Added                                                                          |
|   Gemma 4 27B                                                     +17 GB       |
|   Organic Maps Austria                                            +2 GB        |
| Changed                                                                        |
|   Kokoro 82M        new version                                   12 GB        |
| Kept on the drive                                                              |
|   Wikipedia Medicine   no longer available upstream               4 GB         |
|                                                                                |
| svalbard on the drive: 2 builds update to 2026.12.1                            |
|                                                       [Apply update, 31 GB]    |
+--------------------------------------------------------------------------------+
```

- Summary cells first, then one row per entry, not per file: Added, Changed, Kept with the reason in words, and Unchanged collapsed. File lists open from each row for technical users.
- Kept files are the point of the screen for this product: they stay on the drive until the user removes them. The Kept group says so once under its heading: "These stay on the drive. Remove them later from Overview if you need the space."
- A revoked license shows a warn block above the cells: "This Pro license is revoked. Pro entries stay on the drive but no longer update."
- A catalog that needs a newer app says "This update needs a newer SvalbardDB. Update the app first." with the download link, instead of the diff.
- "Apply update" runs the same sync and verify as a new kit, on the Overview page.
- The svalbard builds on the drive update from the signed release manifest in the same step, as `svalbard update` does.

### License

A page in the main area, reached from the sidebar.

- **Status** as a sentence at panel title size: "Pro is active on this computer", "Pro is active from the kit on Field kit", "Pro is not active" or "This license is revoked" in bad. Under it in quiet: the device label and device id, selectable.
- **Activate**, when not Pro: one field for the key. The check symbol is checked offline as the user types; a wrong key says "This key has a typo. Check the last group." under the field and the button stays disabled, so nothing goes over the network until the key is well formed, as in the TUI. "Also store it on Field kit" is a checkbox when a kit is open, so Pro travels with the drive. The device label field is prefilled with the host name under "More options".
- **Device limit.** When the key is active on five devices, the page lists them as a table: label, activated on, device id in quiet. Each row has "Free this slot". Freeing one calls deactivate with that id and then retries the activation with the same key, so the user presses one button, not two. This is the lost-laptop case and deserves the clarity.
- **Deactivate this computer**, when Pro: a secondary button with a confirm sheet: "This frees one of your five slots. The kit keeps its own copy if you stored one there."

### Settings

A separate small window, as gh0st's. One page now: Appearance, with Theme (System, Dark, Light) and Accent (the presets as swatches with their names). Settings live in `app.toml` in the config dir that already holds the entitlement.

## Screen to core map

What each screen calls. "Core" means `svalbard-core` today; a bold name is a request below.

| Screen | Reads | Does |
| --- | --- | --- |
| Start, sidebar | `storage::volumes`, `sync::read_lock`, **`kits::known`** | **`kits::remember`**, **`kits::forget`** |
| Machines | `host::detect`, `host::resolve`, catalog `profiles` | **`plan::Choices`** holds the picks; **`host::shared_id`** |
| Drive | `storage::volumes`, **`storage::capacity_of`**, **`host::default_languages`** | **`storage::Target::resolve`** (folder, capacity, reserve, languages) |
| Contents | `catalog::fetch`, `plan::plan`, **`plan::offered`**, **`plan::what_if`**, **`plan::Item::smaller_variant`**, **`plan::explain`** | Toggle and pin on **`plan::Choices`** |
| Review | `plan::Plan`, **`plan::Choices::commands`** | `Plan::lock` with **`plan::new_kit_id`**, then the sync below |
| Overview, filling | **`sync::Progress`** fed by `sync::Event` | **`sync::run`** (apply plan, store catalog, sync, verify), **`host::keep_awake`** |
| Overview, complete | `sync::read_lock`, **`schema::Lock::summary`**, **`verify::last_run`** | `verify::verify`, **`verify::mark_for_repair`**, `update::prune` |
| Launch | **`launch::startable`**, `launch::resolve`, `launch::this_host`, `launch::cache_dir` | `Launch::prepare`, `Launch::spawn`, `launch::wait_until_answers`, `launch::open_in_browser` |
| Update | **`update::check`** (fetch, minimum client, access, diff), `Diff::kept_by_entry`, **`Diff::by_entry`** | **`update::run`** (store catalog, apply, sync, verify), `update::release::install` |
| License | **`license::status`** | `license::activate`, `license::deactivate`, `license::default_device_label`, `LicenseKey::parse` |

## Requests to svalbard-core

The acceptance criterion is "no logic in `crates/app` that `svalbard-core` lacks". Today the TUI and CLI hold a fair amount of logic that the app would otherwise copy. Moving it to core first also thins the CLI crate to what decision 0007 promised: parsing and rendering.

Moves from `svalbard-cli` to core, behavior unchanged:

1. **`plan::Choices`**: the wizard's choices (this machine on or off, templates, extra platforms, storage target, languages, selection with pins, catalog source) with `profiles()`, `input()`, `plan()`, `lock()` and `commands()`. Today these live in the TUI's `App` (`chosen_profiles`, `plan_with`, `planned_lock`) and in `review::commands`. The TUI and the app then hold the same model.
2. **`plan::offered`**, **`plan::what_if`** (the per-entry plan the TUI's `replan` builds), **`Item::smaller_variant`** (the TUI's `v` rule) and **`host::shared_id`**.
3. **`plan::explain`**: the sentences in `cli/src/plan.rs` (`item_problems`, `unpinned_text`, `hidden_text`, `pick_text`, `problems`) as structured reasons plus one wording, so CLI, TUI and app say the same thing.
4. **`storage::Target::resolve`** from the TUI's `storage::State::resolve` and `expand_home`, plus **`storage::capacity_of`** (`drive_capacity`), **`host::default_languages`**, **`plan::new_kit_id`** and the size parser `size`.
5. **`license::status`**: access with its origin (this machine or the kit) and the cached revocations, from `cli/src/license.rs::status`; and `has_pro`.
6. **`sync::run`** and **`update::check`** / **`update::run`**: the orchestration in the TUI's `worker.rs` (prepare, read lock, count pending, sync, verify; fetch, minimum client, access, diff; the rule that copies this build only onto a kit without one) and the self-update step in `cli/src/self_update.rs` minus its printing.
7. **`sync::Progress`**: folds `sync::Event`s into files done, bytes, rate, time left, active downloads, retries and failures. Today the TUI's `sync::State` does it and the CLI's `sync.rs` does it again.
8. **`launch::open_when_ready`** with the 120 s timeout, from `cli/src/launch.rs`.
9. Byte formatting: `format::bytes` and `plan::bytes_text` are two copies in the CLI already. One `bytes_text` in core.

New in core, additive:

10. **`kits::known` / `remember` / `forget`**: the list of known kits in the config dir that the [briefing](technical-briefing.md#data-and-compatibility) promises and no code writes yet. Path, kit id and drive name per kit.
11. **`launch::startable(kit, lock, catalog, host)`**: the entries that start on this host with their runner, variant and whether the runner opens a web UI. `OnKit::start` does most of it and is `pub(crate)`.
12. **`sync::Event::Bytes` with the path** (or a per-file progress event), so "Now" can show each download's bytes. Today the count is across all downloads.
13. **`verify::mark_for_repair`**: set missing and corrupt files back to `pending`, so "Repair" (and `svalbard sync`) fetch them again. As far as I read `sync::sync`, it downloads only `pending` files and `verify` never writes the lock, so the hint "run `svalbard sync` to repair it" in the CLI and TUI does not repair a missing or corrupt present file. Worth a test before anyone relies on it.
14. **`verify::last_run`**: the time and result of the last verify, kept under `.svalbard/` on the kit, for "Checked 3 days ago".
15. **`Diff::by_entry`** for added and changed files, as `kept_by_entry` does for kept ones.
16. **`host::keep_awake`**: a guard that holds off idle sleep while a sync or verify runs (IOPMAssertion on macOS, `SetThreadExecutionState` on Windows, `systemd-inhibit` or the portal on Linux). The CLI wants it too.
17. Display names in `svalbard-schema` (owner request, additive): `Slot::label`, `Platform::label`, `Gpu::label`, so the app writes "Speech to text" and "Mac with Apple silicon" instead of `speech-to-text` and `macos-arm64`.
18. An unpack progress callback on `Launch::prepare`, for the first-start bar. Lower priority: without it the row shows an indeterminate bar.

## States

- **Loading.** A view keeps its layout while it loads: labels show, values are quiet bars of their final height, nothing jumps when data arrives. A reopened kit shows its lock at once (it is a local file); only the catalog and update checks wait on the network.
- **Offline.** Kits, launch, verify, repair from the drive's cached catalog and license status work offline. Building, syncing, updating, activating and deactivating need the network and say so. A screen that needs the internet shows one sentence and a retry: "Checking for updates needs the internet. Connect, then try again." There is no global offline banner and no polling.
- **Catalog failure.** A catalog that fails to download or verify shows the reason in words with "Try again" on the Machines step, as the TUI does with `r`. A signature failure says "The catalog did not pass its signature check, so it was not used." and never offers to continue.
- **Errors.** Inline, next to what failed, as a sentence that says what to do. No modal error dialogs except for confirmations of destructive actions.
- **Long syncs.** A 1 TB kit is hours of downloading. The rules: the app keeps the machine awake while it syncs (request 16); the sidebar glyph shows progress, and the dock or taskbar icon too where the pinned gpui supports it, so the window can be hidden; the bar never goes backwards; time left updates at most every five seconds; a cut connection retries with the existing backoff and only then fails a file; a stopped sync resumes from partial files on Resume or on the next launch, where the kit opens with "Continue" in its status block.
- **Drive removed.** A sync, verify or launch whose drive disappears stops and says "The drive was disconnected. Connect it again to continue." The kit stays in the sidebar in faint ink until the drive returns, then the action can resume.
- **Disk full.** The planner keeps the reserve, but a drive filled by other files can still run out. The sync stops with "The drive is full. Free some space or remove kept files, then continue."
- **Long lists.** The Contents table and file lists scroll inside their card; the drive meter, headers and buttons stay put.

## Keyboard

The app is usable from the keyboard alone, with the TUI's keys where they fit. Cmd on macOS is Ctrl on Windows and Linux.

| Key | Does |
| --- | --- |
| Up, Down | Move in a list or table |
| Space | Toggle the focused checkbox row |
| Enter | The primary action of the view (Next, Build kit, Apply update, Open) |
| Esc | Back one step in the build flow, close a sheet or disclosure |
| Cmd N | New kit |
| Cmd O | Open a kit folder |
| Cmd 1, 2, 3 | Overview, Launch, Update of the selected kit |
| Cmd R | Check for updates |
| Cmd , | Settings |
| V | In Contents, use the smaller variant the detail card suggests, as in the TUI |

A table is one tab stop and moves with the arrows. Every action has a menu bar item, so it can be found without knowing the key.

## Accessibility

- WCAG AA for every text and surface pair in both modes and every accent preset; the token tables below are checked at 4.5:1 or more.
- Status is always written in words, with color second. The sidebar's warn dot has a tooltip and an accessible name ("Needs attention: 18 files pending").
- Focus is always visible: a 1px ring in the accent mark color on the control's edge.
- Motion respects the OS setting through gpui's `App::reduce_motion`. With it on, fades and bar animations jump to their end state.
- gpui-pre 0.3.11 depends on AccessKit. How much of the tree reaches VoiceOver, Narrator and Orca in this version is unknown; milestone 12 checks it on each platform before claiming screen reader support.
- The UI follows the OS text size where gpui exposes it, and the layout holds at 125% zoom.

## Visual rules

### Theme and surfaces

- Dark first: design and review in dark, then draw light and fix it. README and site screenshots are dark.
- Layers by lightness, closer is lighter in both modes: frame (title bar, sidebar), canvas (page), card, popover.
- Cards and tables carry a 1px hairline in `line`; no shadows inside the window. Popovers, menus and sheets take one soft shadow.
- Controls are filled (`field`), with the 1px focus ring on their edge.
- Status blocks: the tone at 8% with a 30% hairline of the same tone. Flat, no glow, no colored side bar.
- Corner radius 6px on cards, buttons, fields and chips. No pill shapes: a status word is text with a glyph, not a capsule.

### Neutrals

Neutral, no hue in dark; a slight cool cast in light so the canvas reads as grey, not paper.

| Token | Dark | Light | Use |
| --- | --- | --- | --- |
| frame | #0D0D0D | #E2E3E6 | Title bar, sidebar |
| canvas | #141414 | #ECEDF0 | Page background |
| card | #1B1B1B | #FFFFFF | Cards, tables, the build flow's panels |
| raised | #262626 | #E4E5E8 | Selected and hovered rows, secondary buttons, chosen segment |
| field | #222222 | #F1F2F4 | Inputs, checkboxes, the meter's track |
| line | #2B2B2B | #D3D5D9 | Card hairlines, header rules |
| line soft | #1F1F1F | #E6E7EA | Row dividers |
| ink | #FAFAFA | #0A0A0B | Values, names, titles |
| ink-2 | #D4D4D4 | #2A2B2E | Secondary values, done steps |
| quiet | #8F8F8F | #5F6268 | Labels, summaries, meta |
| faint | #5E5E5E | #9A9DA3 | Empty-cell dash, a disconnected kit, decorative marks only |
| bad | #FF6B6B | #B42A2B | Failed, corrupt, revoked, over budget |
| warn | #F3B13C | #8A5400 | Needs attention, does not fit, retries |
| good | #3FD08F | #146B44 | The check glyph, a fix that worked |

Smallest contrast of each text tone against frame, canvas, card, raised and field: dark quiet 4.7, bad 5.5, warn 8.1, good 7.7; light quiet 4.8, bad 5.0, warn 4.9, good 5.1. `faint` is never used for text a user must read.

### Accent

The accent marks actions and data: the primary button, the focus ring, the checked checkbox, the drive meter's selection share and progress bars. Navigation's active state is not the accent.

The default is **Glacier**, a vivid cyan: cold, readable in both modes, and the same hue the TUI uses for its accent. The user picks another preset under Settings, Appearance.

| Preset | Fill dark | Label on fill | Fill light | Label on fill | Text dark | Text light |
| --- | --- | --- | --- | --- | --- | --- |
| Glacier | #2CC8EA | #0A0A0B | #0E8FB3 | #0A0A0B | #2CC8EA | #0A6884 |
| Blue | #2269FF | #FFFFFF | #2257E8 | #FFFFFF | #558BFF | #1F50DA |
| Violet | #7653FF | #FFFFFF | #5B3DF5 | #FFFFFF | #907AFF | #5B3DF5 |
| Magenta | #E10D76 | #FFFFFF | #CC1F74 | #FFFFFF | #F24F9F | #B41C67 |
| Orange | #C4520F | #FFFFFF | #B8500C | #FFFFFF | #F06A12 | #A04208 |

Label on fill is at least 4.6:1 for every preset; accent text is at least 4.6:1 on every dark surface and 4.7:1 on every light one. Orange is not the default because it sits next to warn and would make every primary button look like a warning.

### Type

Geist, bundled as static 400, 500 and 600 faces under the OFL, as gh0st does, with macOS font smoothing off for the app process so the weights stay apart. Few sizes; hierarchy comes from weight and ink.

| Role | Size / line | Weight | Ink |
| --- | --- | --- | --- |
| Body, table cells, labels, hints, errors | 15 / 22 | 400 | ink, labels quiet |
| Names and values | 15 / 22 | 500 | ink |
| Panel title, status sentence | 20 / 26 | 600 | ink |
| Page title (kit name, build flow question) | 26 / 32 | 600 | ink |
| Summary cell value | 22 / 28 | 600 | ink, or a tone by meaning |
| Headline figure (sync bytes) | 32 / 38 | 600 | ink |

- The value leads. In summary cells the label sits under the value; in forms and cards the label sits above.
- Tabular figures for every number that updates or sits in a column.
- Sizes in decimal units, as drives are sold and as the CLI prints them: "612 GB", "1 TB".
- Catalog ids, paths, commands and checksums are selectable. Commands and checksums use Geist Mono; labels never do.

### Sizes

- Spacing steps: 4, 8, 12, 16, 24, 32. Cards pad 20, with 24 between cards.
- Heights: title bar 38, buttons and fields 32, table rows 40, sidebar rows 32, segmented control 32, summary cells 72.
- Widths: sidebar 220, start column 560, build flow column 880 at most.

### Components

Built once in the app's theme and component modules, on gpui-component where it fits:

- **Summary cells** as gh0st has them, with the sentence-case label under the value.
- **Table** with one subject column (the entry), one key measure (the size), the rest quieter; right-aligned numbers; a faint dash for an empty cell; soft row dividers; group rows for slots.
- **Drive meter**: track in `field`, used in `quiet`, the selection or progress in the accent, overflow in bad. Used on Contents, Review, Overview and in the sidebar's progress ring.
- **Status block**: tone tint and hairline, a sentence, one action button at the right.
- **Change display**: one component for added, changed, kept and removed sizes, so the polarity and wording live in one place.

### Motion

- A view arrives with a 90ms opacity fade and no movement. Hover feedback takes 100ms and changes color only.
- Progress bars ease to their new value over at most 300ms. Nothing else animates.
- The UI holds still: switching kits, pages or steps causes no layout shift. Flicker is a bug.

### Copy

- Plain words for non-developers: "Check every file", not "Verify"; "Kept on the drive", not "Retained"; "Computers", not "Host profiles". Technical names (runner, variant, quantization) appear as values, not as headings.
- Status reads as a sentence: "18 files are not on the drive yet, 140 GB."
- Sentence case, straight quotes, no exclamation marks.

## Pinning and building

As gh0st pins it (gh0st's `crates/app/Cargo.toml`, read on 2026-12-08):

```toml
# gpui-pre 0.3.11 is the crates.io snapshot of zed-industries/zed@f816e1f.
# gpui-component 0.9.0 (longbridge/gpui-kit@7591a35) requires exactly this gpui.
gpui = { package = "gpui-pre", version = "=0.3.11" }
gpui-platform = { package = "gpui-pre-platform", version = "=0.3.11", features = ["font-kit"] }
gpui-component = "=0.9.0"
```

- Exact `=` pins from crates.io, never Zed's git gpui: a git gpui next to the crates.io one builds two incompatible copies. The pins live in `crates/app/Cargo.toml`, not in `[workspace.dependencies]`, because only the app uses gpui.
- `gpui-platform` needs `font-kit` on macOS or no text renders. For Linux the app also turns on its `wayland` and `x11` features; `gpui-pre-platform` 0.3.11 has Windows and Linux backends, so the app can ship on all four kit platforms.
- Before using a gpui API, read the pinned source in `~/.cargo/registry/src/*/gpui-pre-0.3.11`. Docs and examples online are for other versions.
- Fonts in `crates/app/assets/fonts/geist/`, Hugeicons stroke-rounded as in gh0st. Naming Geist on the theme before init skips gpui-component's font scan (210 ms of cold start in gh0st).
- The app's crate is `svalbard-app`, binary `SvalbardDB`, bundle id `com.coderscantina.svalbarddb.app`. It builds with the workspace toolchain (`cargo +1.100.0`) and its own `CARGO_TARGET_DIR` per worktree.
- The app ships a `svalbard` CLI build inside its bundle. Sync copies a `svalbard` build to the kit's `bin/` (`sync::Options::client_binary`), and the app's own executable is not that build. See the open questions.

## Wizard parity

Every TUI action and where it lives in the app:

| TUI | App |
| --- | --- |
| Profiles: this machine, templates, extra platforms | Machines step |
| Storage: folder, capacity, reserve, languages, mounted volumes | Drive step, with More options |
| Slots: toggle, live plan, variant per profile, adds, reasons, `v` pin | Contents step with the detail card and suggestion buttons |
| Review: summary and CLI commands | Review step, commands in a disclosure |
| Sync: progress, retries, failures, verify | Overview, filling |
| `L` license from any step | "Activate" link on Pro rows and the License page |
| Kit: continue sync, check for updates, verify, plan a new kit | Overview status block and header actions, New kit in the sidebar |
| Update: diff with kept per entry, apply | Update page |
| Catalog retry with `r` | Try again on Machines |
| `--catalog-url`, `--api`, `--kit` | The same flags on the app binary, for testing and fixtures; no UI |

Beyond the TUI: Launch, license status, deactivate this computer, free a lost device by id, remove kept files, known kits.

## Open questions for Mike

1. **How does the app put a `svalbard` build on the kit?** Recommendation: bundle the CLI binary for the app's platform inside the app and pass it as `client_binary`; other platforms come from the release manifest through `update::release::install`, as the self-update does. The alternative, the app fetching every build from the release bucket, makes a first sync need the release CDN too.
2. **Does the app itself go on the drive?** Recommendation: not in milestone 12. The drive already carries `svalbard` for every OS plus `START.html`; adding app bundles costs about 4 x 40 MB and a signed, notarized app per platform. Revisit once the app ships.
3. **Should the app check for catalog updates on its own?** Recommendation: no. It checks when the user asks, which keeps the briefing's rule that only sync, update, activate and deactivate touch the network, and it is how the CLI behaves.
4. **Do the core requests go first, as their own milestone?** Recommendation: yes, as milestone 12a before any app code: moving requests 1 to 9 out of `svalbard-cli` is a refactor with the TUI tests as its safety net, and it makes 12 mostly rendering.
5. **Which platforms does the app ship on first?** Recommendation: macOS arm64 first, as gh0st does, with Windows x64 right after, since the Windows reference host is the second buyer profile. Linux follows when the AccessKit and Wayland checks pass.
6. **How do terminal-only runners launch from the app?** Recommendation: open the OS terminal with the `svalbard launch` command and show the command to copy. It needs to know which entries are web, window or terminal; today only `open` marks web runners, so an `interface` field on builds would be an additive catalog change for the cloud repo.
7. **Accent default.** Recommendation: Glacier cyan, for the reasons under Accent. Orange was the obvious emergency-kit color and lost because it reads as warn.
8. **Run the design-variants pass before code?** Recommendation: yes, on Contents, kit Overview (filling and complete), Update and License, at 1440 and 1024 in dark and light, as gh0st did. Those four carry most of the product.

## What this draft avoided

The defaults Mike asked to keep out of new designs, checked after the first pass: no cream or off-white backgrounds (light canvas #ECEDF0 under white cards), no italic accent words in headings, no numbered section or step labels (the build flow's step bar has names only), no monospace labels (Geist Mono only for commands and checksums), no pill-shaped buttons or status capsules (6px radius everywhere).
