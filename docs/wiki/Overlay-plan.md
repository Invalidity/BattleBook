# Overlay plan

BattleBook is meant to help new players through their first Ultras and help
anyone practice Ultra mechanics. Watching a card in another window and
pressing hotkeys mid-fight is too much to ask during a fight, so the plan is
an overlay: a small, see-through window that sits on top of the game and
calls out what's coming. The window test and the replay feed's widgets
are built (see [Replay and the widgets](#replay-and-the-widgets));
the rest is still a plan.

## How it works

- A separate window, not part of the game. It is transparent, stays on top of
  other windows, and lets clicks pass through to the game underneath.
- It never injects into the game client, reads its memory or changes its
  files. Artix's client doesn't know it's there.
- You set it up from the main BattleBook window: pick the fight, place and
  size the overlay, then lock it. Locked means click-through. Unlocking it
  again is a button in the main window, so there's no hotkey to remember.

## Where the data comes from

The overlay runs from one of three feeds. Only the last needs the live module.

| Feed | Game running? | What it knows |
| --- | --- | --- |
| Guided | No | The Ultra card: phases, attacks, taunt order, zone owners |
| Replay | No | A recorded timeline file, played back at normal or slower speed |
| Live | Yes | Events read from your own game traffic, if the [capture plan](Live-capture-plan.md) shows it's plain text |

Guided and replay modes go ahead whatever the capture shows. If the traffic
turns out to be encrypted, replay has no recordings to play, and guided mode
carries the overlay alone.

## What it shows

| Callout | Guided | Replay and live |
| --- | --- | --- |
| Phase callouts ("Phase 2: his crits heal him") | Step through phases by hand | Changes on its own when HP crosses the card's threshold |
| Taunt countdown and whose turn it is | The card's taunt order, advanced with a click | Counts down to the next attack the card says to taunt, names the player due |
| Taunt landed or missed | Not available | A short "taunted by player2" or "missed: Listen stun" |
| Double-taunt warning (Darkon) | Reminder text | Warns when one player is about to taunt twice in a row |
| Party debuffs | Not available | Who has Truth, a stun or Crit Invert, with time left |
| Zone callouts (Speaker) | The card's zone owners for your party size | Only if zone data turns out to be sent; otherwise the card's list |
| Spoken callouts | Optional | Optional |

Spoken callouts read the same short lines aloud, off by default, with a volume
setting. They would use the system's own speech voice (the `tts` crate is the
first one to try), so there's nothing extra to download.

Each callout ties back to a line on the Ultra card, with that line's sources
and fact-check status. A disputed line shows as disputed on the overlay too.

## Practice and new-player mode

- **Walkthrough:** before a first attempt, the overlay steps through the card
  one mechanic at a time: what the attack looks like, what to do, who does it.
  The window is clickable in this mode, since the game isn't being played.
- **Drill:** the overlay plays a fight from the card's own timings and you
  click "taunt" when your turn comes. It scores taunts on time, late and
  missed. Drills only use timings marked confirmed on the card. Speaker's
  cooldowns (Truth 7s, Listen 12s) are still unconfirmed, so a Speaker drill
  waits until a capture or a second source checks them.
- **Replay:** load a timeline file from a real fight and watch the callouts
  play out against it, paused or slowed down. Timeline files hold events, not
  packets, so a party can share them.

## Can GPUI do it on Windows?

Partly, from reading GPUI's Windows code (official GPUI 0.3.0, the version
GPUI Kit 1.0 uses; the gpui-pre 0.3.16 snapshot that Kit 0.13 used behaves
the same on every row below):

| Need | GPUI today |
| --- | --- |
| Transparent background | Yes: `WindowBackgroundAppearance::Transparent` |
| Always on top, no taskbar entry | Yes: `WindowKind::PopUp` sets `WS_EX_TOPMOST` and `WS_EX_TOOLWINDOW` |
| Clicks pass through to the game | No built-in option |
| Get the native window handle | Yes: `Window` implements `HasWindowHandle` |

The plan for click-through: take the window handle and add the
`WS_EX_LAYERED` and `WS_EX_TRANSPARENT` styles with `SetWindowLongPtrW`
(through the `windows-sys` crate), then call `SetLayeredWindowAttributes` so
the window stays visible. Unlocking removes the two styles again.

What still needs a check on a real Windows PC:

- GPUI draws through DirectComposition. We haven't confirmed that a layered
  window still shows GPUI's output.
- GPUI might reset the window's extended styles after we change them.
- If AQW is set to exclusive fullscreen, no overlay can sit on top of it.
  Windowed or borderless should work.

If the GPUI route fails, the fallback is a small separate overlay window built
with egui (eframe), which has transparent, always-on-top and mouse-passthrough
window options, while the main window stays on GPUI. Both read the same
events from `core`.

Linux comes second. Transparency there needs a desktop compositor, and
click-through works differently on X11 and Wayland.

## The overlay test

