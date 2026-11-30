//! How the window's things move from one look to the next, and the one switch that stops all of it.
//!
//! Every animation of the window goes through [`flag`], [`flag_from`], [`value`] or [`value_from`], and all read the
//! one switch ([`on`]). With
//! motion on, a thing moves over its time on egui's clock and asks for the next frame only until it has arrived;
//! with motion off it is at its end in the very first frame and asks for no frame at all. The switch is kept in the
//! context's temporary data: [`set_on`] sets it, and a context it was never set on has motion on.
//!
//! The movements are kept here, in one store in the context's temporary data, one per kind and id (not in egui's
//! own animation store), so that an arrival is exact on the clock and a movement turned back midway starts from the
//! value it had reached.
//!
//! What a caller can rely on: a movement is kept while it is on its way, and while it is asked for. One that has
//! arrived and was not asked for in the two passes before this one is forgotten, and the next call for its id is a
//! first sight. On first sight [`flag`] and [`value`] are at their target at once (for a state that may already
//! hold when it is first drawn: a row that comes into view hovered); [`flag_from`] and [`value_from`] start from the
//! place they are given and move to the target (for a thing that appears: an overlay that opens). So a thing drawn
//! only while it is shown uses the `_from` kind, or it will not fade in once its old movement was forgotten.
//!
//! Every test context comes from `widgets::tests::context()` or `widgets::tests::bare()`, which turn motion off; a
//! test that wants motion asks for `widgets::tests::moving()`.

use std::collections::HashMap;
use std::sync::Arc;

use egui::mutex::Mutex;
use egui::{Color32, Context, Id, Rgba};

use crate::theme::{MOTION_SAME, MOTION_SAME_SHARE};

/// How a movement is spread over its time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ease {
    /// At an even pace from start to end: for tints that follow the pointer.
    Linear,
    /// Fast at first and slowing into its end (cubic-out): for things that open, arrive or glide.
    Out,
    /// Slow at first and speeding into its end (cubic-in): for things that go, which leave with a quick last move.
    In,
}

/// The share of a movement made once `t` of its time has passed (`t` from 0 to 1, clamped), for `ease`: 0 at 0 and
/// exactly 1 at 1, never falling in between.
#[must_use]
pub fn ease(ease: Ease, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match ease {
        Ease::Linear => t,
        Ease::Out => 1.0 - (1.0 - t).powi(3),
        Ease::In => t.powi(3),
    }
}

/// A spring (back-out) of `tension`: the share of a movement made once `t` of its time has passed (`t` from 0 to 1,
/// clamped), fast at first, past its end once by a little (the more the tension, the further: about 4% at
/// [`crate::theme::OPEN_OVERSHOOT`]) and back, settling exactly on 1 at 1: for a menu or a dialog that springs open.
#[must_use]
pub fn spring(tension: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t >= 1.0 {
        return 1.0;
    }
    let left = t - 1.0;
    1.0 + (tension + 1.0) * left.powi(3) + tension * left.powi(2)
}

/// The switch as kept in the context's data.
#[derive(Clone, Copy, Debug)]
struct Switch(bool);

/// Where the switch is kept in the context's data.
fn switch_id() -> Id {
    Id::unique("devassist-motion-switch")
}

/// Turns motion on or off for everything drawn on `ctx` from now on. Off, every movement is at its end at once.
pub fn set_on(ctx: &Context, on: bool) {
    ctx.data_mut(|data| data.insert_temp(switch_id(), Switch(on)));
}

/// Whether things move on `ctx`: on unless [`set_on`] turned it off.
#[must_use]
pub fn on(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp::<Switch>(switch_id())).is_none_or(|Switch(on)| on)
}

/// One movement: from `from` to `to`, started at `start` on egui's clock and taking `time` seconds; `asked` is the
/// pass it was last asked for in.
#[derive(Clone, Copy, Debug)]
struct Track {
    from: f32,
    to: f32,
    start: f64,
    time: f32,
    ease: Ease,
    asked: u64,
}

impl Track {
    /// A movement that has arrived at `at`.
    fn still(at: f32, now: f64) -> Track {
        Track { from: at, to: at, start: now, time: 0.0, ease: Ease::Linear, asked: 0 }
    }

    /// Where the movement is at `now`, and whether it is still on its way.
    fn at(&self, now: f64) -> (f32, bool) {
        let share = share_of(now - self.start, self.time);
        if share >= 1.0 { (self.to, false) } else { (self.from + (self.to - self.from) * ease(self.ease, share), true) }
    }
}

/// The share of `time` seconds that `elapsed` seconds are, from 0 to 1; 1 for no time.
#[expect(clippy::cast_possible_truncation, reason = "a share clamped to 0..=1, which f32 holds")]
fn share_of(elapsed: f64, time: f32) -> f32 {
    if time <= 0.0 { 1.0 } else { (elapsed / f64::from(time)).clamp(0.0, 1.0) as f32 }
}

/// Whether `a` and `b` are the same place for a movement: closer than [`MOTION_SAME`], or than [`MOTION_SAME_SHARE`]
/// of the larger of the two for large values. `0.0` and `-0.0` are the same.
fn same(a: f32, b: f32) -> bool {
    (a - b).abs() <= MOTION_SAME.max(MOTION_SAME_SHARE * a.abs().max(b.abs()))
}

