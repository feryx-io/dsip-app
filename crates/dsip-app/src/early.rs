//! What is said between the answer and the moment the call can carry it: kept, and sent as soon as it can be, a little
//! faster than it was said, until the call is live again.
//!
//! Spec: §14.1, B§7 — nothing is sent before the answer, nor before it can be encrypted. What is kept here is in memory
//! only, and goes out over the call's own encrypted path or not at all.
//!
//! Impl: the catching up is done by the side that speaks. A burst would leave it to the other side's player, and one that
//! bounds its delay drops the oldest of a burst, which is what this is for. So the frames go out at their usual pace,
//! each holding slightly more than its 20 ms: silence is left out, and speech loses a pitch period here and there, which
//! keeps its pitch.

use std::collections::VecDeque;

use crate::audio::FRAME_SAMPLES;

/// The most that is kept: of a longer wait, the last of it. By then the two have said hello again.
const KEPT: usize = 5 * 48_000;
/// A frame with less than this is silence (RMS, about -42 dBFS).
const QUIET: f64 = 250.0;
/// The silence left standing in a pause, in frames, so that speech keeps its onset and does not run together.
const PAUSE: usize = 5;
/// What a frame can lose, in samples: 2.5 to 10 ms, a pitch period or two of a voice.
const SHORTEST: usize = 120;
const LONGEST: usize = 480;
/// Over how many samples the two ends of a cut are blended (5 ms).
const BLEND: usize = 240;

/// The microphone's sound on its way out.
#[derive(Default)]
pub struct Early {
    kept: VecDeque<i16>,
    /// How many silent frames the kept sound ends with.
    quiet: usize,
}

impl Early {
    /// Take the 20 ms just heard; the 20 ms to send now, or none while the call is not `connected`.
    pub fn next(&mut self, heard: &[i16], connected: bool) -> Option<Vec<i16>> {
        if connected && self.kept.is_empty() {
            return Some(heard.to_vec());
        }
        self.keep(heard);
        connected.then(|| self.take())
    }

    /// Let go of what is kept: the user muted the microphone, or the call is on hold.
    pub fn clear(&mut self) {
        *self = Early::default();
    }

    /// How much is waiting to go out, in milliseconds.
    pub fn waiting_ms(&self) -> usize {
        self.kept.len() / 48
    }

    fn keep(&mut self, heard: &[i16]) {
        self.quiet = if rms(heard) < QUIET { self.quiet + 1 } else { 0 };
        self.kept.extend(heard);
        if self.quiet > PAUSE {
            // the oldest frame of the pause goes: its end leads into what is said next
            let at = self.kept.len().saturating_sub(self.quiet * FRAME_SAMPLES);
            self.kept.drain(at..at + FRAME_SAMPLES);
            self.quiet -= 1;
        }
        let over = self.kept.len().saturating_sub(KEPT);
        self.kept.drain(..over);
    }

    /// The next 20 ms, made of slightly more.
    fn take(&mut self) -> Vec<i16> {
        let kept = self.kept.make_contiguous();
        let spare = kept.len().saturating_sub(FRAME_SAMPLES);
        let cut = match spare {
            0 => 0,
            s if s <= LONGEST => s, // the last of it: live from the next frame on
            _ => best_cut(kept),
        };
        let mut out: Vec<i16> = kept.iter().skip(cut).take(FRAME_SAMPLES).copied().collect();
        if cut > 0 {
            for (i, o) in out.iter_mut().take(BLEND).enumerate() {
                let (from, to) = (kept[i] as i32, *o as i32);
                *o = ((from * (BLEND - i) as i32 + to * i as i32) / BLEND as i32) as i16;
            }
        }
        self.kept.drain(..(cut + FRAME_SAMPLES).min(self.kept.len()));
        self.quiet = self.quiet.min(self.kept.len() / FRAME_SAMPLES);
        out.resize(FRAME_SAMPLES, 0);
        out
    }
}

fn rms(pcm: &[i16]) -> f64 {
    (pcm.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / pcm.len().max(1) as f64).sqrt()
}

