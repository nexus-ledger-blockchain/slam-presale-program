//! SLAM Phase 4 staking: emission-capped utility staking and slashable
//! City Special Reporter accuracy bonds.
//!
//! Classic SPL only. This program never holds mint authority and never mints.

use anchor_lang::prelude::*;
use anchor_spl::token::{self, Burn, Mint, Token, TokenAccount, Transfer};

pub mod constants;
pub mod errors;
pub mod events;
pub mod math;
pub mod state;

use constants::*;
use errors::StakingError;
use events::*;
use math::*;
use state::*;

declare_id!("FbTRmRdCEuPFskgHwASU1BMNJwarGTaJtMnpg58bSV8F");

#[program]
pub mod slam_staking {
    use super::*;

    /// Create config and the stake vault. Reward and bond vaults are created by
    /// `init_rewards` and `init_bond_vault` so each instruction stays under the
    /// BPF stack-frame limit.
    /// Enforces Classic SPL mint policy: 6 decimals and `freeze_authority = None`.
    pub fn initialize(
        ctx: Context<Initialize>,
        slash_authority: Pubkey,
        max_slash_bps: u16,
        unbond_cooldown_secs: i64,
        lifetime_emission_cap: u64,
    ) -> Result<()> {
        require!(
            ctx.accounts.slam_mint.decimals == SLAM_DECIMALS,
            StakingError::InvalidMintDecimals
        );
        require!(
            ctx.accounts.slam_mint.freeze_authority.is_none(),
            StakingError::FreezeAuthorityMustBeNone
        );
        require!(
            max_slash_bps > 0 && max_slash_bps <= MAX_SLASH_BPS,
            StakingError::InvalidMaxSlashBps
        );
        require!(
            lifetime_emission_cap > 0 && lifetime_emission_cap <= MAX_LIFETIME_EMISSION_CAP,
            StakingError::InvalidEmissionCap
        );
        require!(
            (MIN_UNBOND_COOLDOWN_SECS..=MAX_UNBOND_COOLDOWN_SECS).contains(&unbond_cooldown_secs),
            StakingError::InvalidUnbondCooldown
        );
        require_keys_neq!(
            slash_authority,
            Pubkey::default(),
            StakingError::InvalidSlashAuthority
        );
        require_keys_eq!(
            ctx.accounts.slash_treasury_vault.mint,
            ctx.accounts.slam_mint.key(),
            StakingError::InvalidVault
        );

        let now = clock_now()?;
        let c = &mut ctx.accounts.config;
        c.admin = ctx.accounts.admin.key();
        c.pending_admin = Pubkey::default();
        c.slash_authority = slash_authority;
        c.slash_treasury_vault = ctx.accounts.slash_treasury_vault.key();
        c.slam_mint = ctx.accounts.slam_mint.key();
        c.stake_vault = ctx.accounts.stake_vault.key();
        c.reward_vault = Pubkey::default();
        c.bond_vault = Pubkey::default();
        c.paused = false;
        c.max_slash_bps = max_slash_bps;
        c.unbond_cooldown_secs = unbond_cooldown_secs;
        c.lifetime_emission_cap = lifetime_emission_cap;
        c.total_rewards_funded = 0;
        c.total_staked = 0;
        c.total_bonded = 0;
        c.reward_rate = 0;
        c.period_finish = 0;
        c.last_update_time = now;
        c.reward_per_token_stored = 0;
        c.bump = ctx.bumps.config;
        c.vault_authority_bump = ctx.bumps.vault_authority;
        c.stake_vault_bump = ctx.bumps.stake_vault;
        c.reward_vault_bump = 0;
        c.bond_vault_bump = 0;
        Ok(())
    }

    /// Admin-only. Create the reward vault.
    pub fn init_rewards(ctx: Context<InitRewards>) -> Result<()> {
        require!(
            ctx.accounts.config.reward_vault == Pubkey::default(),
            StakingError::VaultsAlreadyInitialized
        );
        let c = &mut ctx.accounts.config;
        c.reward_vault = ctx.accounts.reward_vault.key();
        c.reward_vault_bump = ctx.bumps.reward_vault;
        Ok(())
    }

