# Beat Lines Render Cost Scales with Track Length

## Issue overview
Beat lines are recomputed every frame by iterating across the entire track duration. For long tracks, this grows linearly and can dominate render time.

## Plan (medium-level)
1. Precompute beat positions once per track and store them in a compact structure.
2. Use a sliding window based on viewport/time range to render only visible beats.
3. Cache visible beat indices and only update when the playhead crosses a boundary or zoom changes.
4. Consider GPU-friendly approaches (instancing or buffer updates) for consistent frame time.
5. Profile with long tracks to confirm stable frame times at target refresh rates.
