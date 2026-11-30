//! How a page swaps with the next one in its place, as a pair a person sees: the Repositories table and a
//! repository's forks. The old page's last picture is kept as a ghost that takes no input (paint only, like an
//! overlay's [`crate::overlay::Ghost`], and repainted with the same helpers); over [`MOTION_PAGE`] it slides
//! [`PAGE_SLIDE`] away and fades out (eased in), cut to the page's area, while the new page slides in by as much from
//! the other side and fades in (eased out). Going deeper (the table to the forks) moves leftward; going back moves
//! rightward. Only paint moves: the glass panes stay where they are and are baked as they are, and the new page's
//! controls answer at their final places from its first frame.
//!
//! The swap's time starts in its first frame, or in the frame after it when that first frame baked glass (a slow
//! frame), as an overlay's opening does: it is drawn at its start in that frame. A swap back during a swap does not
//! jump: the running ghost (the page that now comes back) is dropped and the page comes back from where its ghost
//! was, and the page that goes leaves from where it was painted. With motion off the swap is at once, and no picture is
//! kept.

use egui::epaint::ClippedShape;
use egui::{Context, Id, LayerId, Rect, Vec2, vec2};

use crate::baker;
use crate::motion::{self, Ease, ease};
use crate::overlay;
use crate::theme::{MOTION_PAGE, PAGE_SLIDE};
use crate::widgets::Arrival;

/// Which way a swap goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Deeper (the table to a repository's forks): the old page leaves to the left, the new comes from the right.
    Deeper,
    /// Back (the forks to the table): the old page leaves to the right, the new comes from the left.
    Back,
}

impl Way {
    /// How far from its place the page that comes starts: [`PAGE_SLIDE`] to the right going deeper, to the left back.
    #[must_use]
    pub fn from(self) -> Vec2 {
        match self {
            Way::Deeper => vec2(PAGE_SLIDE, 0.0),
            Way::Back => vec2(-PAGE_SLIDE, 0.0),
        }
    }

    /// How far the page that goes slides away: [`PAGE_SLIDE`] to the other side.
    #[must_use]
    pub fn away(self) -> Vec2 {
        -self.from()
    }
}

/// How the page that comes is painted at its start, going `way`: from nothing, [`PAGE_SLIDE`] off its place.
#[must_use]
pub fn start(way: Way) -> Arrival {
    Arrival { opacity: 0.0, offset: way.from() }
}

/// How the page that comes is painted `t` of [`MOTION_PAGE`] into its swap (0 to 1, clamped), starting from `from`
/// (its [`start`], or where its ghost was when it comes back): faded in and slid to its place, both eased out.
/// Exactly `from` at 0 and exactly [`Arrival::WHOLE`] at 1.
#[must_use]
pub fn coming(from: Arrival, t: f32) -> Arrival {
    if t >= 1.0 {
        return Arrival::WHOLE;
    }
    let came = ease(Ease::Out, t);
    Arrival { opacity: from.opacity + (1.0 - from.opacity) * came, offset: from.offset * (1.0 - came) }
}

/// How the page that goes is painted `t` of [`MOTION_PAGE`] into its swap (0 to 1, clamped), last painted as `last`
/// (whole for a page at rest): slid `away` further and faded out, both eased in. Exactly `last` at 0, and nothing
/// (opacity 0, `away` past `last`) at 1.
#[must_use]
pub fn leaving(last: Arrival, away: Vec2, t: f32) -> Arrival {
    let gone = ease(Ease::In, t);
    Arrival { opacity: last.opacity * (1.0 - gone), offset: last.offset + away * gone }
}

/// The last picture of the page shown, with motion on: the pass it was painted in, what it showed, how it was
/// painted, and its shapes as painted.
struct Kept<K> {
    pass: u64,
    key: K,
    arrival: Arrival,
    shapes: Vec<ClippedShape>,
}

