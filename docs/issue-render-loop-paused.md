# WebGL Render Loop Runs While Paused

## Issue overview
The waveform renderer continues to run whenever a track is loaded, even when playback is paused. This keeps GPU/CPU busy without visible benefit.

## Plan (medium-level)
1. Gate the render loop on meaningful state changes (play/pause, seek, resize, EQ changes).
2. Switch to event-driven redraws when paused; keep continuous rendering only when playback is active.
3. Add a small redraw throttle to avoid bursts during rapid UI changes.
4. Ensure the render loop resumes cleanly on play, seek, or resize events.
5. Verify performance improvements on low-power devices without regressions in visual responsiveness.
