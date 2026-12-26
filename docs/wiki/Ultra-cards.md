# Reading the Ultra cards

The Ultras page lists every boss on the left; hover one for its rhythm.
Bosses in a muted colour have no recorded timings yet.

A boss with recorded timings shows, top to bottom: HP, `/join` and rhythm
chips; a tab per phase; the timeline, one row per mechanic, with big hits
in the accent colour, boss buffs in the second accent and player debuffs in
gold (rose on dark themes), dashed where a time is estimated or wasn't seen;
tips by role; a tile per mechanic; the debuffs you'll see; and the team.
Pick a timeline row to open its tile and light up the tips that go with it.
Darkon's Cycle's End runs across all three acts, so it has its own strip
above the tabs, and Champion Drakath's track runs on HP, 100% to 0%.

The timings come from the maintainer's recorded runs (see
[Ultra data format](Ultra-data-format.md#card-timings)). Every card also
keeps its guide lines from the community guides, each with a kind, a status
and the sources it comes from, behind the "Show guide lines" button.

## Status

| Status | Means |
| --- | --- |
| Confirmed | Two or more independent sources agree. |
| Disputed | Sources disagree. The line gives each version and who says it. |
| Unconfirmed | One source says so, or no second source covers the detail. |
| Our reading | Worked out from the sources' numbers; no guide states it. The line's note says how. |

The app checks these rules every time it loads the data: a confirmed or
disputed line with fewer than two sources is rejected.

## Kind

| Kind | Covers |
| --- | --- |
| Stat | HP, shields, damage modifiers |
| Timer | Cooldowns and fight time limits |
| Phase | What changes at each HP threshold |
| Ability | What a boss move does and how to answer it |
| Taunt | Who taunts what, and in what order |
| Comp | Class line-ups |
| Tip | Practical advice from the guides |

## Sources

The Sources column lists source ids. The full list, with authors and links,
is at the top of `data/ultras.yaml` and in [ATTRIBUTION.md](../ATTRIBUTION.md).
Class names stay abbreviated the way the guides write them (LoO, LR, AP, PCM).

Each source also carries its credits. The Solaris guild's guide texts name no
writer, so their sources credit the Solaris guild and the people each guide
page credits for its videos. The app's credit line lists them.

## Cards so far

Weekly:

- Ultra Speaker (The First Speaker)
- Ultra Darkon (Darkon the Conductor)
- Ultra Dage, Ultra Nulgath, Ultra Gramiel, Ultra Drago
- Champion Drakath
- Grim Challenge (Mechabinky & Raxborg 2.0)

Daily:

- Ultra Tyndarius
- Ultra Ezrajal, Ultra Warden and Ultra Engineer (Time Inn)
- Ultra Aeacus, Ultra Vordred
- Apex Azalith, Astral Shrine, Kathool Depths, Temple Shrine
- Void Flibbi, Void Nightbane and Void Xyfrag (Originul), Void Nerfkitten
- Ancient Trigoras, Chaos Kraken, Devastator Deimos, Graveclaw the Destroyer
- Legion Lich Lord, The Beast, Warlord Icewing

The daily cards past the Time Inn take their lines from the Solaris guides
alone, so most read as unconfirmed until a second source checks them. Their
`reset` follows Solaris's "Ultra dailies" category, and a card leaves out
the HP when no source we checked gives it. More checks follow once the
crawler can fill in the wiki stats; see the [roadmap](Roadmap.md).