    /// Admin-only. Create the bond vault and emit `Initialized` once setup is complete.
    pub fn init_bond_vault(ctx: Context<InitBondVault>) -> Result<()> {
        require!(
            ctx.accounts.config.reward_vault != Pubkey::default(),
            StakingError::VaultsNotInitialized
        );
        require!(
            ctx.accounts.config.bond_vault == Pubkey::default(),
            StakingError::VaultsAlreadyInitialized
        );
        let c = &mut ctx.accounts.config;
        c.bond_vault = ctx.accounts.bond_vault.key();
        c.bond_vault_bump = ctx.bumps.bond_vault;

        emit!(Initialized {
            admin: c.admin,
            slash_authority: c.slash_authority,
            slam_mint: c.slam_mint,
            stake_vault: c.stake_vault,
            reward_vault: c.reward_vault,
            bond_vault: c.bond_vault,
            slash_treasury_vault: c.slash_treasury_vault,
            max_slash_bps: c.max_slash_bps,
            unbond_cooldown_secs: c.unbond_cooldown_secs,
            lifetime_emission_cap: c.lifetime_emission_cap,
        });
        Ok(())
    }

    /// Admin-only. Transfer pre-funded SLAM into `reward_vault` and start or
    /// roll over the emission period. Never mints.
    pub fn fund_rewards(ctx: Context<FundRewards>, amount: u64, duration_secs: u64) -> Result<()> {
        require!(!ctx.accounts.config.paused, StakingError::Paused);
        require!(amount > 0, StakingError::ZeroAmount);
        require!(
            (MIN_REWARD_DURATION_SECS..=MAX_REWARD_DURATION_SECS).contains(&duration_secs),
            StakingError::InvalidRewardDuration
        );

        let new_funded = checked_add_u64(ctx.accounts.config.total_rewards_funded, amount)?;
        require!(
            new_funded <= ctx.accounts.config.lifetime_emission_cap,
            StakingError::EmissionCapExceeded
        );

        let now = clock_now()?;
        update_global_rewards(&mut ctx.accounts.config, now)?;

        token::transfer(
            CpiContext::new(
                ctx.accounts.token_program.to_account_info(),
                Transfer {
                    from: ctx.accounts.funder_slam_account.to_account_info(),
                    to: ctx.accounts.reward_vault.to_account_info(),
                    authority: ctx.accounts.admin.to_account_info(),
                },
            ),
            amount,
        )?;
        ctx.accounts.reward_vault.reload()?;

        let new_rate = next_reward_rate(
            now,
            ctx.accounts.config.period_finish,
            ctx.accounts.config.reward_rate,
            amount,
            duration_secs,
        )?;
        let scheduled = scheduled_rewards(new_rate, duration_secs)?;
        require!(
            vault_covers_claim(ctx.accounts.reward_vault.amount, scheduled),
            StakingError::InsufficientRewardVault
        );

        let finish = period_finish_at(now, duration_secs)?;
        let c = &mut ctx.accounts.config;
        c.reward_rate = new_rate;
        c.period_finish = finish;
        c.last_update_time = now;
        c.total_rewards_funded = new_funded;

        emit!(RewardsFunded {
            funder: ctx.accounts.admin.key(),
            amount,
            duration_secs,
            reward_rate: new_rate,
            period_finish: finish,
            total_rewards_funded: new_funded,
        });
        Ok(())
    }

    /// Stake liquid SLAM. Creates the position on first stake and supports top-up.
    /// Does not touch vesting or distributor accounts.
    pub fn stake(ctx: Context<Stake>, amount: u64) -> Result<()> {
        require!(!ctx.accounts.config.paused, StakingError::Paused);
        require!(amount > 0, StakingError::ZeroAmount);

        let now = clock_now()?;
        update_global_rewards(&mut ctx.accounts.config, now)?;

        let position = &mut ctx.accounts.stake_position;
        if position.owner == Pubkey::default() {
            position.owner = ctx.accounts.owner.key();
            position.amount = 0;
            position.rewards_owed = 0;
            position.user_reward_per_token_paid = ctx.accounts.config.reward_per_token_stored;
            position.bump = ctx.bumps.stake_position;
        }
        require_keys_eq!(
            position.owner,
            ctx.accounts.owner.key(),
            StakingError::Unauthorized
        );
        snapshot_position(position, &ctx.accounts.config)?;

        token::transfer(
            CpiContext::new(
                ctx.accounts.token_program.to_account_info(),
                Transfer {
                    from: ctx.accounts.owner_slam_account.to_account_info(),
                    to: ctx.accounts.stake_vault.to_account_info(),
                    authority: ctx.accounts.owner.to_account_info(),
                },
            ),
            amount,
        )?;

        position.amount = checked_add_u64(position.amount, amount)?;
        let c = &mut ctx.accounts.config;
        c.total_staked = checked_add_u64(c.total_staked, amount)?;

        emit!(Staked {
            owner: position.owner,
            amount,
            new_stake: position.amount,
            total_staked: c.total_staked,
        });
        Ok(())
    }

