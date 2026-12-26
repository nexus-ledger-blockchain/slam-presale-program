use anchor_lang::prelude::*;

use crate::constants::*;

/// Global staking + bond configuration. Singleton PDA `[b"config"]`.
#[account]
pub struct StakingConfig {
    /// Intended for Squads v4 / DAO. Can be rotated.
    pub admin: Pubkey,
    /// Two-step admin transfer: set by `transfer_admin`, cleared by `accept_admin`.
    pub pending_admin: Pubkey,
    /// Multisig / governance authority allowed to call `slash_bond`.
    pub slash_authority: Pubkey,
    /// Destination token account when `slash_bond` uses `SlashDestination::Treasury`.
    pub slash_treasury_vault: Pubkey,
    pub slam_mint: Pubkey,
    pub stake_vault: Pubkey,
    pub reward_vault: Pubkey,
    pub bond_vault: Pubkey,
    pub paused: bool,
    pub max_slash_bps: u16,
    pub unbond_cooldown_secs: i64,
    pub lifetime_emission_cap: u64,
    pub total_rewards_funded: u64,
    pub total_staked: u64,
    /// Sum of `bonded_amount + unbonding_amount` across reporters.
    pub total_bonded: u64,
    /// Reward tokens emitted per second during the active period.
    pub reward_rate: u64,
    pub period_finish: i64,
    pub last_update_time: i64,
    pub reward_per_token_stored: u128,
    pub bump: u8,
    pub vault_authority_bump: u8,
    pub stake_vault_bump: u8,
    pub reward_vault_bump: u8,
    pub bond_vault_bump: u8,
}

impl StakingConfig {
    pub const SPACE: usize = 8  // discriminator
        + 32 * 8               // pubkeys
        + 1                    // paused
        + 2                    // max_slash_bps
        + 8                    // unbond_cooldown_secs
        + 8 * 5                // cap, funded, staked, bonded, reward_rate
        + 8 * 2                // period_finish, last_update_time
        + 16                   // reward_per_token_stored
        + 1 * 5; // bumps
}

/// Per-wallet utility stake. PDA `[b"stake", owner]`.
///
/// Liquid SLAM only. This account never references a vesting or distributor
/// account, so staking cannot accelerate beta conversion unlocks.
#[account]
pub struct StakePosition {
    pub owner: Pubkey,
    pub amount: u64,
    /// Accrued rewards snapshotted on stake/unstake. Paid only by `claim_rewards`.
    pub rewards_owed: u64,
    pub user_reward_per_token_paid: u128,
    pub bump: u8,
}

impl StakePosition {
    pub const SPACE: usize = 8 + 32 + 8 + 8 + 16 + 1;
}

/// Per-reporter accuracy bond. PDA `[b"bond", reporter]`.
///
/// `unbonding_amount` stays in `bond_vault` and remains fully slashable until
/// `complete_unbond`.
#[account]
pub struct ReporterBond {
    pub reporter: Pubkey,
    pub bonded_amount: u64,
    pub unbonding_amount: u64,
    pub unbond_ready_at: i64,
    pub bump: u8,
}

impl ReporterBond {
    pub const SPACE: usize = 8 + 32 + 8 + 8 + 8 + 1;

    pub fn slashable_amount(&self) -> Result<u64> {
        self.bonded_amount
            .checked_add(self.unbonding_amount)
            .ok_or(crate::errors::StakingError::MathOverflow.into())
    }
}

/// Idempotency receipt. PDA `[b"slash", reporter, dispute_id]`.
/// Existence of this account means `(reporter, dispute_id)` was already slashed.
#[account]
pub struct SlashReceipt {
    pub reporter: Pubkey,
    pub dispute_id: [u8; 32],
    pub slash_bps: u16,
    pub amount_slashed: u64,
    pub destination: SlashDestination,
    pub timestamp: i64,
    pub bump: u8,
}

impl SlashReceipt {
    pub const SPACE: usize = 8 + 32 + 32 + 2 + 8 + 1 + 8 + 1;
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, PartialEq, Eq, Debug, InitSpace)]
pub enum SlashDestination {
    /// SPL `token::burn` from `bond_vault`, permanently reducing supply.
    Burn,
    /// SPL transfer from `bond_vault` to `config.slash_treasury_vault`.
    Treasury,
}

impl SlashDestination {
    pub fn as_u8(self) -> u8 {
        match self {
            SlashDestination::Burn => 0,
            SlashDestination::Treasury => 1,
        }
    }
}

/// Compile-time confirmation that documented ceilings stay inside integer bounds.
const _: () = {
    assert!(SLAM_DECIMALS == 6);
    assert!(MAX_LIFETIME_EMISSION_CAP == 50_000_000 * SLAM_UNIT);
    assert!(MAX_SUPPLY_BASE_UNITS == 1_000_000_000 * SLAM_UNIT);
    assert!(DEFAULT_UNBOND_COOLDOWN_SECS == 14 * 24 * 60 * 60);
};
