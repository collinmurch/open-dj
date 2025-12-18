# Cue Output Deck Selection Drives Activation

## Issue overview
Cue output start/stop is hard-coded to deck B. If the user selects deck A for cue, playback/pause of deck B still controls cue output, which can silence cue unexpectedly. The selected deck should be the only authority for cue activation and lifecycle.

## Plan (medium-level)
1. Define a single source of truth for the active cue deck in the audio layer and ensure all cue start/stop decisions use that value.
2. Route cue activation to follow the selected deck's play/pause state rather than a fixed deck ID.
3. Update cue output start/stop logic to react to deck changes and playback state transitions in a consistent, centralized place.
4. Add lightweight state validation and logging so mismatches between selection and activation are visible during development.
5. Confirm the UI toggle and backend selection stay consistent when switching decks or loading tracks.
