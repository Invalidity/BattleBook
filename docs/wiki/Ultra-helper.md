# The Ultra Helper

The Ultra Helper is part of Live Mode's overlay. It follows the boss's attack
order from your own game traffic and says what he does now, who acts and what
comes next. It only shows things. It presses nothing, sends nothing and never
changes the game.

It works on its own once you press Start in Live Mode and enter an Ultra. If
your team has a plan, set it on the Live Mode page under **Ultra Helper**.

## The turn strip

One strip under the Music button, the same for every boss:

- **Now:** what the boss is doing, and when it lands if it has a wind-up.
- **The big cell:** your step, or the next one that matters. Quiet while you
  wait, amber border in the last 3 seconds, solid gold when you should act,
  teal with a dashed border when you should hold back, and red when you should
  move or stop.
- **Your class's skill**, for the few moments where one class changes the
  fight (the list is below). Other classes don't see it.
- **Next:** the move after that.
- **Focus:** who holds the taunt and for how long.

**When it isn't sure.** The game's messages drop a move now and then. The
strip then counts on by the clock, gets a dashed frame, says how many moves
it filled in and puts a `~` on its times. It's sure again when it sees the
boss's next big move. After four misses in a row it says it lost the order
and waits.

## What each boss gets

| Boss | Strip | Panel, top right |
| --- | --- | --- |
| Speaker | Your next taunt or zone, whether your Focus covers the next hit, and whether a debuff keeps you out | His next five turns with who takes each, and who can't take the next Truth or Zone |
| Gramiel | On the crystals: your side's taunt. After: your place in the taunt order and when to hold damage | Both crystals with HP, taunter and Focus; then his HP with the 70%, 40% and 10% holds and the taunt order |
| Darkon | Your mouth, or WAIT while the other taunter's is due | The act, the next mouth, Cycle's End, and the push to the next act |
| Dage | Which side to go to, and your next taunt if you hold him | Platform, Noxious Decay and Legion charge timers |
| Nulgath | Behold and who taunts it | Blade nuke, Behold and Contract timers |
| Drago | Dene's big hit, then Algie's bleed | Both timers |
| Champion Drakath | HP to go to the next mark and who taunts it | The usual boss strip |
| Void Xyfrag | BLEECH | BLEECH and Heal timers |
| Every other Ultra | Who holds Focus, the boss's last line and the card's next mechanic | The usual boss strip |

## Setting your team's plan

You don't need one. Left on **Auto**, the helper goes by what it sees: two
taunters taking turns, or the order the party taunted Gramiel in. It can't
know a plan nobody has played yet, such as Speaker's, so set that one if you
have it.

1. Type the other players' names under **Your team**, as they are in the
   game. Empty ones show as P2, P3 and P4.
2. Pick the boss.
3. Click a step until it shows who takes it: Auto, You, then the other three.

**Dage as Chaos Avenger** has two plans. *Standard* is skill 3 and a Scroll of
Enrage in turns, each as the last Focus ends. *Flux* is advanced: skill 3
alone, pressed on the plain attack right after each Noxious Decay (and on his
second attack of the pull). It uses no scrolls, so slot 6 is free for a
potion, but a late press leaves a gap in the taunt. It's a community
technique, origin unknown. With Flux on, Dage's panel shows his next turns with
your presses marked.

## Class skills it calls

| Boss | Class | When |
| --- | --- | --- |
| Darkon | Lord of Order | Hold 5 from 5.5M HP; use it at 4.5M, or about 2 seconds before 4,444,444 when his HP is falling fast |
| Speaker | Legion Revenant | 2 right after "All stand equal", so his heal does nothing |
| Dage | Legion Revenant, Verus DoomKnight, Legion DoomKnight | Keep Decay on him for 14 seconds after "the full power of the Legion" |
| Gramiel | Everyone | Who isn't tagged yet before each hold, and to stop hitting him until they are |
| Drago | ArchPaladin | Seal up and unbroken when Dene's big hit lands |
| Champion Drakath | The taunter | From 8M his hits do 3,500: a warning when you have no more HP than that |
| Void Xyfrag | King's Echo | 4 on BLEECH, with 5 used first |
| Ultra Warden | Lord of Order | 5 as he goes berserk at 450,000 HP |
| Temple Shrine | Legion Revenant | 2 with Praxis on "Converges" |
| Grim Challenge | Legendary Hero | Not 5 at 45M; 5 at 30.5M |

## How far to trust it

The orders come from recorded fights in December 2026. Played back through the
helper, the next move was the one it said every time on Speaker, Dage, Darkon,
Drago, Nulgath and Gramiel himself, and 99 times out of 102 on Void Xyfrag.
Times said 5 seconds ahead were usually within a quarter of a second.

What the recordings don't settle:

- Dage after his first Legion charge, and Speaker past two and a half minutes:
  few or no runs went that long.
- The Overfiend Blade's 45 second nuke comes from guides. The recorded fights
  ended before it.
- Whose mouth is next on Darkon was right 34 times out of 43. Most misses were
  mouths nobody taunted, or one player taking two in a row.
- Temple Shrine and Grim Challenge have no recording at all.

The data and its sources are in `data/ultra_helper.yaml`; the format is in
[Ultra data format](Ultra-data-format.md#ultra-helper).
