//! How a page swaps with the next one in its place, as a pair a person sees: the Repositories table and a
//! repository's forks, and the pages the sidebar chooses. The old page's last picture is kept as a ghost that takes no input (paint only, like an
//! overlay's [`crate::overlay::Ghost`], and repainted with the same helpers); over [`MOTION_PAGE`] it slides
//! [`PAGE_SLIDE`] away (eased out: it moves at once) and fades out linearly over its first [`PAGE_OUT_SHARE`], cut to
//! the page's area, while the new page slides in by as much from the other side (eased out) and fades in linearly from
//! [`PAGE_IN_FROM`] to [`PAGE_IN_UNTIL`] of the time. Each is seen sliding most of its way, and the two are never both
//! more than half there, so the pair reads as one page leaving and the next coming, not as two pages blurred into one.
//! Going deeper (the table to the forks) moves leftward; going back moves rightward. A page chosen lower in the sidebar
//! comes from below (the old one leaves upward), one higher from above. Only paint moves: the glass panes
//! stay where they are and are baked as they are, and the new page's controls answer at their final places from its
//! first frame.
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
use crate::theme::{MOTION_PAGE, PAGE_IN_FROM, PAGE_IN_UNTIL, PAGE_OUT_SHARE, PAGE_SLIDE};
use crate::widgets::Arrival;

/// Which way a swap goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Deeper (the table to a repository's forks): the old page leaves to the left, the new comes from the right.
    Deeper,
    /// Back (the forks to the table): the old page leaves to the right, the new comes from the left.
    Back,
    /// Down the sidebar (a page lower in it): the old page leaves upward, the new comes from below.
    Down,
    /// Up the sidebar (a page higher in it): the old page leaves downward, the new comes from above.
    Up,
}

