# SLAM programs

> **Phase 4 status — Earn-First 1B Classic SPL. `slam_staking` is the active program.**
>
> Grokan approved dropping the public presale completely in favor of a clean-slate **Earn-First 1B fixed-supply Classic SPL** model (San Jose Phase 3 off-chain beta → Phase 4 mainnet TGE).
>
> - **`slam_presale` is archived and frozen.** Source now lives in [`archived/slam_presale/`](./archived/slam_presale/). **Do not deploy it to mainnet** (or any other cluster). See [`archived/slam_presale/ARCHIVED.md`](./archived/slam_presale/ARCHIVED.md).
> - **`slam_governance` is archived and frozen.** Source now lives in [`archived/slam_governance/`](./archived/slam_governance/). Phase 4 adopts **Realms + VSR** for binding DAO governance rather than custom signaling-only Rust. See [`archived/slam_governance/ARCHIVED.md`](./archived/slam_governance/ARCHIVED.md).
> - **`slam_staking` is the active Phase 4 program.** It implements emission-capped utility staking and slashable City Special Reporter accuracy bonds on a Classic SPL mint (6 decimals, zero minting, `freeze_authority = None`).
> - **Phase 4 mainnet** will use a fresh **1B fixed-supply Classic SPL mint** (6 decimals, mint authority revoked at TGE, Squads v4 multisig + Streamflow locks/vesting, Merkle distributor for the 50M 180-day linear beta claim). This repository does not deploy that mint.

## Active workspace

| Program | Path | Role in this repo |
| --- | --- | --- |
| `slam_staking` | `programs/slam_staking` | **Active Phase 4 program.** Emission-capped utility staking and slashable reporter bonds. |
| `slam_presale` | `archived/slam_presale` | **Archived / frozen. Not an Anchor build or deploy target.** |
| `slam_governance` | `archived/slam_governance` | **Archived / frozen. Not an Anchor build or deploy target.** |

`Anchor.toml` and the Cargo workspace list only `slam_staking`. `archived/*` is excluded from the Cargo workspace.

## `slam_staking` model

- Classic SPL only (`anchor_spl::token`), 6 decimals, `freeze_authority = None`. The program never holds mint authority and never mints.
- Utility staking is liquid-only and separate from reporter bonds. Principal `unstake` is never blocked by pause or an empty reward vault.
- Rewards are paid from a strictly pre-funded `reward_vault`, capped at 50M SLAM lifetime emissions.
- Reporter bonds live in a dedicated `bond_vault`, remain slashable during the unbond cooldown, and can be burned or sent to the configured treasury.

## Build (active program only)

```bash
cargo check --workspace --locked
anchor build --no-idl
anchor test --skip-build
```

Host IDL generation (`anchor build` without `--no-idl`) is currently blocked on this Anchor 0.30.1 + modern `proc-macro2` combination. The committed client IDL lives at [`idl/slam_staking.json`](./idl/slam_staking.json). This repository change is for review only: do not deploy to devnet or mainnet.

Do not add `archived/slam_presale` or `archived/slam_governance` back to `Anchor.toml` or the Cargo workspace. Do not run the historical presale or governance initialize/deploy scripts.

## Historical notes

The previous presale-oriented README is retained as [`README.SLAM`](./README.SLAM) for history. It is superseded by this file. Treat any instruction there to deploy or initialize `slam_presale` as retired.
