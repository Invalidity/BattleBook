# Attribution

BattleBook is an unofficial fan tool, not affiliated with or endorsed by
Artix Entertainment. AdventureQuest Worlds and AQW are Artix Entertainment's
trademarks.

## Data sources

The Ultra cards in `data/ultras.yaml` and the class files in `data/classes/`
restate game mechanics in our own words. Each line cites its sources by id;
the full list with links is at the top of each file.

- **AQW Wiki** and its contributors, <http://aqwwiki.wikidot.com/>
  (CC BY-SA 3.0): boss stats, abilities and phases, and class skills. The
  wiki crawler's database is built from the wiki too; it records each page's
  address and the editors the page thanks (`battlebook-crawler credits`).
  The crawler's test pages in `crates/crawler/tests/fixtures/` are trimmed
  wiki pages, credited in the README there.
- **Batata-Sofi** (<https://www.reddit.com/user/Batata-Sofi/>; she has a
  newer Reddit profile we haven't found yet), *Simplified bosses guide*
  (Google Sheet, shared for the community): current comps and enhancements,
  Darkon taunt cues, and the Dec 2026 fact-check of the Speaker and Darkon
  cards.
- **Solaris guild guides**, <https://solarisaqw.lol/guides> (free for
  everyone, no license stated; used with the guild's OK on the condition
  that the guide writers are credited). Restated in our own words.
  The guide texts name no writer, so we credit the Solaris guild as publisher
  and, guide by guide, the people each page credits for its embedded videos:
  - Ultra weeklies: Ultra Speaker (Arturia, GXNE); Ultra Darkon (MrGoon,
    Ricochet, Palang R); Ultra Dage (MrGoon, Wahzzers, Fam, AqwThrowAway);
    Ultra Nulgath (Zeb, MrGoon); Ultra Gramiel (MrGoon, Wahzzers); Ultra
    Drago (MrGoon, Ricochet); Champion Drakath (MrGoon, ClickBait,
    Guslocks); Grim Challenge (MrGoon).
  - Ultra dailies: Ultra Tyndarius (FAM); Time Inn, for Ezrajal, Warden and
    Engineer (winds); Ultra Aeacus (Oshane); Ultra Vordred (Vinicius
    Scalcon); Apex Azalith, Astral Shrine and Kathool Depths (MrGoon); Temple
    Shrine and Originul (Mr Flames); Ancient Trigoras (Team AoS); Chaos
    Kraken (Ace Of Spade Clan); Devastator Deimos (Azaroth Thesergal, Bruh
    Moment); Graveclaw the Destroyer (ObakastaHOK, Ayayaaaa); Legion Lich
    Lord (MinatoGaming); The Beast (ZacAQW); Void Nerfkitten (FAM, Kttyy ZE);
    Warlord Icewing (TXRX, Alphae, Northcola, Marky Ed).
  - Class guides, used in the class files: Chaos Avenger, King's Echo,
    Legion Revenant, Lord of Order, ArchPaladin and StoneCrusher. These pages
    credit no videos.
- **AQWHub** Ultra guides: Speaker, Astravia (Darkon), Dage and Nulgath, and
  its weekly and daily guide list.
- **Nandixer**, Ultra Malgor (The First Speaker) guide, April 2023.
- **AQWG**, Ultra Bosses.
- **Artix Entertainment** design notes and release posts, linked as sources.
- **AquaStar** by aquaspy (<https://github.com/aquaspy/AquaStar>), an AQW
  launcher: its reminders' reset times, cited in `data/resets.yaml`.
- **BattleBook maintainer's play notes** (Dec 2026, cited as `maintainer`):
  settled kill orders and phase calls on Ultra Engineer, Ultra Tyndarius,
  Ultra Nulgath, Champion Drakath and Grim Challenge where the guides
  disagreed, plus notes on Champion Drakath and Ultra Darkon.

If you wrote a guide or own data cited here and want the credit changed or
your material removed, open an
[issue](https://github.com/Invalidity/BattleBook/issues).

## Inspiration

- [RealmShark](https://github.com/X-com/RealmShark) (MIT) and
  [RealmHound](https://github.com/pillarzz/RealmHound) (MIT), companion tools
  for Realm of the Mad God. BattleBook's name is a nod to them, and it borrows
  RealmHound's core/app split.

## Icon

The BattleBook icon in `assets/` is original to this project and shares the
code's MIT license. It uses no Artix artwork.

The overlay's aura icons are Artix Entertainment's. BattleBook doesn't ship
them: it draws them at run time from the game files the player's own Artix
Game Launcher keeps on their PC.

## Fonts

The themes' heading fonts are bundled from [Google Fonts](https://fonts.google.com)
under the [SIL Open Font License 1.1](https://openfontlicense.org). Each
font's licence text is beside it in `crates/app/assets/fonts` and in the
`docs/fonts` folder of a release.

- [Fraunces](https://github.com/undercasetype/Fraunces) (Tome), the Fraunces Project Authors
- [Chakra Petch](https://github.com/m4rc1e/Chakra-Petch) (Night Raid), the Chakra Petch Project Authors
- [Cinzel](https://github.com/NDISCOVER/Cinzel) (Grimoire), the Cinzel Project Authors
- [Lora](https://github.com/cyrealtype/Lora-Cyrillic) (Verdant), the Lora Project Authors
- [Space Grotesk](https://github.com/floriankarsten/space-grotesk) (Frostbound), the Space Grotesk Project Authors
- [Oswald](https://github.com/googlefonts/OswaldFont) (Forge), the Oswald Project Authors

## Libraries

- [GPUI](https://www.gpui.rs) (Apache 2.0) by Zed Industries, through
  [GPUI Kit](https://gpui-kit.com) (Apache 2.0) by Longbridge.
- Icons: [Lucide](https://lucide.dev) (ISC), bundled by GPUI Kit.
- [winresource](https://crates.io/crates/winresource) (MIT), which puts the
  icon into the Windows exe at build time.
- The wiki crawler uses [ureq](https://crates.io/crates/ureq) (MIT or
  Apache 2.0) with [rustls](https://crates.io/crates/rustls) (Apache 2.0,
  ISC or MIT), [scraper](https://crates.io/crates/scraper) (ISC),
  [rusqlite](https://crates.io/crates/rusqlite) (MIT) with the bundled
  [SQLite](https://sqlite.org) (public domain), and
  [serde_yaml_ng](https://crates.io/crates/serde_yaml_ng) (MIT).
- [libloading](https://crates.io/crates/libloading) (ISC) and
  [serde_json](https://crates.io/crates/serde_json) (MIT or Apache 2.0), used
  by the probe. The probe loads [Npcap](https://npcap.com/) or libpcap at run
  time; neither is bundled.