    /// Withdraw principal from `stake_vault`. Accrues owed rewards without
    /// requiring `reward_vault` liquidity. Never blocked by pause.
    pub fn unstake(ctx: Context<Unstake>, amount: u64) -> Result<()> {
        require!(amount > 0, StakingError::ZeroAmount);
        require!(
            ctx.accounts.stake_position.amount >= amount,
            StakingError::InsufficientStake
        );

        let now = clock_now()?;
        update_global_rewards(&mut ctx.accounts.config, now)?;
        snapshot_position(&mut ctx.accounts.stake_position, &ctx.accounts.config)?;

        transfer_from_vault(
            &ctx.accounts.token_program,
            &ctx.accounts.stake_vault,
            &ctx.accounts.owner_slam_account,
            &ctx.accounts.vault_authority,
            ctx.accounts.config.vault_authority_bump,
            amount,
        )?;

        let position = &mut ctx.accounts.stake_position;
        position.amount = checked_sub_u64(position.amount, amount)?;
        let c = &mut ctx.accounts.config;
        c.total_staked = checked_sub_u64(c.total_staked, amount)?;

        emit!(Unstaked {
            owner: position.owner,
            amount,
            remaining_stake: position.amount,
            rewards_owed: position.rewards_owed,
            total_staked: c.total_staked,
        });
        Ok(())
    }

    /// Pay snapshotted + newly accrued rewards. Rejects if `reward_vault`
    /// cannot cover the full claim; never underpays.
    pub fn claim_rewards(ctx: Context<ClaimRewards>) -> Result<()> {
        let now = clock_now()?;
        update_global_rewards(&mut ctx.accounts.config, now)?;
        snapshot_position(&mut ctx.accounts.stake_position, &ctx.accounts.config)?;

        let claimable = ctx.accounts.stake_position.rewards_owed;
        require!(claimable > 0, StakingError::ZeroAmount);
        require!(
            vault_covers_claim(ctx.accounts.reward_vault.amount, claimable),
            StakingError::InsufficientRewardVault
        );

        transfer_from_vault(
            &ctx.accounts.token_program,
            &ctx.accounts.reward_vault,
            &ctx.accounts.owner_slam_account,
            &ctx.accounts.vault_authority,
            ctx.accounts.config.vault_authority_bump,
            claimable,
        )?;

        ctx.accounts.stake_position.rewards_owed = 0;
        emit!(RewardsClaimed {
            owner: ctx.accounts.stake_position.owner,
            amount: claimable,
        });
        Ok(())
    }

    /// Lock liquid SLAM as a reporter accuracy bond. Supports top-ups.
    pub fn post_bond(ctx: Context<PostBond>, amount: u64) -> Result<()> {
        require!(!ctx.accounts.config.paused, StakingError::Paused);
        require!(amount > 0, StakingError::ZeroAmount);

        let bond = &mut ctx.accounts.reporter_bond;
        if bond.reporter == Pubkey::default() {
            bond.reporter = ctx.accounts.reporter.key();
            bond.bonded_amount = 0;
            bond.unbonding_amount = 0;
            bond.unbond_ready_at = 0;
            bond.bump = ctx.bumps.reporter_bond;
        }
        require_keys_eq!(
            bond.reporter,
            ctx.accounts.reporter.key(),
            StakingError::Unauthorized
        );

        token::transfer(
            CpiContext::new(
                ctx.accounts.token_program.to_account_info(),
                Transfer {
                    from: ctx.accounts.reporter_slam_account.to_account_info(),
                    to: ctx.accounts.bond_vault.to_account_info(),
                    authority: ctx.accounts.reporter.to_account_info(),
                },
            ),
            amount,
        )?;

        bond.bonded_amount = checked_add_u64(bond.bonded_amount, amount)?;
        let c = &mut ctx.accounts.config;
        c.total_bonded = checked_add_u64(c.total_bonded, amount)?;

        emit!(BondPosted {
            reporter: bond.reporter,
            amount,
            bonded_amount: bond.bonded_amount,
        });
        Ok(())
    }

