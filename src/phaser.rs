//! The phaser engine: per channel, a chain of first-order all-pass stages swept by the LFO, with
//! zero-delay feedback around the chain, then the dry/wet mix, the feedback's level
//! compensation and the output gain (ADRs 0003, 0004 and 0006).
//!
//! The dry signal is never delayed or filtered, so there's no latency and mix 0 is the input
//! bit for bit.

use crate::lfo::{shape_value, Lfo, Rate, Shape, Transport};

pub const MAX_CHANNELS: usize = 2;
pub const MIN_STAGES: usize = 2;
pub const MAX_STAGES: usize = 12;
pub const MAX_FEEDBACK: f32 = 0.9;
/// How far the LFO sweeps at 100% depth, in octaves either side of the center.
pub const MAX_DEPTH_OCTAVES: f32 = 3.0;
pub const MIN_CENTER_HZ: f32 = 50.0;
pub const MAX_CENTER_HZ: f32 = 5_000.0;
/// The swept frequency stays between this and `MAX_SWEEP_FRACTION` of the sample rate.
pub const MIN_SWEEP_HZ: f32 = 20.0;
pub const MAX_SWEEP_FRACTION: f32 = 0.45;
/// How long a change of stage count crossfades between the old and new chains.
const CROSSFADE_MS: f32 = 20.0;

#[inline]
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 {
        0.0
    } else {
        x
    }
}

/// The settings that change once per block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockSettings {
    /// An even number from `MIN_STAGES` to `MAX_STAGES`.
    pub stages: usize,
    pub rate: Rate,
    pub shape: Shape,
    /// How far ahead the right channel's LFO runs, in cycles (0 to 0.5).
    pub stereo_phase: f32,
}

impl Default for BlockSettings {
    fn default() -> Self {
        Self { stages: 4, rate: Rate::Hz(0.5), shape: Shape::Sine, stereo_phase: 0.0 }
    }
}

/// The smoothed settings for one sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleSettings {
    pub center_hz: f32,
    /// 0 to 1, a fraction of `MAX_DEPTH_OCTAVES`.
    pub depth: f32,
    /// -`MAX_FEEDBACK` to `MAX_FEEDBACK`.
    pub feedback: f32,
    pub mix: f32,
    pub output_gain: f32,
}

impl Default for SampleSettings {
    fn default() -> Self {
        Self { center_hz: 800.0, depth: 0.5, feedback: 0.0, mix: 0.5, output_gain: 1.0 }
    }
}

/// The stages' corner frequency for an LFO value from -1 to 1: the center moved up or down by
/// up to `depth * MAX_DEPTH_OCTAVES` octaves, kept clear of DC and Nyquist (ADR 0004).
pub fn swept_hz(center_hz: f32, depth: f32, lfo: f32, sample_rate: f32) -> f32 {
    let hz = center_hz * (depth * MAX_DEPTH_OCTAVES * lfo).exp2();
    hz.clamp(MIN_SWEEP_HZ, MAX_SWEEP_FRACTION * sample_rate)
}

/// The level compensation for feedback, applied to the whole output so the notches stay
/// notches: 1 at mix 0, `sqrt(1 - feedback)` from mix 50% up (ADR 0006).
#[inline]
pub fn compensation(feedback: f32, mix: f32) -> f32 {
    1.0 + (2.0 * mix).min(1.0) * ((1.0 - feedback).sqrt() - 1.0)
}

/// The frequencies of the notches at mix 50% for `stages` all-pass stages at `corner_hz`:
/// where the chain turns the phase by an odd multiple of 180°. There are `stages / 2` of them,
/// and feedback doesn't move them (ADR 0003).
pub fn notch_frequencies(corner_hz: f32, stages: usize, sample_rate: f32) -> impl Iterator<Item = f32> {
    let g = (std::f32::consts::PI * corner_hz / sample_rate).tan();
    (0..stages / 2).map(move |k| {
        let angle = std::f32::consts::PI * (2 * k + 1) as f32 / (2 * stages) as f32;
        (g * angle.tan()).atan() * sample_rate / std::f32::consts::PI
    })
}

#[derive(Clone, Copy, Debug)]
struct Complex {
    re: f32,
    im: f32,
}

