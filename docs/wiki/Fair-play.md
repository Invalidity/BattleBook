# Fair play and Artix's rules

BattleBook is a planner. It works from public guides and pages and shows you
what to farm and how a fight works. If you press Start in Record session, it
also reads your own game traffic to follow a fight. It does not play the game
for you.

## What BattleBook will never do

- Send packets to the game server, or sit between the client and the server.
- Load shops or quests, or automate any input.
- Wrap, inject into or modify the game client.
- Ask for your AQW username or password. Character lookup will use the public
  character page only.
- Ship Artix game art (item icons, badges, sprites). The overlay draws aura
  icons at run time from the game files the Artix Game Launcher already keeps
  on your PC.

Pull requests that add any of these are closed; see
[CONTRIBUTING.md](../../CONTRIBUTING.md).

## The account risk

Artix's rules ban bots and cheats, and they also ban "third-party programs"
without saying which ones. BattleBook never touches the client, which keeps
it well away from bots and cheats, but we can't promise how Artix will read
the third-party rule. Using any outside tool with AQW is at your own risk.

## The live module

The live module is Record session, a panel in the app. Release builds have
it; a build from source has it only with the app's `live` feature. Record
session reads this PC's own game traffic through Npcap (libpcap on Linux),
only between Start and Stop. If you never press Start, or never install
Npcap, BattleBook reads no traffic. The check that decided it could
go ahead found the game's messages in plain text; the
[live capture plan](Live-capture-plan.md) has the details.

Reading your own traffic doesn't touch the client, but it's a grey area under
the "third-party programs" rule. Record session only reads: it never sends,
writes, changes, blocks or injects packets or code, and a test
(`crates/live/tests/read_only.rs`) fails if the crate's source uses pcap's
sending functions.

## The overlay

The [overlay](Overlay-plan.md) is a set of separate widget windows drawn on
top of the game, opened by Record session's Start. It doesn't touch the
client or read its memory. It shows the fight that Record session follows: boss HP,
taunts, auras and deaths.

Please don't discuss the live module on Artix's forums or Discord; their
rules ban talk about bots and hacks there.