    /// Move `amount` from `bonded_amount` into `unbonding_amount`. Funds stay
    /// in `bond_vault` and remain slashable until `complete_unbond`.
    /// A new request while already unbonding adds to `unbonding_amount` and
    /// resets `unbond_ready_at` to `now + cooldown`.
    pub fn request_unbond(ctx: Context<RequestUnbond>, amount: u64) -> Result<()> {
        require!(amount > 0, StakingError::ZeroAmount);
        require!(
            ctx.accounts.reporter_bond.bonded_amount >= amount,
            StakingError::InsufficientBond
        );

        let now = clock_now()?;
        let cooldown = ctx.accounts.config.unbond_cooldown_secs;
        let ready_at = now
            .checked_add(cooldown)
            .ok_or(StakingError::MathOverflow)?;

        let bond = &mut ctx.accounts.reporter_bond;
        bond.bonded_amount = checked_sub_u64(bond.bonded_amount, amount)?;
        bond.unbonding_amount = checked_add_u64(bond.unbonding_amount, amount)?;
        bond.unbond_ready_at = ready_at;

        emit!(UnbondRequested {
            reporter: bond.reporter,
            amount,
            bonded_amount: bond.bonded_amount,
            unbonding_amount: bond.unbonding_amount,
            unbond_ready_at: ready_at,
        });
        Ok(())
    }

    /// Return remaining unbonding SLAM after the cooldown. Callable only when
    /// `now >= unbond_ready_at` and `unbonding_amount > 0`.
    pub fn complete_unbond(ctx: Context<CompleteUnbond>) -> Result<()> {
        let now = clock_now()?;
        let bond = &ctx.accounts.reporter_bond;
        require!(bond.unbonding_amount > 0, StakingError::NothingToUnbond);
        require!(
            now >= bond.unbond_ready_at,
            StakingError::UnbondCooldownActive
        );

        let amount = bond.unbonding_amount;
        transfer_from_vault(
            &ctx.accounts.token_program,
            &ctx.accounts.bond_vault,
            &ctx.accounts.reporter_slam_account,
            &ctx.accounts.vault_authority,
            ctx.accounts.config.vault_authority_bump,
            amount,
        )?;

        let bond = &mut ctx.accounts.reporter_bond;
        bond.unbonding_amount = 0;
        bond.unbond_ready_at = 0;
        let c = &mut ctx.accounts.config;
        c.total_bonded = checked_sub_u64(c.total_bonded, amount)?;

        emit!(UnbondCompleted {
            reporter: bond.reporter,
            amount,
            bonded_amount: bond.bonded_amount,
        });
        Ok(())
    }

