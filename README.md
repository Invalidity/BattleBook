<img src="assets/icon.svg" alt="BattleBook icon: a red spellbook in front of a crossed sword and mage staff on a navy badge with a gold ring" width="96">

# BattleBook

An unofficial AQW companion for Ultras and item goals.

[![CI](https://github.com/Invalidity/BattleBook/actions/workflows/ci.yml/badge.svg)](https://github.com/Invalidity/BattleBook/actions/workflows/ci.yml)

BattleBook is a desktop app for AdventureQuest Worlds players. Today it holds
a card for each Ultra boss: its mechanics, timings, tips, comps and taunt
plans. It also counts down to the daily and weekly resets, with a checklist of
the Ultras you've done, and the Ledger tracks what an item you're farming for
needs. The app never changes the game client or reads its memory.

> BattleBook is a fan project. It is not affiliated with, endorsed by or
> supported by Artix Entertainment. AdventureQuest Worlds and AQW are
> trademarks of Artix Entertainment.

![The BattleBook window on Windows in the Tome theme: the boss list beside The First Speaker's card, with its mechanics timeline and tips](docs/img/ultras-windows.png)

## What it does now

BattleBook is in early development (version 0.1).

- **Ultras:** 29 Ultra bosses, the weeklies from Speaker to Grim Challenge
  and the Ultra dailies the Solaris guides cover. Pick a boss from the list
  to open its card. Nine bosses have a timeline of their mechanics, timed
  from recorded runs, with tips by role and a tile per mechanic. Every card
  keeps its guide lines behind "Show guide lines with sources", each with a fact-check
  status and its sources. See [Reading the Ultra cards](docs/wiki/Ultra-cards.md).
- **Resets:** countdowns to the weekly and daily resets, and a checklist of
  the Ultras. A tick clears itself when that Ultra resets. See
  [Resets](docs/wiki/Resets.md).
- **Ledger:** pick an item goal and see everything it needs, with how much of
  each you have. It needs an item data file made with the wiki crawler, which
  no release includes yet. See [The Ledger](docs/wiki/Ledger.md).
- **Settings:** eight themes. Tome (parchment, deep red and gold) is the
  default; the others are Night Raid, Field Guide, Grimoire, Verdant,
  Frostbound, Forge and High Contrast.
- **Live Mode and the overlay:** Live Mode reads your own game
  traffic between Start and Stop, and the overlay shows the fight on
  widgets over the AQW window: boss HP, taunts, auras and deaths. The
  [Ultra Helper](docs/wiki/Ultra-helper.md) follows the boss's attack order:
  what he does now, whose turn it is and what comes next.
  `Ctrl+Shift+B` switches the widgets between locked and edit. Both only
  read, but reading game traffic is a grey area under Artix's rules, so use
  them at your own risk; see [Fair play](docs/wiki/Fair-play.md). They need
  [Npcap](https://npcap.com/) on Windows, or libpcap on Linux. The rest of
  the app works without it.
- **Wiki crawler:** a separate command-line tool that reads AQW Wiki pages
  into a local database, and makes the Ledger's item data file from it. See
  [Wiki crawler](docs/wiki/Wiki-crawler.md).

What comes after that is on the [roadmap](docs/wiki/Roadmap.md).

## Download

Builds for Windows and Linux are on the
[Releases page](https://github.com/Invalidity/BattleBook/releases), with a
`SHA256SUMS.txt` to check them against. The Windows build isn't
code-signed, so SmartScreen warns about it the first time.
[Installing](docs/wiki/Installing.md) covers both systems and the checksum
check.

To build it yourself:

```sh
git clone https://github.com/Invalidity/BattleBook.git
cd BattleBook
cargo run --release -p battlebook
```

Add `--features live` for Live Mode and the overlay, which the release
builds have. You need Rust and, on Windows, the Visual Studio Build Tools. See
[Building from source](docs/wiki/Building-from-source.md).

## Made with AI

BattleBook is written with AI. The code, documentation, data cards and icon
were produced by Claude, Anthropic's AI model, working in Claude Code under
the direction of the maintainer ([Invalidity](https://github.com/Invalidity)).
Every guide line on an Ultra card cites the guides it comes from, and its
status says whether they agree. Please report anything wrong as an issue.
More in [Made with AI](docs/wiki/Made-with-AI.md).

## Fair play

BattleBook will never include bots, automation, packet sending, shop or quest
loading, or any change to the game client, and it never asks for your AQW
password. Artix's rules ban bots, cheats and third-party programs without
defining the last one, so using any outside tool with AQW carries some risk
to your account. The Ultra cards work only from built-in data and files you
open. Live Mode reads your own game traffic, only between Start and Stop,
and never sends, changes or blocks any of it. See
[Fair play and Artix's rules](docs/wiki/Fair-play.md).

## Privacy

The app makes no network requests. It collects nothing, has no accounts and
sends no telemetry. Live Mode saves its logs on your PC, with logins,
chat and tokens removed and player names swapped for player1, player2 and so
on, and uploads nothing. The wiki crawler reads public AQW Wiki pages only
when you run it and keeps what it fetches on your computer. See
[Privacy](docs/wiki/Privacy.md).

## Documentation

The [wiki pages](docs/wiki/Home.md) cover installing, building, reading the
Ultra cards, the data formats, the overlay and live capture plans, the
roadmap and how releases are made.

## Contributing

Issues and pull requests are welcome: bug
reports, Ultra data corrections with a source, fixes and QoL ideas. Read
[CONTRIBUTING.md](CONTRIBUTING.md) first; it has the rules a pull request must
keep and the issue templates to use.

Everyone whose fix, QoL change or data correction is merged is credited in
[CONTRIBUTORS.md](CONTRIBUTORS.md) and in the release notes of the version
that ships it.

Everyone in the project follows the [code of conduct](CODE_OF_CONDUCT.md).
Report security problems privately as [SECURITY.md](SECURITY.md) describes.

## License

- Code: [MIT](LICENSE).
- Data in `data/` and anything derived from the AQW Wiki: CC BY-SA 3.0, see
  [DATA_LICENSE.md](docs/DATA_LICENSE.md).
- The themes' heading fonts: SIL Open Font License 1.1, listed in
  [ATTRIBUTION.md](docs/ATTRIBUTION.md#fonts).
- No Artix game art is included. The overlay draws aura icons at run time
  from the game files the Artix Game Launcher already keeps on your PC;
  none are bundled or downloaded.

## Credits

- **Batata-Sofi** ([u/Batata-Sofi](https://www.reddit.com/user/Batata-Sofi/)
  on Reddit), whose *Simplified bosses guide* sheet, shared for the community,
  informs the Speaker and Darkon cards.
- The [Solaris guild guides](https://solarisaqw.lol/guides), used with
  the guild's OK as long as the writers are credited. The guide texts
  name no writer, so we credit the Solaris guild and the people each guide
  page credits for its videos: MrGoon, Wahzzers, Ricochet, Arturia, GXNE,
  Palang R, Fam, AqwThrowAway, Zeb, ClickBait, Guslocks, winds, Oshane,
  Vinicius Scalcon, Mr Flames, Team AoS, Ace Of Spade Clan, Azaroth Thesergal,
  Bruh Moment, ObakastaHOK, Ayayaaaa, MinatoGaming, ZacAQW, Kttyy ZE, TXRX,
  Alphae, Northcola and Marky Ed.
- The [AQW Wiki](http://aqwwiki.wikidot.com/) and its contributors, AQWHub,
  Nandixer and AQWG, for the guides the cards cite.
- [RealmShark](https://github.com/X-com/RealmShark) and
  [RealmHound](https://github.com/pillarzz/RealmHound), the Realm of the Mad
  God companions behind BattleBook's name and its core and app split.
- [GPUI](https://www.gpui.rs) by Zed Industries and
  [GPUI Kit](https://gpui-kit.com) by Longbridge.

Full list with licenses: [ATTRIBUTION.md](docs/ATTRIBUTION.md).

If you wrote a guide or own data that BattleBook cites and want the credit
changed or your material removed, open an
[issue](https://github.com/Invalidity/BattleBook/issues) and we'll take care
of it.