/// The page that went: what it showed, the pass its swap began in and which way, its last picture and how it was
/// painted in it, and how it was painted in the last frame that painted it.
struct Ghost<K> {
    key: K,
    since: u64,
    way: Way,
    shapes: Vec<ClippedShape>,
    last: Arrival,
    now: Arrival,
}

/// The page that comes: the pass its swap began in, and how it is painted at the swap's start.
#[derive(Clone, Copy)]
struct Coming {
    since: u64,
    from: Arrival,
}

/// What a place's swaps keep between frames: the page's last picture, the ghost of the page that went, and the page
/// that comes. `K` names what the place shows.
pub(crate) struct Swap<K> {
    kept: Option<Kept<K>>,
    ghost: Option<Ghost<K>>,
    coming: Option<Coming>,
}

impl<K> Default for Swap<K> {
    /// Nothing kept, nothing swapping.
    fn default() -> Swap<K> {
        Swap { kept: None, ghost: None, coming: None }
    }
}

impl<K: Clone + PartialEq> Swap<K> {
    /// Before the place is drawn, in every pass it is drawn: how the page `key` is painted when it came in another's
    /// place in a swap (`swap`: the pass the swap began in, and its way), `None` when it did not. In the swap's first
    /// pass the page shown in the pass before becomes the ghost, and a running ghost of `key` is dropped: the page comes
    /// back from where its ghost was.
    pub(crate) fn page(&mut self, ctx: &Context, key: &K, swap: Option<(u64, Way)>) -> Option<Arrival> {
        let Some((since, way)) = swap else {
            self.coming = None;
            return None;
        };
        let now = ctx.cumulative_pass_nr();
        let coming = match self.coming {
            Some(coming) if coming.since == since => coming,
            // A swap that began while this place was not told: nothing comes.
            _ if since != now => Coming { since, from: Arrival::WHOLE },
            _ => {
                let back = self.ghost.take().filter(|ghost| ghost.key == *key);
                let from = back.map_or(start(way), |ghost| ghost.now);
                self.ghost = self
                    .kept
                    .take()
                    .filter(|kept| kept.pass.saturating_add(1) == now && kept.key != *key && motion::on(ctx))
                    .map(|kept| Ghost { key: kept.key, since, way, shapes: kept.shapes, last: kept.arrival, now: kept.arrival });
                Coming { since, from }
            }
        };
        self.coming = Some(coming);
        Some(if coming.from.whole() { Arrival::WHOLE } else { self::coming(coming.from, time(ctx, since)) })
    }

    /// After the place was drawn on `layer`: keeps the page `key`'s picture (`shapes`, painted as `arrival`) with motion
    /// on, and paints the ghost over it, cut to `area` (the page's area in this frame), until its time is over.
    pub(crate) fn after(&mut self, ctx: &Context, layer: LayerId, (key, arrival): (&K, Arrival), shapes: Vec<ClippedShape>, area: Rect) {
        let moving = motion::on(ctx);
        let now = ctx.cumulative_pass_nr();
        self.kept = moving.then(|| Kept { pass: now, key: key.clone(), arrival, shapes });
        let Some(ghost) = self.ghost.as_mut() else { return };
        let t = time(ctx, ghost.since);
        if !moving || t >= 1.0 {
            self.ghost = None;
            return;
        }
        let gone = ease(Ease::In, t);
        let (by, opacity) = (ghost.way.away() * gone, 1.0 - gone);
        ghost.now = leaving(ghost.last, ghost.way.away(), t);
        ctx.graphics_mut(|layers| {
            let list = layers.entry(layer);
            for clipped in &ghost.shapes {
                let mut shape = clipped.shape.clone();
                if by != Vec2::ZERO {
                    shape.translate(by);
                }
                overlay::faded(&mut shape, opacity);
                list.add(clipped.clip_rect.intersect(area), shape);
            }
        });
    }

    /// How the ghost was painted in the last frame that painted it, while there is one.
    #[cfg(test)]
    pub(crate) fn ghost(&self) -> Option<Arrival> {
        self.ghost.as_ref().map(|ghost| ghost.now)
    }
}

