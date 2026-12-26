use anchor_lang::prelude::*;

use crate::constants::*;
use crate::errors::StakingError;

pub fn checked_add_u64(a: u64, b: u64) -> Result<u64> {
    a.checked_add(b).ok_or(StakingError::MathOverflow.into())
}

pub fn checked_sub_u64(a: u64, b: u64) -> Result<u64> {
    a.checked_sub(b).ok_or(StakingError::MathUnderflow.into())
}

pub fn checked_add_u128(a: u128, b: u128) -> Result<u128> {
    a.checked_add(b).ok_or(StakingError::MathOverflow.into())
}

pub fn checked_sub_u128(a: u128, b: u128) -> Result<u128> {
    a.checked_sub(b).ok_or(StakingError::MathUnderflow.into())
}

pub fn u64_from_u128(v: u128) -> Result<u64> {
    u64::try_from(v).map_err(|_| StakingError::MathOverflow.into())
}

pub fn elapsed_secs(later: i64, earlier: i64) -> Result<u64> {
    if later <= earlier {
        return Ok(0);
    }
    let delta = later
        .checked_sub(earlier)
        .ok_or(StakingError::MathOverflow)?;
    u64::try_from(delta).map_err(|_| StakingError::MathOverflow.into())
}

pub fn last_time_reward_applicable(now: i64, period_finish: i64) -> i64 {
    if now < period_finish {
        now
    } else {
        period_finish
    }
}

/// `reward_per_token_stored + elapsed * reward_rate * PRECISION / total_staked`.
/// Returns the stored value unchanged when nothing is staked.
pub fn reward_per_token(
    stored: u128,
    last_update_time: i64,
    period_finish: i64,
    reward_rate: u64,
    total_staked: u64,
    now: i64,
) -> Result<u128> {
    if total_staked == 0 {
        return Ok(stored);
    }
    let applicable = last_time_reward_applicable(now, period_finish);
    let elapsed = elapsed_secs(applicable, last_update_time)?;
    if elapsed == 0 || reward_rate == 0 {
        return Ok(stored);
    }
    let increment = (elapsed as u128)
        .checked_mul(reward_rate as u128)
        .ok_or(StakingError::MathOverflow)?
        .checked_mul(PRECISION)
        .ok_or(StakingError::MathOverflow)?
        .checked_div(total_staked as u128)
        .ok_or(StakingError::MathOverflow)?;
    checked_add_u128(stored, increment)
}

/// Rewards accrued since the last snapshot, plus already-owed rewards.
pub fn earned(
    amount: u64,
    reward_per_token_now: u128,
    user_reward_per_token_paid: u128,
    rewards_owed: u64,
) -> Result<u64> {
    let delta = checked_sub_u128(reward_per_token_now, user_reward_per_token_paid)?;
    let accrued = (amount as u128)
        .checked_mul(delta)
        .ok_or(StakingError::MathOverflow)?
        .checked_div(PRECISION)
        .ok_or(StakingError::MathOverflow)?;
    checked_add_u64(rewards_owed, u64_from_u128(accrued)?)
}

/// Tokens that must still be funded to cover `duration` seconds at `reward_rate`.
pub fn scheduled_rewards(reward_rate: u64, duration_secs: u64) -> Result<u64> {
    reward_rate
        .checked_mul(duration_secs)
        .ok_or(StakingError::MathOverflow.into())
}

/// Synthetix-style rollover: leftover unstreamed rewards plus the new deposit.
pub fn next_reward_rate(
    now: i64,
    period_finish: i64,
    current_rate: u64,
    new_amount: u64,
    duration_secs: u64,
) -> Result<u64> {
    require!(duration_secs > 0, StakingError::InvalidRewardDuration);
    let leftover = if now >= period_finish {
        0
    } else {
        let remaining = elapsed_secs(period_finish, now)?;
        scheduled_rewards(current_rate, remaining)?
    };
    let total = checked_add_u64(leftover, new_amount)?;
    let rate = total
        .checked_div(duration_secs)
        .ok_or(StakingError::MathOverflow)?;
    require!(rate > 0, StakingError::ZeroRewardRate);
    Ok(rate)
}

