# IPC Boundary and Ownership

## Issue overview
Tauri IPC calls are initiated from both UI components and stores. This blurs architectural boundaries, complicates testing, and makes it harder to reason about data flow.

## Plan (medium-level)
1. Define a clear IPC boundary (e.g., stores/services own all `invoke` calls).
2. Refactor UI components to call store actions or service functions instead of invoking directly.
3. Consolidate error handling and logging in the IPC layer for consistent behavior.
4. Add lightweight interfaces for IPC commands to keep component code declarative.
5. Validate that UI behavior stays the same while reducing cross-layer coupling.