/// Where the swaps' clocks are named.
fn clock_id() -> Id {
    Id::unique("swap-clock")
}

/// How far into its time (0 to 1 of [`MOTION_PAGE`]) the swap begun in the pass `since` is in this pass: its time
/// starts in its first frame, or, when that frame baked glass, in the next (asked for), being 0 until then. With
/// motion off it is over at once.
fn time(ctx: &Context, since: u64) -> f32 {
    if ctx.cumulative_pass_nr() == since && motion::on(ctx) && baker::baked_now(ctx) {
        ctx.request_repaint();
        return 0.0;
    }
    motion::flag_from(ctx, clock_id().with(since), true, false, MOTION_PAGE, Ease::Linear)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Arrival, b: Arrival) -> bool {
        (a.opacity - b.opacity).abs() < 1e-5 && (a.offset - b.offset).length() < 1e-4
    }

    #[test]
    fn going_deeper_the_new_page_comes_from_the_right_and_the_old_leaves_left_and_back_the_other_way() {
        assert_eq!(Way::Deeper.from(), vec2(PAGE_SLIDE, 0.0));
        assert_eq!(Way::Deeper.away(), vec2(-PAGE_SLIDE, 0.0));
        assert_eq!(Way::Back.from(), vec2(-PAGE_SLIDE, 0.0));
        assert_eq!(Way::Back.away(), vec2(PAGE_SLIDE, 0.0));
        assert_eq!(start(Way::Deeper), Arrival { opacity: 0.0, offset: vec2(PAGE_SLIDE, 0.0) });
    }

    #[test]
    fn the_page_that_comes_fades_in_and_slides_eased_out_from_where_it_starts_to_exactly_whole() {
        for way in [Way::Deeper, Way::Back] {
            let from = start(way);
            assert_eq!(coming(from, 0.0), from);
            // Eased out: seven eighths of the way at half time.
            let half = coming(from, 0.5);
            assert!(near(half, Arrival { opacity: 0.875, offset: way.from() * 0.125 }), "{way:?}: {half:?}");
            assert_eq!(coming(from, 1.0), Arrival::WHOLE);
            assert_eq!(coming(from, 1.5), Arrival::WHOLE);
        }
        // From where a ghost was: it goes on from there.
        let back = Arrival { opacity: 0.6, offset: vec2(-10.0, 0.0) };
        assert_eq!(coming(back, 0.0), back);
        assert!(near(coming(back, 0.5), Arrival { opacity: 0.6 + 0.4 * 0.875, offset: vec2(-1.25, 0.0) }));
        assert_eq!(coming(back, 1.0), Arrival::WHOLE);
    }

    #[test]
    fn the_page_that_goes_slides_away_and_fades_out_eased_in_from_how_it_was_painted() {
        for way in [Way::Deeper, Way::Back] {
            assert_eq!(leaving(Arrival::WHOLE, way.away(), 0.0), Arrival::WHOLE);
            // Eased in: an eighth of the way at half time.
            let half = leaving(Arrival::WHOLE, way.away(), 0.5);
            assert!(near(half, Arrival { opacity: 0.875, offset: way.away() * 0.125 }), "{way:?}: {half:?}");
            let end = leaving(Arrival::WHOLE, way.away(), 1.0);
            assert!(near(end, Arrival { opacity: 0.0, offset: way.away() }), "{way:?}: {end:?}");
        }
        // A page that goes while it still came: from how it was painted.
        let last = Arrival { opacity: 0.5, offset: vec2(8.0, 0.0) };
        assert_eq!(leaving(last, Way::Back.away(), 0.0), last);
        assert!(near(leaving(last, Way::Back.away(), 0.5), Arrival { opacity: 0.4375, offset: vec2(12.0, 0.0) }));
        assert!(near(leaving(last, Way::Back.away(), 1.0), Arrival { opacity: 0.0, offset: vec2(40.0, 0.0) }));
    }
}
