# Library Scan I/O Efficiency

## Issue overview
Library scanning performs per-file path joins and awaits sequentially. For large folders, this can cause unnecessary latency during initial load.

## Plan (medium-level)
1. Reduce per-file async overhead by batching or deriving paths synchronously where possible.
2. Use a single pass to collect file paths and metadata before any expensive work begins.
3. Consider parallelizing non-I/O-bound transformations once file entries are known.
4. Keep scanning logic simple and predictable to avoid UI stalls.
5. Benchmark large directories to confirm improved responsiveness.