/// What a movement is: a flag and a value with the same id are two movements.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    Flag,
    Value,
}

/// Every movement of a context, by kind and id, and the pass in which the settled ones were last dropped.
#[derive(Default)]
struct Store {
    tracks: HashMap<(Kind, Id), Track>,
    swept: u64,
}

impl Store {
    /// Once a pass, before the pass asks for anything: drops the movements that have arrived and were asked for in
    /// neither of the two passes before (a row that went away), so the store does not grow with every id ever
    /// drawn. A movement on its way stays, and so does one skipped for a single pass.
    fn sweep(&mut self, pass: u64, now: f64) {
        if self.swept == pass {
            return;
        }
        self.swept = pass;
        self.tracks.retain(|_, track| track.asked.saturating_add(2) >= pass || track.at(now).1);
    }
}

/// The store as kept in the context's data: written there once, then changed under its own lock, so a call that
/// changes nothing writes nothing to the context's data.
type Shared = Arc<Mutex<Store>>;

/// Where the store is kept in the context's data.
fn store_id() -> Id {
    Id::unique("devassist-motion-store")
}

/// The context's store, put there by the first call.
fn store(ctx: &Context) -> Shared {
    match ctx.data(|data| data.get_temp::<Shared>(store_id())) {
        Some(store) => store,
        None => ctx.data_mut(|data| data.get_temp_mut_or_default::<Shared>(store_id()).clone()),
    }
}

/// Moves the movement `(kind, id)` on `ctx` towards `target`. A target the same ([`same`]) as the one it is going
/// to, or as where it is, changes nothing; another starts a new movement from where it is, taking `time` seconds
/// (for a flag, `time` times the distance to go). Gives where it is now, exactly `target` once arrived, and asks for
/// the next frame while it is on its way. On first sight it is at `target` at once, or, given a finite `first`, it
/// moves to `target` from `first`. A target or time that is no finite number gives `target` back and keeps no
/// movement.
fn follow(ctx: &Context, kind: Kind, id: Id, target: f32, first: Option<f32>, time: f32, ease: Ease) -> f32 {
    let store = store(ctx);
    let (now, pass) = (ctx.input(|input| input.time), ctx.cumulative_pass_nr());
    let moving = on(ctx) && time > 0.0;
    let mut store = store.lock();
    store.sweep(pass, now);
    let key = (kind, id);
    if !target.is_finite() || !time.is_finite() {
        store.tracks.remove(&key);
        return target;
    }
    let towards = |from: f32| {
        if same(from, target) {
            Track::still(target, now)
        } else {
            let time = if kind == Kind::Flag { time * (target - from).abs() } else { time };
            Track { from, to: target, start: now, time, ease, asked: 0 }
        }
    };
    let mut track = match (store.tracks.get(&key), first.filter(|first| first.is_finite())) {
        (Some(track), _) if moving && same(track.to, target) => *track,
        (Some(track), _) if moving => towards(track.at(now).0),
        (None, Some(first)) if moving => towards(first),
        _ => Track::still(target, now),
    };
    track.asked = pass;
    store.tracks.insert(key, track);
    drop(store);
    match track.at(now) {
        (value, true) => {
            ctx.request_repaint();
            value
        }
        (_, false) => target,
    }
}

/// The flag's place as a number: 1 for on, 0 for off.
fn place(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

/// How far the flag `id` is towards `on`, from 0 (off) to 1 (on), eased by `ease`: a change of `on` moves it there
/// in `time` seconds (a turn back midway in the share of `time` it has to go back), asking for frames until it has
/// arrived. With motion off, and on first sight, it is 0 or 1 at once: for a state that may already hold when it is
/// first drawn. The flag is kept while it moves or is asked for; after two passes unasked an arrived flag is
/// forgotten and the next call is a first sight (so ask for it every frame it is drawn, or use [`flag_from`]). A
/// flag and a value may share an id; two flags may not.
#[must_use]
pub fn flag(ctx: &Context, id: Id, on: bool, time: f32, ease: Ease) -> f32 {
    follow(ctx, Kind::Flag, id, place(on), None, time, ease)
}

/// [`flag`], but on first sight (a new id, or one forgotten) it starts at `first` and moves to `on` from there:
/// `first = false` is for a thing that appears, which fades in whenever it is drawn again. With motion off it is 0
/// or 1 at once; with `first == on` it is [`flag`].
#[must_use]
pub fn flag_from(ctx: &Context, id: Id, on: bool, first: bool, time: f32, ease: Ease) -> f32 {
    follow(ctx, Kind::Flag, id, place(on), Some(place(first)), time, ease)
}

/// The value `id` on its way to `target`, eased by `ease`: a new target is reached in `time` seconds from where
/// the value is, asking for frames until it has arrived. With motion off, on first sight, and for a target or time
/// that is no finite number, it is `target` at once. The value is kept while it moves or is asked for; after two
/// passes unasked an arrived value is forgotten and the next call is a first sight (see [`value_from`]). A flag and a
/// value may share an id; two values may not.
#[must_use]
pub fn value(ctx: &Context, id: Id, target: f32, time: f32, ease: Ease) -> f32 {
    follow(ctx, Kind::Value, id, target, None, time, ease)
}

/// [`value`], but on first sight (a new id, or one forgotten) it starts at `first` and moves to `target` from there:
/// for a thing that appears and slides or grows into place. With motion off, or a `first` that is no finite number,
/// it is `target` at once.
#[must_use]
pub fn value_from(ctx: &Context, id: Id, target: f32, first: f32, time: f32, ease: Ease) -> f32 {
    follow(ctx, Kind::Value, id, target, Some(first), time, ease)
}

/// The colour `t` of the way from `a` to `b` (`t` from 0 to 1, clamped), mixed in linear light: exactly `a` at 0
/// (and for a `t` that is no number) and exactly `b` at 1.
#[must_use]
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    if t.is_nan() || t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    let part = |from: f32, to: f32| from + (to - from) * t;
    Color32::from(Rgba::from_rgba_premultiplied(part(a.r(), b.r()), part(a.g(), b.g()), part(a.b(), b.b()), part(a.a(), b.a())))
}

