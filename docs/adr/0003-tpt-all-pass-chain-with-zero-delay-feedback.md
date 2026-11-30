---
status: accepted (built)
---

# The stages are TPT all-passes with zero-delay feedback

Each channel runs a chain of first-order all-pass filters, all at the same corner frequency. Each stage is a topology-preserving (TPT) one-pole filter: the low-pass `lp` it computes gives the all-pass `2 lp - x`, with the coefficient `g = tan(pi f / fs)` set every sample from the LFO. TPT filters keep their state meaningful while the frequency moves, so a fast sweep doesn't click or zip, and the response is the analog all-pass mapped through the bilinear transform.

Every stage's output is `a * input + b * state`, so the whole chain's is `gain * input + offset`. Feedback adds the chain's output to its input in the same sample, and `src/phaser.rs` solves that loop directly instead of delaying the feedback by a sample. The phaser's response is then exactly `A^N / (1 - feedback * A^N)` for one stage's all-pass `A`, which is what the editor draws (`response`, checked against the processing by `response_matches_the_processing`).

The wet signal is scaled by `1 + feedback`. At mix 50% that makes the dry and wet cancel exactly wherever the chain turns the phase by an odd multiple of 180°, whatever the feedback, so the notches stay complete and stay where `notch_frequencies` says (`notches_are_where_the_formula_puts_them`).

The stage count is even, 2 to 12: each pair of stages makes one notch, so 12 stages give 6 notches.

## Considered Options

- **Direct-form all-passes:** cheaper per stage, but recomputing the coefficients every sample while sweeping disturbs their state more.
- **Feedback through a one-sample delay:** the usual shortcut. It moves the notches and peaks with the sample rate and makes the drawn response an approximation.
- **Stages spread over different frequencies:** some analog phasers do it. Spacing them evenly would need a second control and loses the closed-form notch positions the editor marks.
- **Odd stage counts:** they leave a half-turned phase at the top of the spectrum and a notch count that's hard to explain.

## Consequences

- No latency: nothing looks ahead and the dry signal is never delayed. Mix 0 is the input bit for bit (`mix_zero_is_bit_transparent`).
- Feedback is capped at ±90%: `1 - feedback * gain` never reaches 0, and the resonant peaks stay below about +20 dB before compensation ([ADR 0006](0006-feedback-level-compensation.md)).
- Changing the stage count crossfades over 20 ms between two copies of the chain, the new one starting from the old one's state, instead of clicking (`changing_the_stage_count_crossfades_instead_of_clicking`).