impl Complex {
    fn mul(self, o: Self) -> Self {
        Self { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
    }
    fn div(self, o: Self) -> Self {
        let d = o.re * o.re + o.im * o.im;
        Self { re: (self.re * o.re + self.im * o.im) / d, im: (self.im * o.re - self.re * o.im) / d }
    }
    fn scale(self, k: f32) -> Self {
        Self { re: self.re * k, im: self.im * k }
    }
    fn add(self, o: Self) -> Self {
        Self { re: self.re + o.re, im: self.im + o.im }
    }
    fn abs(self) -> f32 {
        self.re.hypot(self.im)
    }
}

/// The output's gain at `hz` with the stages held at `corner_hz`: what the editor draws. The
/// processing matches it once the sweep is held still (`response_matches_the_processing`).
pub fn response(hz: f32, corner_hz: f32, stages: usize, feedback: f32, mix: f32, sample_rate: f32) -> f32 {
    let g = (std::f32::consts::PI * corner_hz / sample_rate).tan();
    let a = (g - 1.0) / (g + 1.0);
    let w = std::f32::consts::TAU * hz / sample_rate;
    let z1 = Complex { re: w.cos(), im: -w.sin() };
    let one = Complex { re: 1.0, im: 0.0 };
    // One stage: (a + z^-1) / (1 + a z^-1).
    let stage = Complex { re: a, im: 0.0 }.add(z1).div(one.add(z1.scale(a)));
    let mut chain = one;
    for _ in 0..stages {
        chain = chain.mul(stage);
    }
    let wet = chain.div(one.add(chain.scale(-feedback))).scale(1.0 + feedback);
    one.scale(1.0 - mix).add(wet.scale(mix)).abs() * compensation(feedback, mix)
}

/// One channel's chain of all-pass stages. Each stage is a topology-preserving one-pole filter
/// whose low-pass `lp` gives the all-pass `2 lp - x` (ADR 0003).
#[derive(Clone, Copy, Debug, Default)]
struct Chain {
    state: [f32; MAX_STAGES],
}

impl Chain {
    /// The chain's output for input `x`, with its output fed back into its input without a
    /// sample of delay. `big_g` is `g / (1 + g)` for `g = tan(pi f / fs)`.
    #[inline]
    fn process(&mut self, x: f32, big_g: f32, stages: usize, feedback: f32) -> f32 {
        let a = 2.0 * big_g - 1.0;
        let b = 2.0 * (1.0 - big_g);
        // Each stage's output is `a * in + b * state`, so the chain's is `gain * in + offset`.
        let (mut gain, mut offset) = (1.0f32, 0.0f32);
        for &s in &self.state[..stages] {
            gain *= a;
            offset = a * offset + b * s;
        }
        // in = x + feedback * out, solved for in. |feedback * gain| < 1, so this never divides by 0.
        let mut v = (x + feedback * offset) / (1.0 - feedback * gain);
        for s in &mut self.state[..stages] {
            let hp = (v - *s) * big_g;
            let lp = hp + *s;
            *s = flush(lp + hp);
            v = 2.0 * lp - v;
        }
        v
    }
}

/// What the editor shows of the last sample processed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// Each channel's swept corner frequency.
    pub corner_hz: [f32; MAX_CHANNELS],
    /// The left channel's LFO phase, 0 to 1.
    pub phase: f32,
}

pub struct Phaser {
    sample_rate: f32,
    lfo: Lfo,
    block: BlockSettings,
    /// Two chains per channel, so a change of stage count can crossfade between them.
    chains: [[Chain; 2]; MAX_CHANNELS],
    /// Each chain slot's stage count.
    stages: [usize; 2],
    active: usize,
    /// 0 when not crossfading, else how far the crossfade to the other slot has gone (0 to 1).
    fade: f32,
    fade_step: f32,
}

/// Rounds a stage count to an even number in range.
pub fn valid_stages(stages: usize) -> usize {
    (stages.clamp(MIN_STAGES, MAX_STAGES) / 2) * 2
}

impl Phaser {
    pub fn new(sample_rate: f32) -> Self {
        let block = BlockSettings::default();
        Self {
            sample_rate,
            lfo: Lfo::default(),
            block,
            chains: [[Chain::default(); 2]; MAX_CHANNELS],
            stages: [block.stages; 2],
            active: 0,
            fade: 0.0,
            fade_step: 1.0 / (CROSSFADE_MS * 0.001 * sample_rate).max(1.0),
        }
    }

    pub fn reset(&mut self) {
        self.lfo.reset();
        self.chains = [[Chain::default(); 2]; MAX_CHANNELS];
        self.stages = [self.block.stages; 2];
        self.fade = 0.0;
    }

