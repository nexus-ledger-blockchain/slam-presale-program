# SLAM programs

> **Phase 1 status — public presale dropped; `slam_presale` is archived/frozen.**
>
> Grokan approved dropping the public presale completely in favor of a clean-slate **Earn-First 1B fixed-supply Classic SPL** model (San Jose Phase 3 off-chain beta → Phase 4 mainnet TGE).
>
> - **`slam_presale` is archived and frozen.** Source now lives in [`archived/slam_presale/`](./archived/slam_presale/). **Do not deploy it to mainnet** (or any other cluster). See [`archived/slam_presale/ARCHIVED.md`](./archived/slam_presale/ARCHIVED.md).
> - **Phase 4 mainnet** will use a fresh **1B fixed-supply Classic SPL mint** (6 decimals, mint authority revoked at TGE, Squads v4 multisig + Streamflow locks/vesting, Merkle distributor for the 50M 180-day linear beta claim). That mint and those launch mechanics are **not** this archived presale program.
> - **`slam_staking` and `slam_governance` remain in this repo** for **devnet / Phase 3 reference**, pending Phase 4 redesign: emission-capped staking + slashable reporter accuracy bonds; binding governance via Realms/VSR or Squads + timelock.

## Active workspace

| Program | Path | Role in this repo |
| --- | --- | --- |
| `slam_staking` | `programs/slam_staking` | Devnet / Phase 3 reference. Pending Phase 4 redesign. |
| `slam_governance` | `programs/slam_governance` | Devnet / Phase 3 reference. Pending Phase 4 redesign. |
| `slam_presale` | `archived/slam_presale` | **Archived / frozen. Not an Anchor build or deploy target.** |

`Anchor.toml` and the Cargo workspace list only `slam_staking` and `slam_governance`.

## Build (active programs only)

```bash
anchor build
```

Do not add `archived/slam_presale` back to `Anchor.toml` or the Cargo workspace. Do not run the historical presale initialize/deploy scripts.

## Historical notes

The previous presale-oriented README is retained as [`README.SLAM`](./README.SLAM) for history. It is superseded by this file. Treat any instruction there to deploy or initialize `slam_presale` as retired.