/// How much to leave out at the start of `pcm` so that what follows goes on as what was left out began.
fn best_cut(pcm: &[i16]) -> usize {
    let head = &pcm[..BLEND];
    let alike = |cut: usize| {
        let (mut dot, mut power) = (0f64, 1f64);
        for (a, b) in head.iter().zip(&pcm[cut..cut + BLEND]).step_by(2) {
            dot += *a as f64 * *b as f64;
            power += (*b as f64).powi(2);
        }
        dot / power.sqrt()
    };
    (SHORTEST..=LONGEST).step_by(2).map(|c| (c, alike(c))).fold((LONGEST, f64::MIN), |best, x| if x.1 >= best.1 { x } else { best }).0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, from: usize, n: usize) -> Vec<i16> {
        (from..from + n).map(|i| ((i as f32 * hz * 2.0 * std::f32::consts::PI / 48_000.0).sin() * 8_000.0) as i16).collect()
    }

    #[test]
    fn a_connected_call_sends_what_is_heard_as_it_is() {
        let mut e = Early::default();
        let f = tone(200.0, 0, FRAME_SAMPLES);
        assert_eq!(e.next(&f, true), Some(f));
        assert_eq!(e.waiting_ms(), 0);
    }

    #[test]
    fn nothing_goes_out_before_the_call_is_connected() {
        let mut e = Early::default();
        for i in 0..50 {
            assert_eq!(e.next(&tone(200.0, i * FRAME_SAMPLES, FRAME_SAMPLES), false), None);
        }
        assert_eq!(e.waiting_ms(), 1000);
    }

    #[test]
    fn the_first_words_go_out_from_their_beginning_and_the_call_is_live_again_soon() {
        let mut e = Early::default();
        let frame = |i: usize| tone(200.0, i * FRAME_SAMPLES, FRAME_SAMPLES);
        (0..50).for_each(|i| assert!(e.next(&frame(i), false).is_none()));
        let mut sent = vec![];
        let mut n = 50;
        while e.waiting_ms() > 0 {
            let out = e.next(&frame(n), true).unwrap();
            assert_eq!(out.len(), FRAME_SAMPLES);
            sent.extend(out);
            n += 1;
            assert!(n < 50 + 400, "a second is made up within eight: {} ms still wait", e.waiting_ms());
        }
        // no click: a 200 Hz tone of 8000 moves at most 210 from one sample to the next
        let jump = sent.windows(2).map(|w| (w[1] as i32 - w[0] as i32).abs()).max().unwrap();
        assert!(jump < 600, "a jump of {jump}");
        // and its pitch is kept: it crosses zero upwards 200 times a second
        let ups = sent.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count() as f32 / (sent.len() as f32 / 48_000.0);
        assert!((185.0..215.0).contains(&ups), "{ups} Hz");
        assert_eq!(e.next(&frame(n), true), Some(frame(n)), "live");
    }

    #[test]
    fn silence_is_not_made_up_for() {
        let mut e = Early::default();
        let quiet = vec![0i16; FRAME_SAMPLES];
        (0..100).for_each(|_| assert!(e.next(&quiet, false).is_none()));
        assert_eq!(e.waiting_ms(), PAUSE * 20, "two silent seconds leave a tenth of one");
        // a word, a long pause, a word: both words are kept, and little of the pause
        (0..10).for_each(|i| assert!(e.next(&tone(200.0, i * FRAME_SAMPLES, FRAME_SAMPLES), false).is_none()));
        (0..100).for_each(|_| assert!(e.next(&quiet, false).is_none()));
        (0..10).for_each(|i| assert!(e.next(&tone(200.0, i * FRAME_SAMPLES, FRAME_SAMPLES), false).is_none()));
        assert_eq!(e.waiting_ms(), (PAUSE + 10 + PAUSE + 10) * 20);
    }

    #[test]
    fn a_long_wait_keeps_the_last_of_it() {
        let mut e = Early::default();
        (0..500).for_each(|i| assert!(e.next(&tone(200.0, i * FRAME_SAMPLES, FRAME_SAMPLES), false).is_none()));
        assert_eq!(e.waiting_ms(), 5_000);
        e.clear();
        assert_eq!(e.waiting_ms(), 0);
    }
}
