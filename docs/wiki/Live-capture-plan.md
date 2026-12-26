# Live capture plan

This is the plan for the check that decides whether the optional `live`
module (Phase 3 on the [roadmap](Roadmap.md)) goes ahead. The probe below
runs the check; the Wireshark steps further down do the same by hand. Either
way, it's your own PC and your own fights.

## Do you need Wireshark?

No. The probe does the check, and Wireshark is a fallback.

RealmShark doesn't use Wireshark either. Its README says it reads packets
"directly from the network adapter" through Npcap and a pcap library,
"without the ability to modify, block or send packets". The probe and the
live module work the same way: Npcap underneath, BattleBook's own reader on
top. Players install Npcap, not Wireshark. We found no public write-up of how
RealmHound reads the game.

## Live Mode (was the probe)

The probe was a separate test program until 2026-12-17. It is now the
Live Mode panel in the main app, built with the app's `live` feature,
which release builds have; the reading and cleaning code is the `live`
crate, which has no UI. It:

- reads every network adapter with an address, without promiscuous mode, so
  it sees only this PC's own traffic;
- finds the game connection on its own by looking for SmartFoxServer message
  starts (`%xt%`, `{"t":"xt"` and `<msg t=`), so there's no port to guess;
- says in one line whether the game's messages are plain text, or whether
  the busiest connection that isn't HTTPS looks encrypted;
- reads each connection's host name from the start of its TLS handshake,
  which isn't encrypted, and says so when AQW's game connection goes to an
  encrypted WebSocket server such as `ws8.aq.com`. Host names on any site
  that isn't Artix's are dropped as soon as they're read, so the log doesn't
  list the sites you visit;
- has a Mark event button, so you don't need to write times down;
- feeds the messages to the overlay widgets as they arrive, using the Ultra
  card whose `join` matches the map you enter (`moveToArea`'s
  `strMapName`); on a map with no card the widgets stay empty;
- saves a text file of game messages only, cleaned as described under
  "Saving and sharing a capture" below, plus counts per connection. No
  packets, addresses or raw bytes go into the file;
- saves a second file listing the commands the fight parser doesn't read
  yet, with how often each came and up to three cleaned examples.

The app loads Npcap when it opens, and the panel says so if Npcap isn't
installed. Nothing is read until Start. It only
loads Npcap's receiving functions: the pcap functions that send or inject
packets are never looked up, and a test fails the build if they appear in the
crate's source. It loads `wpcap.dll` from Npcap's own folder only, so a file
planted next to the exe can't be picked up.

To use it:

1. Install Npcap from [npcap.com](https://npcap.com/) (free for personal
   use). This is an install on your PC, so it's your call.
2. Log in to AQW first, then open BattleBook. Starting after login keeps
   the login message out of what it reads. It only sees a
   connection's host name when the connection opens, so if AQW is already on
   a server when you press Start, switch servers once.
3. Type your character name and your party's names, separated by commas.
   It also swaps names it finds in name fields, the who list and
   combat updates, so players already in the room are covered too.
4. Press **Start** and do an Ultra fight. Press **Mark event** at moments you
   want to find later: a phase change, a taunt, a death, a Speaker zone.
5. Press **Stop and save**. Both files are in the `recordings` folder next
   to the exe. Read them before you share them.

Checking a capture saved from Wireshark (`--file capture.pcap`) went with
the probe program; the pcap reader is still in the `live` crate.

It's in the release builds. For a newer one, build it with
`cargo run -p battlebook --features live`, or get the Windows exe from the artifacts of any passing CI run (`scripts/get-build.ps1`
downloads them).

The cleaning rules are guesses until we see real AQW messages, which is why
the log needs a read before it's shared.

## Read-only, always

The live module may only read traffic that already reaches your PC. It never
sends, writes, changes or injects packets or code, never sits between the
client and the server as a proxy, and never touches the game client. Sending
or changing game traffic would be botting or cheating, and pull requests that
do it are closed.

## The grey area

Reading your own network traffic doesn't touch the client, but Artix's rules
ban "third-party programs" without saying which ones. A packet reader is the
kind of tool that rule could be read to cover. We can't promise how Artix will
treat it, and using it is at your own risk. The live module ships with this
warning and reads nothing until you press Start. See [Fair play](Fair-play.md).

## What we know and what we don't

Probe runs on 14 to 16 December 2026 settled most of this. They used the
normal Artix Game Launcher 2.2.0 and covered Queen Iona, Nulgath, Overfiend
Blade and Dage, solo and in parties of up to four, including one 55-minute
session.

