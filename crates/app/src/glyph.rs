//! The download list's ring glyph (plan 14b): a 16-point mark for each state, painted, no icon
//! file. A ring that closes with the progress around a soft core while it runs, a grey arc
//! and a square when stopped, dashes while it waits, a red mark for an error, a green ring and an
//! arrow while it shares, a grey check when it is done.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

use crate::views::State;

/// The side the glyph is drawn for; its ring's radius and the strokes' width there.
pub const SIDE: f32 = 16.0;
const RING: f32 = 6.25;
const WIDE: f32 = 1.7;
/// The soft core's radius, and how much of the accent it keeps.
const CORE: f32 = 3.4;
const CORE_INK: f32 = 0.38;
/// A waiting ring's dashes: this many, each this share of its step.
const DASHES: usize = 10;
const DASH: f32 = 0.41;
/// An unknown size's arc: a quarter, one turn in this many seconds.
const QUARTER: f32 = 0.25;
const TURN: f64 = 1.25;

/// What the ring says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glyph {
    /// Running: closes with the progress (0 to 1); None, a size not known: a turning quarter.
    Running(Option<f32>),
    /// Stopped at a share of it; None, a size not known: the track alone.
    Stopped(Option<f32>),
    Waiting,
    Error,
    Sharing,
    Done,
}

impl Glyph {
    /// `state`'s glyph, `fraction` of it come (or checked).
    pub fn of(state: State, fraction: Option<f64>) -> Glyph {
        let share = fraction.map(|f| f.clamp(0.0, 1.0) as f32);
        match state {
            State::Downloading | State::Checking => Glyph::Running(share),
            State::Stopped => Glyph::Stopped(share),
            State::Waiting => Glyph::Waiting,
            State::Error | State::ExpiredLink | State::WebPage => Glyph::Error,
            State::Sharing => Glyph::Sharing,
            State::Complete => Glyph::Done,
        }
    }

    /// How far the ring is closed, in percent: the row's value for screen readers (none for a
    /// size not known, or a state without one).
    pub fn percent(self) -> Option<f64> {
        match self {
            Glyph::Running(share) | Glyph::Stopped(share) => {
                share.map(|s| f64::from(s * 100.0).round())
            }
            Glyph::Done => Some(100.0),
            Glyph::Waiting | Glyph::Error | Glyph::Sharing => None,
        }
    }
}

/// The colours a glyph is drawn in, as the row under it asks for them.
#[derive(Clone, Copy, Debug)]
pub struct Inks {
    /// The ring's empty part.
    pub track: Color32,
    pub accent: Color32,
    pub error: Color32,
    /// A stopped ring, a waiting one, a done disc.
    pub quiet: Color32,
    /// A stopped ring's square.
    pub mark: Color32,
    /// What the glyph is on: a done disc's check is cut out in it.
    pub ground: Color32,
}

/// An arc of the circle `r` around `c` from `from` to `to`, in turns clockwise from 12 o'clock.
fn arc(c: Pos2, r: f32, from: f32, to: f32) -> Vec<Pos2> {
    let n = ((to - from).abs() * 60.0).ceil().max(2.0) as usize;
    (0..=n)
        .map(|k| {
            let a = (from + (to - from) * k as f32 / n as f32) * std::f32::consts::TAU;
            c + vec2(a.sin(), -a.cos()) * r
        })
        .collect()
}

/// `points` as a line with round ends.
fn round_line(out: &mut Vec<Shape>, points: Vec<Pos2>, stroke: Stroke) {
    for end in [points.first(), points.last()].into_iter().flatten() {
        out.push(Shape::circle_filled(*end, stroke.width / 2.0, stroke.color));
    }
    out.push(Shape::line(points, stroke));
}

