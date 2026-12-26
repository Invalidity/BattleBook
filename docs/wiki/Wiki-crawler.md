# Wiki crawler

`battlebook-crawler` reads the [AQW Wiki](http://aqwwiki.wikidot.com/) into a
SQLite file, and writes the item data file that the app's [Ledger](Ledger.md)
reads. There is one crawler for the whole project, and it works through the
wiki in a fixed order:

1. **Most-farmed items**, the `farmed` list in `data/crawl/seeds.yaml`, and
   everything each one needs.
2. **Niche items**, the `niche` list in the same file.
3. **Requests**, `data/crawl/requests.yaml` and anything queued with
   `battlebook-crawler request`.

"Everything it needs" means the prerequisites, followed one step at a time:
the materials of each merge, the quest pages that reward the item (only the
quests the item names) and the items those quests ask for, and the monsters
that drop it. Shops and monsters are recorded but not followed further, since
the item pages already list their merges and drops.

## Running it

```sh
cargo run --release -p battlebook-crawler -- crawl
```

That queues the seed and request lists built into the crawler and makes at
most 100 requests to the wiki, one every 4 seconds (about 7 minutes). Run it
again to carry on. Stop it whenever you like: each page is saved as it
arrives, and the next run picks up where this one stopped.

| Command | What it does |
| --- | --- |
| `crawl` | Queue the seeds and requests, then crawl. Options: `--limit N` requests this run (default 100), `--delay SECS` between requests (default 4, never under 2), `--max-depth N` steps of prerequisites (default 10), `--max-age DAYS` before a cached page is fetched again (default 30), `--seeds FILE`, `--requests FILE`. |
| `request SLUG...` | Queue pages players asked for. The slug is the end of the wiki address: `void-aura` for `aqwwiki.wikidot.com/void-aura`. |
| `status` | Pages stored, the queue by tier and state, and any pages that failed. |
| `tree SLUG` | What an item needs, from the pages crawled so far. |
| `export` | Write `aqw-items.json`, the file the Ledger reads. `--out FILE` picks another name. See below. |
| `refresh` | Queue every page again. On the next `crawl`, pages younger than `--max-age` are parsed again from the cache without a request, so a parser fix reaches them; older pages are fetched again. |
| `credits` | The license notice and every stored page with the editors it thanks. |

`--db FILE` (before the command) picks the database; the default is
`aqw.sqlite` in the current folder. Git ignores `*.sqlite`.

Example, after the first 8 pages of a crawl:

```text
$ battlebook-crawler tree necrotic-sword-of-doom-sword
Necrotic Sword of Doom (Sword)
  merge (one way):
    Necrotic Sword's Blade x1
      merge:
        Energized Blade x1
          merge:
            Barium of Doom x1  (not crawled yet)
            Unenhanced Doom Blade x1  (not crawled yet)
            Void Aura x100
              quest 'Retrieve Void Auras' (braeus-quests)
              ...
        Void Aura x200  (see above)
    ...
    Void Aura x800  (see above)
    Doom Heart x1
      dropped by ULTRA Sepulchure
  merge (one way):
    Dual Necrotic Swords of Doom x1
      merge:
        Necrotic Sword of Doom (Sword) x1  (see above)
        Weapon Reflection x1  (not crawled yet)
```

Each item is broken down the first time it comes up; later mentions say
"see above". "Not crawled yet" means the crawl hasn't reached that page.

## The item data file

```sh
cargo run --release -p battlebook-crawler -- export
```

`export` turns the database into `aqw-items.json`: every item with its merges,
the quests that reward it, the monsters that drop it and where it is. It
first reads the stored pages again with the current parser, so a parser fix
needs no new crawl, and it asks the wiki for nothing. It ends by listing any
needed item or quest page that isn't in the database; `refresh` and then
`crawl` fetch those.

Counts are per merge or per quest turn-in, as the wiki lists them. A merge has
how many it gives when that's more than one (`gives`). A quest has how many one
turn-in gives (`gives_min` to `gives_max`), and `random` when it doesn't give
the item every time. The layout is in `crates/core/src/items.rs`. Its number
(`schema`) goes up when the layout changes, and the app only reads files with
its own number, so a new app version can need a new export.

The file has no page text. It holds the license, the notice, and the address
and editors of every page it came from, and the app refuses a file without
them.

## Being polite to the wiki

The wiki is run by volunteers on a free host. The crawler keeps to these
rules, and pull requests must not loosen them (see CONTRIBUTING.md):

- **One request at a time.** The crawler is single-threaded, and the
  database is opened in exclusive mode, so a second crawler on the same file
  stops at once.
- **A rate limit.** At least 2 seconds between requests, 4 by default. If
  robots.txt sets a `Crawl-delay`, that wins when it is longer. A 429 answer
  doubles the delay for the rest of the run, and 429 or 5xx answers are
  retried after the `Retry-After` time (at most 10 minutes) or an increasing
  wait.
- **robots.txt is obeyed**, read once per run before the first page.
- **A cache.** Every page is stored with the time it was fetched, and is
  not fetched again for 30 days. Pages the wiki doesn't have are remembered
  too.
- **Resumable.** The queue lives in the database, so a stopped crawl never
  starts over. A page that fails three times is marked failed and skipped.
- **An honest user agent**: `BattleBook-crawler/<version>
  (+https://github.com/Invalidity/BattleBook; one request every few seconds)`.
- **Pages only.** The crawler can only name wiki pages (lowercase letters,
  digits and hyphens on `aqwwiki.wikidot.com`), so it never fetches images,
  files or other sites.

## License and credit

The wiki's text is licensed
[CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/), and so is
everything the crawler stores. The database says so itself: its `meta` table
holds the license, its address and a notice, and the `pages` table keeps each
page's address and the "Thanks to" line naming the editors who wrote it.
`battlebook-crawler credits` prints all of it. The item data file carries the
same license, notice and credits. When BattleBook ships either as a release
download, it goes out under that license with that credit; see [DATA_LICENSE.md](../DATA_LICENSE.md).

## No Artix art

The crawler stores no images. It removes `<img>` tags (and scripts and
iframes) from every page before saving it, so not even the links to item
pictures are kept. If the app shows item art later, it will link to it or
load it at run time, never bundle it.

## The database

| Table | Holds |
| --- | --- |
| `meta` | License, source, notice and schema version. |
| `pages` | The cache: address, title, kind, wiki tags, the page body without images, the editors it thanks, when it was fetched. |
| `missing` | Pages the wiki doesn't have, and when it said so. |
| `queue`, `wanted_quests` | The crawl queue: tier, depth, state, tries, and which quests on a quest page are needed. |
| `items` | Name, type, rarity, price, sellback, description, and AC and Legend tags. |
| `item_locations` | Where an item is: a map, or a shop and its map. |
| `recipes` | Merge materials and counts; rows with the same `recipe` number are one merge. |
| `item_quests`, `item_drops` | Quests that reward an item, monsters that drop it. |
| `quests`, `quest_items` | Each quest on a quest page, its requirements, what one turn-in takes (`required`), what it always gives (`reward`) and what it gives some of the time (`random`). |
| `loose_needs` | What a merge or quest needs that has no page of its own, such as a drop that only exists during the quest, and who drops it. |
| `shop_items`, `monster_drops` | Shop rows with their costs, and monster drop lists. |

## Adding seeds and requests

- **Most-farmed and niche items** go in `data/crawl/seeds.yaml`, in the order
  they should be crawled. Give the exact item page: a name that several
  pages share (such as "Blinding Light of Destiny") is a disambiguation page,
  and `status` lists any seed that is one.
- **Requests** go in `data/crawl/requests.yaml`, or open an item request
  issue and the maintainer adds it. A local `battlebook-crawler request SLUG`
  queues a page in your own database only.

`cargo test -p battlebook-crawler` checks both files.