impl Way {
    /// How far from its place the page that comes starts: [`PAGE_SLIDE`] to the right going deeper, to the left back,
    /// below going down the sidebar, above going up.
    #[must_use]
    pub fn from(self) -> Vec2 {
        match self {
            Way::Deeper => vec2(PAGE_SLIDE, 0.0),
            Way::Back => vec2(-PAGE_SLIDE, 0.0),
            Way::Down => vec2(0.0, PAGE_SLIDE),
            Way::Up => vec2(0.0, -PAGE_SLIDE),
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
/// (its [`start`], or where its ghost was when it comes back): slid to its place over the whole time (eased out), and
/// faded in linearly from [`PAGE_IN_FROM`] to [`PAGE_IN_UNTIL`] of the time, once the page that goes is mostly gone and
/// with most of its slide still to be seen. Exactly `from` at 0 and exactly [`Arrival::WHOLE`] at 1.
#[must_use]
pub fn coming(from: Arrival, t: f32) -> Arrival {
    if t >= 1.0 {
        return Arrival::WHOLE;
    }
    let shown = ((t - PAGE_IN_FROM) / (PAGE_IN_UNTIL - PAGE_IN_FROM)).clamp(0.0, 1.0);
    Arrival { opacity: from.opacity + (1.0 - from.opacity) * shown, offset: from.offset * (1.0 - ease(Ease::Out, t)) }
}

/// How the page that goes is painted `t` of [`MOTION_PAGE`] into its swap (0 to 1, clamped), last painted as `last`
/// (whole for a page at rest): slid `away` further over the whole time (eased out, so it moves at once), and faded
/// out linearly over the first [`PAGE_OUT_SHARE`] of it, before the page that comes is half there: it has slid most
/// of its way by then. Exactly `last` at 0, and nothing (opacity 0, `away` past `last`) at 1.
#[must_use]
pub fn leaving(last: Arrival, away: Vec2, t: f32) -> Arrival {
    Arrival { opacity: last.opacity * kept(t), offset: last.offset + away * ease(Ease::Out, t) }
}

/// How much of its opacity the page that goes keeps `t` of [`MOTION_PAGE`] into its swap: all at 0, falling linearly
/// to none at [`PAGE_OUT_SHARE`].
fn kept(t: f32) -> f32 {
    (1.0 - t / PAGE_OUT_SHARE).clamp(0.0, 1.0)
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
    /// back from where its ghost was. A page that came in no swap (one the sidebar chose) ends the swap at once, its
    /// ghost with it.
    pub(crate) fn page(&mut self, ctx: &Context, key: &K, swap: Option<(u64, Way)>) -> Option<Arrival> {
        let Some((since, way)) = swap else {
            self.coming = None;
            self.ghost = None;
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
        // Its shapes are painted as it was last: from there, the rest of the way.
        let (by, opacity) = (ghost.way.away() * ease(Ease::Out, t), kept(t));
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
    fn down_the_sidebar_the_new_page_comes_from_below_and_the_old_leaves_up_and_up_the_other_way() {
        assert_eq!(Way::Down.from(), vec2(0.0, PAGE_SLIDE));
        assert_eq!(Way::Down.away(), vec2(0.0, -PAGE_SLIDE));
        assert_eq!(Way::Up.from(), vec2(0.0, -PAGE_SLIDE));
        assert_eq!(Way::Up.away(), vec2(0.0, PAGE_SLIDE));
        assert_eq!(start(Way::Up), Arrival { opacity: 0.0, offset: vec2(0.0, -PAGE_SLIDE) });
    }

    #[test]
    fn the_page_that_comes_slides_in_eased_out_over_the_whole_time_and_fades_in_linearly_inside_it_to_exactly_whole() {
        assert!((PAGE_IN_FROM - 0.15).abs() < f32::EPSILON && (PAGE_IN_UNTIL - 0.7).abs() < f32::EPSILON);
        for way in [Way::Deeper, Way::Back, Way::Down, Way::Up] {
            let from = start(way);
            assert_eq!(coming(from, 0.0), from);
            // Unseen until it starts to fade in, though it slides from the start.
            let unseen = coming(from, PAGE_IN_FROM);
            assert!(near(unseen, Arrival { opacity: 0.0, offset: way.from() * 0.85f32.powi(3) }), "{way:?}: {unseen:?}");
            // At half time: slid seven eighths of the way, faded in (0.5 - 0.15) / 0.55 of the way.
            let half = coming(from, 0.5);
            assert!(near(half, Arrival { opacity: 7.0 / 11.0, offset: way.from() * 0.125 }), "{way:?}: {half:?}");
            // Whole in opacity before its slide ends.
            let solid = coming(from, PAGE_IN_UNTIL);
            assert!(near(solid, Arrival { opacity: 1.0, offset: way.from() * 0.3f32.powi(3) }), "{way:?}: {solid:?}");
            assert_eq!(coming(from, 1.0), Arrival::WHOLE);
            assert_eq!(coming(from, 1.5), Arrival::WHOLE);
        }
        // From where a ghost was: it goes on from there.
        let back = Arrival { opacity: 0.6, offset: vec2(-10.0, 0.0) };
        assert_eq!(coming(back, 0.0), back);
        assert!(near(coming(back, 0.5), Arrival { opacity: 0.6 + 0.4 * 7.0 / 11.0, offset: vec2(-1.25, 0.0) }));
        assert_eq!(coming(back, 1.0), Arrival::WHOLE);
    }

    #[test]
    fn the_page_that_goes_slides_away_eased_out_over_the_whole_time_and_fades_out_linearly_over_its_share() {
        assert!((PAGE_OUT_SHARE - 0.45).abs() < f32::EPSILON);
        let out = |t: f32| 1.0 - (1.0 - t).powi(3);
        for way in [Way::Deeper, Way::Back, Way::Down, Way::Up] {
            assert_eq!(leaving(Arrival::WHOLE, way.away(), 0.0), Arrival::WHOLE);
            // Half its fade's time: half faded, and already well on its way.
            let early = leaving(Arrival::WHOLE, way.away(), PAGE_OUT_SHARE / 2.0);
            assert!(near(early, Arrival { opacity: 0.5, offset: way.away() * out(PAGE_OUT_SHARE / 2.0) }), "{way:?}: {early:?}");
            // Gone once its share is over, while it still slides: seven eighths of the way at half time.
            let gone = leaving(Arrival::WHOLE, way.away(), PAGE_OUT_SHARE);
            assert_eq!(gone.opacity.to_bits(), 0.0f32.to_bits(), "{way:?}: {gone:?}");
            let half = leaving(Arrival::WHOLE, way.away(), 0.5);
            assert!(near(half, Arrival { opacity: 0.0, offset: way.away() * 0.875 }), "{way:?}: {half:?}");
            let end = leaving(Arrival::WHOLE, way.away(), 1.0);
            assert!(near(end, Arrival { opacity: 0.0, offset: way.away() }), "{way:?}: {end:?}");
        }
        // A page that goes while it still came: from how it was painted.
        let last = Arrival { opacity: 0.5, offset: vec2(8.0, 0.0) };
        assert_eq!(leaving(last, Way::Back.away(), 0.0), last);
        assert!(near(
            leaving(last, Way::Back.away(), PAGE_OUT_SHARE / 2.0),
            Arrival { opacity: 0.25, offset: vec2(8.0 + 32.0 * out(PAGE_OUT_SHARE / 2.0), 0.0) }
        ));
        assert!(near(leaving(last, Way::Back.away(), 1.0), Arrival { opacity: 0.0, offset: vec2(40.0, 0.0) }));
    }

    #[test]
    fn each_page_is_seen_sliding_the_old_one_most_of_its_way_out_and_the_new_one_much_of_its_way_in() {
        for way in [Way::Deeper, Way::Back, Way::Down, Way::Up] {
            let (mut left_at_gone, mut to_go_at_seen) = (None, None);
            for step in 0..=10_000u16 {
                let t = f32::from(step) / 10_000.0;
                let goes = leaving(Arrival::WHOLE, way.away(), t);
                if goes.opacity <= 0.0 && left_at_gone.is_none() {
                    left_at_gone = Some(goes.offset.length());
                }
                let comes = coming(start(way), t);
                if comes.opacity > 0.0 && to_go_at_seen.is_none() {
                    to_go_at_seen = Some(comes.offset.length());
                }
            }
            let left = left_at_gone.expect("the old page never went");
            assert!(left >= 24.0, "{way:?}: the old page had slid only {left} points when it was gone");
            let to_go = to_go_at_seen.expect("the new page never showed");
            assert!(to_go >= 16.0, "{way:?}: the new page had only {to_go} points left to slide when it showed");
        }
    }

    #[test]
    fn at_no_time_of_a_swap_are_both_pages_more_than_half_there() {
        for way in [Way::Deeper, Way::Back, Way::Down, Way::Up] {
            for step in 0..=1000u16 {
                let t = f32::from(step) / 1000.0;
                let (comes, goes) = (coming(start(way), t), leaving(Arrival::WHOLE, way.away(), t));
                assert!(comes.opacity.min(goes.opacity) <= 0.5, "at {t} both show: {comes:?} {goes:?}");
                // Each moves one way only: the one that comes never fades back, the one that goes never comes back.
                let (came, went) = (coming(start(way), t + 1e-3), leaving(Arrival::WHOLE, way.away(), t + 1e-3));
                assert!(came.opacity >= comes.opacity && went.opacity <= goes.opacity, "at {t}");
            }
        }
    }

    /// Runs one pass of `ctx` at egui's clock `time` and gives back the shapes painted on the background layer.
    fn painted(ctx: &Context, time: f64, mut pass: impl FnMut(&Context)) -> Vec<ClippedShape> {
        let input =
            egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))), time: Some(time), ..Default::default() };
        let output = ctx.run_ui(input, |ui| pass(ui.ctx()));
        let shapes = output.shapes.clone();
        output.drop_without_applying_deltas();
        shapes
    }

    #[test]
    fn the_ghost_is_cut_to_the_page_area_and_goes_with_its_swap_when_a_page_that_does_not_swap_comes() {
        let ctx = crate::widgets::tests::context();
        motion::set_on(&ctx, true);
        let (layer, area) = (LayerId::background(), Rect::from_min_max(egui::pos2(100.0, 100.0), egui::pos2(300.0, 300.0)));
        // The page's one shape, wider than the page's area and not cut at all.
        let wide = Rect::from_min_max(egui::pos2(50.0, 50.0), egui::pos2(350.0, 350.0));
        let shape = ClippedShape::new(Rect::EVERYTHING, egui::Shape::rect_filled(wide, 0.0, egui::Color32::RED));
        let mut swap: Swap<u8> = Swap::default();
        painted(&ctx, 1.0, |ctx| {
            assert_eq!(swap.page(ctx, &1, None), None);
            swap.after(ctx, layer, (&1, Arrival::WHOLE), vec![shape.clone()], area);
        });
        // Page 2 comes in its place: the ghost of page 1 is painted, never outside the page's area.
        let shapes = painted(&ctx, 1.01, |ctx| {
            let since = ctx.cumulative_pass_nr();
            assert!(swap.page(ctx, &2, Some((since, Way::Deeper))).is_some());
            swap.after(ctx, layer, (&2, Arrival::WHOLE), Vec::new(), area);
        });
        assert_eq!(swap.ghost(), Some(Arrival::WHOLE));
        assert!(!shapes.is_empty() && shapes.iter().all(|clipped| area.contains_rect(clipped.clip_rect)), "{shapes:?}");
        // A third page that comes at once (a page the sidebar chose) ends the swap: its ghost goes with it.
        let shapes = painted(&ctx, 1.02, |ctx| {
            assert_eq!(swap.page(ctx, &3, None), None);
            swap.after(ctx, layer, (&3, Arrival::WHOLE), Vec::new(), area);
        });
        assert!(swap.ghost().is_none() && shapes.is_empty(), "the ghost stayed over the page that came: {shapes:?}");
    }
}