/// The glyph's shapes in the square `rc`; `turn`: where an unknown size's arc is, in turns.
pub fn shapes(glyph: Glyph, rc: Rect, inks: Inks, turn: f32) -> Vec<Shape> {
    let k = rc.width() / SIDE;
    let c = rc.center();
    let at = |x: f32, y: f32| rc.min + vec2(x, y) * k;
    let ring =
        |width: f32, ink: Color32| Shape::circle_stroke(c, RING * k, Stroke::new(width * k, ink));
    let mut out = Vec::new();
    // The ring and how far round it is: whole once it would meet its own start.
    let progress = |out: &mut Vec<Shape>, share: f32, ink: Color32| {
        out.push(ring(WIDE, inks.track));
        if share >= 0.995 {
            out.push(ring(WIDE, ink));
        } else if share > 0.0 {
            round_line(
                out,
                arc(c, RING * k, 0.0, share),
                Stroke::new(WIDE * k, ink),
            );
        }
    };
    match glyph {
        Glyph::Running(Some(share)) => {
            progress(&mut out, share, inks.accent);
            let soft = inks.accent.gamma_multiply(CORE_INK);
            if share >= 0.995 {
                out.push(Shape::circle_filled(c, CORE * k, soft));
            } else if share > 0.0 {
                // The core closes as the ring does: an arc as wide as its own circle.
                let r = CORE * k / 2.0;
                out.push(Shape::line(
                    arc(c, r, 0.0, share),
                    Stroke::new(2.0 * r, soft),
                ));
            }
        }
        Glyph::Running(None) => {
            out.push(ring(WIDE, inks.track));
            round_line(
                &mut out,
                arc(c, RING * k, turn, turn + QUARTER),
                Stroke::new(WIDE * k, inks.accent),
            );
        }
        Glyph::Stopped(share) => {
            progress(&mut out, share.unwrap_or(0.0), inks.quiet);
            out.push(Shape::rect_filled(
                Rect::from_min_max(at(6.2, 6.2), at(9.8, 9.8)),
                0.6 * k,
                inks.mark,
            ));
        }
        Glyph::Waiting => {
            let step = 1.0 / DASHES as f32;
            for d in 0..DASHES {
                let from = d as f32 * step;
                out.push(Shape::line(
                    arc(c, RING * k, from, from + step * DASH),
                    Stroke::new(1.5 * k, inks.quiet),
                ));
            }
        }
        Glyph::Error => {
            out.push(ring(1.6, inks.error));
            let s = Stroke::new(WIDE * k, inks.error);
            round_line(&mut out, vec![at(8.0, 5.0), at(8.0, 8.6)], s);
            out.push(Shape::circle_filled(
                at(8.0, 10.9),
                WIDE * k / 2.0,
                inks.error,
            ));
        }
        Glyph::Sharing => {
            out.push(ring(1.6, inks.accent));
            let s = Stroke::new(1.5 * k, inks.accent);
            round_line(&mut out, vec![at(8.0, 10.6), at(8.0, 5.4)], s);
            round_line(&mut out, vec![at(5.9, 7.6), at(8.0, 5.4), at(10.1, 7.6)], s);
        }
        Glyph::Done => {
            out.push(Shape::circle_filled(c, (RING + WIDE / 2.0) * k, inks.quiet));
            let check = vec![at(5.4, 8.2), at(7.2, 10.0), at(10.6, 6.4)];
            round_line(&mut out, check, Stroke::new(WIDE * k, inks.ground));
        }
    }
    out
}

/// The first start's mark (44 points): a thin ring, a quarter of it in the accent.
pub fn first_start(p: &Painter, rc: Rect, track: Color32, accent: Color32) {
    let k = rc.width() / SIDE;
    p.circle_stroke(rc.center(), RING * k, Stroke::new(k, track));
    let mut out = Vec::new();
    let quarter = arc(rc.center(), RING * k, 0.0, QUARTER);
    round_line(&mut out, quarter, Stroke::new(k, accent));
    p.extend(out);
}