    /// Takes the block's settings. A new stage count starts a crossfade, unless one is running;
    /// the next block after it ends picks the change up.
    pub fn set_block(&mut self, block: &BlockSettings, transport: &Transport) {
        self.block = BlockSettings { stages: valid_stages(block.stages), stereo_phase: block.stereo_phase.clamp(0.0, 0.5), ..*block };
        self.lfo.begin_block(self.block.rate, transport, false, self.sample_rate);
        if self.fade == 0.0 && self.block.stages != self.stages[self.active] {
            let (from, to) = (self.active, 1 - self.active);
            for chains in &mut self.chains {
                chains[to] = chains[from];
            }
            self.stages[to] = self.block.stages;
            self.fade = f32::MIN_POSITIVE;
        }
    }

    /// Processes one sample per channel; `input` and `output` have the same length, 1 or 2.
    pub fn process(&mut self, s: &SampleSettings, input: &[f32], output: &mut [f32]) -> Frame {
        let phase = self.lfo.advance();
        let feedback = s.feedback.clamp(-MAX_FEEDBACK, MAX_FEEDBACK);
        let mix = s.mix.clamp(0.0, 1.0);
        let gain = compensation(feedback, mix) * s.output_gain;
        let fading = self.fade > 0.0;
        let t = self.fade.min(1.0);
        let mut frame = Frame { phase: phase as f32, ..Default::default() };
        for (c, (&x, y)) in input.iter().zip(output.iter_mut()).enumerate().take(MAX_CHANNELS) {
            let channel_phase = phase + c as f64 * self.block.stereo_phase as f64;
            let lfo = shape_value(self.block.shape, channel_phase);
            let corner = swept_hz(s.center_hz, s.depth, lfo, self.sample_rate);
            frame.corner_hz[c] = corner;
            let g = (std::f32::consts::PI * corner / self.sample_rate).tan();
            let big_g = g / (1.0 + g);
            // Non-finite input is treated as silence.
            let x = if x.is_finite() { x } else { 0.0 };
            let chains = &mut self.chains[c];
            let mut wet = chains[self.active].process(x, big_g, self.stages[self.active], feedback);
            if fading {
                let other = 1 - self.active;
                let next = chains[other].process(x, big_g, self.stages[other], feedback);
                wet += (next - wet) * t;
            }
            // Scaling the wet by 1 + feedback keeps the notches at mix 50% complete (ADR 0003).
            let wet = wet * (1.0 + feedback);
            *y = ((1.0 - mix) * x + mix * wet) * gain;
        }
        if fading {
            self.fade += self.fade_step;
            if self.fade >= 1.0 {
                self.active = 1 - self.active;
                self.fade = 0.0;
            }
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lfo::Division;

    const SR: f32 = 48_000.0;

    fn still(stages: usize) -> Phaser {
        let mut p = Phaser::new(SR);
        p.set_block(&BlockSettings { stages, rate: Rate::Hz(0.0), ..Default::default() }, &Transport::default());
        p
    }

    /// Settings with the sweep held at `center_hz`.
    fn held(center_hz: f32, feedback: f32, mix: f32) -> SampleSettings {
        SampleSettings { center_hz, depth: 0.0, feedback, mix, output_gain: 1.0 }
    }

    /// The steady-state gain of a sine at `hz` through the phaser.
    fn measured_gain(p: &mut Phaser, s: &SampleSettings, hz: f32) -> f32 {
        let mut out = [0.0];
        let n = (SR * 0.5) as usize;
        let (mut in_power, mut out_power) = (0.0, 0.0);
        for i in 0..n {
            let x = (std::f32::consts::TAU * hz * i as f32 / SR).sin();
            p.process(s, &[x], &mut out);
            if i > n / 2 {
                in_power += x * x;
                out_power += out[0] * out[0];
            }
        }
        (out_power / in_power).sqrt()
    }

    fn noise(n: usize, seed: u32) -> Vec<f32> {
        let mut state = seed.wrapping_mul(747_796_405).wrapping_add(1);
        (0..n)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as f32 / u32::MAX as f32 * 2.0 - 1.0
            })
            .collect()
    }

    #[test]
    fn mix_zero_is_bit_transparent() {
        let mut p = Phaser::new(SR);
        let s = SampleSettings { mix: 0.0, feedback: 0.7, depth: 1.0, ..Default::default() };
        let input = noise(5_000, 1);
        let mut out = [0.0; 2];
        for (i, &x) in input.iter().enumerate() {
            if i == 2_000 {
                // Even during a crossfade between stage counts.
                p.set_block(&BlockSettings { stages: 10, ..Default::default() }, &Transport::default());
            }
            p.process(&s, &[x, -x], &mut out);
            assert_eq!(out[0].to_bits(), x.to_bits());
            assert_eq!(out[1].to_bits(), (-x).to_bits());
        }
    }