| Item | Status |
| --- | --- |
| AQW runs on SmartFoxServer over a plain TCP socket | Confirmed with the normal launcher. The experimental Ruffle launcher maps the game hosts to WebSocket over TLS on port 443 (its program file holds the host table, and the first probe run on 2026-12-14 saw only encrypted port 443 traffic from it), which the probe can't read. |
| The game server listens on port 5588 | Partly. The port depends on the server: runs saw 5588, 5591 and 5594. The probe finds the connection by its messages, so this doesn't matter. |
| Game messages are plain text: `%xt%...%` strings and JSON | Confirmed. The gate for Phase 3 is passed. |
| Each message ends with a null byte | Confirmed. No saved message was cut off. |
| Combat updates arrive as JSON with a `cmd` field (a combat tick, often called `ct`) holding monster HP, auras and animations | Confirmed. `ct` carries monster HP under `m`, player HP under `p`, auras under `a` and animations under `anims`. |
| The traffic is encrypted | No, with the normal launcher. Some single messages arrive as one long encoded string (3,532 in the 55-minute run); they seem to follow player data requests, so they may hold join data. The probe now logs their length and characters so we can tell what they are. |
| Speaker's zone assignment or player position is sent to clients | Partly. Queen Iona's zones arrive as `event` with `zoneSet` (`"A"`, then `""` about four seconds later). Positions arrive in `%xt%uotls%` (`tx`, `ty`). A per-player zone assignment hasn't been seen yet; Speaker isn't captured. |
| Login happens over HTTPS, then the game socket carries the username and a session token | Unconfirmed. The probe starts after login, so it hasn't seen one. Treat every capture as if it holds the token until you've checked. |

## By hand with Wireshark

Use these steps if the probe can't run, or to double-check what it says.

### Setting up Wireshark on Windows

1. Install Wireshark from [wireshark.org](https://www.wireshark.org/). Let it
   install Npcap, the Windows capture driver. This is an install on your PC,
   so it's your call.
2. Close other programs that use the network heavily (downloads, streams) so
   the capture stays small.
3. Open AQW, log in, pick a server and wait until you're standing in a town.
   Starting the capture after login keeps the login message, and the session
   token in it, out of the file.
4. In Wireshark, pick the network adapter that's carrying traffic (the one
   with the moving line), and set the capture filter to `tcp port 5588`.
5. Start the capture.

If nothing shows up on port 5588, the port guess is wrong. Capture with no
filter for 30 seconds while you walk between rooms, then open
**Statistics > Conversations > TCP** and look for the conversation whose
packet count goes up when you move. Its server port is the game port. Write it
down and use it as the filter from then on.

### Checking whether it's plain text

1. Right-click any packet on the game port and choose **Follow > TCP Stream**.
2. If you can read words like room names, your character name or `%xt%`, the
   traffic is plain text. If it's random characters, it's encrypted.
3. Note which one you saw. If it's encrypted, stop here: that answers the
   Phase 3 question.

## The event checklist

Record one fight per capture. Before each fight, note the clock time so you
can match the capture to what happened. For each event, write down the time
you saw it in game (to the second if you can) and what happened.

| Event | What to do or watch for | What to note |
| --- | --- | --- |
| Boss HP | Fight normally | HP at a few moments you can read off the boss bar |
| Phase change | Push Darkon past 70% and 20%, or watch Speaker's heal at a zone | The time and HP when the phase changed |
| Boss auras | Watch the boss's buff icons | Aura name, when it appeared, when it went away |
| Player auras | Watch your own and party debuffs (Truth, stun, Crit Invert, mana cost) | Aura name, who had it, start and end time |
| Taunt applied | Each time someone taunts | Who taunted and when |
| Missed taunt | A warning nobody taunted in time | The warning's time and what hit |
| Boss attack warnings | The yellow warning, Darkon's mouth or tentacles animation | Which attack and when |
| Deaths | Anyone dies | Who and when |
| Speaker zones | Who stands in zones 1 to 4 | Who was in which zone, and when the zone hit |
| Player position | Walk across the room once during the fight | Rough time and where you walked to |

A Speaker run and a Darkon run cover most of the list. One clean run of each
is enough to start.

## Saving and sharing a capture

A full capture holds more than the fight: your PC's local network address,
the game server's address, your character name, other players' names and their
chat. It may also hold your session token if the capture started before login.

The probe does these steps for you. It keeps game data so a log can be
mapped: item, character and entity IDs, guild names, classes, boosts and file
names stay. It only hides what someone could misuse: passwords, tokens,
session IDs, account details and addresses.

By hand, share text, not the raw capture file:

1. In **Follow > TCP Stream**, set "Show data as" to ASCII and choose
   **Save as** to write the stream to a `.txt` file.
2. Open the text file and search for `login`, your account name and your email
   address. Delete any line that holds them, and anything that looks like a
   long random token.
3. Delete chat lines (whispers, party and guild chat) unless they matter to the
   fight.
4. Replace other players' names with `player1`, `player2` and so on, if you
   plan to share the file beyond your own party.