`battlebook-overlay-test` is a small program that answers the GPUI question
above on a real Windows PC. It opens the overlay with test callouts on a loop
(a Darkon phase line and a taunt countdown between player1 and player2) and a
control window with Lock, Lock (second way), Unlock and Check styles buttons.
Lock is the `WS_EX_LAYERED` and `WS_EX_TRANSPARENT` route; the second way
sets `WS_EX_TRANSPARENT` alone. It doesn't read or touch the game.

Run it from source with `cargo run -p battlebook --bin battlebook-overlay-test`,
or get the Windows exe from the artifacts of any passing CI run
(`scripts/get-build.ps1` downloads them).

## Replay and the widgets

The overlay is a set of widgets, each in its own small window with its own
place on the game window, like HunterPie's:

| Widget | Default place | Shows |
| --- | --- | --- |
| Boss strip | Top right, above the boss's name | Name, fight time, phase, the next one or two mechanics (the card's hard timer and the next phase's HP), and the boss's auras as chips: the auras the card names first, then the boss's own buffs, then what the party put on it, five at most. An HP bar only with `aqw_hide_ui`, since the game's target frame already shows it. The fight time and the hard timer start when the boss first takes damage and start over when it resets to full HP, dies, or the whole party is dead |
| Party | The free left column | One row per player (the game writes a name in different cases in different messages; it's still one row), taunters first: HP % with a bar, Focus seconds on the holder's tag, and their auras as chips. When the Ultra's timings list auras to watch (`watch` in `data/ultra_timings.yaml`, up to three per phase), each gets a column, so who has it is one glance down; the other auras become a count. Without a watch list the row shows its three most important chips (watched and card-named auras, then monster debuffs, then timed buffs) and a count. `party_two_lines` puts each row on two lines with up to eight chips, for the first four players. A dead player's row greys out with how long ago they died |
| Taunt bar | Under the Music button | Who holds the taunt with a bar counting down; red for 3 seconds when it drops, then gone. A line when one player taunts twice in a row |
| Alerts | Under the taunt bar | One line for 3 seconds: a phase change, or the hard timer 10 seconds out |
| Your bars | Where the game's portrait is | Only with `aqw_hide_ui`: your HP, mana and skill points, since Hide UI hides the game's own. You are the player named in the `tfer` your client sends when you join a map, so the bars appear after your first `/join` while recording |

**Docked.** With `docked` on, the boss strip sits just outside the game
window's right edge and the party and your bars just outside its left edge,
so the fight area stays clear. The taunt bar and alerts stay inside, near
the fight. A docked widget that wouldn't fit on the screen, such as when AQW
is maximized, goes back to its place inside. In edit mode a widget dropped
against the outside of the frame snaps there. Both switches are in the
Record session panel and start off. A docked widget sits over the desktop
or another window, so it always draws a solid panel and never dims, in
either style and at any opacity.

The places come from where AQW's own UI isn't, measured on screenshots of
a game area about 960 by 580: the player frame and its auras top left, the
target frame and boss auras top centre, chat bottom left, the skill bar
and menu along the bottom, and the fight across the middle (x 280 to 620,
y 220 to 530).

**Aura chips.** Each aura is an 18 px chip with a two-letter code ("CF" for
Chaos Fury, "Em" for Empowerment), its stacks in the corner and seconds
left under it. Amber is on the boss, red is on a player and cast by a
monster, blue is cast by a player. The colour comes from the aura's caster
in the game message, not from a list. Only tracked auras show: everything
on the boss, everything harmful, and timed buffs. Untimed buffs (class
passives and stances) show with `show_all_auras`.

**Game icons from your own install.** Each aura message names its icon,
such as `i,i,i,i,i,LoO1`: symbols in the game client's SWF, which the Artix
Game Launcher keeps in its cache (`%APPDATA%\Artix Game Launcher\Cache`).
BattleBook reads that cache, draws the symbol's first frame and saves it as
a PNG in `%LOCALAPPDATA%\BattleBook\icons`, then shows it in the chip with
a border in the chip's colour. No Artix art is in the repo or downloaded,
and the cache is only read. An icon that can't be found keeps its letter
chip. The drawing covers solid and gradient fills, lines, nested sprites,
colour transforms and masks. Many icons animate, and their first frame is
often a flash that fades, so each animated sprite is drawn at its middle
frame. Bitmap fills, filters (glows and blurs) and blend modes are left
out, so a few icons look plainer than in the game. Delete the icons folder
to have them drawn again after a game update.

Most auras a monster casts come with no `icon` in the message at all
(Chaorrupted, Dirge of Astravia, Darkon's notes and the boss's own buffs in
the 17 December recording), so they keep their letter chip.

**Quiet by default.** Panels are 55% opaque (the Record session panel has a
slider) and text has a dark outline, so the game shows through. A widget
that hasn't changed for 4 seconds dims to 40%; countdowns and HP ticks
don't count as changes. Holding the peek key (`Alt` by default) shows full
names, the phase name and aura names in the party list.

`core`'s `board` module works out what to show from timeline events and the
card, and the app's `FightClock` keeps it up to date, so every widget and the
tests read the same thing.

**Locked and edit.** The widgets start locked: clicks pass through to the
game (`WS_EX_LAYERED` and `WS_EX_TRANSPARENT`, the overlay test's Lock), and
a widget with nothing to show draws nothing. `Ctrl+Shift+B` switches to edit:
each widget gets a gold border and its name, even when empty, and can be
dragged anywhere on it. A layer over the game window shades AQW's own UI in
red, the fight in amber and the free space in green. Pressing the hotkey again locks them and hands focus
back to the game. The hotkey is registered with `RegisterHotKey` only while
AQW or a widget is in front, so other programs keep the combination the rest
of the time.

**Following the game.** Every 33 ms the overlay checks which window is in
front. If it belongs to a program in `game_processes` (the Artix Game
Launcher by default), that's the game window, and the widgets sit on its
client area. When anything else is in front, or the game is minimized, the
widgets hide. The only things read from the game window are its position,
its size and which program owns it.

**Snapping.** A widget hangs from one of nine points of the game window (a
corner, the middle of an edge, or the centre) plus an offset. Dropped within
16 pixels of an edge or of a centre line, it snaps flush to it; otherwise it
hangs from the third of the window it was dropped in, so it stays on that
side when the game window is resized.

**Settings.** `%APPDATA%\BattleBook\overlay.json` holds the hotkey, the
peek key, the game programs, how the widgets look and each widget's place.
It's written when a widget is dropped or the opacity slider is let go. A
missing file or a missing setting means the default; a file that doesn't
parse stops the overlay with the reason, so a typo is never overwritten.

```json
{
  "hotkey": "Ctrl+Shift+B",
  "peek_key": "Alt",
  "game_processes": ["Artix Game Launcher.exe"],
  "opacity": 0.55,
  "style": "compact",
  "show_all_auras": false,
  "party_two_lines": false,
  "aqw_hide_ui": false,
  "docked": false,
  "widgets": {
    "taunt_bar": { "x": "middle", "y": "start", "dx": 62, "dy": 88 }
  }
}
```

`style` is `compact` (see-through panels) or `minimal` (no panels, outlined
text only). `opacity` runs from 0.2 to 1 and sets the panels inside the
game window; docked widgets and your bars are always solid. `party_two_lines` is the Record session panel's "Two-line party rows" switch. The widget keys are `boss_strip`,
`party`, `taunt_bar`, `alerts` and `your_bars`; `docked_widgets` holds
their docked places the same way. Places saved for the old `boss`,
`taunt`, `auras` and `deaths` widgets are ignored.

The hotkey takes Ctrl, Shift and Alt with a letter, a digit, F1 to F24 or
ScrollLock. Letters and digits need Ctrl or Alt, so typing in chat can't hit
them. The peek key is one key: Alt, Ctrl, Shift, a letter, a digit or F1 to
F24. It's only read while the game is in front, and the game still gets
it.

The widgets are fed by the Record session panel in the main app, built with
the `live` feature (`cargo run -p battlebook --features live`). Start opens
the widgets and feeds them the recording as it fills; they pick the Ultra's
card when you enter its room and stay empty elsewhere. Stop saves the log
and leaves the widgets open but empty until the next Start.

The replay programs (`battlebook-replay` for timeline files and
`battlebook-fight-replay` for saved logs) were dropped on 2026-12-17. Saved
logs and timelines are now test inputs: `crates/app/tests/live_feed.rs`
plays logs through the same feed as the live panel, and
`crates/app/tests/fight_overlay.rs` plays the sample timeline.

On Windows the widgets show only while AQW is in front. Other systems have
no game window to follow, so the widgets sit on the primary display.

The app uses the `live` crate only with the `live` feature. Release builds
have it; a default build from source doesn't. Either way, no traffic is read
until you press Start. Still to come: a
settings screen in the main window (today the hotkey is changed in the
file).

## Fair play

Suggested wording for the overlay's first-run notice and the README:

> The overlay is a separate window drawn on top of the game. It doesn't touch
> the AQW client, read its memory or send anything to the game server. It
> shows what the Ultra card says, a recorded fight, or, if you turn on the
> live module, what your own PC already receives from the server.
>
> Artix's rules ban bots, cheats and undefined "third-party programs". The
> overlay doesn't play for you, but we can't promise how Artix will read that
> rule. The live module reads your game traffic, which is a grey area, and
> only between Start and Stop. Use either at your own risk.

## Build order

1. Event types and the timeline file format in `core`.
2. Overlay window spike on Windows: transparent, on top, click-through,
   locked and unlocked from the main window.
3. Guided mode and the walkthrough, starting with the easier Ultras:
   Nulgath, Dage and Drago. Easier fights make overlay problems quicker to
   troubleshoot. They need Ultra cards in
   `data/ultras.yaml` first, sourced like Speaker's and Darkon's. Speaker
   and Darkon follow once the easier fights work.
4. Drill mode from confirmed card numbers.
5. Spoken callouts.
6. Replay mode, once a timeline file exists. The widgets replay
   timeline files and saved probe logs, and `--speed` below 1 slows it down;
   pausing is next.
7. Live feed, only if the capture plan's gate passes.