    #[test]
    fn the_chain_alone_is_an_all_pass() {
        for stages in [2, 6, 12] {
            for hz in [100.0, 1_000.0, 8_000.0] {
                let mut p = still(stages);
                let gain = measured_gain(&mut p, &held(700.0, 0.0, 1.0), hz);
                assert!((gain - 1.0).abs() < 0.01, "{stages} stages at {hz} Hz: {gain}");
            }
        }
    }

    #[test]
    fn notches_are_where_the_formula_puts_them() {
        for stages in [2, 4, 8, 12] {
            for feedback in [0.0, 0.6, -0.6] {
                let notches: Vec<f32> = notch_frequencies(1_000.0, stages, SR).collect();
                assert_eq!(notches.len(), stages / 2);
                for &notch in &notches {
                    let mut p = still(stages);
                    let gain = measured_gain(&mut p, &held(1_000.0, feedback, 0.5), notch);
                    assert!(gain < 0.02, "{stages} stages, feedback {feedback}: {gain} at {notch} Hz");
                    assert!(response(notch, 1_000.0, stages, feedback, 0.5, SR) < 1e-3);
                }
            }
        }
        // Two stages: one notch, at the corner frequency.
        let only: Vec<f32> = notch_frequencies(1_000.0, 2, SR).collect();
        assert!((only[0] - 1_000.0).abs() < 0.5, "{only:?}");
    }

    #[test]
    fn response_matches_the_processing() {
        for (stages, feedback, mix) in [(4, 0.0, 0.5), (6, 0.7, 0.5), (8, -0.5, 0.8), (12, 0.85, 0.3)] {
            for hz in [60.0, 300.0, 1_234.0, 5_000.0, 15_000.0] {
                let mut p = still(stages);
                let measured = measured_gain(&mut p, &held(900.0, feedback, mix), hz);
                let predicted = response(hz, 900.0, stages, feedback, mix, SR);
                assert!((measured - predicted).abs() < 0.02 * predicted.max(0.1), "{stages}/{feedback}/{mix} at {hz}: {measured} vs {predicted}");
            }
        }
    }

    #[test]
    fn feedback_compensation_keeps_the_average_level() {
        // The power averaged over a log-spaced sweep of frequencies stays within 3 dB of the
        // level without feedback.
        let average = |feedback: f32| {
            let n = 2_000;
            let power: f32 = (0..n)
                .map(|i| {
                    let hz = 20.0 * 1_000f32.powf(i as f32 / n as f32);
                    response(hz, 1_000.0, 6, feedback, 0.5, SR).powi(2)
                })
                .sum();
            10.0 * (power / n as f32).log10()
        };
        let reference = average(0.0);
        for feedback in [-0.9, -0.5, 0.5, 0.9] {
            let db = average(feedback) - reference;
            assert!(db.abs() < 3.0, "feedback {feedback}: {db} dB");
        }
    }

    #[test]
    fn sweep_is_in_octaves_and_clamped() {
        assert_eq!(swept_hz(1_000.0, 0.0, 1.0, SR), 1_000.0);
        assert!((swept_hz(1_000.0, 1.0 / 3.0, 1.0, SR) - 2_000.0).abs() < 0.1);
        assert!((swept_hz(1_000.0, 1.0 / 3.0, -1.0, SR) - 500.0).abs() < 0.1);
        assert_eq!(swept_hz(100.0, 1.0, -1.0, SR), MIN_SWEEP_HZ);
        assert_eq!(swept_hz(5_000.0, 1.0, 1.0, SR), MAX_SWEEP_FRACTION * SR);
    }

    #[test]
    fn stereo_phase_offsets_the_right_channel() {
        let mut p = Phaser::new(SR);
        p.set_block(&BlockSettings { rate: Rate::Hz(1.0), stereo_phase: 0.5, ..Default::default() }, &Transport::default());
        let s = SampleSettings { depth: 0.5, ..Default::default() };
        let mut out = [0.0; 2];
        for _ in 0..12_000 {
            p.process(&s, &[0.0, 0.0], &mut out);
        }
        // A quarter cycle in, half a cycle apart: the left is at the top, the right at the bottom.
        let frame = p.process(&s, &[0.0, 0.0], &mut out);
        let octaves = (frame.corner_hz[0] / frame.corner_hz[1]).log2();
        assert!((octaves - 3.0).abs() < 0.01, "{octaves}");
    }