/// How many movements `ctx` keeps.
#[cfg(test)]
pub(crate) fn kept(ctx: &Context) -> usize {
    store(ctx).lock().tracks.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{MOTION_GLIDE, MOTION_TINT};
    use crate::widgets::tests::{context, moving};

    const CLOSE: f32 = 1e-4;

    #[test]
    fn the_tests_context_has_motion_off_and_a_fresh_one_has_it_on() {
        assert!(!on(&context()));
        assert!(on(&Context::default()));
        assert!(on(&moving().ctx));
    }

    #[test]
    fn a_flag_goes_from_0_to_1_within_its_time_eased_and_is_exactly_1_after_it() {
        let mut m = moving();
        let id = Id::unique("flag");
        let time = MOTION_GLIDE;
        assert!(m.frame(0.0, |ui| flag(ui.ctx(), id, false, time, Ease::Out)).abs() < f32::EPSILON);
        assert!(!m.repaint, "a flag seen for the first time is at its end and asks for nothing");
        // Turned on: the first frame is where it was, and asks for the next.
        assert!(m.frame(0.02, |ui| flag(ui.ctx(), id, true, time, Ease::Out)).abs() < f32::EPSILON);
        assert!(m.repaint);
        let mut last = 0.0;
        let mut elapsed = 0.0;
        while elapsed + 0.02 < f64::from(time) - 1e-6 {
            elapsed += 0.02;
            let now = m.frame(0.02, |ui| flag(ui.ctx(), id, true, time, Ease::Out));
            #[expect(clippy::cast_possible_truncation, reason = "a share of a fraction of a second")]
            let expected = ease(Ease::Out, (elapsed / f64::from(time)) as f32);
            assert!((now - expected).abs() < CLOSE, "{now} at {elapsed}, not {expected}");
            assert!(now > last && now < 1.0, "{now} after {last} at {elapsed}");
            assert!(m.repaint, "on its way at {elapsed}");
            last = now;
        }
        // Arrived, it asks for nothing more: the frame after is egui's own one more (it keeps every request for a
        // frame), and the one after that is asked for by nobody.
        assert_eq!(m.frame(0.05, |ui| flag(ui.ctx(), id, true, time, Ease::Out)).to_bits(), 1.0f32.to_bits());
        assert_eq!(m.frame(0.5, |ui| flag(ui.ctx(), id, true, time, Ease::Out)).to_bits(), 1.0f32.to_bits());
        assert!(!m.repaint, "an arrived flag asks for no frame");
    }

    #[test]
    fn a_flag_turned_back_midway_starts_from_the_value_it_reached() {
        let mut m = moving();
        let id = Id::unique("back");
        let time = 0.2;
        m.frame(0.0, |ui| flag(ui.ctx(), id, false, time, Ease::Out));
        m.frame(0.01, |ui| flag(ui.ctx(), id, true, time, Ease::Out));
        let reached = m.frame(0.1, |ui| flag(ui.ctx(), id, true, time, Ease::Out));
        assert!((reached - ease(Ease::Out, 0.5)).abs() < CLOSE, "{reached}");
        // Turned off 0.05 s later: it goes back from where the way in had come to by then.
        let turned = m.frame(0.05, |ui| flag(ui.ctx(), id, false, time, Ease::Out));
        let way_in = ease(Ease::Out, 0.75);
        assert!((turned - way_in).abs() < CLOSE, "{turned}, not {way_in}");
        assert!(m.repaint);
        // Back in the share of the time it has to go back, falling all the way.
        let back = time * way_in;
        let mut last = turned;
        for step in 1..=4 {
            let now = m.frame(f64::from(back) / 5.0, |ui| flag(ui.ctx(), id, false, time, Ease::Out));
            assert!(now < last && now > 0.0, "{now} after {last} at step {step}");
            last = now;
        }
        assert_eq!(m.frame(f64::from(back) / 5.0 + 0.001, |ui| flag(ui.ctx(), id, false, time, Ease::Out)).to_bits(), 0.0f32.to_bits());
        m.frame(0.1, |ui| flag(ui.ctx(), id, false, time, Ease::Out));
        assert!(!m.repaint);
    }

    #[test]
    fn with_motion_off_a_flag_is_at_its_end_in_the_first_frame_and_asks_for_no_frame() {
        let mut m = moving();
        set_on(&m.ctx, false);
        let id = Id::unique("off");
        m.frame(0.0, |ui| flag(ui.ctx(), id, false, MOTION_GLIDE, Ease::Out));
        for (on, end) in [(true, 1.0f32), (false, 0.0), (true, 1.0)] {
            let (now, asked) = m.frame(0.01, |ui| {
                let now = flag(ui.ctx(), id, on, MOTION_GLIDE, Ease::Out);
                (now, ui.ctx().has_requested_repaint())
            });
            assert_eq!(now.to_bits(), end.to_bits(), "{on}");
            assert!(!asked && !m.repaint, "{on}");
        }
        // Turned off midway, it is at its end at once.
        set_on(&m.ctx, true);
        m.frame(0.01, |ui| flag(ui.ctx(), id, false, MOTION_GLIDE, Ease::Out));
        assert!(m.frame(0.05, |ui| flag(ui.ctx(), id, false, MOTION_GLIDE, Ease::Out)) < 1.0);
        set_on(&m.ctx, false);
        let (now, asked) = m.frame(0.01, |ui| (flag(ui.ctx(), id, false, MOTION_GLIDE, Ease::Out), ui.ctx().has_requested_repaint()));
        assert_eq!(now.to_bits(), 0.0f32.to_bits());
        assert!(asked, "egui keeps the last frame's request for this one");
        m.frame(0.01, |ui| flag(ui.ctx(), id, false, MOTION_GLIDE, Ease::Out));
        assert!(!m.repaint, "and nothing asks for one after");
    }

    #[test]
    fn a_value_glides_to_its_target_and_turns_back_from_where_it_is() {
        let mut m = moving();
        let id = Id::unique("value");
        let time = MOTION_TINT;
        assert_eq!(m.frame(0.0, |ui| value(ui.ctx(), id, 10.0, time, Ease::Linear)).to_bits(), 10.0f32.to_bits());
        assert!(!m.repaint);
        assert_eq!(m.frame(0.01, |ui| value(ui.ctx(), id, 20.0, time, Ease::Linear)).to_bits(), 10.0f32.to_bits());
        assert!(m.repaint);
        let half = m.frame(f64::from(time) / 2.0, |ui| value(ui.ctx(), id, 20.0, time, Ease::Linear));
        assert!((half - 15.0).abs() < 1e-3, "{half}");
        assert!(m.repaint);
        // A new target midway: from 15 to 5, over the whole time again.
        let turned = m.frame(0.0, |ui| value(ui.ctx(), id, 5.0, time, Ease::Linear));
        assert!((turned - half).abs() < 1e-3, "{turned}");
        let quarter = m.frame(f64::from(time) / 4.0, |ui| value(ui.ctx(), id, 5.0, time, Ease::Linear));
        assert!((quarter - (half - (half - 5.0) / 4.0)).abs() < 1e-3, "{quarter}");
        assert!(quarter < turned);
        assert_eq!(m.frame(f64::from(time), |ui| value(ui.ctx(), id, 5.0, time, Ease::Linear)).to_bits(), 5.0f32.to_bits());
        assert_eq!(m.frame(0.1, |ui| value(ui.ctx(), id, 5.0, time, Ease::Linear)).to_bits(), 5.0f32.to_bits());
        assert!(!m.repaint, "an arrived value asks for no frame");
        // With motion off, a new target is there in its first frame, and no frame is asked for.
        set_on(&m.ctx, false);
        let (now, asked) = m.frame(0.01, |ui| (value(ui.ctx(), id, 40.0, time, Ease::Out), ui.ctx().has_requested_repaint()));
        assert_eq!(now.to_bits(), 40.0f32.to_bits());
        assert!(!asked && !m.repaint);
    }

    #[test]
    fn once_its_time_has_passed_no_frame_is_asked_for() {
        let mut m = moving();
        let (a, b) = (Id::unique("a"), Id::unique("b"));
        let draw = |ui: &mut egui::Ui, on: bool| {
            let _ = flag(ui.ctx(), a, on, MOTION_GLIDE, Ease::Out);
            let _ = value(ui.ctx(), b, if on { 3.0 } else { 1.0 }, MOTION_TINT, Ease::Linear);
        };
        m.frame(0.0, |ui| draw(ui, false));
        m.frame(0.01, |ui| draw(ui, true));
        assert!(m.repaint);
        // The frame they arrive in still has egui's one more frame of the last request; none after it is asked for.
        m.frame(f64::from(MOTION_GLIDE) + 0.001, |ui| draw(ui, true));
        for _ in 0..3 {
            m.frame(0.1, |ui| draw(ui, true));
            assert!(!m.repaint, "an idle window asks for no frames");
        }
    }

    #[test]
    fn a_mix_is_exactly_its_ends_at_0_and_1_and_mixes_in_linear_light() {
        let colours =
            [Color32::BLACK, Color32::WHITE, Color32::TRANSPARENT, Color32::from_rgba_premultiplied(40, 90, 200, 180), Color32::from_rgb(1, 2, 3)];
        for a in colours {
            for b in colours {
                assert_eq!(mix(a, b, 0.0), a);
                assert_eq!(mix(a, b, 1.0), b);
                assert_eq!(mix(a, b, -1.0), a);
                assert_eq!(mix(a, b, 2.0), b);
            }
        }
        // Half way from black to white in linear light is sRGB 188, not 128.
        let grey = mix(Color32::BLACK, Color32::WHITE, 0.5);
        assert!((i16::from(grey.r()) - 188).abs() <= 1 && grey.r() == grey.g() && grey.g() == grey.b() && grey.a() == 255, "{grey:?}");
    }

    #[test]
    fn ease_out_is_cubic_out_and_never_falls() {
        let mut last = ease(Ease::Out, 0.0);
        assert_eq!(last.to_bits(), 0.0f32.to_bits());
        assert_eq!(ease(Ease::Out, 1.0).to_bits(), 1.0f32.to_bits());
        for step in 1..=1000u16 {
            let t = f32::from(step) / 1000.0;
            let now = ease(Ease::Out, t);
            assert!((now - (1.0 - (1.0 - t).powi(3))).abs() < f32::EPSILON, "{t}");
            assert!(now >= last, "{t}");
            assert!((ease(Ease::Linear, t) - t).abs() < f32::EPSILON);
            last = now;
        }
        assert!((ease(Ease::Out, 0.5) - 0.875).abs() < f32::EPSILON);
        assert_eq!(ease(Ease::Out, 2.0).to_bits(), 1.0f32.to_bits());
        assert_eq!(ease(Ease::Linear, -1.0).to_bits(), 0.0f32.to_bits());
    }

    #[test]
    fn ease_in_is_cubic_in_and_never_falls() {
        assert_eq!(ease(Ease::In, 0.0).to_bits(), 0.0f32.to_bits());
        assert_eq!(ease(Ease::In, 1.0).to_bits(), 1.0f32.to_bits());
        let mut last = 0.0;
        for step in 1..=1000u16 {
            let t = f32::from(step) / 1000.0;
            let now = ease(Ease::In, t);
            assert!((now - t.powi(3)).abs() < f32::EPSILON && now >= last, "{t}");
            last = now;
        }
        assert!((ease(Ease::In, 0.5) - 0.125).abs() < f32::EPSILON);
    }

    #[test]
    fn the_spring_starts_at_0_rises_to_one_peak_above_1_and_settles_exactly_on_1() {
        for (c, least, most) in [(crate::theme::OPEN_OVERSHOOT, 1.03, 1.05), (crate::theme::DIALOG_OVERSHOOT, 1.13, 1.15)] {
            assert_eq!(spring(c, 0.0).to_bits(), 0.0f32.to_bits());
            assert_eq!(spring(c, 1.0).to_bits(), 1.0f32.to_bits());
            assert_eq!(spring(c, 2.0).to_bits(), 1.0f32.to_bits());
            assert_eq!(spring(c, -1.0).to_bits(), 0.0f32.to_bits());
            // The peak of a back-out of tension c: 1 + 4c³ / (27 (c + 1)²), at t = 1 - 2c / (3 (c + 1)).
            let (peak, at) = (1.0 + 4.0 * c.powi(3) / (27.0 * (c + 1.0).powi(2)), 1.0 - 2.0 * c / (3.0 * (c + 1.0)));
            assert!((spring(c, at) - peak).abs() < 1e-5, "{} at {at}, not {peak}", spring(c, at));
            assert!(peak > least && peak < most, "the spring of {c} runs past its end by {peak}");
            // Rising until the peak, falling after it to exactly 1, and above 1 only once.
            let (mut last, mut peaks, mut crossings) = (0.0f32, 0, 0);
            let mut rising = true;
            for step in 1..=1000u16 {
                let t = f32::from(step) / 1000.0;
                let now = spring(c, t);
                assert!(now <= peak + 1e-6, "{now} at {t} is past the peak");
                if t < at - 1e-3 {
                    assert!(now > last, "{now} after {last} at {t}: it falls before its peak");
                }
                if t > at + 1e-3 {
                    assert!(now <= last, "{now} after {last} at {t}: it rises after its peak");
                }
                if rising && now < last {
                    rising = false;
                    peaks += 1;
                }
                if last < 1.0 && now >= 1.0 {
                    crossings += 1;
                }
                last = now;
            }
            assert_eq!((peaks, crossings), (1, 1), "{c}");
        }
    }

    #[test]
    fn a_target_that_wobbles_in_its_last_bit_asks_for_no_frame_and_a_real_one_still_moves() {
        let mut m = moving();
        let (id, time) = (Id::unique("wobble"), MOTION_TINT);
        let target = 300.0f32 * 0.3;
        m.frame(0.0, |ui| value(ui.ctx(), id, target, time, Ease::Linear));
        m.frame(0.01, |ui| value(ui.ctx(), id, target, time, Ease::Linear));
        for step in 0..50u32 {
            let wobbled = if step % 2 == 0 { f32::from_bits(target.to_bits() + 1) } else { f32::from_bits(target.to_bits() - 1) };
            let now = m.frame(0.016, |ui| value(ui.ctx(), id, wobbled, time, Ease::Linear));
            assert_eq!(now.to_bits(), wobbled.to_bits(), "an arrived value is the target it is given, at step {step}");
            assert!(!m.repaint, "a wobble of one bit asks for no frame, at step {step}");
        }
        // 0.0 and -0.0 are the same target.
        let flat = Id::unique("zero");
        m.frame(0.016, |ui| value(ui.ctx(), flat, 0.0, time, Ease::Linear));
        for step in 0..10u32 {
            let zero = if step % 2 == 0 { -0.0 } else { 0.0 };
            // The first value is still asked for, so it is kept for the real change below.
            let both = |ui: &mut egui::Ui| (value(ui.ctx(), flat, zero, time, Ease::Linear), value(ui.ctx(), id, target, time, Ease::Linear));
            m.frame(0.016, both);
            m.frame(0.016, both);
            assert!(!m.repaint, "0.0 and -0.0, step {step}");
        }
        // A real change still moves.
        let moved = m.frame(0.016, |ui| value(ui.ctx(), id, target + 1.0, time, Ease::Linear));
        assert!((moved - target).abs() < 1e-3 && m.repaint, "{moved}");
        let half = m.frame(f64::from(time) / 2.0, |ui| value(ui.ctx(), id, target + 1.0, time, Ease::Linear));
        assert!((half - (target + 0.5)).abs() < 1e-3, "{half}");
    }

    #[test]
    fn a_retarget_to_where_the_movement_already_is_changes_nothing() {
        let mut m = moving();
        let (id, time) = (Id::unique("where"), 0.2);
        m.frame(0.0, |ui| value(ui.ctx(), id, 0.0, time, Ease::Linear));
        m.frame(0.01, |ui| value(ui.ctx(), id, 10.0, time, Ease::Linear));
        let there = m.frame(0.1, |ui| value(ui.ctx(), id, 10.0, time, Ease::Linear));
        // Asked to stay where it is, it stops there at once.
        let stopped = m.frame(0.0, |ui| value(ui.ctx(), id, there + 1e-5, time, Ease::Linear));
        assert_eq!(stopped.to_bits(), (there + 1e-5).to_bits());
        m.frame(0.016, |ui| value(ui.ctx(), id, there + 1e-5, time, Ease::Linear));
        assert!(!m.repaint);
    }

    #[test]
    fn a_target_or_time_that_is_no_number_is_given_back_with_nothing_kept_and_no_frame() {
        let mut m = moving();
        let id = Id::unique("nan");
        m.frame(0.0, |ui| value(ui.ctx(), id, 1.0, MOTION_TINT, Ease::Linear));
        m.frame(0.01, |ui| value(ui.ctx(), id, 2.0, MOTION_TINT, Ease::Linear));
        assert!(m.repaint);
        let before = kept(&m.ctx);
        let nan = m.frame(0.01, |ui| value(ui.ctx(), id, f32::NAN, MOTION_TINT, Ease::Linear));
        assert!(nan.is_nan());
        assert_eq!(kept(&m.ctx), before - 1, "the movement is not kept");
        m.frame(0.01, |_| ());
        for (target, time) in
            [(f32::NAN, MOTION_TINT), (f32::INFINITY, MOTION_TINT), (f32::NEG_INFINITY, MOTION_TINT), (3.0, f32::NAN), (3.0, f32::INFINITY)]
        {
            let now = m.frame(0.01, |ui| value(ui.ctx(), id, target, time, Ease::Out));
            assert_eq!(now.to_bits(), target.to_bits(), "{target} over {time}: {now}");
            assert!(!m.repaint, "{target} over {time}");
            assert_eq!(kept(&m.ctx), before - 1, "{target} over {time}");
        }
        // The next number is taken at once, as on first sight: nothing moves from a NaN.
        assert_eq!(m.frame(0.01, |ui| value(ui.ctx(), id, 4.0, MOTION_TINT, Ease::Out)).to_bits(), 4.0f32.to_bits());
        assert_eq!(m.frame(0.01, |ui| flag(ui.ctx(), id, true, f32::NAN, Ease::Out)).to_bits(), 1.0f32.to_bits());
    }

    #[test]
    fn a_flag_and_a_value_with_one_id_are_two_movements() {
        let mut m = moving();
        let id = Id::unique("both");
        m.frame(0.0, |ui| (flag(ui.ctx(), id, false, MOTION_GLIDE, Ease::Out), value(ui.ctx(), id, 50.0, MOTION_GLIDE, Ease::Out)));
        let (open, width) =
            m.frame(0.01, |ui| (flag(ui.ctx(), id, false, MOTION_GLIDE, Ease::Out), value(ui.ctx(), id, 50.0, MOTION_GLIDE, Ease::Out)));
        assert_eq!((open.to_bits(), width.to_bits()), (0.0f32.to_bits(), 50.0f32.to_bits()));
        assert!(!m.repaint, "neither reads the other's target");
        assert_eq!(kept(&m.ctx), 2);
    }

    #[test]
    fn a_movement_no_longer_asked_for_is_dropped_and_one_still_asked_for_stays() {
        let mut m = moving();
        let (gone, kept_on, moving_away) = (Id::unique("gone"), Id::unique("stays"), Id::unique("moving"));
        m.frame(0.0, |ui| {
            let _ = value(ui.ctx(), gone, 1.0, MOTION_TINT, Ease::Linear);
            let _ = value(ui.ctx(), kept_on, 1.0, MOTION_TINT, Ease::Linear);
            let _ = value(ui.ctx(), moving_away, 1.0, 10.0, Ease::Linear);
        });
        // The long one starts moving and is then not asked for again: it stays while it is on its way.
        m.frame(0.01, |ui| {
            let _ = value(ui.ctx(), kept_on, 1.0, MOTION_TINT, Ease::Linear);
            let _ = value(ui.ctx(), moving_away, 2.0, 10.0, Ease::Linear);
        });
        assert_eq!(kept(&m.ctx), 3);
        for _ in 0..3 {
            m.frame(0.01, |ui| value(ui.ctx(), kept_on, 1.0, MOTION_TINT, Ease::Linear));
        }
        assert_eq!(kept(&m.ctx), 2, "the one asked for once is gone, the moving one and the asked one stay");
        m.frame(20.0, |ui| value(ui.ctx(), kept_on, 1.0, MOTION_TINT, Ease::Linear));
        assert_eq!(kept(&m.ctx), 1, "once arrived and not asked for, the moving one goes too");
        // With motion off the store does not grow either.
        set_on(&m.ctx, false);
        for step in 0..5u8 {
            let row = Id::unique(("row", step));
            m.frame(0.01, |ui| value(ui.ctx(), row, 1.0, MOTION_TINT, Ease::Linear));
        }
        m.frame(0.01, |ui| value(ui.ctx(), kept_on, 1.0, MOTION_TINT, Ease::Linear));
        assert!(kept(&m.ctx) <= 3, "{}", kept(&m.ctx));
    }

    #[test]
    fn no_time_or_a_negative_time_is_the_end_at_once_and_a_long_first_frame_arrives_exactly() {
        let mut m = moving();
        let id = Id::unique("time");
        m.frame(0.0, |ui| value(ui.ctx(), id, 1.0, MOTION_TINT, Ease::Out));
        for (target, time) in [(5.0f32, 0.0f32), (6.0, -1.0), (7.0, -0.0)] {
            let now = m.frame(0.01, |ui| value(ui.ctx(), id, target, time, Ease::Out));
            assert_eq!(now.to_bits(), target.to_bits(), "{time}");
            assert!(!m.repaint, "{time}");
        }
        // One frame much longer than the time, straight after the change: exactly the end, then no frame.
        let long = Id::unique("long");
        m.frame(0.01, |ui| flag(ui.ctx(), long, false, MOTION_GLIDE, Ease::Out));
        m.frame(0.01, |ui| flag(ui.ctx(), long, true, MOTION_GLIDE, Ease::Out));
        assert_eq!(m.frame(5.0, |ui| flag(ui.ctx(), long, true, MOTION_GLIDE, Ease::Out)).to_bits(), 1.0f32.to_bits());
        m.frame(0.01, |ui| flag(ui.ctx(), long, true, MOTION_GLIDE, Ease::Out));
        assert!(!m.repaint);
    }

    #[test]
    fn a_mix_of_see_through_colours_mixes_their_cover_and_a_nan_share_is_the_start() {
        let red = Color32::from_rgb(255, 0, 0);
        let half = mix(Color32::TRANSPARENT, red, 0.5);
        assert!((i16::from(half.a()) - 128).abs() <= 1 && half.r() > 0 && half.g() == 0 && half.b() == 0, "{half:?}");
        let veil = Color32::from_rgba_premultiplied(30, 60, 90, 120);
        let mid = mix(veil, veil, 0.5);
        for (got, want) in mid.to_array().into_iter().zip(veil.to_array()) {
            assert!((i16::from(got) - i16::from(want)).abs() <= 1, "{mid:?} from {veil:?}");
        }
        assert_eq!(mix(veil, red, f32::NAN), veil);
        assert_eq!(mix(veil, red, f32::INFINITY), red);
        assert_eq!(mix(veil, red, f32::NEG_INFINITY), veil);
    }

    #[test]
    fn a_flag_from_off_fades_in_on_first_sight_and_again_once_forgotten() {
        let mut m = moving();
        let (id, other, time) = (Id::unique("appears"), Id::unique("other"), MOTION_GLIDE);
        let open = |ui: &mut egui::Ui, on: bool| flag_from(ui.ctx(), id, on, false, time, Ease::Out);
        assert_eq!(m.frame(0.0, |ui| open(ui, true)).to_bits(), 0.0f32.to_bits(), "first sight starts at 0");
        assert!(m.repaint);
        let half = m.frame(f64::from(time) / 2.0, |ui| open(ui, true));
        assert!((half - ease(Ease::Out, 0.5)).abs() < CLOSE, "{half}");
        assert_eq!(m.frame(f64::from(time) / 2.0 + 0.001, |ui| open(ui, true)).to_bits(), 1.0f32.to_bits());
        m.frame(0.01, |ui| open(ui, true));
        assert!(!m.repaint);
        // Closed and no longer drawn: forgotten after two passes unasked.
        m.frame(0.01, |ui| open(ui, false));
        m.frame(f64::from(time) + 0.01, |ui| open(ui, false));
        let before = kept(&m.ctx);
        for _ in 0..3 {
            m.frame(0.01, |ui| flag(ui.ctx(), other, false, time, Ease::Out));
        }
        assert_eq!(kept(&m.ctx), before, "the other came, the closed one went");
        // Drawn again, it fades in again.
        assert_eq!(m.frame(0.01, |ui| open(ui, true)).to_bits(), 0.0f32.to_bits());
        assert!(m.repaint);
        // With motion off it is open at once (a frame first for egui's one more frame of the fade's last request).
        set_on(&m.ctx, false);
        assert_eq!(m.frame(0.01, |ui| open(ui, true)).to_bits(), 1.0f32.to_bits());
        let shut = Id::unique("shut");
        assert_eq!(m.frame(0.01, |ui| flag_from(ui.ctx(), shut, true, false, time, Ease::Out)).to_bits(), 1.0f32.to_bits());
        assert!(!m.repaint);
    }

    #[test]
    fn a_flag_from_its_own_end_is_a_flag() {
        let mut m = moving();
        for on in [true, false] {
            let now = m.frame(0.01, |ui| flag_from(ui.ctx(), Id::unique(("same-start", on)), on, on, MOTION_GLIDE, Ease::Out));
            assert_eq!(now.to_bits(), place(on).to_bits(), "{on}");
        }
        m.frame(0.01, |_| ());
        assert!(!m.repaint);
        // And a later change moves as a flag's does.
        assert_eq!(
            m.frame(0.01, |ui| flag_from(ui.ctx(), Id::unique(("same-start", true)), false, true, MOTION_GLIDE, Ease::Out)).to_bits(),
            1.0f32.to_bits()
        );
        assert!(m.repaint);
    }

    #[test]
    fn a_value_from_slides_in_on_first_sight() {
        let mut m = moving();
        let (id, time) = (Id::unique("slides"), MOTION_TINT);
        assert_eq!(m.frame(0.0, |ui| value_from(ui.ctx(), id, 0.0, 8.0, time, Ease::Linear)).to_bits(), 8.0f32.to_bits());
        assert!(m.repaint);
        let half = m.frame(f64::from(time) / 2.0, |ui| value_from(ui.ctx(), id, 0.0, 8.0, time, Ease::Linear));
        assert!((half - 4.0).abs() < 1e-3, "{half}");
        assert_eq!(m.frame(f64::from(time), |ui| value_from(ui.ctx(), id, 0.0, 8.0, time, Ease::Linear)).to_bits(), 0.0f32.to_bits());
        // A `first` that is no number is no start.
        let odd = Id::unique("odd");
        assert_eq!(m.frame(0.01, |ui| value_from(ui.ctx(), odd, 3.0, f32::NAN, time, Ease::Linear)).to_bits(), 3.0f32.to_bits());
    }

    #[test]
    fn a_flag_skipped_for_one_pass_still_moves_its_next_change_and_one_skipped_for_three_does_not() {
        let mut m = moving();
        let (id, other, time) = (Id::unique("skipped"), Id::unique("drawn"), MOTION_GLIDE);
        m.frame(0.0, |ui| flag(ui.ctx(), id, false, time, Ease::Out));
        // One pass that does not ask for it (but asks for another, so the store is swept).
        m.frame(0.01, |ui| flag(ui.ctx(), other, false, time, Ease::Out));
        assert_eq!(m.frame(0.01, |ui| flag(ui.ctx(), id, true, time, Ease::Out)).to_bits(), 0.0f32.to_bits(), "it moves from 0");
        assert!(m.repaint);
        m.frame(f64::from(time) + 0.01, |ui| flag(ui.ctx(), id, true, time, Ease::Out));
        // Three passes unasked: forgotten, and the next change is a first sight.
        for _ in 0..3 {
            m.frame(0.01, |ui| flag(ui.ctx(), other, false, time, Ease::Out));
        }
        assert_eq!(m.frame(0.01, |ui| flag(ui.ctx(), id, false, time, Ease::Out)).to_bits(), 0.0f32.to_bits(), "at its target at once");
        m.frame(0.01, |ui| flag(ui.ctx(), id, false, time, Ease::Out));
        assert!(!m.repaint);
    }

    #[test]
    fn an_arrived_flag_skipped_for_one_pass_is_kept_and_one_skipped_for_the_two_before_is_forgotten() {
        // The boundary of the module's promise: an arrived movement not asked for in the two passes before this one is
        // forgotten. Asked at rest, skipped for `skipped` passes that ask for another (so the store is swept), then
        // turned on: a kept movement moves from 0, a forgotten one is a first sight, at 1 at once.
        let time = MOTION_GLIDE;
        let other = Id::unique("drawn");
        let turned_on_after = |skipped: usize| {
            let mut m = moving();
            let id = Id::unique("skipped");
            m.frame(0.0, |ui| flag(ui.ctx(), id, false, time, Ease::Linear));
            for _ in 0..skipped {
                m.frame(0.01, |ui| flag(ui.ctx(), other, false, time, Ease::Linear));
            }
            m.frame(0.01, |ui| flag(ui.ctx(), id, true, time, Ease::Linear))
        };
        assert_eq!(turned_on_after(1).to_bits(), 0.0f32.to_bits(), "skipped one pass, it was forgotten (it is to be kept)");
        assert_eq!(turned_on_after(2).to_bits(), 1.0f32.to_bits(), "skipped the two passes before, it was kept (it is to be forgotten)");
        assert_eq!(turned_on_after(3).to_bits(), 1.0f32.to_bits(), "skipped three passes, it was kept (it is to be forgotten)");
    }
}
