# Class rotation format

The class rotation helper will show a class's skills, which of them taunt,
and the skill order players use for a job such as a taunt loop. The data
comes from players, one JSON file per class in `data/classes/`. The files
are compiled into the app and are CC BY-SA 3.0 (see
[DATA_LICENSE.md](../DATA_LICENSE.md)).

Three classes ship as examples: `chaos-avenger.json`, `kings-echo.json`
and `frostval-barbarian.json`. Copying one is the quickest way to start.

## Adding or fixing a class

1. Copy an example to `data/classes/<id>.json`, where `<id>` is the class
   name in lowercase words joined by dashes (`kings-echo`, `legion-revenant`).
   The file name and the `id` inside must match.
2. Fill in the five skills from the class's AQW Wiki page, in the order the
   page lists them.
3. Add what you know about taunts and rotations, each with its sources and
   a status (below).
4. Run `cargo test -p battlebook-core`. It names the file and the line that
   breaks a rule. CI runs the same check.
5. Open a pull request. Say how you'd like to be credited, as
   [CONTRIBUTING.md](../../CONTRIBUTING.md) explains.

Write in your own words. Don't copy text from guides or sheets, and don't
copy data from a community sheet unless its owner has said you may.

## Skill slots

Slots use the names the game sends, so a rotation can be matched against the
skills the live parser records.

| Slot | Hotbar key | What it is |
| --- | --- | --- |
| `aa` | 1 | Auto attack, the wiki's first skill |
| `a1` | 2 | Second skill on the wiki page |
| `a2` | 3 | Third skill |
| `a3` | 4 | Fourth skill |
| `a4` | 5 | Fifth skill |
| `i1` | 6 | Consumable: a potion or a scroll such as Scroll of Enrage |

Guides that say "skill 3" mean hotbar key 3, which is `a2`. The slot names
are confirmed from the probe; that they line up with the keys this way is
our reading. Passives aren't listed.

## Status

Every claim has a `status` and the `sources` that back it, as on the Ultra
cards:

- `confirmed`: two or more independent sources agree
- `disputed`: sources disagree; say each version and its source in `note`
- `unconfirmed`: one source, or sources nobody has checked against a fight
- `inference`: your own reading; `note` must say how you got there

Taunts change between game updates, and old lists keep classes that no
longer taunt. When in doubt, use `unconfirmed`.

## A class file

```json
{
  "schema": 1,
  "license": "CC-BY-SA-3.0",
  "id": "kings-echo",
  "name": "King's Echo",
  "aliases": ["KE"],
  "sources": [ ... ],
  "skills": [ ... ],
  "taunt": { ... },
  "rotations": [ ... ],
  "notes": [ ... ]
}
```

| Field | Holds |
| --- | --- |
| `schema` | Format version, currently `1` |
| `license` | `CC-BY-SA-3.0` |
| `id` | Lowercase words joined by dashes, the same as the file name |
| `name` | The class's name in the game |
| `aliases` | Optional. Short names players use. Case and dots don't count, so `KE` also matches `K.E` |
| `sources` | Every page or person a claim cites, written like the Ultra card sources (see [Ultra data format](Ultra-data-format.md)) |
| `skills` | Exactly one skill for each of `aa`, `a1`, `a2`, `a3` and `a4` |
| `taunt` | Optional. Whether the class taunts at all |
| `rotations` | Optional. Skill orders for a job |
| `notes` | Optional. Lines that fit nowhere else: `text`, `status`, `sources`, `note` |

No two classes may share a name or alias. Unknown fields in the class, its
skills, taunt, rotations and notes are refused, so a typo shows up in the
test instead of being ignored.

When a source is also in `data/ultras.yaml`, use the same `id` and copy its
title, author, URL and video credits as they are there. The test checks
this.

### A skill

```json
{
  "slot": "a3",
  "name": "King's Shield",
  "cooldown_seconds": 5,
  "status": "confirmed",
  "sources": ["wiki-kings-echo", "artix-kings-echo"],
  "focus": {
    "applies": true,
    "seconds": 4,
    "status": "confirmed",
    "sources": ["wiki-kings-echo", "artix-kings-echo"],
    "note": "Can't apply Focus again until CORVAK! is used."
  }
}
```

`status` and `sources` on the skill back its name and cooldown.
`cooldown_seconds`, `focus` and `note` are optional. Leave `focus` out
when no source says either way. Give `seconds` only when `applies` is true.

### Taunt

```json
"taunt": {
  "applies": false,
  "status": "confirmed",
  "sources": ["wiki-frostval-barbarian", "maintainer"],
  "note": "Older taunt lists still name this class."
}
```

Use it to record that a class doesn't taunt, or that it does when no source
says which skill. A class whose `taunt` says `false` can't have a skill whose
`focus` says `true`.

### A rotation

```json
{
  "id": "dage-loop-taunt",
  "label": "Loop taunt",
  "ultra": "ultradage",
  "repeat": true,
  "steps": [
    { "slot": "a2", "note": "Flux: Focus on Dage." },
    { "slot": "i1", "note": "Scroll of Enrage." }
  ],
  "skip": ["a3"],
  "status": "unconfirmed",
  "sources": ["solaris-dage", "aqwhub-dage"],
  "note": "Optional, required for an inference."
}
```

| Field | Holds |
| --- | --- |
| `id` | Unique within the class, lowercase words joined by dashes |
| `label` | What the rotation is for, shown in the app |
| `ultra` | Optional. The Ultra card's `id` from `data/ultras.yaml`, when the rotation is for one fight |
| `steps` | The presses in order. `slot` is a skill slot or `i1`; `times` (optional, at least 1) is how many presses in a row, as in "3 (×8)"; `note` is optional |
| `repeat` | Optional, default `false`. Whether the steps loop |
| `any_order` | Optional, default `false`. The steps are a set to keep pressing, not an order, as in a guide that says "just spam" |
| `skip` | Optional. Skills to leave out; a skipped skill can't be a step |

List only the steps your sources give. If a guide names the taunts but not
the presses in between, list the taunts and say so in `note`.

Guides number skills by hotbar key, so "5 → 3 → 2 → 4" is `a4`, `a2`, `a1`,
`a3`. When you work a rotation out from the skill text yourself, mark it
`inference` and say in `note` what you read.

## Rules the loader checks

- `schema` is `1`, `license` is `CC-BY-SA-3.0`, and the file name is
  `<id>.json`.
- Ids are lowercase words joined by dashes; class ids, rotation ids within a
  class and source ids within a file are unique.
- No two classes share a name or alias.
- Every class has exactly one skill in each of `aa`, `a1`, `a2`, `a3`, `a4`.
- Rotation steps use those slots or `i1`, with `times` at least 1 when
  given; `skip` uses skill slots only.
- Every cited source exists in the same file.
- A claim has at least one source unless it is an `inference`, and an
  `inference` has a `note`.
- `confirmed` and `disputed` claims cite at least two different sources.
- A rotation's `ultra` is a card in `data/ultras.yaml`.
