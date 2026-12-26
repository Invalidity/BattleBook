# Ultra data format

The cards live in `data/ultras.yaml` and are compiled into the app. The file
is CC BY-SA 3.0 (see [DATA_LICENSE.md](../DATA_LICENSE.md)).

## Top level

| Field | Holds |
| --- | --- |
| `schema` | Format version, currently `1` |
| `license` | `CC-BY-SA-3.0` |
| `sources` | Every guide, sheet or page a line cites |
| `ultras` | One entry per boss |

## A source

```yaml
- id: sheet
  title: "Simplified bosses guide"
  author: Batata-Sofi
  author_url: "https://www.reddit.com/user/Batata-Sofi/"
  url: "https://docs.google.com/spreadsheets/d/..."
  as_of: "2026-12-12"
```

`author`, `author_url` and `as_of` are optional. The app's credit line lists
every author once.

Two more optional fields credit people a source carries without naming them
as its writer:

```yaml
- id: solaris-dage
  title: "Solaris guild guides: Ultra Dage"
  author: Solaris guild
  url: "https://solarisaqw.lol/guides/ultra-weeklies/ultradage"
  video_credits: [MrGoon, Wahzzers, Fam, AqwThrowAway]
  note: "The guide text names no writer. The page credits the people above for its videos."
```

`video_credits` lists the people a guide page credits for the videos it
embeds; the credit line names each of them once. `note` says anything worth
knowing about the source.

## An Ultra

```yaml
- id: ultradarkon
  name: Darkon the Conductor
  short_name: Ultra Darkon
  join: ultradarkon
  reset: weekly
  hp: 22222222   # optional: leave it out when no source gives the HP
  hard_timer: { at_seconds: 270, ability: Curtain Call }
  reward: 5 Insignia
  facts: [...]
  comps: [...]
```

`reset` is `daily` or `weekly`. It puts the boss on that list of the
[Resets](Resets.md) page.

A fact is one line on the card:

```yaml
- kind: taunt
  text: "Taunters take turns; nobody takes two in a row."
  status: confirmed
  sources: [sheet, solaris-darkon]
  note: "Optional. Required in practice for an inference."
```

An Ultra can also list its phases, when a source gives the HP each one
starts at. The overlay names the current phase from this list and the live
parser takes the thresholds from it:

```yaml
phases:
  - { name: Overture, status: unconfirmed, sources: [wiki-darkon] }
  - { name: Recitative, starts_at_hp: 15555555, status: confirmed, sources: [wiki-darkon, solaris-darkon] }
  - { name: Aria, starts_at_hp: 4444444, status: confirmed, sources: [wiki-darkon, solaris-darkon] }
```

The first phase has no `starts_at_hp`; every later one does, each below the
one before it and below the card's `hp`. A phase carries the status and
sources of the card line it comes from, under the same rules as a line.
Leave `phases` out when no source gives the thresholds.

A comp is one source's class line-up:

```yaml
- label: "Solaris"
  source: solaris-darkon
  note: "Optional"
  slots:
    - { class: LoO, enhancements: "Awe Blast, Lucky, Base Forge, Absolution" }
    - { class: "AI, K.E, CSS or LC", job: Damage }
```

## Rules the loader checks

- Source and Ultra ids are unique.
- `reset` is `daily` or `weekly`.
- Every cited source id exists.
- A line has at least one source unless it is an `inference`.
- `confirmed` and `disputed` lines cite at least two different sources.
- Every Ultra has at least one line.
- Phases start in order: only the first has no `starts_at_hp`, and each
  later start is below the one before it and below the card's `hp`.

`cargo test -p battlebook-core` also checks that every inference has a note.

## Card timings

`data/ultra_timings.yaml` holds what the Ultra cards draw for bosses with
recorded timings: phase tabs, the timeline strip, tips, debuffs and team.
Each boss names its card in `ultras.yaml` by `id`. A boss with no entry here
shows its guide lines only, with "No timings recorded yet".

| Field | Means |
| --- | --- |
| `hp`, `beat`, `from` | The header chips: HP, the boss's rhythm, and which run the timings come from |
| `fight_wide` | A phase drawn above the tabs, for mechanics on one clock across every phase (Darkon's Cycle's End) |
| `phases` | One tab each: `label`, `sub` (the line under it), `from` (what 0 on the track is), `axis` (`time` or `hp`), `span` (seconds the track shows, default 60), `mechs`, and `watch`: up to 3 player debuffs the overlay's party list gives a column each in that phase, spelled as in `debuffs` |
| `mechs` | One row and one tile each: `id`, `name`, `kind` (`big`, `boss`, `player`, `beat`), `trigger` (`time`, `hp`, `line`, `event`), `every`, `lasts`, `on`, `act` (one line), `more` (behind Details) and `segs` |
| `segs` | `at` in seconds on a time axis or `hp` in percent on an HP axis, `len` (0 is a tick), `label`, `est` (drawn dashed) and `alt` (a second target, lighter) |
| `tips` | `role` (`all`, `taunt`, `damage`, `support`), `do`, `sign`, `when`, and `mechs`, the ids it lights up |
| `debuffs`, `team` | `name` and `dur`; `role` and `class` |

Mark anything estimated or not seen with `est: true`. Tips stay generic:
taunt order and class tricks depend on the team and come from the player's
own notes. `cargo test -p battlebook-core` checks that every boss has a
card, every segment fits its track, and every tip names a mechanic on the
card.
