# ARCHIVED / FROZEN: `slam_presale`

**Status:** retired. Do not build, deploy, upgrade, or initialize this program on any cluster. **Never deploy `slam_presale` to mainnet.**

## Why this program is retired

Grokan approved dropping the public presale completely. SLAM is moving to a clean-slate **Earn-First 1B fixed-supply Classic SPL** model:

1. **Phase 3** — San Jose off-chain beta
2. **Phase 4** — mainnet TGE with a fresh mint (this archived program is not part of that launch)

The public sale, round pricing, escrow/refund flow, and on-chain presale vesting in this crate are historical. They are not the Phase 4 distribution path.

## What replaced it (Phase 4, not this repo’s current programs)

Phase 4 mainnet will use:

- A **fresh 1B fixed-supply Classic SPL mint** (6 decimals)
- **Mint authority revoked at TGE**
- **Squads v4** multisig for treasury / upgrade authority
- **Streamflow** locks and vesting
- A **Merkle distributor** for the 50M 180-day linear beta claim

None of that is implemented by `slam_presale`. Do not revive this program to stand in for those pieces.

## Freeze rules

- Source lives here for history only: `archived/slam_presale/`
- The crate is **excluded** from the active Cargo workspace and from `Anchor.toml` program lists
- Active tests and deploy scripts no longer target this program
- Historical helpers under `scripts/` and `tests/` in this folder are frozen with the program; they are not part of the active Anchor test/deploy path
- Last known program id (devnet/localnet, historical): `Fnv8zccRsC7r4FCbjj9pHxHQkd1ZQQA7odHaqDxV7Lau`

## Remaining programs in this repo

`slam_staking` and `slam_governance` stay under `programs/` for **devnet / Phase 3 reference only**, pending Phase 4 redesign:

- Staking: emission-capped staking + slashable reporter accuracy bonds
- Governance: binding governance via Realms/VSR or Squads + timelock

Those remaining programs are also not a mainnet launch vehicle in their current form.
