# Ruchy 5.0 Contract Migration Ledger

Per Rule 3 (no silent claim weakening), every pre-diet Ruchy 4.x contract moved out of
`contracts/` is explicitly accounted for below as `ported` (replaced by a Ruchy 5.0 contract/test)
or `superseded` (archived to `contracts/archive/` because the 4.x component was removed in the 5.0 diet).

| Contract | Disposition | Replacement / Notes |
|---|---|---|
| `checkpoint-v1.yaml` | `superseded` | Pre-diet Ruchy 4.x contract archived in `contracts/archive/` |
| `clean-room-v1.yaml` | `ported` | Superseded by `.github/workflows/ci.yml` + `scripts/check-paiml-versions.sh` + `ruchy bake --verify` |
| `dispatch-v1.yaml` | `ported` | Superseded by `contracts/ruchy-5-soundness-v1.yaml` + `tests/m1..m4_*` + `tests/cli.rs` |
| `dogfood-gates-v1.yaml` | `ported` | Superseded by `.github/workflows/ci.yml` + `scripts/check-paiml-versions.sh` + `ruchy bake --verify` |
| `dogfood-receipt-v1.yaml` | `ported` | Superseded by `.github/workflows/ci.yml` + `scripts/check-paiml-versions.sh` + `ruchy bake --verify` |
| `eval-dispatch-v1.yaml` | `ported` | Superseded by `contracts/ruchy-5-soundness-v1.yaml` + `tests/m1..m4_*` + `tests/cli.rs` |
| `examples-parse-v1.yaml` | `ported` | Superseded by `contracts/ruchy-5-soundness-v1.yaml` + `tests/m1..m4_*` + `tests/cli.rs` |
| `feature-matrix-v1.yaml` | `ported` | Superseded by `contracts/ruchy-5-soundness-v1.yaml` + `tests/m1..m4_*` + `tests/cli.rs` |
| `release-hygiene-v1.yaml` | `ported` | Superseded by `.github/workflows/ci.yml` + `scripts/check-paiml-versions.sh` + `ruchy bake --verify` |
| `release-policy-v1.yaml` | `ported` | Superseded by `.github/workflows/ci.yml` + `scripts/check-paiml-versions.sh` + `ruchy bake --verify` |
| `release-workflow-v1.yaml` | `ported` | Superseded by `.github/workflows/ci.yml` + `scripts/check-paiml-versions.sh` + `ruchy bake --verify` |
| `rhl-fleet-disk-free-of-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-disk-free-of-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-disk-usage-of-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-disk-usage-of-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-gb-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-gb-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-host-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-host-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-hour-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-hour-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-pin-status-of-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-pin-status-of-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-runner-load-of-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-runner-load-of-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-runner-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-fleet-runner-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-pre-registration-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-tickets-file-ticket-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-tickets-file-ticket-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-tickets-label-ticket-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-tickets-label-ticket-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-tickets-repo-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-tickets-repo-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-tickets-ticket-count-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-tickets-ticket-label-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-tickets-ticket-label-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-tickets-ticket-title-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-tickets-ticket-title-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-tickets-tickets-filed-in-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-tickets-tickets-filed-in-v2.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `rhl-vocabulary-shape-v1.yaml` | `superseded` | Ruchy 4.x fleet/ticket harness removed in 5.0 diet; archived in `contracts/archive/` |
| `roadmap-sot-v1.yaml` | `superseded` | Pre-diet Ruchy 4.x contract archived in `contracts/archive/` |
| `sec-1-advisory-expiry-v1.yaml` | `superseded` | Pre-diet Ruchy 4.x contract archived in `contracts/archive/` |
| `test-feature-gates-v1.yaml` | `superseded` | Pre-diet Ruchy 4.x contract archived in `contracts/archive/` |
| `transpile-dispatch-v1.yaml` | `ported` | Superseded by `contracts/ruchy-5-soundness-v1.yaml` + `tests/m1..m4_*` + `tests/cli.rs` |
