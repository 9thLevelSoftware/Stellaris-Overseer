# Contributing to Stellaris Overseer

Thanks for helping. Bug reports, ideas and pull requests are all welcome. This page covers what a useful bug report includes, the project's ground rules, and how to build, test and release it.

## Reporting a bug

Check the [FAQ](docs/faq.md) and [If something goes wrong](docs/install.md#if-something-goes-wrong) first: setup problems are usually answered there. Otherwise, open an issue and include:

- **Game version** (shown in the dashboard's header) and whether you use mods. Mods aren't supported yet, so say if any are on.
- **What you expected and what you saw.** A screenshot of the view helps.
- **The save, if you can.** A single-player save holds only game data, with the player recorded as "unknown". Saves are in `Documents\Paradox Interactive\Stellaris\save games`.

## Ground rules

These keep the tool safe to run next to the game. Pull requests that break them can't be merged.

- **Read-only.** Never write to the game folder or the save folders. Saves are copied to a temp folder and read from there.
- **Nothing outside the files.** Never read game memory, send input to the game, or parse event or story files.
- **No AI built in.** The tool produces text for people to paste wherever they like; it never calls a model itself.
- **No guessed numbers.** Values come from the save or from the installed game files. A field that's missing shows as "not found in save". Every save field the tool reads is documented in [docs/save-format.md](docs/save-format.md), with an example from a real save.
- **No game files in the repository.** Names, icons and art are read from the player's own install at run time, never shipped.

## Building

You need Rust (stable, 1.91 or newer) from [rustup.rs](https://rustup.rs) and the Steam version of Stellaris on Windows, macOS or Linux. On Linux you also need a C compiler (`build-essential` on Debian, Ubuntu and Mint). On macOS or Linux, run `./target/release/stellaris-overseer ui` after building.

```powershell
git clone https://github.com/U-LF/Stellaris-Overseer.git
cd Stellaris-Overseer
cargo build --release
.\target\release\stellaris-overseer.exe ui
```

The dashboard is plain HTML, CSS and JavaScript in `crates/webui/assets`, with no build step. The files are built into the exe, so rebuild after changing them.

Colours come from role tokens at the top of `wire.css`, so both papers work: `--ink` for text, `--slab` for solid black chips and `--on-slab` for text on them, `--on-acc` for text on the empire colour, `--acc-tx` and `--red-tx` for coloured text. The Blackout paper only changes those tokens (`html[data-paper=blackout]`), so a new rule that uses the role for what it draws works on both. Check a change on both papers (wire control, `O`, under **Paper**).

If the game or your saves aren't found automatically, run `stellaris-overseer config init` in the repository folder and edit the `stellaris-overseer.toml` it writes. That file is ignored by git.

## Tests and checks

Run all three before opening a pull request:

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all --check
```

- **Fixture saves:** the tests use the saves in `tests/fixtures` (a 2200 start and a 2264 mid-game).
- **The game install:** tests that need game files find the game through `STELLARIS_GAME_PATH`, the repository's `stellaris-overseer.toml`, or auto-detection, and skip themselves when there's none. The release build on GitHub runs without the game, so those tests only run on your machine.
- **Snapshot tests** use [insta](https://insta.rs). When an output change is intended, review and accept it with `cargo insta review` (install it with `cargo install cargo-insta`).

## Project layout

| Crate | Purpose |
|---|---|
| `crates/core` | Config, path detection, Clausewitz text parsing, typed IDs |
| `crates/save` | Safe save loading (temp copy, retry) and extraction into a snapshot |
| `crates/gamedata` | Game files: localisation, technologies, conditions, megastructures, art, cache |
| `crates/export` | Report building, Markdown and JSON rendering, `export.toml` |
| `crates/map` | The galaxy map: system cells and borders, threats, forts and chokepoints, politics, resources, megastructures, creatures and their options (`data/creatures.json`), fallen empires (`fallen.rs`), gates |
| `crates/history` | A campaign's history: what each save said, kept in one file per campaign, leaving out saves from a game you went back on |
| `crates/techtree` | Tech states for an empire, dangerous techs, text view, offline HTML page |
| `crates/webui` | Local web server and the dashboard |
| `crates/desktop` | Running in the background: one copy at a time, starting with the computer, no console window, and the icon next to the clock on each system |
| `crates/update` | New versions: asking GitHub for releases, the download, its checksum check, unpacking the macOS and Linux zips, and swapping the program |
| `crates/cli` | The `stellaris-overseer` command |

To check the galaxy map's data by hand, write it out as JSON:

```powershell
cargo run --release -p stellaris-map --example dump -- <save.sav> <game folder> <cache folder> map.json
```

[docs/save-format.md](docs/save-format.md) documents every save field, formula and threshold the tool uses, with the game file or save field each comes from.

## Pull requests

- Keep each pull request to one change, and say what it changes for players.
- Start commit messages with a verb that says what changed for players ("Add …", "Fix …", "Show …"). A `feat:`, `fix:` or `refactor:` prefix is welcome but not needed: see [Commit messages](#commit-messages).
- New save fields go into [docs/save-format.md](docs/save-format.md) in the same pull request. Never guess what a field means; check it against a real save.
- A change players will notice updates the page in [docs/](docs/) that describes it, and the README's feature list if it's a headline feature. The README stays a short front page: details go in the docs pages.
- Game patches can change save fields and rules. Say which game version you tested with.

## Commit messages

Write commit messages as plain sentences. The repository has a commit hook that adds the prefix for you when you commit, from the command line or GitHub Desktop:

| You write | Committed as |
|---|---|
| `Add intel ladder` | `feat: Add intel ladder` |
| `Fix wrong allies in war check` | `fix: Fix wrong allies in war check` |
| `Refactor the parser` | `refactor: Refactor the parser` |
| `CI/CD fixes` | `ci: CI/CD fixes` |
| `Update readme screenshots` (only docs changed) | `docs: Update readme screenshots` |

The first word decides: add, show, support, find, allow, enable → `feat`; fix, correct, resolve, prevent → `fix`; refactor, clean, rename, improve, polish, adjust, rework → `refactor`; speed, optimise → `perf`; docs, readme → `docs`; ci, workflow → `ci`; test → `test`; bump, release, version → `build`. Any other first word: a message that mentions a bug, crash or something wrong or broken gets `fix`; otherwise the files in the commit decide (only docs → `docs`, only `.github` → `ci`, only tests → `test`, only `Cargo.toml`/`Cargo.lock` → `build`, anything in the app → `feat`). Messages that already have a prefix, merges, reverts and `fixup!`/`squash!` commits are left as they are. The hook is [.githooks/commit-msg.py](.githooks/commit-msg.py); it needs Python, and without it the message is kept as written.

Switch it on once per clone:

```powershell
git config core.hooksPath .githooks
```

On macOS or Linux, also run `chmod +x .githooks/commit-msg`.

**Say what changed for players in the description**, one bullet for each thing. The release notes are made of these bullets, and only what they say gets in:

```text
fix: Count waystation income and market trades

- Nomads see about what each waystation gathers a month, and the war chest counts it
- Monthly market trades count in your income
- Tidy up the budget reader (internal)
```

End a bullet with `(internal)` to keep it out of the notes: something players never notice, or a fix for something added since the last release, which no player ever had.

## Releases

Pushing a version tag builds and publishes a release with GitHub Actions ([.github/workflows/release.yml](.github/workflows/release.yml)):

```powershell
git tag v2
git push origin v2
```

In GitHub Desktop: open **History**, right-click the commit, choose **Create Tag…**, then **Push origin**.

- **Tags:** push the version however you like. Short tags are completed to three numbers, and the release uses the full tag:

  | You push | Released as |
  |---|---|
  | `v2` | `v2.0.0` |
  | `v2.1` | `v2.1.0` |
  | `v2.1.3` | `v2.1.3` (unchanged) |
  | `v3-beta` | `v3.0.0-beta`, as a pre-release |

  The short tag is replaced by the full one once the release is out, and the exe reports the same version. Pushing a tag again for a version that's already released from that commit just removes the duplicate tag. If the full version already exists on a different commit, the run stops and says so.
- **Your own copy:** the workflow can only remove the short tag on GitHub. To have your clone drop it too, and pick up the full tag, whenever you fetch (GitHub Desktop fetches by itself), run this once in the repository:

  ```powershell
  git config fetch.prune true; git config fetch.pruneTags true
  ```

  Fetching then also deletes any local tag that isn't on GitHub, so push a new tag right after creating it.
- **Tag a commit on `main`.** GitHub only lets the workflow create the full tag where the commit's workflow file matches `main`'s. Elsewhere the release keeps the tag you pushed, titled with the full version, and the run shows a warning.
- **Updates:** the workflow builds with `STELLARIS_OVERSEER_RELEASE=1`, which marks the exe as a release. Only such copies check for new versions and install them; a local `cargo build` never does. Copies people already have find a new release within 6 hours (anyone on a version from before the updater downloads once by hand), as long as it's published (not a draft or pre-release) and has the download for their system attached with GitHub's checksum, which GitHub adds by itself: `stellaris-overseer.exe` for Windows, `stellaris-overseer-macos.zip` for macOS, `stellaris-overseer-linux.zip` for Linux. The updater takes the file named `stellaris-overseer` out of the zip, so keep that name if you change how the zips are made.
- **What it does:** builds and tests the program on Windows, macOS and Linux and writes the release notes, all at the same time. The release goes out with `stellaris-overseer.exe` as soon as Windows and the notes are done; a failing Windows test stops it and removes the full tag it made. `stellaris-overseer-macos.zip` (Apple Silicon and Intel in one program) and `stellaris-overseer-linux.zip` (built inside Ubuntu 22.04, so that it runs on that and newer systems) follow when they're ready, so a macOS or Linux failure never holds up the Windows release. Last, each download is fetched from the release page and started on its own system.
- **The same build on every push:** [build.yml](.github/workflows/build.yml) does the building for releases and for the tests that run on every push to `main` and every pull request ([tests.yml](.github/workflows/tests.yml)), so a problem on macOS or Linux shows up before a release. Those tests also check the formatting and the lints, and the **Checks** page shows what the next release's notes would list so far. Pushes to `main` keep the built libraries, which makes the next builds faster.
- **Release notes:** [scripts/generate_release_notes.py](scripts/generate_release_notes.py) makes them from the bullets in the commits since the previous release ([Commit messages](#commit-messages)). With a `GEMINI_API_KEY` repository secret, Gemini words, groups and sorts them under three fixed headings, without seeing the code. It has to say which bullets each line is made of, and the script checks the answer: a bullet it left out is added, a line that comes from none is dropped, and a line that says more than its bullets ("ensuring ...", "sometimes", a number, a panel nobody mentioned) goes back to their words. An answer that strays in more than a third of its lines goes to the next model. A commit with only a title brings its diff along, so Gemini can say what it did. Without a key, or if no model answers within 5 minutes, the bullets themselves are the notes. The run's page shows the notes and everything the check changed.
- **Commits without descriptions:** when none has bullets, or the ones without change a lot of code, the notes are written from the code instead: the commit messages, a list of every changed app file, each code file's diff and the notes of the last three releases, so nothing is announced twice. Read those before you rely on them: a model that reads everything leaves things out and adds things. If every model fails, they list the commit titles by kind (features, fixes, improvements). README changes aren't sent: they also reword old features, and Gemini then announced those as new.
- **In both cases** there are no dashes between words (any Gemini still writes become commas, colons or brackets), commits that only touch CI, docs, tests or the build are left out, and anyone else whose pull request is in the release is credited under **Contributors**, whatever it changed.
- **What counts as a bug fix:** only something that was wrong in a release players had. A commit message says what changed since the commit before it, so a `fix:` can repair something added two commits earlier that no player ever saw. For each commit, the script checks with `git blame`, limited to the commits since the last release, which of the lines it changes were already in that release, and tells Gemini. A fix that touches only code added since then is never listed as one: it's part of the new thing, or left out. The script can't tell when only part of a commit is like that, so mark such a bullet `(internal)`.
- **Gemini models:** the script asks the API which models the key can use. The notes are written by the strongest: the newest Gemini generation (Carbon, Neon, then Hydrogen), then the `gemini-pro-latest` alias, then Flash newest first. Models a free key can't use fail at once and are skipped, and the small ones, which answer when the strong ones are too busy, come last. When the notes are written from the code, every diff goes in one prompt, whole, up to about 230,000 tokens (the galaxy map release was 173,000; a Flash model read it in about 12 seconds). Only a bigger release is split into parts by area of the code. A Flash model summarises each part, with Flash-Lite as a backup since it missed changes when tested, and the writer joins changes that span parts. Big files are split between hunks, so nothing is cut. Google doesn't say how much of a limit is left, so each error decides the next step:
  - a per-minute limit waits as long as the error says;
  - a token limit sends a shorter diff;
  - a used-up daily limit, a model without free quota or one that doesn't answer in 1 minute (2 when it reads the code) is skipped for the rest of the run;
  - an overloaded model is tried once more, unless it took 30 seconds or more to say so;
  - a refused key stops.

  After 5 minutes (15 when the notes are written from the code) it gives up and uses the commits as they are. To pin models, add a `GEMINI_MODEL` (writer) or `GEMINI_BATCH_MODEL` (parts) variable to the workflow step, one name or a comma-separated list. The free tier's limits for your key are on [AI Studio's rate-limit page](https://aistudio.google.com/rate-limit).
- **Preview the notes:** on GitHub, open **Actions**, pick **Preview release notes** and click **Run workflow**. It writes the notes the next release would get onto the run's page, with the real key, and builds and publishes nothing. Locally, `python scripts/generate_release_notes.py --no-ai --prompt RELEASE_PROMPT.txt` shows the notes without Gemini and everything it would be sent, and `python -m unittest scripts/test_release_notes.py` tests the script without calling Gemini.
