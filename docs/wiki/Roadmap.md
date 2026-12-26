# Roadmap

BattleBook is a planner built from public data. It aims to give AQW players
most of what RealmHound gives Realm of the Mad God players, with no contact
with the AQW client.

## MVP

- **Goal tree:** pick a target item and see everything it needs (quests,
  merges, drops, Ultras) with have/need counts and a farm route by map. Built
  as [the Ledger](Ledger.md), without the farm route.
- **Ultra helper:** a mechanics card per boss (phases, abilities, buffs and
  debuffs, taunt rotation, comps and builds), every line with its sources and
  a fact-check status, plus fight timers started from the main window or
  the overlay, with no hotkey needed. In a fight the
  [Ultra Helper](Ultra-helper.md) follows the boss's order.
- **Resets:** weekly and daily Ultra checklists and reset timers. Built: see
  [Resets](Resets.md).

## Data

- AQW Wiki (CC BY-SA 3.0), crawled slowly into SQLite and shipped as a
  release asset.
- Inventory from the public character page.
- Ultra cards hand-written in `data/ultras.yaml`.

## Stack

One Rust workspace: `crawler` (ureq + scraper + rusqlite), `core`, `app`
(GPUI with GPUI Kit's components; egui/eframe is the fallback if GPUI's churn
costs too much), and `live` (a separate crate, left out of a default build from
source and included in releases).

## Phases

0. **Data spike:** crawl one item chain plus its maps and monsters into
   SQLite; find the char page's inventory call. Gate: the tree comes out right
   with no manual fixes. The crawler is built (see [Wiki crawler](Wiki-crawler.md)):
   one central, rate-limited, cached and resumable crawl that takes the
   most-farmed items and their prerequisites first, then niche items, then
   requests, and prints each item's tree for checking. Still to do: the char
   page call.
1. **MVP:** full crawler, goal tree, Ultra helper from YAML, reset tracker,
   char page import. Gate: a week of real farming with it.
2. **Planning:** class readiness per Ultra comp, party planner, what's-new
   feed, a class rotation helper built on community data (see the
   [class rotation format](Class-rotation-format.md)), and more overlay callouts (see the
   [overlay plan](Overlay-plan.md)). Gate: one other player uses it.
3. **Optional live log:** only if a Wireshark check of your own session shows
   plain-text traffic, and only as a separate read-only module, off by
   default, with a ban-risk warning. Feeds the overlay. Dropped if the traffic
   is encrypted. The check itself is in the
   [live capture plan](Live-capture-plan.md). The traffic is plain text, so
   this is now the app's `live` feature: the Live Mode panel and the
   live feed to the overlay. Release builds include it, and it reads only
   between Start and Stop.

## Rules

Artix's rules ban bots, cheats and undefined "third-party programs". BattleBook
stays a planner: it never sends, writes or injects packets or code, never
automates input, never changes the client and never asks for passwords. The
optional live module only reads traffic that already reaches your PC.