5. Keep the raw `.pcapng` file on your PC. Don't upload it anywhere.

Captures don't go into the repository. The `captures/` folder is in
`.gitignore` for local copies. Share the cleaned text privately with the
maintainer, not in a public issue.

## How the live module would read each event

The probe already does steps 1 to 3 and keeps the messages. If the capture
shows plain text, the module would add steps 4 and 5. Every step reads; none
sends.

1. **Capture:** open each adapter through Npcap without promiscuous mode,
   filtered to TCP, loading Npcap when the program starts. If Npcap isn't
   installed, the program says so and stays off. BattleBook won't install it
   for you.
2. **Reassemble:** put each TCP flow's bytes back in order, then split on the
   message terminator the capture shows (a null byte is the guess).
3. **Decode:** sort each message by its first character. `%xt%` messages split
   on `%`; messages starting with `{` go through `serde_json`; messages
   starting with `<` are SmartFox system messages and are skipped, since they
   carry login and room joins.
4. **Map to events:** turn known commands into typed events with a timestamp.
   Unknown commands are counted and dropped.
5. **Publish:** send the events to the overlay and, if you turn it on, to a
   recorder that writes a timeline file.

`m:1` is a monster by its number in the room and `p:270602` is a player by
entity ID; the `who` list ties entity IDs to names and classes.

| Event | Where it is | Seen? | Event type |
| --- | --- | --- | --- |
| Boss HP | `ct` → `"m":{"1":{"intHP":...}}`; `mtls` with `intHP` changes it mid-fight and, with `intState`, resets it after a wipe | Yes | `BossHp { hp, max_hp }` |
| Phase change | Worked out from HP crossing a card's threshold, or from an aura the capture ties to a phase | Not yet | `PhaseChanged { phase }` |
| Boss aura | `aura+` / `aura-` in `ct`, `tInf` is `m:N` | Yes | `AuraOn` / `AuraOff { target, name, duration }` |
| Player aura | Same, `tInf` is `p:<entity ID>` | Yes | `AuraOn` / `AuraOff` |
| Taunt applied | `aura+` named `Focus` (6 s) on the boss, `cInf` is the taunter; `aura-` `Focus` when it ends | Yes, 86 taunts by 8 players in one run | `Taunt { by }` |
| Missed taunt | A boss attack that lands while no `Focus` is up, checked against the card | Not yet | `TauntMissed { attack }` |
| Attack warning | `anims` in `ct` (`animStr`), and boss lines in `umsg` such as "Your screams are music to my ears." | Partly: seen, not yet tied to attacks | `BossCast { attack }` |
| Death | `playerDeath` (`userID`, `did`, `entType`), with the player's `intHP` reaching 0; revives as `resPlayerTimed` / `resTimed` | Yes | `Death { player }` |
| Zone | `event` with `zoneSet` (Queen Iona, Dage). Dage's `A` is the left platform and `B` the right | Room-wide only | `Zone { zone }` |
| A monster's move | `anims` in `ct` with a monster in `cInf`; `animStr` tells the moves apart | Yes | `Action { monster, anim, on }` |
| A boss line | `anims[].msg` and `umsg` | Yes | `Line { text }` |
| Another monster's HP, taunt and respawn | The same messages as the boss's, by its number | Yes | `MonsterHp`, `MonsterTaunt`, `MonsterReset` |
| Class | `who` (`sClass`), `initUserData(s)` (`strClassName`), `updateClass` | Yes | `Class { player, class }` |
| Your key presses | `gar`, by the skill's slot | Yes | `Pressed { key }` |
| Position | `%xt%uotls%` with `tx`, `ty`; your own moves as `%xt%zm%mv%` | Yes | `Moved { player, x, y }` |

The event types live in `core`, not in `live`, so tests can play a recorded
fight through the overlay without the live module.

## The parser

Step 4 is `fight::Parser` in the `live` crate. It reads one kept message at
a time, keeps the fight state (boss HP and phase, auras and their stacks,
who holds the taunt, players' HP and positions, the room's zone, the boss's
latest line and animation) and returns timeline events, plus the player's
own skill uses for a later rotation helper. It only reads text the probe
already kept. `fight::read_probe_log` replays a saved probe log through it.

- **Phases:** the caller gives the HP at which each phase starts, from the
  card. A heal never takes the phase back; a reset starts again at
  phase 1. An `mtls` is a reset only with `intState` in it. With `intHP`
  alone it's a change mid-fight, such as Darkon's second bar.
- **The boss:** the monster with the most HP, unless the caller names its
  number. Auras on other monsters, such as crystals, aren't boss auras.
- **Hits:** your own results come in `ct`'s `sarsa` (with the skill's slot
  in `actRef`) and everyone's in `sara`: hit, crit, miss, dodge, `none` for
  a skill that does no damage, and `typ: "d"` for a damage- or
  heal-over-time tick. The parser adds up each player's damage to the boss.
