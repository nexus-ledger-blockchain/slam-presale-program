use anchor_lang::prelude::*;

#[error_code]
pub enum StakingError {
    #[msg("Only the admin can perform this action")]
    Unauthorized,
    #[msg("Only the slash authority can slash a reporter bond")]
    UnauthorizedSlash,
    #[msg("Pending admin must sign to accept the admin transfer")]
    UnauthorizedAcceptAdmin,
    #[msg("Staking, bonding, and reward funding are paused")]
    Paused,
    #[msg("Amount must be greater than zero")]
    ZeroAmount,
    #[msg("SLAM mint must use 6 decimals")]
    InvalidMintDecimals,
    #[msg("SLAM mint freeze authority must be None")]
    FreezeAuthorityMustBeNone,
    #[msg("max_slash_bps must be between 1 and 10_000")]
    InvalidMaxSlashBps,
    #[msg("lifetime_emission_cap must be > 0 and <= 50_000_000 SLAM")]
    InvalidEmissionCap,
    #[msg("unbond_cooldown_secs is outside the allowed bounds")]
    InvalidUnbondCooldown,
    #[msg("Reward duration is outside the allowed bounds")]
    InvalidRewardDuration,
    #[msg("Lifetime emission cap would be exceeded")]
    EmissionCapExceeded,
    #[msg("Reward rate would be zero; increase amount or shorten duration")]
    ZeroRewardRate,
    #[msg("Reward vault does not have enough SLAM to cover this claim")]
    InsufficientRewardVault,
    #[msg("Stake amount exceeds the active stake")]
    InsufficientStake,
    #[msg("Bond amount exceeds the active bonded amount")]
    InsufficientBond,
    #[msg("No unbonding amount is available to complete")]
    NothingToUnbond,
    #[msg("Unbond cooldown has not elapsed")]
    UnbondCooldownActive,
    #[msg("slash_bps must be > 0 and <= max_slash_bps")]
    InvalidSlashBps,
    #[msg("Slash amount rounded to zero")]
    ZeroSlashAmount,
    #[msg("Slash destination token account does not match the configured treasury vault")]
    InvalidSlashTreasury,
    #[msg("Vault token account mint or authority is invalid")]
    InvalidVault,
    #[msg("Reward and bond vaults are already initialized")]
    VaultsAlreadyInitialized,
    #[msg("Reward and bond vaults are not initialized")]
    VaultsNotInitialized,
    #[msg("Admin pubkey is invalid")]
    InvalidAdmin,
    #[msg("Slash authority pubkey is invalid")]
    InvalidSlashAuthority,
    #[msg("Clock timestamp is invalid")]
    InvalidTimestamp,
    #[msg("Arithmetic overflow")]
    MathOverflow,
    #[msg("Arithmetic underflow")]
    MathUnderflow,
}
