# Library Analysis Cancellation and Race Safety

## Issue overview
Library analysis is launched in the background without cancellation or generation tracking. If the user selects a new folder while analysis is running, stale results can be applied to the current library state.

## Plan (medium-level)
1. Introduce a versioned or token-based analysis session ID per folder selection.
2. Ensure analysis results are only applied if the session ID still matches the active library selection.
3. Add cancellation hooks (or soft-cancel checks) so long-running analysis can exit early when superseded.
4. Centralize folder selection state transitions so UI and analysis remain consistent.
5. Verify behavior by rapidly switching folders while analysis is in progress.
