# ADR-0004: ProMotion-Safe Time-Based DSP & Beat-Delayed Second Hand

- **Status:** Accepted
- **Date:** 2026-12-28

## Context

Users run displays from 60 Hz to 120 Hz ProMotion and 144+ Hz monitors. Per-frame decay multipliers run twice as fast at 120 Hz (which made early phosphor trails disappear in ~80 ms on MacBook Pro displays). Additionally, analog clock `#47` needed a second hand that steps rhythmically with the beat while still telling accurate seconds.

## Decision

1. **Time-based ballistics & fixed-rate accumulators:** All smoothing uses `1 - exp(-rate * dt)` (with `dt <= 0.05s`). Scrolling lanes (`#31b`, `#32`, `#33`, `#44`, `#51`) and `CRT + Phosphor` decay (`30 Hz`) step via fixed-interval `dt` accumulators and consume fractional sub-column offsets (`scroll_*_frac ∈ [0, 1)`) for silky 60/120 fps sub-pixel gliding rather than discrete column stepping.
2. **Tempo-locked rhythm & beat-phase tracker (`tempo.rs`):** Instead of firing on every drum or bass transient, `TempoTracker` samples linear spectral flux at `100 Hz` (`4.0 s` ring buffer), estimates dominant BPM (`68–176 BPM`) via `1× + 0.55×2×` periodic comb autocorrelation with Ellis's log-Gaussian tempo prior and parabolic sub-sample refinement, computes global beat phase via a recency-weighted circular phasor sum, and runs a phase-locked beat clock. Off-beat hi-hats, fills, and syncopated bass hits are ignored; silence and beatless drones unlock cleanly without phantom beats.
3. **Auto-leveled dynamic VU & parallax contrast (`#31b`, `#32`, `#33`, `#44`, `#51`):** Live scrolling VU uses true time-domain stereo PCM RMS (`21 ms` window) and linear 3-band FFT energies with slow AGC peak + partial-floor dynamic range expansion, preventing bars from pegging at the top on brickwall-limited pop/dance tracks. Higher parallax lanes still advance faster — Treble at `45 Hz` (`4×`), Mid at `22.5 Hz` (`2×`), Bass at `11.25 Hz` (`1×`).
4. **Smooth sub-row oscilloscope (`#04`):** Live waveform extraction applies a zero-phase ~`420 Hz` low-pass filter, locks to the steepest rising zero-crossing, auto-levels amplitude, smooths temporally across frames (`20 /s`), and stamps sub-row anti-aliased squircles across adjacent rows with `28 /s` decay.
5. **Beat-delayed real-time second hand (`#47`):** Track monotonic sub-second wall-clock time (`beat_sec_target: f64`). On every locked beat, advance `beat_sec_target = now_epoch_secs` and snap crisply (`28 /s`) toward it — so the second hand ticks on **every single beat** (even at 120–160+ BPM) while staying within `0–1` beat of true clock seconds. When no beats arrive for `>= 1.5 s` (silence/ambient), tick cleanly once per whole integer second.

## Consequences

- Visual motion, scroll speeds, and phosphor trails look identical across 60 Hz, 120 Hz, and 144 Hz monitors.
- `#47` ticks rhythmically on beats while staying within `0–1` beat of real clock time and rolling smoothly across `59 → 0`.
