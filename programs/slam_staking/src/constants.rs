//! Phase 4 SLAM staking constants.
//!
//! Classic SPL, 6 decimals, 1B fixed supply. Utility rewards are funded from a
//! pre-allocated 50M / 48-month pool. This program never mints.

/// SLAM mint decimals. `initialize` rejects any other mint.
pub const SLAM_DECIMALS: u8 = 6;

/// 10^SLAM_DECIMALS. 1 SLAM = 1_000_000 base units.
pub const SLAM_UNIT: u64 = 1_000_000;

/// 1B SLAM at 6 decimals. Used only as an overflow-analysis ceiling.
pub const MAX_SUPPLY_BASE_UNITS: u64 = 1_000_000_000 * SLAM_UNIT;

/// Hard ceiling for `lifetime_emission_cap`: 50M SLAM at 6 decimals.
pub const MAX_LIFETIME_EMISSION_CAP: u64 = 50_000_000 * SLAM_UNIT;

/// 100% in basis points.
pub const BPS_DENOMINATOR: u64 = 10_000;

/// Maximum configurable slash, in bps. `max_slash_bps` must be in `1..=MAX_SLASH_BPS`.
pub const MAX_SLASH_BPS: u16 = 10_000;

/// Synthetix-style reward accumulator scale.
///
/// Overflow bound (checked `u128` math):
/// - lifetime rewards `R <= 50_000_000 * 10^6 = 5 * 10^13`
/// - a staker's earned intermediate is `<= R * PRECISION`
/// - `5 * 10^13 * 10^18 = 5 * 10^31`, which fits in `u128` (`~3.4 * 10^38`)
///
/// `1e18` keeps `reward_rate * PRECISION / total_staked` from truncating to
/// zero when `total_staked` approaches the 1B supply (`10^15` base units).
pub const PRECISION: u128 = 1_000_000_000_000_000_000;

/// Unbond cooldown bounds. Floor of 1 second lets tests use a short window.
/// Production deployments should pass [`DEFAULT_UNBOND_COOLDOWN_SECS`].
pub const MIN_UNBOND_COOLDOWN_SECS: i64 = 1;
pub const MAX_UNBOND_COOLDOWN_SECS: i64 = 90 * 24 * 60 * 60;
/// Documented production default: 14 days. Not applied automatically.
pub const DEFAULT_UNBOND_COOLDOWN_SECS: i64 = 14 * 24 * 60 * 60;

/// Reward-period bounds for `fund_rewards`.
pub const MIN_REWARD_DURATION_SECS: u64 = 1;
/// 48 months, matching the 50M emission schedule (30-day months).
pub const MAX_REWARD_DURATION_SECS: u64 = 48 * 30 * 24 * 60 * 60;

pub const CONFIG_SEED: &[u8] = b"config";
pub const VAULT_AUTHORITY_SEED: &[u8] = b"vault-authority";
pub const STAKE_VAULT_SEED: &[u8] = b"stake-vault";
pub const REWARD_VAULT_SEED: &[u8] = b"reward-vault";
pub const BOND_VAULT_SEED: &[u8] = b"bond-vault";
pub const STAKE_SEED: &[u8] = b"stake";
pub const BOND_SEED: &[u8] = b"bond";
pub const SLASH_SEED: &[u8] = b"slash";
