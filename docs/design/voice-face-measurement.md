# Measuring the voice face

Use the release build and the same Inter fonts as the panel. Run `wallview-ui bench <fonts>` on a quiet host first. Each scenario starts from the same seed twice. The second pass disables both eye light and halo in the benchmark alone. It includes the resulting change in damage. It preserves the bodies, labels, timing and audio input. The table reports thread CPU time including event processing. A desktop result cannot qualify the panel.

## Panel test plan

Use the project’s silent, reversible panel procedure under the panel lock. Do not install a test image. At a verified 600 MHz keep the on-panel wake word detector, echo cancellation, thinking sound and playback active. Inject the same input in each run, keep speaker output at zero, and record no speech. Test over dashboard and clock. Alternate the order of the two illumination passes to check for thermal drift.

1. Run the synthetic benchmark. Record p50, p99 and maximum thread CPU per scenario, especially entry, a changing chip, a tilted failure and a wide pair. Record the version and actual frequency. The no-glow pass isolates the combined cost of illumination and its larger damaged region.
2. Run the complete UI at 60 Hz with the compositor. Measure CPU per displayed frame with CLOCK_THREAD_CPUTIME_ID, including fades, underlay, label changes and partial paints. Record dirty pixels, callback misses, surface uploads, tap-to-close and first presented microphone chip. Check that the stable chip remains on both buffers. Exercise re-entry during exit, a long pause, filler, 20 seconds of thinking, a long answer, timer, error, refusal, mute and night.
3. Record combined UI and compositor CPU against elapsed wall time, plus changes in capture overrun and playback underrun counts. Compare time to the first audible sample against the baseline. Verify an interrupted run cannot leave a cue or stale microphone sign.

Require p99 UI CPU at most 6 ms and UI plus compositor at most 30% of one core over a run, equivalent to 5 ms average at 60 Hz. Require zero audio faults. If the gate fails, reduce light work first. Retain continuous motion, immediate cancellation and the independent recording indicator.
