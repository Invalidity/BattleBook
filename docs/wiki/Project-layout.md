# Project layout

```
BattleBook/
  assets/      icon (SVG sources: full, 32 px and 16-24 px; ICO for the Windows exe; PNG)
  crates/
    core/      Ultra cards, class rotations, reset times (data/resets.yaml), data loading and validation, fight events and the overlay's fight board
    app/       the GPUI desktop app, the overlay test (src/overlay.rs) and the fight panel with its timeline replay (src/fight_overlay.rs)
    crawler/   AQW Wiki crawler: polite fetching, SQLite cache and queue, page parser, prerequisite tree
    live/      read-only capture probe, fight-state parser, DPS logger and probe log replay (built with the app's `live` feature)
  data/        ultras.yaml, classes/*.json and the crawl's seed and request lists in crawl/ (CC BY-SA 3.0)
  docs/        licenses, attribution, screenshots and these wiki pages
```

The app is built with [GPUI](https://www.gpui.rs) through
[GPUI Kit](https://gpui-kit.com), pinned to an exact version in the workspace
`Cargo.toml` because GPUI is still pre-1.0. The `crawler` and `live` crates
are not published. `live` is left out of a default build from source; release
builds have it.