    #[test]
    fn changing_the_stage_count_crossfades_instead_of_clicking() {
        let mut p = still(2);
        let s = held(500.0, 0.5, 0.5);
        let mut out = [0.0];
        let tone = |i: usize| (std::f32::consts::TAU * 220.0 * i as f32 / SR).sin() * 0.5;
        let mut previous = 0.0;
        let mut biggest_step = 0.0f32;
        for i in 0..48_000 {
            if i == 24_000 {
                p.set_block(&BlockSettings { stages: 12, rate: Rate::Hz(0.0), ..Default::default() }, &Transport::default());
            }
            p.process(&s, &[tone(i)], &mut out);
            if i > 1_000 {
                biggest_step = biggest_step.max((out[0] - previous).abs());
            }
            previous = out[0];
        }
        // A 220 Hz sine at 0.5 moves at most about 0.015 per sample; a click would be far more.
        assert!(biggest_step < 0.05, "{biggest_step}");
        assert_eq!(p.stages[p.active], 12);
    }

    #[test]
    fn odd_or_out_of_range_stage_counts_are_rounded() {
        assert_eq!(valid_stages(0), 2);
        assert_eq!(valid_stages(5), 4);
        assert_eq!(valid_stages(13), 12);
    }

    #[test]
    fn stable_at_max_feedback() {
        for feedback in [MAX_FEEDBACK, -MAX_FEEDBACK] {
            let mut p = Phaser::new(SR);
            p.set_block(&BlockSettings { stages: 12, rate: Rate::Hz(5.0), ..Default::default() }, &Transport::default());
            let s = SampleSettings { feedback, depth: 1.0, mix: 1.0, center_hz: 3_000.0, ..Default::default() };
            let mut out = [0.0];
            let mut peak = 0.0f32;
            for x in noise(SR as usize * 4, 3) {
                p.process(&s, &[x * 0.5], &mut out);
                peak = peak.max(out[0].abs());
            }
            assert!(peak.is_finite() && peak < 20.0, "{feedback}: {peak}");
        }
    }

    #[test]
    fn no_nans_or_denormals_at_extreme_settings() {
        let mut p = Phaser::new(SR);
        p.set_block(&BlockSettings { stages: 12, rate: Rate::Hz(10.0), ..Default::default() }, &Transport::default());
        let s = SampleSettings { feedback: MAX_FEEDBACK, depth: 1.0, mix: 1.0, center_hz: MAX_CENTER_HZ, ..Default::default() };
        let mut out = [0.0; 2];
        p.process(&s, &[f32::NAN, f32::INFINITY], &mut out);
        p.process(&s, &[1.0, -1.0], &mut out);
        for _ in 0..SR as usize * 10 {
            p.process(&s, &[0.0, 0.0], &mut out);
            assert!(out.iter().all(|v| v.is_finite()));
        }
        for chains in &p.chains {
            for chain in chains {
                assert!(chain.state.iter().all(|v| *v == 0.0 || v.is_normal()), "{:?}", chain.state);
            }
        }
        assert!(out.iter().all(|v| *v == 0.0 || v.is_normal()));
    }

    #[test]
    fn mono_works() {
        let mut p = Phaser::new(SR);
        let mut out = [0.0];
        for x in noise(2_000, 4) {
            p.process(&SampleSettings::default(), &[x], &mut out);
            assert!(out[0].is_finite());
        }
    }

    #[test]
    fn synced_lfo_follows_the_song_position() {
        let mut p = Phaser::new(SR);
        let transport = Transport { playing: true, tempo: Some(120.0), pos_beats: Some(2.0) };
        p.set_block(&BlockSettings { rate: Rate::Sync(Division::Bar1), ..Default::default() }, &transport);
        let frame = p.process(&SampleSettings::default(), &[0.0], &mut [0.0]);
        assert!((frame.phase - 0.5).abs() < 1e-6, "{}", frame.phase);
    }

    #[test]
    fn processing_never_allocates() {
        let mut p = Phaser::new(96_000.0);
        nice_assert_no_alloc::assert_no_alloc(|| {
            for i in 0..20_000 {
                if i % 512 == 0 {
                    let block = BlockSettings {
                        stages: 2 + 2 * ((i / 512) % 6),
                        rate: Rate::Sync(Division::Half),
                        shape: if i % 1024 == 0 { Shape::Sine } else { Shape::Triangle },
                        stereo_phase: 0.25,
                    };
                    p.set_block(&block, &Transport { playing: true, tempo: Some(128.0), pos_beats: Some(i as f64 / 1000.0) });
                }
                let s = SampleSettings { feedback: 0.6, depth: 0.8, ..Default::default() };
                let x = (i as f32 * 0.01).sin();
                p.process(&s, &[x, x], &mut [0.0; 2]);
            }
        });
    }
}
