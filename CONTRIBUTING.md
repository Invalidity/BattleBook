# Contributing to BattleBook

BattleBook is a planner: it works from public data and never touches the
game client. Read these rules before opening a pull request. Everyone in the
project follows the [code of conduct](CODE_OF_CONDUCT.md), and security
problems go through [SECURITY.md](SECURITY.md), not public issues.

## Issues

Pick the template that fits: bug report, Ultra data correction, or feature
and QoL idea. A data correction needs a source; your own runs count if you
say how many and with which comp. Security problems go through
[SECURITY.md](SECURITY.md) instead.

## Credit

Everyone whose fix, feature, QoL change or data correction is merged gets
credited:

- in [CONTRIBUTORS.md](CONTRIBUTORS.md), with what they did, added in the
  same pull request or right after the merge;
- in the release notes of the version that ships it, which name each pull
  request's author and list first-time contributors.

A data correction reported in an issue counts too, even if someone else
writes the change. Say in the issue or pull request how you'd like to be
named, or write "none" to stay uncredited.

## Hard rules

These PRs get closed:

- Anything that sends packets, loads shops or quests, automates input, or
  wraps, injects into or modifies the game client.
- Anything that asks for an AQW username or password. Character lookup uses
  the public char page only.
- Game art (item icons, badges, sprites) committed to the repo. Link to it or
  load it at runtime instead.

The `live` crate is the optional, read-only module (Phase 3): capture,
cleaning and the fight-state parser, with no UI. The app uses it only with
its `live` feature, which release builds turn on. It may only read; it never
sends, proxies or injects. `crates/live/tests/read_only.rs` fails the build if the pcap
functions that send packets appear in its source.

Please don't discuss the live module on Artix's forums or Discord; their rules
ban discussing bots and hacks there. More in
[Fair play and Artix's rules](docs/wiki/Fair-play.md).

## Ultra data (`data/ultras.yaml`)

- Write lines in your own words and cite every source by its `id`. No
  copy-paste from guides or sheets.
- `status` says how well the line is backed:
  - `confirmed`: two or more independent sources agree
  - `disputed`: sources disagree; give each version with its source
  - `unconfirmed`: one source only
  - `inference`: your own reading; say how you got there in `note`
- When a community guide or sheet informs a line, add it to `sources` with its
  author so they're credited.
- `cargo test -p battlebook-core` checks these rules. The full format is in
  [Ultra data format](docs/wiki/Ultra-data-format.md).

## Class skills and rotations (`data/classes/`)

- One JSON file per class, named after its `id`. Copy one of the examples.
- The same source and status rules as the Ultra data apply. Taunts change
  between updates, so mark a taunt `unconfirmed` unless two sources agree.
- `cargo test -p battlebook-core` checks the files. The full format is in
  [Class rotation format](docs/wiki/Class-rotation-format.md).

Data contributions are licensed CC BY-SA 3.0 (see `docs/DATA_LICENSE.md`).

## Wiki crawler

Keep the rate limit, robots.txt, the local cache and the resumable queue. No
parallel crawling of the wiki, no lower minimum delay, and no fetching of
images or anything but wiki pages. Item seeds go in
`data/crawl/seeds.yaml`; ask for an item with the item request issue. The
data the crawler stores stays CC BY-SA 3.0 with its credit. More in
[Wiki crawler](docs/wiki/Wiki-crawler.md).

## Code

BattleBook is written with AI (see [Made with AI](docs/wiki/Made-with-AI.md)).
Contributions written with AI tools are welcome on the same terms as any
other: you're responsible for what you submit, and the tests must pass.

- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`
  and `cargo test --workspace` must pass; CI runs them on Windows and Linux.
- GPUI is pre-1.0 and pinned to an exact `gpui-kit` version in the workspace
  `Cargo.toml`. Bump it in its own PR and check the window on Windows.

Code contributions are licensed MIT.

## Releases

See [Releasing](docs/wiki/Releasing.md).
