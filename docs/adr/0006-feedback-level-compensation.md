---
status: accepted (built)
---

# Feedback is level-compensated on the whole output

Feedback sharpens the notches and raises resonant peaks between them; positive feedback also puts a peak at DC. Averaged over the phase the chain can turn, the output's power at mix 50% goes up by `1 / (1 - feedback)`. The phaser multiplies the whole output, dry and wet together, by `sqrt(1 - feedback)`, so turning feedback up changes the colour more than the loudness (`feedback_compensation_keeps_the_average_level` keeps it within 3 dB over a log-spaced sweep).

The compensation fades in with the mix: it's 1 at mix 0 and full from mix 50% up, so mix 0 stays bit-transparent.

## Considered Options

- **Compensating only the wet signal:** it would break the exact cancellation that makes the notches ([ADR 0003](0003-tpt-all-pass-chain-with-zero-delay-feedback.md)).
- **Normalising the peaks to 0 dB:** keeps the output from ever exceeding the input, but at high feedback everything between the peaks drops by 20 dB or more.
- **No compensation:** at 90% feedback the output would be about 10 dB louder, which makes the control hard to judge by ear.

## Consequences

- With high feedback the resonant peaks still stand up to about 10 dB above the input, and negative feedback is boosted slightly. That's the sound of a resonant phaser; Output is there to trim it.
