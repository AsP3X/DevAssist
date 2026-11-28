//! How the window's things move from one look to the next, and the one switch that stops all of it.
//!
//! Every animation of the window goes through [`flag`] or [`value`], and both read the one switch ([`on`]). With
//! motion on, a thing moves over its time on egui's clock and asks for the next frame only until it has arrived;
//! with motion off it is at its end in the very first frame and asks for no frame at all. The switch is kept in the
//! context's temporary data: [`set_on`] sets it, and a context it was never set on has motion on.
//!
//! The movements are kept here, in the context's temporary data, one per id (not in egui's own animation store),
//! so that an arrival is exact on the clock and a movement turned back midway starts from the value it had reached.
//! The first time an id is seen it is at its target at once: nothing moves on first sight.

use egui::{Color32, Context, Id, Rgba};

/// How a movement is spread over its time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ease {
    /// At an even pace from start to end: for tints that follow the pointer.
    Linear,
    /// Fast at first and slowing into its end (cubic-out): for things that open, arrive or glide.
    Out,
}

/// The share of a movement made once `t` of its time has passed (`t` from 0 to 1, clamped), for `ease`: 0 at 0 and
/// exactly 1 at 1, and never falling in between.
#[must_use]
pub fn ease(ease: Ease, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match ease {
        Ease::Linear => t,
        Ease::Out => 1.0 - (1.0 - t).powi(3),
    }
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

/// One movement: from `from` to `to`, started at `start` on egui's clock and taking `time` seconds.
#[derive(Clone, Copy, Debug)]
struct Track {
    from: f32,
    to: f32,
    start: f64,
    time: f32,
    ease: Ease,
}

impl Track {
    /// A movement that has arrived at `at`.
    fn still(at: f32, now: f64) -> Track {
        Track { from: at, to: at, start: now, time: 0.0, ease: Ease::Linear }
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

/// Moves the movement `id` on `ctx` towards `target`: a new target starts a new movement from where the last one
/// is, taking `time` seconds, or `time` times the distance to go when `by_distance`. Gives where it is now and asks
/// for the next frame while it is on its way.
fn follow(ctx: &Context, id: Id, target: f32, time: f32, ease: Ease, by_distance: bool) -> f32 {
    let now = ctx.input(|input| input.time);
    let moving = on(ctx) && time > 0.0;
    let (value, on_its_way) = ctx.data_mut(|data| {
        let track = match data.get_temp::<Track>(id) {
            Some(track) if moving && track.to.to_bits() == target.to_bits() => track,
            Some(track) if moving => {
                let (from, _) = track.at(now);
                let time = if by_distance { time * (target - from).abs() } else { time };
                Track { from, to: target, start: now, time, ease }
            }
            _ => Track::still(target, now),
        };
        data.insert_temp(id, track);
        track.at(now)
    });
    if on_its_way {
        ctx.request_repaint();
    }
    value
}

/// How far the flag `id` is towards `on`, from 0 (off) to 1 (on), eased by `ease`: a change of `on` moves it there
/// in `time` seconds (a turn back midway in the share of `time` it has to go back), asking for frames until it has
/// arrived. With motion off, and on first sight, it is 0 or 1 at once.
#[must_use]
pub fn flag(ctx: &Context, id: Id, on: bool, time: f32, ease: Ease) -> f32 {
    follow(ctx, id, if on { 1.0 } else { 0.0 }, time, ease, true)
}

/// The value `id` on its way to `target`, eased by `ease`: a new target is reached in `time` seconds from where
/// the value is, asking for frames until it has arrived. With motion off, and on first sight, it is `target` at
/// once.
#[must_use]
pub fn value(ctx: &Context, id: Id, target: f32, time: f32, ease: Ease) -> f32 {
    follow(ctx, id, target, time, ease, false)
}

/// The colour `t` of the way from `a` to `b` (`t` from 0 to 1, clamped), mixed in linear light: exactly `a` at 0
/// and exactly `b` at 1.
#[must_use]
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    let part = |from: f32, to: f32| from + (to - from) * t;
    Color32::from(Rgba::from_rgba_premultiplied(part(a.r(), b.r()), part(a.g(), b.g()), part(a.b(), b.b()), part(a.a(), b.a())))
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
}
