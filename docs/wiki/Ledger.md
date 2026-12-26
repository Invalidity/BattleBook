# The Ledger

The Ledger tracks an item you're working towards: everything it needs, what
those things need, and how much of each you have.

## The item data file

The Ledger reads one file, `aqw-items.json`, made from the AQW Wiki by the
project's [wiki crawler](Wiki-crawler.md). Your app never visits the wiki by
itself. BattleBook looks for the file in two places and uses the newest:

- the settings folder: `%APPDATA%\BattleBook` on Windows,
  `~/.config/battlebook` on Linux;
- the folder BattleBook is in.

Without the file, the page says so and shows the folder, and the rest of the
app works as usual. The file covers the most-farmed items and what they need,
not the whole wiki.

## Using it

- **Add a goal** lists the most-farmed items. Type to search every item in
  the file, including the ones that are only sold in a shop.
- **Outline** shows a goal as a list you can fold. **Map** shows a card per
  part, for goals with up to 5 parts.
- **Counts** are yours to type in; BattleBook doesn't read your inventory.
  What a part needs is per merge or per quest turn-in.
- **Ready to turn in** (or to merge) shows when you have everything for one.
  Pressing "I turned it in" takes the materials off your counts and adds what
  the quest or merge gives, using the lowest number when it varies.
- **Where to get it** lists every way the wiki gives. When there are several,
  pick the one you're doing and the goal follows it.

You have one count per item, like in your inventory. When a goal needs an item
in several places, your count goes to the deepest step first.

Goals and counts are saved in `ledger.json` in the settings folder.

## Credit

Item data comes from the AQW Wiki and its contributors under
[CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/); see
[DATA_LICENSE.md](../DATA_LICENSE.md). Each item's panel names the editors its
page thanks and links to the page.
