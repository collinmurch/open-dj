# Crossfader Single Source of Truth

## Issue overview
Crossfader state is split between local component state and the sync store. The UI seeds from the store once but doesn’t reliably reflect subsequent store updates, risking divergence.

## Plan (medium-level)
1. Decide a single authoritative owner for crossfader state (store vs. component).
2. Make the UI a pure view of that source, avoiding local copies except for transient drag state if needed.
3. Ensure store updates propagate to UI and back without circular updates or drift.
4. Add a small, explicit synchronization policy for external updates (e.g., hardware control in the future).
5. Verify with controlled updates from both UI and backend.
