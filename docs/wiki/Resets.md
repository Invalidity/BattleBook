# Resets

The Resets page counts down to AQW's weekly and daily resets and lists the
Ultras under each. Tick an Ultra once you've turned in its quest; the tick
clears itself when that Ultra resets, even if BattleBook was closed.

BattleBook can't see your quests, so it only knows what you tick. The list
is for one character. Ticks are kept in `resets.json` in
`%APPDATA%\BattleBook` (`~/.config/battlebook` on Linux) and stay on your PC.

## Reset times

| Reset | Server time (US Eastern) | UTC, November to March | UTC, March to November |
| --- | --- | --- | --- |
| Daily | Midnight | 05:00 | 04:00 |
| Weekly | Friday, 12:01 AM | Friday, 05:01 | Friday, 04:01 |

The app shows each reset in your own time zone, from your system's setting.

| Rule | Status | Sources |
| --- | --- | --- |
| Daily quests reset at midnight, server time | Confirmed | [Artix, March 2023](https://www.aq.com/gamedesignnotes/aqw-22mar23-wednesdayupdates-9134), [AquaStar](https://github.com/aquaspy/AquaStar) |
| Weekly quests reset on Friday at 12:01 AM | Confirmed | [Artix, March 2022](https://www.aq.com/gamedesignnotes/aqw-4mar22-dagechallenge-8728), [AQWG](https://sites.google.com/view/aqwg-net/ultra-bosses), AquaStar |
| Server time is US Eastern | Confirmed | [Artix's gift schedule](https://www.aq.com/lore/dailygifts), AquaStar |
| The server follows US daylight saving | Unconfirmed | AquaStar |

Artix writes "EST" all year and never says whether the server's clock changes
with US daylight saving. BattleBook follows AquaStar, which says it does. If
that's wrong, the countdowns will run out an hour early from March to
November. If you see that happen, please open an issue.

The rules live in `data/resets.yaml`, with the same statuses as the
[Ultra cards](Ultra-cards.md#status). `cargo test -p battlebook-core` checks
them, including the clock changes.
