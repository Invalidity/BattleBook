# Data license

Everything in `data/`, and any dataset BattleBook builds from the AQW Wiki
(such as the `aqw.sqlite` file the wiki crawler writes, the `aqw-items.json`
file it exports for the app, and any release asset of either), is licensed
under
[Creative Commons Attribution-ShareAlike 3.0](https://creativecommons.org/licenses/by-sa/3.0/)
(CC BY-SA 3.0), as the AQW Wiki requires for material derived from it.

If you redistribute the data or something built from it, keep the same
license and the attribution in [ATTRIBUTION.md](ATTRIBUTION.md). The crawler's
database carries its own notice in its `meta` table and each page's address
and editors in its `pages` table. The exported file has the same in its
`notice` and `credits`. Keep those too.

The code in this repository is MIT licensed (see `LICENSE`); it is not derived
from wiki text.

Game art is not included and not covered by any license here; it belongs to
Artix Entertainment.
