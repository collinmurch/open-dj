# Player Store Lifecycle and Listener Cleanup

## Issue overview
Player store instances initialize immediately and register event listeners, but cleanup is not tied to component lifecycle. Remounts or HMR can leak listeners and duplicate events.

## Plan (medium-level)
1. Make initialization explicit and scoped (e.g., create store, then call init in the component lifecycle).
2. Ensure cleanup is always called on unmount or when replacing a store instance.
3. Guard against duplicate listeners by enforcing a single active subscription per store.
4. Provide clear APIs for start/stop to keep lifecycle ownership visible.
5. Validate by hot-reloading or remounting components and confirming listener counts stay stable.