    /// Slash a reporter bond. Callable only by `slash_authority`. Idempotent
    /// per `(reporter, dispute_id)`. Deducts `unbonding_amount` first, then
    /// `bonded_amount`, so requesting unbond cannot evade a slash.
    pub fn slash_bond(
        ctx: Context<SlashBond>,
        dispute_id: [u8; 32],
        slash_bps: u16,
        destination: SlashDestination,
    ) -> Result<()> {
        require!(
            slash_bps > 0 && slash_bps <= ctx.accounts.config.max_slash_bps,
            StakingError::InvalidSlashBps
        );

        let slash_amt = slash_amount(
            ctx.accounts.reporter_bond.bonded_amount,
            ctx.accounts.reporter_bond.unbonding_amount,
            slash_bps,
        )?;
        require!(slash_amt > 0, StakingError::ZeroSlashAmount);

        match destination {
            SlashDestination::Burn => {
                let bump = ctx.accounts.config.vault_authority_bump;
                let seeds: &[&[u8]] = &[VAULT_AUTHORITY_SEED, &[bump]];
                let signer: &[&[&[u8]]] = &[seeds];
                token::burn(
                    CpiContext::new_with_signer(
                        ctx.accounts.token_program.to_account_info(),
                        Burn {
                            mint: ctx.accounts.slam_mint.to_account_info(),
                            from: ctx.accounts.bond_vault.to_account_info(),
                            authority: ctx.accounts.vault_authority.to_account_info(),
                        },
                        signer,
                    ),
                    slash_amt,
                )?;
            }
            SlashDestination::Treasury => {
                require_keys_eq!(
                    ctx.accounts.slash_treasury_vault.key(),
                    ctx.accounts.config.slash_treasury_vault,
                    StakingError::InvalidSlashTreasury
                );
                transfer_from_vault(
                    &ctx.accounts.token_program,
                    &ctx.accounts.bond_vault,
                    &ctx.accounts.slash_treasury_vault,
                    &ctx.accounts.vault_authority,
                    ctx.accounts.config.vault_authority_bump,
                    slash_amt,
                )?;
            }
        }

        let (bonded, unbonding) = apply_slash(
            ctx.accounts.reporter_bond.bonded_amount,
            ctx.accounts.reporter_bond.unbonding_amount,
            slash_amt,
        )?;
        let bond = &mut ctx.accounts.reporter_bond;
        bond.bonded_amount = bonded;
        bond.unbonding_amount = unbonding;
        if unbonding == 0 {
            bond.unbond_ready_at = 0;
        }

        let c = &mut ctx.accounts.config;
        c.total_bonded = checked_sub_u64(c.total_bonded, slash_amt)?;

        let now = clock_now()?;
        let receipt = &mut ctx.accounts.slash_receipt;
        receipt.reporter = bond.reporter;
        receipt.dispute_id = dispute_id;
        receipt.slash_bps = slash_bps;
        receipt.amount_slashed = slash_amt;
        receipt.destination = destination;
        receipt.timestamp = now;
        receipt.bump = ctx.bumps.slash_receipt;

        emit!(BondSlashed {
            reporter: bond.reporter,
            dispute_id,
            slash_bps,
            amount_slashed: slash_amt,
            destination,
            remaining_bonded: bonded,
            remaining_unbonding: unbonding,
        });
        Ok(())
    }

    pub fn set_paused(ctx: Context<AdminOnly>, paused: bool) -> Result<()> {
        ctx.accounts.config.paused = paused;
        emit!(PauseUpdated { paused });
        Ok(())
    }

    pub fn set_slash_authority(ctx: Context<AdminOnly>, new_slash_authority: Pubkey) -> Result<()> {
        require_keys_neq!(
            new_slash_authority,
            Pubkey::default(),
            StakingError::InvalidSlashAuthority
        );
        let previous = ctx.accounts.config.slash_authority;
        ctx.accounts.config.slash_authority = new_slash_authority;
        emit!(AuthorityUpdated {
            authority_kind: AuthorityKind::SlashAuthority,
            previous,
            new_authority: new_slash_authority,
        });
        Ok(())
    }

    /// Step 1 of admin rotation. The pending admin must call `accept_admin`.
    pub fn transfer_admin(ctx: Context<AdminOnly>, new_admin: Pubkey) -> Result<()> {
        require_keys_neq!(new_admin, Pubkey::default(), StakingError::InvalidAdmin);
        ctx.accounts.config.pending_admin = new_admin;
        emit!(AuthorityUpdated {
            authority_kind: AuthorityKind::PendingAdmin,
            previous: ctx.accounts.config.admin,
            new_authority: new_admin,
        });
        Ok(())
    }

    /// Step 2 of admin rotation. Signed by `pending_admin`.
    pub fn accept_admin(ctx: Context<AcceptAdmin>) -> Result<()> {
        let previous = ctx.accounts.config.admin;
        let new_admin = ctx.accounts.pending_admin.key();
        ctx.accounts.config.admin = new_admin;
        ctx.accounts.config.pending_admin = Pubkey::default();
        emit!(AuthorityUpdated {
            authority_kind: AuthorityKind::Admin,
            previous,
            new_authority: new_admin,
        });
        Ok(())
    }
}

