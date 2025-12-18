# Cue Routing Work in the Hot Loop

## Issue overview
Per-sample cue routing takes locks and pushes into a shared buffer on every sample. This adds heavy, unpredictable work inside the hottest loop and increases the chance of glitching under load.

## Plan (medium-level)
1. Move cue routing decisions out of the per-sample loop into a coarser, frame-level or buffer-level decision.
2. Use a lock-free ring buffer or a single-producer single-consumer queue for cue samples to avoid mutexes.
3. Implement a lightweight fast-path that writes only when cue is active and pre-validated.
4. Batch or interleave samples at the buffer boundary to reduce overhead per sample.
5. Measure callback CPU time before/after to ensure sustained real-time safety.
