# Sample files

Made-up files for testing. None of them comes from a real fight or a real
capture, and the player names are placeholders.

- `ultradarkon-synthetic.timeline.jsonl`: a three-minute Ultra Darkon fight
  in the [timeline format](../wiki/Live-capture-plan.md#timeline-files),
  written by hand from the card's phase thresholds. The HP drops on a steady
  2-second beat, player1 and player2 swap the taunt every 6 seconds, and the
  aura names and timings are invented. The board and overlay tests read it
  (`crates/core/tests/board.rs`, `crates/app/tests/fight_overlay.rs`).