/// Paints `glyph` in the square `rc` (on screen). An unknown size's arc turns, and asks for the
/// next frame, only while it is drawn and the system wants animations (`animation_time`).
pub fn paint(ui: &egui::Ui, p: &Painter, rc: Rect, glyph: Glyph, inks: Inks) {
    let mut turn = 0.0;
    if glyph == Glyph::Running(None) && ui.style().animation_time > 0.0 {
        turn = (ui.input(|i| i.time) / TURN).fract() as f32;
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
    p.extend(shapes(glyph, rc, inks, turn));
}

/// `rc`'s glyph square, centred on `mid` and starting at English x `x`.
pub fn place(x: f32, mid: f32) -> Rect {
    Rect::from_min_size(pos2(x, (mid - SIDE / 2.0).round()), vec2(SIDE, SIDE))
}

#[cfg(test)]
mod tests {
    use super::*;

    const INKS: Inks = Inks {
        track: Color32::from_rgb(1, 1, 1),
        accent: Color32::from_rgb(0, 200, 0),
        error: Color32::from_rgb(200, 0, 0),
        quiet: Color32::from_rgb(90, 90, 90),
        mark: Color32::from_rgb(160, 160, 160),
        ground: Color32::from_rgb(10, 10, 10),
    };

    fn drawn(g: Glyph) -> Vec<Shape> {
        let rc = Rect::from_min_size(Pos2::ZERO, vec2(SIDE, SIDE));
        shapes(g, rc, INKS, 0.0)
    }

    /// The colours of a glyph's shapes, in their order.
    fn inks(g: Glyph) -> Vec<Color32> {
        drawn(g)
            .iter()
            .map(|s| match s {
                Shape::Circle(c) if c.stroke.width > 0.0 => c.stroke.color,
                Shape::Circle(c) => c.fill,
                Shape::Rect(r) => r.fill,
                Shape::Path(p) => match p.stroke.color {
                    egui::epaint::ColorMode::Solid(c) => c,
                    _ => panic!("a solid line"),
                },
                s => panic!("{s:?}"),
            })
            .collect()
    }

    /// Where `g`'s ring ends: its first line (the core's comes after).
    fn end(g: Glyph) -> Pos2 {
        let mut paths = drawn(g).into_iter().filter_map(|s| match s {
            Shape::Path(p) => Some(p.points),
            _ => None,
        });
        *paths.next().unwrap().last().unwrap()
    }

    #[test]
    fn each_state_has_its_glyph() {
        for (state, want) in [
            (State::Downloading, Glyph::Running(Some(0.5))),
            (State::Checking, Glyph::Running(Some(0.5))),
            (State::Stopped, Glyph::Stopped(Some(0.5))),
            (State::Waiting, Glyph::Waiting),
            (State::Error, Glyph::Error),
            (State::ExpiredLink, Glyph::Error),
            (State::WebPage, Glyph::Error),
            (State::Sharing, Glyph::Sharing),
            (State::Complete, Glyph::Done),
        ] {
            assert_eq!(Glyph::of(state, Some(0.5)), want, "{state:?}");
        }
        assert_eq!(Glyph::of(State::Downloading, None), Glyph::Running(None));
        assert_eq!(Glyph::of(State::Stopped, None), Glyph::Stopped(None));
        assert_eq!(
            Glyph::Stopped(None).percent(),
            None,
            "no 0 % without a size"
        );
        assert_eq!(Glyph::Stopped(Some(0.5)).percent(), Some(50.0));
        assert_eq!(
            Glyph::of(State::Downloading, Some(7.0)),
            Glyph::Running(Some(1.0))
        );
    }

    /// Each state in its own colours: green moves, red failed, grey rests.
    #[test]
    fn each_glyph_is_drawn_in_its_states_colours() {
        let soft = INKS.accent.gamma_multiply(CORE_INK);
        let running = inks(Glyph::Running(Some(0.4)));
        assert!(running.contains(&INKS.track) && running.contains(&INKS.accent));
        assert!(running.contains(&soft), "the soft core");
        assert!(!inks(Glyph::Running(None)).contains(&soft), "no core");
        let stopped = inks(Glyph::Stopped(Some(0.4)));
        assert!(stopped.contains(&INKS.quiet) && stopped.contains(&INKS.mark));
        assert!(!stopped.contains(&INKS.accent));
        let waiting = inks(Glyph::Waiting);
        assert_eq!(waiting, vec![INKS.quiet; DASHES]);
        assert!(inks(Glyph::Error).iter().all(|c| *c == INKS.error));
        assert!(inks(Glyph::Sharing).iter().all(|c| *c == INKS.accent));
        let done = inks(Glyph::Done);
        assert_eq!(done[0], INKS.quiet, "a filled disc");
        assert!(done[1..].iter().all(|c| *c == INKS.ground), "its check");
    }

    /// The ring runs clockwise from 12 o'clock: a quarter ends at 3, a half at 6; nothing but
    /// the track at 0; whole at the end, with no seam.
    #[test]
    fn the_ring_closes_with_the_progress() {
        let near = |a: Pos2, b: Pos2| a.distance(b) < 0.01;
        assert!(near(end(Glyph::Running(Some(0.25))), pos2(8.0 + RING, 8.0)));
        assert!(near(end(Glyph::Running(Some(0.5))), pos2(8.0, 8.0 + RING)));
        assert!(near(end(Glyph::Stopped(Some(0.75))), pos2(8.0 - RING, 8.0)));
        assert_eq!(inks(Glyph::Running(Some(0.0))), [INKS.track]);
        let whole = drawn(Glyph::Running(Some(1.0)));
        assert!(whole.iter().all(|s| matches!(s, Shape::Circle(_))));
    }
}
