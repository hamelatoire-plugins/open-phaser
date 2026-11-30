---
status: accepted (built)
---

# A synced LFO follows the song position

`src/lfo.rs` comes from Open Chorus, which took it from Open Auto Filter. When the rate is synced and the host is playing, each block sets the LFO's phase from the host's position in beats divided by the cycle's length in beats, so the phaser sweeps the same way at the same place in the song on every playback, and survives tempo changes and loops. Free-running (in Hz, or synced with the transport stopped) the phase just advances. Both channels take their phase from this one LFO, the right one adding the Stereo offset, so they stay in step.

## Considered Options

- **Only setting the rate from the tempo:** simple, but the sweep's position would depend on where playback started.
- **Restarting the LFO when the transport starts:** the chorus's LFO supports it, but with the phase locked to the song position it only matters for free rates, where a fixed starting point isn't musically meaningful. The phaser passes `retrigger: false`.

## Consequences

- Without a host tempo (the standalone), a synced LFO runs at 120 BPM.
- Synced cycles go from 8 bars to a thirty-second-note triplet, so slow, bar-long sweeps and fast rhythmic ones both lock to the beat.
