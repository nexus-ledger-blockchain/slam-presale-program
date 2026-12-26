use anchor_lang::prelude::*;

use crate::state::SlashDestination;

#[event]
pub struct Initialized {
    pub admin: Pubkey,
    pub slash_authority: Pubkey,
    pub slam_mint: Pubkey,
    pub stake_vault: Pubkey,
    pub reward_vault: Pubkey,
    pub bond_vault: Pubkey,
    pub slash_treasury_vault: Pubkey,
    pub max_slash_bps: u16,
    pub unbond_cooldown_secs: i64,
    pub lifetime_emission_cap: u64,
}

#[event]
pub struct RewardsFunded {
    pub funder: Pubkey,
    pub amount: u64,
    pub duration_secs: u64,
    pub reward_rate: u64,
    pub period_finish: i64,
    pub total_rewards_funded: u64,
}

#[event]
pub struct Staked {
    pub owner: Pubkey,
    pub amount: u64,
    pub new_stake: u64,
    pub total_staked: u64,
}

#[event]
pub struct Unstaked {
    pub owner: Pubkey,
    pub amount: u64,
    pub remaining_stake: u64,
    pub rewards_owed: u64,
    pub total_staked: u64,
}

#[event]
pub struct RewardsClaimed {
    pub owner: Pubkey,
    pub amount: u64,
}

#[event]
pub struct BondPosted {
    pub reporter: Pubkey,
    pub amount: u64,
    pub bonded_amount: u64,
}

#[event]
pub struct UnbondRequested {
    pub reporter: Pubkey,
    pub amount: u64,
    pub bonded_amount: u64,
    pub unbonding_amount: u64,
    pub unbond_ready_at: i64,
}

#[event]
pub struct UnbondCompleted {
    pub reporter: Pubkey,
    pub amount: u64,
    pub bonded_amount: u64,
}

#[event]
pub struct BondSlashed {
    pub reporter: Pubkey,
    pub dispute_id: [u8; 32],
    pub slash_bps: u16,
    pub amount_slashed: u64,
    pub destination: SlashDestination,
    pub remaining_bonded: u64,
    pub remaining_unbonding: u64,
}

#[event]
pub struct AuthorityUpdated {
    pub authority_kind: AuthorityKind,
    pub previous: Pubkey,
    pub new_authority: Pubkey,
}

#[event]
pub struct PauseUpdated {
    pub paused: bool,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum AuthorityKind {
    Admin,
    PendingAdmin,
    SlashAuthority,
}
