//! Where a widget sits on the game window, in physical pixels.
//!
//! A widget hangs from one of nine points of the game window's client area
//! (a corner, the middle of an edge, or the centre) plus an offset, so it
//! keeps its place when the game window moves or changes size. Dropping a
//! widget within [`SNAP`] pixels of an edge or of the centre line snaps it
//! there.

use serde::{Deserialize, Serialize};

/// How close, in physical pixels, a dropped widget has to be to snap.
pub const SNAP: i32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Where along one axis of the game window a widget hangs from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
    Start,
    Middle,
    End,
}

/// A widget's anchor on the game window. The widget's own point at the same
/// edges lines up with the game window's point, then moves by `dx`, `dy`:
/// `End`/`End` puts the widget's bottom-right corner on the game's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    pub x: Edge,
    pub y: Edge,
    pub dx: i32,
    pub dy: i32,
}

fn axis(edge: Edge, game_start: i32, game_len: i32, len: i32, offset: i32) -> i32 {
    offset
        + match edge {
            Edge::Start => game_start,
            Edge::Middle => game_start + (game_len - len) / 2,
            Edge::End => game_start + game_len - len,
        }
}

/// The top-left corner for a widget of size `w` by `h`.
pub fn place(p: Placement, game: Rect, w: i32, h: i32) -> (i32, i32) {
    (
        axis(p.x, game.x, game.w, w, p.dx),
        axis(p.y, game.y, game.h, h, p.dy),
    )
}

fn settle_axis(start: i32, len: i32, game_start: i32, game_len: i32) -> (Edge, i32) {
    for edge in [Edge::Start, Edge::End, Edge::Middle] {
        let offset = start - axis(edge, game_start, game_len, len, 0);
        if offset.abs() <= SNAP {
            return (edge, 0);
        }
    }
    // Just outside the frame: flush against its outer side, for docking.
    let before = start - (game_start - len);
    if before.abs() <= SNAP {
        return (Edge::Start, -len);
    }
    let after = start - (game_start + game_len);
    if after.abs() <= SNAP {
        return (Edge::End, len);
    }
    // Not near a snap line: hang from the third of the game window the
    // widget's centre is in, so it stays on that side when the game resizes.
    let centre = start + len / 2 - game_start;
    let edge = if centre < game_len / 3 {
        Edge::Start
    } else if centre > game_len - game_len / 3 {
        Edge::End
    } else {
        Edge::Middle
    };
    (edge, start - axis(edge, game_start, game_len, len, 0))
}

/// True when `inner` lies wholly inside `outer`.
pub fn fits(inner: Rect, outer: Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.w <= outer.x + outer.w
        && inner.y + inner.h <= outer.y + outer.h
}

/// Where a widget goes: its docked place when there is one and it fits on
/// `screen`, else its place inside the game window. Also says which was
/// used.
pub fn choose(
    docked: Option<Placement>,
    inside: Placement,
    game: Rect,
    screen: Rect,
    w: i32,
    h: i32,
) -> (i32, i32, bool) {
    if let Some(p) = docked {
        let (x, y) = place(p, game, w, h);
        if fits(Rect { x, y, w, h }, screen) {
            return (x, y, true);
        }
    }
    let (x, y) = place(inside, game, w, h);
    (x, y, false)
}

/// The placement for a widget dropped at `widget`, snapped where it is
/// close enough.
pub fn settle(widget: Rect, game: Rect) -> Placement {
    let (x, dx) = settle_axis(widget.x, widget.w, game.x, game.w);
    let (y, dy) = settle_axis(widget.y, widget.h, game.y, game.h);
    Placement { x, y, dx, dy }
}

#[cfg(test)]
mod tests {
    use super::{Edge, Placement, Rect, choose, place, settle};

    const GAME: Rect = Rect {
        x: 100,
        y: 50,
        w: 1200,
        h: 900,
    };

    fn at(x: i32, y: i32) -> Rect {
        Rect {
            x,
            y,
            w: 300,
            h: 80,
        }
    }

    #[test]
    fn dropping_near_an_edge_snaps_flush_to_it() {
        let p = settle(at(110, 875), GAME);
        assert_eq!(
            p,
            Placement {
                x: Edge::Start,
                y: Edge::End,
                dx: 0,
                dy: 0
            }
        );
        assert_eq!(place(p, GAME, 300, 80), (100, 870));
        let right = settle(at(1300 - 300 + 12, 400), GAME);
        assert_eq!((right.x, right.dx), (Edge::End, 0));
    }

    #[test]
    fn dropping_near_the_centre_line_centres_it() {
        let p = settle(at(100 + 450 + 9, 58), GAME);
        assert_eq!((p.x, p.dx, p.y, p.dy), (Edge::Middle, 0, Edge::Start, 0));
        assert_eq!(place(p, GAME, 300, 80), (550, 50));
    }

    #[test]
    fn a_free_drop_stays_where_it_was_dropped() {
        let dropped = at(950, 300);
        let p = settle(dropped, GAME);
        assert_eq!((p.x, p.y), (Edge::End, Edge::Start));
        assert_eq!(place(p, GAME, 300, 80), (950, 300));
    }

    #[test]
    fn dropping_against_the_outside_of_the_frame_docks_there() {
        // Right edge of the game is at 1300; the widget's left lands at 1305.
        let p = settle(at(1305, 300), GAME);
        assert_eq!((p.x, p.dx), (Edge::End, 300));
        assert_eq!(place(p, GAME, 300, 80).0, 1300);
        // Left edge at 100; the widget's right lands at 95.
        let p = settle(at(100 - 300 - 5, 300), GAME);
        assert_eq!((p.x, p.dx), (Edge::Start, -300));
        assert_eq!(place(p, GAME, 300, 80).0, -200);
    }

    #[test]
    fn docked_widgets_move_inside_when_there_is_no_room() {
        let docked = Placement {
            x: Edge::End,
            y: Edge::Start,
            dx: 308,
            dy: 40,
        };
        let inside = Placement {
            x: Edge::End,
            y: Edge::Start,
            dx: -6,
            dy: 40,
        };
        let wide = Rect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1080,
        };
        assert_eq!(
            choose(Some(docked), inside, GAME, wide, 300, 80),
            (1308, 90, true)
        );
        // The game fills the screen: no room to the right.
        let full = Rect {
            x: 100,
            y: 50,
            w: 1200,
            h: 900,
        };
        assert_eq!(
            choose(Some(docked), inside, GAME, full, 300, 80),
            (994, 90, false)
        );
        assert_eq!(choose(None, inside, GAME, wide, 300, 80), (994, 90, false));
    }

    #[test]
    fn widgets_keep_their_side_when_the_game_moves_and_grows() {
        let p = settle(at(950, 300), GAME);
        let bigger = Rect {
            x: 0,
            y: 0,
            w: 1600,
            h: 1000,
        };
        // Same distance from the right edge and the top as before.
        assert_eq!(place(p, bigger, 300, 80), (1600 - 50 - 300, 250));
    }
}
