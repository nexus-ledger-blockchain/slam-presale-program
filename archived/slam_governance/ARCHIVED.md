# ARCHIVED / FROZEN: `slam_governance`

**Status:** retired. Do not build, deploy, upgrade, or initialize this program on any cluster.

## Why this program is retired

Phase 4 adopts **Realms + VSR** for binding DAO governance rather than custom signaling-only Rust.

`slam_governance` was a stake-weighted signaling program: proposals, yes/no votes, and an admin-finalized outcome. Votes did not execute treasury actions, parameter changes, or program upgrades. That design is not the Phase 4 governance path.

## What replaced it (Phase 4, not this crate)

Binding governance for SLAM is intended to run through:

- **Realms** as the DAO framework
- **VSR** (Vote Stake Registry) for locked-token voting power
- Squads v4 / DAO authority where operational control is required

None of that is implemented by `slam_governance`. Do not revive this program to stand in for Realms or VSR.

## Freeze rules

- Source lives here for history only: `archived/slam_governance/`
- Governance-only scripts are frozen under `archived/slam_governance/scripts/`
- The crate is **excluded** from the active Cargo workspace and from `Anchor.toml` program lists
- Active tests no longer target this program
- Last known program id (devnet/localnet, historical): `2vM3ByRmDVDV95mWr1PwX3AKyJtT7Cx5WrQWswn87CkV`

## Remaining program in this repo

`slam_staking` under `programs/slam_staking` is the sole active Anchor program. It implements Phase 4 emission-capped utility staking and slashable City Special Reporter accuracy bonds.
