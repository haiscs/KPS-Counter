# KPS Counter — performance

What KPS Counter costs while it runs, how that was measured and which tests guard it. See also
[ARCHITECTURE.md](ARCHITECTURE.md) and [TESTING.md](TESTING.md).

## Cost per press

| Step | Cost | Where |
|---|---|---|
| Raw Input event → filter | O(1) table lookup; unconfigured keys are dropped there | capture thread |
| Register in the engine | O(1) amortized: push to the window, update per-entry and per-tab counters, check the record | capture thread |
| Read statistics for a frame | O(entries); per-tab values in O(1) (no scan of the window) | interface thread |
| Paint a frame | ~0.2 ms (bitmap copies of pre-rendered digits), at most one frame per 10 ms | interface thread |
| Save (when it happens) | one atomic write, ~4 ms on an SSD (mostly `sync_all`) | save thread |

The window's capacity (4096 presses within one second) is reserved up front, so the hot path
doesn't allocate.

## CPU and memory

Measured during development with the release `.exe` on a laptop with an i3-1215U and Windows 11,
with the focus on another window. CPU measured with `QueryProcessCycleTime` and expressed as a
percentage of **one** core:

| Scenario | Keyboard-only profile | Keyboard + mouse profile | Private RAM |
|---|---|---|---|
| Idle | 0 % | 0 % | 3.5 MB |
| 20 KPS | 1.1 % | 1.2 % | 3.5 MB |
| 60 KPS | 3.6 % | 3.6 % | 3.5 MB |
| 1000 KPS (stress) | 18.4 % | 18.5 % | 3.5 MB |
| Mouse moving, 1000 movements/s | 0.3 % | **3.7 %** | 3.5 MB |

- Every press accepted by the system was counted under every load (10,001 of 10,001).
- With *KPS precision* on, the 1000 Hz calculation adds ≈ 1 % while visible and ≈ 0.04 % while
  hidden.
- In long sessions, memory, handles and GDI/USER objects stay constant.
- Most of the cost at high rates is repainting; the counting itself is a few hundred nanoseconds
  per press (see the regression tests below).
- The mouse is only registered with Raw Input while the profile has a mouse entry: Raw Input
  can't ask for buttons only, so with the mouse registered every movement wakes the capture
  thread. Without mouse entries the cost is 0.

## Disk writes

With the default autosave, a profile is written when something changes, every 30 s if there were
presses, and when it closes. With *Autosave › After every press*, each press asks for a write,
and the save thread writes as fast as the disk allows, grouping the rest.

Measured on the same laptop (NVMe SSD), with a profile of 8 entries (~2.5 KB):

| Measurement | Result |
|---|---|
| One complete atomic write (temp + `sync_all` + backup + rename) | median 3.9 ms, p90 4.8 ms, p99 5.9 ms |
| 20 KPS for 5 s, autosave after every press | 100 presses → 100 writes (each press written) |
| 100 KPS for 2 s | 200 presses → 200 writes (each press written) |
| 500 KPS for 2 s | 1000 presses → 427 writes (the rest grouped) |
| 1000 KPS for 2 s | 2000 presses → 391 writes |
| 2000 KPS for 2 s | 4000 presses → 415 writes |
| Pending requests in the save queue, any rate | at most 2 |

So on this disk every press gets its own write up to roughly 200 presses per second; above that
the number of writes stays at what the disk can do (~200 per second), every write holds the
complete totals, no press is lost and memory stays flat however long the burst lasts.

To repeat the measurement on another machine:

```powershell
cargo test -p kps-core --release --test performance -- --ignored --nocapture
```

## Regression tests

`kps-core/tests/performance.rs` runs in release mode (CI does it on every push). The limits are
tens of times above what a normal machine needs, so they only fail if something becomes much
slower, for example if a query goes back to scanning the window:

| Test | Limit |
|---|---|
| `registering_a_million_presses_is_fast` | 10⁶ presses at 2000 KPS over two tabs in under 1 s |
| `tab_queries_do_not_depend_on_the_window_size` | 100,000 per-tab queries with 200,000 presses of another tab in the window, in under 250 ms |
| `session_stats_per_press_cost_stays_small` | 200,000 presses through the session statistics, including the state for per-press autosave, in under 1 s |

On the development laptop these take about 60 ms together.

## Load generator

`examples/stress_input.rs` produces a steady stream of presses or mouse movements for the CPU
measurements above:

```powershell
cargo run --release --example stress_input -- <events/s> <seconds> [mouse]
```