- **Deaths:** `playerDeath` names the dead by character ID in `did`, which
  the `who` list's `ID` turns into a name, or `ID` in a `uotls` for a
  player who joined after the `who` list. The killer is in `entType` with
  `monPad` (a monster) or `kid` (a player).
- **Not read yet:** missed taunts, which need the card's attack list; zone
  owners, since `zoneSet` is room-wide; `aura*`, `clearAuras` and `auSnap`
  (a list of a player's auras when they come into view), whose meaning the
  run didn't make clear; and `aura+p`, a class's passive auras on equip.

A 23-minute daily run (launcher 2.2.0, December 2026) confirmed the field
names: aura entries (`aura+` / `aura-` with `auras[].nam`, `dur` and `stk`,
or one `aura.nam` when removed, plus standalone `aura-` messages), `mtls`
(`id` and `o.intHP`), `playerDeath`, `umsg` (`s`), monster lines in
`anims[].msg`, `zoneSet` under `args`, and the `gar` slots. Still our
reading, with tests named `inferred_*` in `crates/live/tests/fight.rs`: the
boss as the monster with the most HP, `aura++` / `aura--` (seen only on a
monster's own buffs) working like `aura+` / `aura-`, and `typ: "d"` as a
tick.

A taunt is read from the `Focus` aura alone: whoever cast it holds the
taunt, whatever class skill or scroll put it there. The parser keeps no list
of taunting classes, since that list changes between game updates.

To check the parser against a new log:

```
cargo run -p battlebook-live --example replay -- captures/battlebook-probe-123.txt
```

It prints what the parser read (events, deaths, hits, skill slots) and the
commands it didn't read, then each attempt's damage per second. Add
`--dps-out captures/fight.dps.jsonl` to save that as a DPS log.

Two more examples check the [Ultra Helper](Ultra-helper.md) against a log:
`turns` counts how often the boss's next move was the one it said and how far
off its times were, and `strip` prints what the turn strip would have said:

```
cargo run -p battlebook-live --example turns -- captures/session.txt
cargo run -p battlebook-live --example strip -- ultradage captures/session.txt --panel
```

### Damage per second

`dps::DpsLogger` reads the parser's updates and keeps each player's damage
to the boss over time: the same damage as the parser's running total (hits,
crits and over-time ticks on the boss; heals, adds and damage taken don't
count). It gives the overlay's meter two numbers per player: rolling DPS over
the last 5 seconds, and the attempt's average from its first damage. A wipe
starts a new attempt when the boss comes back to full HP after taking damage,
which is how the parser reports a reset (our reading: a heal never brings an
Ultra boss back to full).

A DPS log is JSON lines like a timeline file: a header with
`"format":"battlebook-dps"`, then one line per attempt with each player's
damage, DPS, share, hits, crits, ticks, misses, biggest hit and damage per
second for the graph. Players are written as `player1`, `player2` and so on,
numbered by who hit the boss first, unless you ask for real names.

## Timeline files

The recorder writes events, not packets: one JSON object per line with a
time offset from the start of the fight. A timeline file holds no addresses,
no login data and no chat. Player names are written as `player1`, `player2`
and so on by default, with an option to keep real names for your own use.
Timeline files are what the overlay replays, and they're safe to share.

The format, in `core`'s `timeline` module: the first line is a header
naming the format, its version and the Ultra's id from `ultras.yaml`. Each
line after it is one event, with `at` in seconds since the fight started and
`type` naming the event:

```
{"format":"battlebook-timeline","version":2,"ultra":"ultradarkon"}
{"at":4.5,"type":"taunt","by":"player1"}
{"at":5.0,"type":"aura_on","target":{"player":"player2"},"name":"Truth","duration":7.0,"from_monster":true}
{"at":5.0,"type":"aura_on","target":"boss","name":"Focus"}
{"at":12.0,"type":"phase_changed","phase":2}
```

`from_monster` is set when a monster cast the aura, so the overlay can
colour it as harmful; files without it still read, with every aura counted
as cast by a player.

Version 2 added the monsters' moves, lines, classes and key presses; version 1
files still read.

Every event in the table above has a matching `type`, every time comes
after the one before it, and the reader names the line when a file breaks
either rule. A file from a newer BattleBook is refused with a message to
update, rather than half-read.

## What happens after the capture

1. Fill in the "What we know" table from the capture. Done for the runs of
   14 to 16 December 2026; phase changes, missed taunts and Speaker still
   need a capture.
2. If the traffic is encrypted: drop Phase 3 and delete the `live` crate.
3. If it's plain text: write the parser against the saved text captures as
   test fixtures, then wire it to the overlay. The parser is in, and a daily
   run confirmed most of its fields; an Ultra fight with phase changes and
   taunts would settle the rest.
