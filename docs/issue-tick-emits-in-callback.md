# UI Tick Events Emitted in Audio Callback

## Issue overview
The audio callback emits UI tick events at a high frequency. Emitting UI events from the real-time thread can block on IPC internals and create backpressure, risking audio glitches and UI lag.

## Plan (medium-level)
1. Move event emission off the audio callback into a non-real-time task or scheduler.
2. Create a lightweight, lock-free timing signal from the callback (e.g., atomic time or frame counters).
3. Add a dedicated UI update loop that reads the signal at a fixed cadence and emits events.
4. Rate-limit and coalesce updates to avoid redundant UI traffic under heavy load.
5. Validate that timing accuracy remains acceptable for waveform and transport UI.
