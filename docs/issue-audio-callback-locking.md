# Audio Callback Lock Contention

## Issue overview
The audio callback acquires multiple mutex locks in the hot path (EQ, trim, seek, timing state). Any contention or lock poisoning can block the real-time thread, causing audible dropouts or unstable playback.

## Plan (medium-level)
1. Audit all shared state used in the callback and classify it as: real-time safe, read-mostly, or control-plane only.
2. Replace blocking locks in the callback with lock-free or single-writer patterns (atomics or double-buffered snapshots).
3. Move heavy or mutable state updates to the control thread, and only expose precomputed, read-only values to the callback.
4. Introduce a clear handoff boundary (e.g., frame-aligned state snapshot) to decouple UI/control changes from the audio thread.
5. Add stress testing with simulated contention to confirm the callback remains non-blocking under load.
