# Rovik integration crate layout

Date: 2026-12-23
Status: approved

## Intent

Rename the workspace, packages, and binaries from omnissh to Rovik. Give
each remote integration its own crate so SFTP, Docker, Kubernetes, and later
providers can land without growing the SSH crate. SSH remains the only
working integration.

## Goals

- Rename packages and binaries to `rovik-*` and `rovik`.
- Move the current SSH app crate to `rovik-ssh`.
- Give `rovik-core` shared transport-free code that current and future
  integration crates use.
- Keep dependency direction front ends -> integration crates -> core.

## Non-goals

- New SFTP, Docker, Kubernetes, or database behavior.
- A GUI beyond the existing placeholder.
- A separate orchestrator crate. The CLI wires SSH directly until a second
  integration needs shared dispatch.

## Approaches

Chosen: front ends depend on integration crates, each integration crate
depends on core, and each new integration becomes a new crate.

Rejected: keep `omnissh-app` as an orchestrator beside an SSH crate. With
one integration it would only forward calls and add an empty layer.

## Design

Workspace crates:

- `rovik-core`: shared errors plus the `Provider` contract and `Capability`
  list. No I/O, no protocol dependency.
- `rovik-ssh`: config, `known_hosts`, authentication, shell, and terminal
  I/O moved from the old app crate. Owns SSH-specific host-key errors.
- `rovik-cli`: binary `rovik`. Depends on `rovik-ssh`.
- `rovik-gui`: placeholder binary `rovik-gui`.

Future crates such as `rovik-sftp`, `rovik-docker`, and `rovik-kubernetes`
follow the `rovik-ssh` shape. `rovik-ssh` exposes `SshProvider` as its
`rovik_core::Provider` entry.

The workspace folder on disk keeps its current name.