fn clock_now() -> Result<i64> {
    let now = Clock::get()?.unix_timestamp;
    require!(now >= 0, StakingError::InvalidTimestamp);
    Ok(now)
}

fn update_global_rewards(config: &mut StakingConfig, now: i64) -> Result<()> {
    config.reward_per_token_stored = reward_per_token(
        config.reward_per_token_stored,
        config.last_update_time,
        config.period_finish,
        config.reward_rate,
        config.total_staked,
        now,
    )?;
    config.last_update_time = last_time_reward_applicable(now, config.period_finish);
    Ok(())
}

fn snapshot_position(position: &mut StakePosition, config: &StakingConfig) -> Result<()> {
    position.rewards_owed = earned(
        position.amount,
        config.reward_per_token_stored,
        position.user_reward_per_token_paid,
        position.rewards_owed,
    )?;
    position.user_reward_per_token_paid = config.reward_per_token_stored;
    Ok(())
}

fn transfer_from_vault<'info>(
    token_program: &Program<'info, Token>,
    from: &Account<'info, TokenAccount>,
    to: &Account<'info, TokenAccount>,
    vault_authority: &UncheckedAccount<'info>,
    bump: u8,
    amount: u64,
) -> Result<()> {
    let seeds: &[&[u8]] = &[VAULT_AUTHORITY_SEED, &[bump]];
    let signer: &[&[&[u8]]] = &[seeds];
    token::transfer(
        CpiContext::new_with_signer(
            token_program.to_account_info(),
            Transfer {
                from: from.to_account_info(),
                to: to.to_account_info(),
                authority: vault_authority.to_account_info(),
            },
            signer,
        ),
        amount,
    )
}

