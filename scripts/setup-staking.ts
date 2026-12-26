/**
 * Local/devnet setup helper for the Phase 4 slam_staking program.
 *
 * This repository change is for review only. Do not run this script against
 * devnet or mainnet as part of the Phase 4 rewrite PR.
 *
 * Usage (local validator only):
 *   npx ts-node scripts/setup-staking.ts
 */
import * as anchor from "@coral-xyz/anchor";
import { PublicKey } from "@solana/web3.js";
import { TOKEN_PROGRAM_ID, getAssociatedTokenAddress } from "@solana/spl-token";
import idl from "../target/idl/slam_staking.json";

const MAX_SLASH_BPS = 5_000;
const UNBOND_COOLDOWN_SECS = 14 * 24 * 60 * 60;
const LIFETIME_EMISSION_CAP = 50_000_000 * 1_000_000;

async function main() {
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);
  const program = new anchor.Program(idl as anchor.Idl, provider);
  const admin = provider.wallet.publicKey;

  const seed = (s: string) => Buffer.from(s);
  const [config] = PublicKey.findProgramAddressSync([seed("config")], program.programId);
  const [vaultAuthority] = PublicKey.findProgramAddressSync(
    [seed("vault-authority")],
    program.programId
  );
  const [stakeVault] = PublicKey.findProgramAddressSync([seed("stake-vault")], program.programId);
  const [rewardVault] = PublicKey.findProgramAddressSync([seed("reward-vault")], program.programId);
  const [bondVault] = PublicKey.findProgramAddressSync([seed("bond-vault")], program.programId);

  const mintEnv = process.env.SLAM_MINT;
  if (!mintEnv) {
    throw new Error("Set SLAM_MINT to the Classic SPL mint pubkey");
  }
  const slamMint = new PublicKey(mintEnv);
  const slashTreasuryVault = await getAssociatedTokenAddress(slamMint, admin);

  console.log("Config:", config.toBase58());
  console.log("Stake vault:", stakeVault.toBase58());
  console.log("Reward vault:", rewardVault.toBase58());
  console.log("Bond vault:", bondVault.toBase58());

  const existing = await provider.connection.getAccountInfo(config);
  if (!existing) {
    await program.methods
      .initialize(
        admin,
        MAX_SLASH_BPS,
        new anchor.BN(UNBOND_COOLDOWN_SECS),
        new anchor.BN(LIFETIME_EMISSION_CAP)
      )
      .accounts({
        admin,
        config,
        vaultAuthority,
        slamMint,
        stakeVault,
        slashTreasuryVault,
        tokenProgram: TOKEN_PROGRAM_ID,
        systemProgram: anchor.web3.SystemProgram.programId,
      })
      .rpc();
    await program.methods
      .initRewards()
      .accounts({
        admin,
        config,
        vaultAuthority,
        slamMint,
        rewardVault,
        tokenProgram: TOKEN_PROGRAM_ID,
        systemProgram: anchor.web3.SystemProgram.programId,
      })
      .rpc();
    await program.methods
      .initBondVault()
      .accounts({
        admin,
        config,
        vaultAuthority,
        slamMint,
        bondVault,
        tokenProgram: TOKEN_PROGRAM_ID,
        systemProgram: anchor.web3.SystemProgram.programId,
      })
      .rpc();
    console.log("initialized Phase 4 staking config + vaults");
  } else {
    console.log("config already exists — skipping init");
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
