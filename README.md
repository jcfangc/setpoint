# Setpoint

Setpoint is an experiment in a small typed desired-state runtime. The first
implementation follows the phases recorded in `diaries/`:

1. typed resource storage with revision/CAS and watch events;
2. single-owner, acyclic ownership plus non-lifecycle references;
3. persistent, retryable lifecycle finalization;
4. ownership-driven cascading deletion;
5. explicit reconciliation plans and a fake driver;
6. typed local and checked-out Git snapshots as desired-state sources.

The runtime is intentionally in memory. Container runtimes, networking,
arbitrary Kubernetes manifests, Helm/Kustomize compatibility, and Git fetch or
parsing are not part of this first slice.

Run the invariant-focused test suite with:

```sh
cargo test
```