// ─────────────────────────── Accounts ───────────────────────────

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    #[account(init, payer = admin, space = StakingConfig::SPACE, seeds = [CONFIG_SEED], bump)]
    pub config: Box<Account<'info, StakingConfig>>,

    /// CHECK: vault authority PDA; seeds constraint is the verification.
    #[account(seeds = [VAULT_AUTHORITY_SEED], bump)]
    pub vault_authority: UncheckedAccount<'info>,

    pub slam_mint: Box<Account<'info, Mint>>,

    #[account(
        init,
        payer = admin,
        token::mint = slam_mint,
        token::authority = vault_authority,
        seeds = [STAKE_VAULT_SEED],
        bump
    )]
    pub stake_vault: Box<Account<'info, TokenAccount>>,

    #[account(constraint = slash_treasury_vault.mint == slam_mint.key() @ StakingError::InvalidVault)]
    pub slash_treasury_vault: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct InitRewards<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = admin @ StakingError::Unauthorized,
        has_one = slam_mint @ StakingError::InvalidVault,
    )]
    pub config: Box<Account<'info, StakingConfig>>,

    /// CHECK: vault authority PDA; seeds constraint is the verification.
    #[account(seeds = [VAULT_AUTHORITY_SEED], bump = config.vault_authority_bump)]
    pub vault_authority: UncheckedAccount<'info>,

    pub slam_mint: Box<Account<'info, Mint>>,

    #[account(
        init,
        payer = admin,
        token::mint = slam_mint,
        token::authority = vault_authority,
        seeds = [REWARD_VAULT_SEED],
        bump
    )]
    pub reward_vault: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct InitBondVault<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = admin @ StakingError::Unauthorized,
        has_one = slam_mint @ StakingError::InvalidVault,
    )]
    pub config: Box<Account<'info, StakingConfig>>,

    /// CHECK: vault authority PDA; seeds constraint is the verification.
    #[account(seeds = [VAULT_AUTHORITY_SEED], bump = config.vault_authority_bump)]
    pub vault_authority: UncheckedAccount<'info>,

    pub slam_mint: Box<Account<'info, Mint>>,

    #[account(
        init,
        payer = admin,
        token::mint = slam_mint,
        token::authority = vault_authority,
        seeds = [BOND_VAULT_SEED],
        bump
    )]
    pub bond_vault: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct FundRewards<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = admin @ StakingError::Unauthorized,
        has_one = reward_vault @ StakingError::InvalidVault,
        has_one = slam_mint @ StakingError::InvalidVault,
    )]
    pub config: Box<Account<'info, StakingConfig>>,

    pub slam_mint: Box<Account<'info, Mint>>,

    #[account(
        mut,
        token::mint = slam_mint,
        token::authority = admin,
    )]
    pub funder_slam_account: Box<Account<'info, TokenAccount>>,

    #[account(mut, seeds = [REWARD_VAULT_SEED], bump = config.reward_vault_bump)]
    pub reward_vault: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct Stake<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = stake_vault @ StakingError::InvalidVault,
        has_one = slam_mint @ StakingError::InvalidVault,
    )]
    pub config: Box<Account<'info, StakingConfig>>,

    #[account(
        init_if_needed,
        payer = owner,
        space = StakePosition::SPACE,
        seeds = [STAKE_SEED, owner.key().as_ref()],
        bump
    )]
    pub stake_position: Box<Account<'info, StakePosition>>,

    pub slam_mint: Box<Account<'info, Mint>>,

    #[account(
        mut,
        token::mint = slam_mint,
        token::authority = owner,
    )]
    pub owner_slam_account: Box<Account<'info, TokenAccount>>,

    #[account(mut, seeds = [STAKE_VAULT_SEED], bump = config.stake_vault_bump)]
    pub stake_vault: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct Unstake<'info> {
    pub owner: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = stake_vault @ StakingError::InvalidVault,
        has_one = slam_mint @ StakingError::InvalidVault,
    )]
    pub config: Box<Account<'info, StakingConfig>>,

    #[account(
        mut,
        seeds = [STAKE_SEED, owner.key().as_ref()],
        bump = stake_position.bump,
        has_one = owner @ StakingError::Unauthorized,
    )]
    pub stake_position: Box<Account<'info, StakePosition>>,

    /// CHECK: vault authority PDA.
    #[account(seeds = [VAULT_AUTHORITY_SEED], bump = config.vault_authority_bump)]
    pub vault_authority: UncheckedAccount<'info>,

    pub slam_mint: Box<Account<'info, Mint>>,

    #[account(
        mut,
        token::mint = slam_mint,
        token::authority = owner,
    )]
    pub owner_slam_account: Box<Account<'info, TokenAccount>>,

    #[account(mut, seeds = [STAKE_VAULT_SEED], bump = config.stake_vault_bump)]
    pub stake_vault: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct ClaimRewards<'info> {
    pub owner: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = reward_vault @ StakingError::InvalidVault,
        has_one = slam_mint @ StakingError::InvalidVault,
    )]
    pub config: Box<Account<'info, StakingConfig>>,

    #[account(
        mut,
        seeds = [STAKE_SEED, owner.key().as_ref()],
        bump = stake_position.bump,
        has_one = owner @ StakingError::Unauthorized,
    )]
    pub stake_position: Box<Account<'info, StakePosition>>,

    /// CHECK: vault authority PDA.
    #[account(seeds = [VAULT_AUTHORITY_SEED], bump = config.vault_authority_bump)]
    pub vault_authority: UncheckedAccount<'info>,

    pub slam_mint: Box<Account<'info, Mint>>,

    #[account(
        mut,
        token::mint = slam_mint,
        token::authority = owner,
    )]
    pub owner_slam_account: Box<Account<'info, TokenAccount>>,

    #[account(mut, seeds = [REWARD_VAULT_SEED], bump = config.reward_vault_bump)]
    pub reward_vault: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct PostBond<'info> {
    #[account(mut)]
    pub reporter: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = bond_vault @ StakingError::InvalidVault,
        has_one = slam_mint @ StakingError::InvalidVault,
    )]
    pub config: Box<Account<'info, StakingConfig>>,

    #[account(
        init_if_needed,
        payer = reporter,
        space = ReporterBond::SPACE,
        seeds = [BOND_SEED, reporter.key().as_ref()],
        bump
    )]
    pub reporter_bond: Box<Account<'info, ReporterBond>>,

    pub slam_mint: Box<Account<'info, Mint>>,

    #[account(
        mut,
        token::mint = slam_mint,
        token::authority = reporter,
    )]
    pub reporter_slam_account: Box<Account<'info, TokenAccount>>,

    #[account(mut, seeds = [BOND_VAULT_SEED], bump = config.bond_vault_bump)]
    pub bond_vault: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct RequestUnbond<'info> {
    pub reporter: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Box<Account<'info, StakingConfig>>,

    #[account(
        mut,
        seeds = [BOND_SEED, reporter.key().as_ref()],
        bump = reporter_bond.bump,
        has_one = reporter @ StakingError::Unauthorized,
    )]
    pub reporter_bond: Box<Account<'info, ReporterBond>>,
}

