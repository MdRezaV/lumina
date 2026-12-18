# Connection continuity

A Setup runs one core with its own local listeners. On the canvas, an Input Endpoint leads to a Router or an outbound path. A Router picks the default path, a named branch, a direct rule, or a block rule. A Profile contributes configurations through a membership wire. It does not carry traffic itself. A Group chooses a member, and a **Chain** wire makes that hop the dialer for the next hop.

## Group behavior

- **Automatic recovery** keeps the current member while its path works. The sing-box supervisor switches new traffic to a healthy member after repeated failures. It requires a successful standby probe in the current recovery round. It does not switch back when the old member recovers.
- **Fixed server** leaves the choice to the user. Saved preferences are separate from the current selection in each running Setup.
- **Diagnostics and benchmark** are opt-in measurements. Speed runs use temporary core processes and never repoint the live listener. Measurements no longer prune the runtime pool, promote a winner, or reset a manual preference. Subscription schedules belong to Profiles. Existing Group subscription refresh schedules continue to work. Legacy policy fields remain readable for existing installations and backups. Legacy automatic speed and latency ranking schedules no longer select a live route.

In sing-box, Lumina replaces reachable automatic URLTest groups with live selectors at startup. It adds one authenticated loopback-only probe listener per core. Probe traffic is routed to its explicit outbound before user routing rules, and unmatched requests on the private listener are rejected. Candidate checks traverse their compiled upstream detours. For a fixed downstream chain, probe-only copies of the downstream hops route through each candidate, so the test can reach the exit without changing the live selector. Changes to a monitored upstream selector invalidate dependent health observations.

Active checks and discovery have separate process-wide concurrency limits. The supervisor keeps a small set of backups fresh, explores the rest in bounded batches, and backs off on repeated failures. It ranks healthy choices using recent loss, smoothed latency, and jitter. Sustained upload with zero download can wake the check early. After an active probe fails, historical successes can put up to two standbys at the front of the next probe queue, even after an idle interval. Only a successful probe in the current round qualifies a standby to take over. Routine failover uses the core's existing selector and never changes the local SOCKS or HTTP address. The Home view reads the actual sing-box selection. Recovery decisions are recorded in Logs.

## Applying changes

Choosing a profile, a server or Auto on Home or Proxies switches the default setup away from its group. A rejected selection leaves the saved preference in place. For a manual change within a running sing-box profile, Lumina updates the live selector and its rollback snapshot together. An explicit return to Auto can then restore the automatic route.

Editing a local endpoint takes effect on **Apply changes**. Proxy ports and controller ports must be distinct across setups. A live listener or TUN change may need a core restart. If a settings change fails partway through several setups, Lumina tries to restore the previous configuration for those already changed.

Canvas edits save automatically. Incomplete wiring is stored as a separate draft and survives reopening the editor. The applied graph and running processes stay in place until the wiring validates. The compiler checks wired Setup paths before saving, and the installed core validates proposed runtime configurations before Lumina stops a live process. Identical runtime configurations keep the existing process. If a replacement fails to start or bind, Lumina attempts to restore the previous configuration and its compatible live choices. Unexpected core exits trigger a restart with last-known-good configuration and backoff. A deliberate disconnect clears that restart state.

Subscription refreshes retain stable member identities and preferences. Reordering a subscription or changing its metadata alone does not reload the core. Changes to actual membership or connection settings can require a core replacement. Xray balancers explicitly fall back to a blocking outbound, and legacy Extra Security balancing probes full paths that include the configured exit hop.

## Reproduce the measurements

Run the suite with local core binaries and no external probe service:

```bash
LUMINA_TEST_PATTCORE=/path/to/pattcore LUMINA_TEST_SING_BOX=/path/to/sing-box LUMINA_TEST_XRAY=/path/to/xray \
  cargo test --workspace --locked -- --nocapture
```

The sing-box fixture starts real HTTP proxy listeners on loopback. It compares native URLTest with a 60-second interval against the managed selector while a proxy keeps accepting TCP connections but stops answering HTTP. Requests time out after 300 ms and retry after 100 ms. Another standby returns HTTP 503 and must never win. A separate two-hop fixture only works when the entry routes through the fixed exit. Xray's test validates the generated Extra Security configuration with the installed binary.

| Scenario | Observed result |
| --- | --- |
| Native URLTest baseline, silent single-hop failure | No recovery within 7.25 s. 18 failed requests. |
| Managed sing-box, same failure | Recovery in about 4.44 s. 11 failed requests. The core PID and local listener stayed the same. |
| Managed sing-box, failed entry with a fixed second hop | Recovery in about 4.84 s. The core PID and local listener stayed the same. |
| Managed sing-box, two Groups fail together | Both recovered in about 4.84 s. The unrelated route kept serving requests. |

The figures above are individual loopback observations with sing-box 1.14.7. They are neither latency guarantees nor estimates for production networks. The suite also checks a 2,000-member compiled pool, expiry and failure scoring, malformed configuration preflight, bind failure rollback, no failback after recovery, and restarting an exited core.

A separate 100 ms process sample of the same single-hop fixture recorded median sing-box RSS of 59.11 MiB with native URLTest and 59.85 MiB with the supervisor. The native core used 0.020 CPU seconds over 7.22 seconds. The supervised core used 0.030 CPU seconds over 8.26 seconds. These samples cover the core process only and exclude the Rust supervisor.

## Current limits

- Existing streams can remain on a working old outbound. A stream already broken on a failed proxy must reconnect. Selector switching cannot replay requests or migrate a TCP, TLS, QUIC, or UDP session.
- Full replacements still rebind listeners. Rollback and preflight constrain the interruption, but graph and subscription deployments are not atomic across multiple Setups or across daemon restarts. The last-known-good runtime configuration is held in memory.
- The checks verify TCP and HTTP connectivity to the configured probe destination. They do not measure UDP loss, per-destination health, or actual throughput. Health history resets on daemon restart. A warm standby has recent verification, not a universally reusable transport session.
- A dynamic downstream Group can make a broader path unhealthy even when an upstream candidate passes its position-specific probe. The supervisor does not enumerate combinations of dynamic hops. Fixed downstream clones do not cover WireGuard endpoints. Xray and PattCore retain native observatory or fixed-hop behavior where live selectors are unavailable.
- The loopback suite does not establish sustained CPU, RAM, or bandwidth usage, a recovery success rate across unstable networks, or behavior for every simultaneous failure, real subscription server, TUN, UDP, or vendor transport. The 2,000-member check verifies the generated pool and listener count, not soak performance.