pub fn period_finish_at(now: i64, duration_secs: u64) -> Result<i64> {
    let duration_i64 = i64::try_from(duration_secs).map_err(|_| StakingError::MathOverflow)?;
    now.checked_add(duration_i64)
        .ok_or(StakingError::MathOverflow.into())
}

/// Slash size against `bonded + unbonding`. Rounds down.
pub fn slash_amount(bonded: u64, unbonding: u64, slash_bps: u16) -> Result<u64> {
    let total = checked_add_u64(bonded, unbonding)?;
    let raw = (total as u128)
        .checked_mul(slash_bps as u128)
        .ok_or(StakingError::MathOverflow)?
        .checked_div(BPS_DENOMINATOR as u128)
        .ok_or(StakingError::MathOverflow)?;
    u64_from_u128(raw)
}

/// Deduct `slash_amt` from `unbonding_amount` first, then `bonded_amount`.
/// Requesting unbond therefore cannot evade a slash.
pub fn apply_slash(bonded: u64, unbonding: u64, slash_amt: u64) -> Result<(u64, u64)> {
    let total = checked_add_u64(bonded, unbonding)?;
    require!(slash_amt <= total, StakingError::MathUnderflow);
    if slash_amt <= unbonding {
        Ok((bonded, checked_sub_u64(unbonding, slash_amt)?))
    } else {
        let from_bonded = checked_sub_u64(slash_amt, unbonding)?;
        Ok((checked_sub_u64(bonded, from_bonded)?, 0))
    }
}

pub fn vault_covers_claim(vault_amount: u64, claimable: u64) -> bool {
    vault_amount >= claimable
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reward_per_token_is_zero_when_nothing_staked() {
        let rpt = reward_per_token(7, 0, 100, 5, 0, 50);
        assert_eq!(rpt.ok(), Some(7));
    }

    #[test]
    fn reward_per_token_accrues_with_precision() {
        // 10 tokens/sec, 10 seconds, 100 staked → 1.0 reward-per-token.
        let rpt = reward_per_token(0, 0, 10, 10, 100, 10).expect("rpt");
        assert_eq!(rpt, PRECISION);
        let earned_amt = earned(100, rpt, 0, 0).expect("earned");
        assert_eq!(earned_amt, 100);
    }

    #[test]
    fn earned_does_not_overflow_at_cap_and_unit_stake() {
        let rpt = (MAX_LIFETIME_EMISSION_CAP as u128)
            .checked_mul(PRECISION)
            .expect("cap * precision fits u128");
        let got = earned(1, rpt, 0, 0).expect("earned");
        assert_eq!(got, MAX_LIFETIME_EMISSION_CAP);
    }

    #[test]
    fn next_reward_rate_rolls_over_leftover() {
        // 100 leftover over 10s remaining at rate 10, plus 100 new, over 10s → 20/s.
        let rate = next_reward_rate(0, 10, 10, 100, 10).expect("rate");
        assert_eq!(rate, 20);
    }

    #[test]
    fn slash_deducts_unbonding_first() {
        let amt = slash_amount(700, 300, 5_000).expect("slash");
        assert_eq!(amt, 500);
        let (bonded, unbonding) = apply_slash(700, 300, amt).expect("apply");
        assert_eq!(unbonding, 0);
        assert_eq!(bonded, 500);
    }

    #[test]
    fn vault_guard_rejects_underfunded_claim() {
        assert!(!vault_covers_claim(9, 10));
        assert!(vault_covers_claim(10, 10));
    }

    #[test]
    fn max_supply_times_precision_fits_documented_bound() {
        let rewards = MAX_LIFETIME_EMISSION_CAP as u128;
        let product = rewards.checked_mul(PRECISION);
        assert!(product.is_some());
        let supply_product = (MAX_SUPPLY_BASE_UNITS as u128).checked_mul(PRECISION);
        assert!(supply_product.is_some());
    }
}