#[derive(Accounts)]
pub struct CompleteUnbond<'info> {
    pub reporter: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = bond_vault @ StakingError::InvalidVault,
        has_one = slam_mint @ StakingError::InvalidVault,
    )]
    pub config: Box<Account<'info, StakingConfig>>,

    #[account(
        mut,
        seeds = [BOND_SEED, reporter.key().as_ref()],
        bump = reporter_bond.bump,
        has_one = reporter @ StakingError::Unauthorized,
    )]
    pub reporter_bond: Box<Account<'info, ReporterBond>>,

    /// CHECK: vault authority PDA.
    #[account(seeds = [VAULT_AUTHORITY_SEED], bump = config.vault_authority_bump)]
    pub vault_authority: UncheckedAccount<'info>,

    pub slam_mint: Box<Account<'info, Mint>>,

    #[account(
        mut,
        token::mint = slam_mint,
        token::authority = reporter,
    )]
    pub reporter_slam_account: Box<Account<'info, TokenAccount>>,

    #[account(mut, seeds = [BOND_VAULT_SEED], bump = config.bond_vault_bump)]
    pub bond_vault: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
#[instruction(dispute_id: [u8; 32])]
pub struct SlashBond<'info> {
    #[account(mut)]
    pub slash_authority: Signer<'info>,

    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = slash_authority @ StakingError::UnauthorizedSlash,
        has_one = bond_vault @ StakingError::InvalidVault,
        has_one = slam_mint @ StakingError::InvalidVault,
        has_one = slash_treasury_vault @ StakingError::InvalidSlashTreasury,
    )]
    pub config: Box<Account<'info, StakingConfig>>,

    /// CHECK: reporter whose bond is being slashed. Seeds bind the bond PDA.
    pub reporter: UncheckedAccount<'info>,

    #[account(
        mut,
        seeds = [BOND_SEED, reporter.key().as_ref()],
        bump = reporter_bond.bump,
        constraint = reporter_bond.reporter == reporter.key() @ StakingError::Unauthorized,
    )]
    pub reporter_bond: Box<Account<'info, ReporterBond>>,

    #[account(
        init,
        payer = slash_authority,
        space = SlashReceipt::SPACE,
        seeds = [SLASH_SEED, reporter.key().as_ref(), dispute_id.as_ref()],
        bump
    )]
    pub slash_receipt: Box<Account<'info, SlashReceipt>>,

    /// CHECK: vault authority PDA.
    #[account(seeds = [VAULT_AUTHORITY_SEED], bump = config.vault_authority_bump)]
    pub vault_authority: UncheckedAccount<'info>,

    #[account(mut)]
    pub slam_mint: Box<Account<'info, Mint>>,

    #[account(mut, seeds = [BOND_VAULT_SEED], bump = config.bond_vault_bump)]
    pub bond_vault: Box<Account<'info, TokenAccount>>,

    #[account(mut)]
    pub slash_treasury_vault: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct AdminOnly<'info> {
    pub admin: Signer<'info>,
    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = admin @ StakingError::Unauthorized,
    )]
    pub config: Box<Account<'info, StakingConfig>>,
}

#[derive(Accounts)]
pub struct AcceptAdmin<'info> {
    pub pending_admin: Signer<'info>,
    #[account(
        mut,
        seeds = [CONFIG_SEED],
        bump = config.bump,
        constraint = config.pending_admin == pending_admin.key() @ StakingError::UnauthorizedAcceptAdmin,
        constraint = config.pending_admin != Pubkey::default() @ StakingError::UnauthorizedAcceptAdmin,
    )]
    pub config: Box<Account<'info, StakingConfig>>,
}
