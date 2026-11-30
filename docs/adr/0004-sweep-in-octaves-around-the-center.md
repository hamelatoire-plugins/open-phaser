---
status: accepted (built)
---

# The LFO sweeps in octaves around the center

The stages' corner frequency is `center * 2^(depth * 3 * lfo)`: the LFO, from -1 to 1, moves it up and down by up to three octaves at 100% depth, so a sweep spends as long in each octave as the ear expects and the notches move evenly across a log-frequency display. The result is kept between 20 Hz and 45% of the sample rate, so the all-pass coefficient stays finite and the stages never sit on DC or Nyquist (`sweep_is_in_octaves_and_clamped`).

The Stereo control runs the right channel's LFO up to half a cycle ahead of the left's. At 180° one channel's notches go up while the other's go down, which is the widest a phaser gets without changing its sound in mono.

## Considered Options

- **A linear sweep in Hz:** the notches would rush through the low end and crawl through the top.
- **Separate minimum and maximum frequencies:** as flexible, but two knobs that can cross, and a depth control is what players reach for.

## Consequences

- At high centers and full depth the top of the sweep is clamped, so the notches pause there. The editor shades the sweep's range so this is visible.
- Shape (sine or triangle) changes how long the sweep lingers at its ends, not its range.
