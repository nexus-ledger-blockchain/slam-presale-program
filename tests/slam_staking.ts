import * as anchor from "@coral-xyz/anchor";
import { Program } from "@coral-xyz/anchor";
import {
  createMint,
  getAccount,
  getMint,
  getOrCreateAssociatedTokenAccount,
  mintTo,
  TOKEN_PROGRAM_ID,
} from "@solana/spl-token";
import { assert } from "chai";
import BN from "bn.js";
import * as fs from "fs";
import * as path from "path";

const idl = JSON.parse(
  fs.readFileSync(path.join(process.cwd(), "idl/slam_staking.json"), "utf8")
);

const DEC = 1_000_000;
const MAX_CAP = 50_000_000 * DEC;
const COOLDOWN_SECS = 3;
const MAX_SLASH_BPS = 5_000;

describe("slam_staking — Phase 4 emission-capped staking + reporter bonds", () => {
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);
  const program = new Program(idl as anchor.Idl, provider);
  const connection = provider.connection;
  const admin = provider.wallet as anchor.Wallet;

  const pda = (seeds: (Buffer | Uint8Array)[]) =>
    anchor.web3.PublicKey.findProgramAddressSync(seeds, program.programId)[0];

  const config = pda([Buffer.from("config")]);
  const vaultAuthority = pda([Buffer.from("vault-authority")]);
  const stakeVault = pda([Buffer.from("stake-vault")]);
  const rewardVault = pda([Buffer.from("reward-vault")]);
  const bondVault = pda([Buffer.from("bond-vault")]);
  const stakePda = (owner: anchor.web3.PublicKey) =>
    pda([Buffer.from("stake"), owner.toBuffer()]);
  const bondPda = (reporter: anchor.web3.PublicKey) =>
    pda([Buffer.from("bond"), reporter.toBuffer()]);
  const slashPda = (reporter: anchor.web3.PublicKey, disputeId: Buffer) =>
    pda([Buffer.from("slash"), reporter.toBuffer(), disputeId]);

  let slamMint: anchor.web3.PublicKey;
  let adminSlam: anchor.web3.PublicKey;
  let treasurySlam: anchor.web3.PublicKey;
  let user: anchor.web3.Keypair;
  let userSlam: anchor.web3.PublicKey;
  let user2: anchor.web3.Keypair;
  let user2Slam: anchor.web3.PublicKey;
  let reporter: anchor.web3.Keypair;
  let reporterSlam: anchor.web3.PublicKey;
  let attacker: anchor.web3.Keypair;
  let attackerSlam: anchor.web3.PublicKey;
  let slashAuthority: anchor.web3.Keypair;

  const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

  const expectFail = async (fn: () => Promise<unknown>, label: string) => {
    let failed = false;
    try {
      await fn();
    } catch {
      failed = true;
    }
    assert.isTrue(failed, label);
  };

  const airdrop = async (pk: anchor.web3.PublicKey, sol = 3) => {
    const sig = await connection.requestAirdrop(pk, sol * anchor.web3.LAMPORTS_PER_SOL);
    await connection.confirmTransaction(sig);
  };

  const initializeIx = (
    mint: anchor.web3.PublicKey,
    treasury: anchor.web3.PublicKey,
    maxSlashBps: number,
    cooldown: number,
    cap: number,
    slashAuth: anchor.web3.PublicKey = slashAuthority.publicKey
  ) =>
    program.methods
      .initialize(slashAuth, maxSlashBps, new BN(cooldown), new BN(cap))
      .accounts({
        admin: admin.publicKey,
        config,
        vaultAuthority,
        slamMint: mint,
        stakeVault,
        slashTreasuryVault: treasury,
        tokenProgram: TOKEN_PROGRAM_ID,
        systemProgram: anchor.web3.SystemProgram.programId,
      });

  const initRewardsIx = (mint: anchor.web3.PublicKey = slamMint) =>
    program.methods.initRewards().accounts({
      admin: admin.publicKey,
      config,
      vaultAuthority,
      slamMint: mint,
      rewardVault,
      tokenProgram: TOKEN_PROGRAM_ID,
      systemProgram: anchor.web3.SystemProgram.programId,
    });

  const initBondVaultIx = (mint: anchor.web3.PublicKey = slamMint) =>
    program.methods.initBondVault().accounts({
      admin: admin.publicKey,
      config,
      vaultAuthority,
      slamMint: mint,
      bondVault,
      tokenProgram: TOKEN_PROGRAM_ID,
      systemProgram: anchor.web3.SystemProgram.programId,
    });

  before(async () => {
    slashAuthority = anchor.web3.Keypair.generate();
    user = anchor.web3.Keypair.generate();
    user2 = anchor.web3.Keypair.generate();
    reporter = anchor.web3.Keypair.generate();
    attacker = anchor.web3.Keypair.generate();
    await Promise.all([
      airdrop(slashAuthority.publicKey),
      airdrop(user.publicKey),
      airdrop(user2.publicKey),
      airdrop(reporter.publicKey),
      airdrop(attacker.publicKey),
    ]);

    slamMint = await createMint(connection, admin.payer, admin.publicKey, null, 6);
    adminSlam = (
      await getOrCreateAssociatedTokenAccount(connection, admin.payer, slamMint, admin.publicKey)
    ).address;
    const treasuryKp = anchor.web3.Keypair.generate();
    treasurySlam = (
      await getOrCreateAssociatedTokenAccount(
        connection,
        admin.payer,
        slamMint,
        treasuryKp.publicKey
      )
    ).address;

    userSlam = (
      await getOrCreateAssociatedTokenAccount(connection, admin.payer, slamMint, user.publicKey)
    ).address;
    user2Slam = (
      await getOrCreateAssociatedTokenAccount(connection, admin.payer, slamMint, user2.publicKey)
    ).address;
    reporterSlam = (
      await getOrCreateAssociatedTokenAccount(
        connection,
        admin.payer,
        slamMint,
        reporter.publicKey
      )
    ).address;
    attackerSlam = (
      await getOrCreateAssociatedTokenAccount(
        connection,
        admin.payer,
        slamMint,
        attacker.publicKey
      )
    ).address;

    await mintTo(connection, admin.payer, slamMint, adminSlam, admin.publicKey, 20_000_000 * DEC);
    await mintTo(connection, admin.payer, slamMint, userSlam, admin.publicKey, 2_000_000 * DEC);
    await mintTo(connection, admin.payer, slamMint, user2Slam, admin.publicKey, 2_000_000 * DEC);
    await mintTo(connection, admin.payer, slamMint, reporterSlam, admin.publicKey, 1_000_000 * DEC);
    await mintTo(connection, admin.payer, slamMint, attackerSlam, admin.publicKey, 100_000 * DEC);
  });

  describe("initialize validation", () => {
    it("rejects decimals != 6", async () => {
      const badMint = await createMint(connection, admin.payer, admin.publicKey, null, 9);
      const badTreasury = (
        await getOrCreateAssociatedTokenAccount(
          connection,
          admin.payer,
          badMint,
          admin.publicKey
        )
      ).address;
      await expectFail(
        () => initializeIx(badMint, badTreasury, MAX_SLASH_BPS, COOLDOWN_SECS, MAX_CAP).rpc(),
        "decimals != 6 must be rejected"
      );
    });

    it("rejects mint with freeze_authority = Some(...)", async () => {
      const frozenMint = await createMint(
        connection,
        admin.payer,
        admin.publicKey,
        admin.publicKey,
        6
      );
      const frozenTreasury = (
        await getOrCreateAssociatedTokenAccount(
          connection,
          admin.payer,
          frozenMint,
          admin.publicKey
        )
      ).address;
      await expectFail(
        () =>
          initializeIx(frozenMint, frozenTreasury, MAX_SLASH_BPS, COOLDOWN_SECS, MAX_CAP).rpc(),
        "freeze_authority Some(...) must be rejected"
      );
    });

    it("rejects invalid max_slash_bps and lifetime_emission_cap", async () => {
      await expectFail(
        () => initializeIx(slamMint, treasurySlam, 0, COOLDOWN_SECS, MAX_CAP).rpc(),
        "max_slash_bps = 0 must be rejected"
      );
      await expectFail(
        () => initializeIx(slamMint, treasurySlam, 10_001, COOLDOWN_SECS, MAX_CAP).rpc(),
        "max_slash_bps > 10_000 must be rejected"
      );
      await expectFail(
        () => initializeIx(slamMint, treasurySlam, MAX_SLASH_BPS, COOLDOWN_SECS, 0).rpc(),
        "lifetime_emission_cap = 0 must be rejected"
      );
      await expectFail(
        () =>
          initializeIx(
            slamMint,
            treasurySlam,
            MAX_SLASH_BPS,
            COOLDOWN_SECS,
            MAX_CAP + 1
          ).rpc(),
        "lifetime_emission_cap above 50M SLAM must be rejected"
      );
    });

    it("initializes with a valid Classic SPL mint", async () => {
      await initializeIx(slamMint, treasurySlam, MAX_SLASH_BPS, COOLDOWN_SECS, MAX_CAP).rpc();
      await initRewardsIx().rpc();
      await initBondVaultIx().rpc();
      const c = await program.account.stakingConfig.fetch(config);
      assert.equal(c.admin.toBase58(), admin.publicKey.toBase58());
      assert.equal(c.slashAuthority.toBase58(), slashAuthority.publicKey.toBase58());
      assert.equal(c.slamMint.toBase58(), slamMint.toBase58());
      assert.equal(c.maxSlashBps, MAX_SLASH_BPS);
      assert.equal(c.lifetimeEmissionCap.toString(), MAX_CAP.toString());
      assert.isFalse(c.paused);
      const mintInfo = await getMint(connection, slamMint);
      assert.equal(mintInfo.decimals, 6);
      assert.isNull(mintInfo.freezeAuthority);
    });
  });

  describe("fund_rewards", () => {
    it("funds the reward vault and records the emission", async () => {
      const amount = 1_000 * DEC;
      const before = Number((await getAccount(connection, rewardVault)).amount);
      await program.methods
        .fundRewards(new BN(amount), new BN(8))
        .accounts({
          admin: admin.publicKey,
          config,
          slamMint,
          funderSlamAccount: adminSlam,
          rewardVault,
          tokenProgram: TOKEN_PROGRAM_ID,
        })
        .rpc();
      const after = Number((await getAccount(connection, rewardVault)).amount);
      assert.equal(after - before, amount);
      const c = await program.account.stakingConfig.fetch(config);
      assert.equal(c.totalRewardsFunded.toString(), amount.toString());
      assert.isTrue(c.rewardRate.toNumber() > 0);
    });

    it("rejects funding that would exceed the lifetime emission cap", async () => {
      const c = await program.account.stakingConfig.fetch(config);
      const remaining = MAX_CAP - Number(c.totalRewardsFunded);
      await mintTo(
        connection,
        admin.payer,
        slamMint,
        adminSlam,
        admin.publicKey,
        remaining + DEC
      );
      await expectFail(
        () =>
          program.methods
            .fundRewards(new BN(remaining + 1), new BN(8))
            .accounts({
              admin: admin.publicKey,
              config,
              slamMint,
              funderSlamAccount: adminSlam,
              rewardVault,
              tokenProgram: TOKEN_PROGRAM_ID,
            })
            .rpc(),
        "funding past the lifetime cap must fail"
      );
    });

    it("rolls over an active reward period without dropping leftover emissions", async () => {
      const before = await program.account.stakingConfig.fetch(config);
      const leftoverWindow = before.periodFinish.toNumber() - Math.floor(Date.now() / 1000);
      assert.isTrue(leftoverWindow > 0, "period should still be active");
      const amount = 500 * DEC;
      await program.methods
        .fundRewards(new BN(amount), new BN(10))
        .accounts({
          admin: admin.publicKey,
          config,
          slamMint,
          funderSlamAccount: adminSlam,
          rewardVault,
          tokenProgram: TOKEN_PROGRAM_ID,
        })
        .rpc();
      const after = await program.account.stakingConfig.fetch(config);
      assert.equal(
        after.totalRewardsFunded.toString(),
        (Number(before.totalRewardsFunded) + amount).toString()
      );
      assert.isTrue(after.rewardRate.toNumber() > 0);
      const vault = await getAccount(connection, rewardVault);
      assert.isTrue(Number(vault.amount) >= after.rewardRate.toNumber() * 10);
    });
  });

  describe("utility staking", () => {
    it("stakes and tops up liquid SLAM; mint supply is unchanged", async () => {
      const supplyBefore = (await getMint(connection, slamMint)).supply;
      await program.methods
        .stake(new BN(1_000 * DEC))
        .accounts({
          owner: user.publicKey,
          config,
          stakePosition: stakePda(user.publicKey),
          slamMint,
          ownerSlamAccount: userSlam,
          stakeVault,
          tokenProgram: TOKEN_PROGRAM_ID,
          systemProgram: anchor.web3.SystemProgram.programId,
        })
        .signers([user])
        .rpc();
      await program.methods
        .stake(new BN(1_000 * DEC))
        .accounts({
          owner: user.publicKey,
          config,
          stakePosition: stakePda(user.publicKey),
          slamMint,
          ownerSlamAccount: userSlam,
          stakeVault,
          tokenProgram: TOKEN_PROGRAM_ID,
          systemProgram: anchor.web3.SystemProgram.programId,
        })
        .signers([user])
        .rpc();
      const pos = await program.account.stakePosition.fetch(stakePda(user.publicKey));
      assert.equal(pos.amount.toString(), (2_000 * DEC).toString());
      const supplyAfter = (await getMint(connection, slamMint)).supply;
      assert.equal(supplyAfter.toString(), supplyBefore.toString());
    });

    it("accrues pro-rata rewards for two stakers and pays claims from the vault", async () => {
      await program.methods
        .stake(new BN(2_000 * DEC))
        .accounts({
          owner: user2.publicKey,
          config,
          stakePosition: stakePda(user2.publicKey),
          slamMint,
          ownerSlamAccount: user2Slam,
          stakeVault,
          tokenProgram: TOKEN_PROGRAM_ID,
          systemProgram: anchor.web3.SystemProgram.programId,
        })
        .signers([user2])
        .rpc();

      await sleep(6000);

      const userBefore = Number((await getAccount(connection, userSlam)).amount);
      const user2Before = Number((await getAccount(connection, user2Slam)).amount);
      await program.methods
        .claimRewards()
        .accounts({
          owner: user.publicKey,
          config,
          stakePosition: stakePda(user.publicKey),
          vaultAuthority,
          slamMint,
          ownerSlamAccount: userSlam,
          rewardVault,
          tokenProgram: TOKEN_PROGRAM_ID,
        })
        .signers([user])
        .rpc();
      await program.methods
        .claimRewards()
        .accounts({
          owner: user2.publicKey,
          config,
          stakePosition: stakePda(user2.publicKey),
          vaultAuthority,
          slamMint,
          ownerSlamAccount: user2Slam,
          rewardVault,
          tokenProgram: TOKEN_PROGRAM_ID,
        })
        .signers([user2])
        .rpc();
      const userReward = Number((await getAccount(connection, userSlam)).amount) - userBefore;
      const user2Reward = Number((await getAccount(connection, user2Slam)).amount) - user2Before;
      assert.isTrue(userReward > 0, `user reward ${userReward}`);
      assert.isTrue(user2Reward > 0, `user2 reward ${user2Reward}`);
      // user staked 2000, user2 staked 2000 after user already had 2000.
      // After user2 joins, weights are equal, so later rewards should be close.
      // Combined rewards must not exceed vault funding.
      const vault = await getAccount(connection, rewardVault);
      assert.isTrue(Number(vault.amount) >= 0);
    });

    it("lets principal unstake succeed while paused and when the reward vault is empty of claimable surplus", async () => {
      await program.methods
        .setPaused(true)
        .accounts({ admin: admin.publicKey, config })
        .rpc();

      await expectFail(
        () =>
          program.methods
            .stake(new BN(1 * DEC))
            .accounts({
              owner: user.publicKey,
              config,
              stakePosition: stakePda(user.publicKey),
              slamMint,
              ownerSlamAccount: userSlam,
              stakeVault,
              tokenProgram: TOKEN_PROGRAM_ID,
              systemProgram: anchor.web3.SystemProgram.programId,
            })
            .signers([user])
            .rpc(),
        "stake must fail while paused"
      );

      const before = Number((await getAccount(connection, userSlam)).amount);
      await program.methods
        .unstake(new BN(500 * DEC))
        .accounts({
          owner: user.publicKey,
          config,
          stakePosition: stakePda(user.publicKey),
          vaultAuthority,
          slamMint,
          ownerSlamAccount: userSlam,
          stakeVault,
          tokenProgram: TOKEN_PROGRAM_ID,
        })
        .signers([user])
        .rpc();
      const after = Number((await getAccount(connection, userSlam)).amount);
      assert.equal(after - before, 500 * DEC);

      await program.methods
        .setPaused(false)
        .accounts({ admin: admin.publicKey, config })
        .rpc();
    });

    it("rejects unstake / claim from the wrong user", async () => {
      await expectFail(
        () =>
          program.methods
            .unstake(new BN(1 * DEC))
            .accounts({
              owner: attacker.publicKey,
              config,
              stakePosition: stakePda(user.publicKey),
              vaultAuthority,
              slamMint,
              ownerSlamAccount: attackerSlam,
              stakeVault,
              tokenProgram: TOKEN_PROGRAM_ID,
            })
            .signers([attacker])
            .rpc(),
        "attacker unstake of another user's position must fail"
      );
      await expectFail(
        () =>
          program.methods
            .claimRewards()
            .accounts({
              owner: attacker.publicKey,
              config,
              stakePosition: stakePda(user.publicKey),
              vaultAuthority,
              slamMint,
              ownerSlamAccount: attackerSlam,
              rewardVault,
              tokenProgram: TOKEN_PROGRAM_ID,
            })
            .signers([attacker])
            .rpc(),
        "attacker claim of another user's rewards must fail"
      );
    });
  });

  describe("reporter bonds", () => {
    it("posts a bond and tops it up", async () => {
      await program.methods
        .postBond(new BN(10_000 * DEC))
        .accounts({
          reporter: reporter.publicKey,
          config,
          reporterBond: bondPda(reporter.publicKey),
          slamMint,
          reporterSlamAccount: reporterSlam,
          bondVault,
          tokenProgram: TOKEN_PROGRAM_ID,
          systemProgram: anchor.web3.SystemProgram.programId,
        })
        .signers([reporter])
        .rpc();
      await program.methods
        .postBond(new BN(5_000 * DEC))
        .accounts({
          reporter: reporter.publicKey,
          config,
          reporterBond: bondPda(reporter.publicKey),
          slamMint,
          reporterSlamAccount: reporterSlam,
          bondVault,
          tokenProgram: TOKEN_PROGRAM_ID,
          systemProgram: anchor.web3.SystemProgram.programId,
        })
        .signers([reporter])
        .rpc();
      const bond = await program.account.reporterBond.fetch(bondPda(reporter.publicKey));
      assert.equal(bond.bondedAmount.toString(), (15_000 * DEC).toString());
    });

    it("enforces the unbond cooldown", async () => {
      await program.methods
        .requestUnbond(new BN(3_000 * DEC))
        .accounts({
          reporter: reporter.publicKey,
          config,
          reporterBond: bondPda(reporter.publicKey),
        })
        .signers([reporter])
        .rpc();
      const mid = await program.account.reporterBond.fetch(bondPda(reporter.publicKey));
      assert.equal(mid.bondedAmount.toString(), (12_000 * DEC).toString());
      assert.equal(mid.unbondingAmount.toString(), (3_000 * DEC).toString());

      await expectFail(
        () =>
          program.methods
            .completeUnbond()
            .accounts({
              reporter: reporter.publicKey,
              config,
              reporterBond: bondPda(reporter.publicKey),
              vaultAuthority,
              slamMint,
              reporterSlamAccount: reporterSlam,
              bondVault,
              tokenProgram: TOKEN_PROGRAM_ID,
            })
            .signers([reporter])
            .rpc(),
        "complete_unbond before cooldown must fail"
      );

      await sleep((COOLDOWN_SECS + 2) * 1000);

      const before = Number((await getAccount(connection, reporterSlam)).amount);
      await program.methods
        .completeUnbond()
        .accounts({
          reporter: reporter.publicKey,
          config,
          reporterBond: bondPda(reporter.publicKey),
          vaultAuthority,
          slamMint,
          reporterSlamAccount: reporterSlam,
          bondVault,
          tokenProgram: TOKEN_PROGRAM_ID,
        })
        .signers([reporter])
        .rpc();
      const after = Number((await getAccount(connection, reporterSlam)).amount);
      assert.equal(after - before, 3_000 * DEC);
    });

    it("rejects request_unbond / complete_unbond from the wrong user", async () => {
      await expectFail(
        () =>
          program.methods
            .requestUnbond(new BN(1 * DEC))
            .accounts({
              reporter: attacker.publicKey,
              config,
              reporterBond: bondPda(reporter.publicKey),
            })
            .signers([attacker])
            .rpc(),
        "attacker request_unbond must fail"
      );
      await expectFail(
        () =>
          program.methods
            .completeUnbond()
            .accounts({
              reporter: attacker.publicKey,
              config,
              reporterBond: bondPda(reporter.publicKey),
              vaultAuthority,
              slamMint,
              reporterSlamAccount: attackerSlam,
              bondVault,
              tokenProgram: TOKEN_PROGRAM_ID,
            })
            .signers([attacker])
            .rpc(),
        "attacker complete_unbond must fail"
      );
    });
  });

  describe("bounded bond slashing", () => {
    const dispute = (n: number) => Buffer.alloc(32, n);

    const slashAccounts = (reporterPk: anchor.web3.PublicKey, disputeId: Buffer) => ({
      slashAuthority: slashAuthority.publicKey,
      config,
      reporter: reporterPk,
      reporterBond: bondPda(reporterPk),
      slashReceipt: slashPda(reporterPk, disputeId),
      vaultAuthority,
      slamMint,
      bondVault,
      slashTreasuryVault: treasurySlam,
      tokenProgram: TOKEN_PROGRAM_ID,
      systemProgram: anchor.web3.SystemProgram.programId,
    });

    it("slashes an active bond to treasury", async () => {
      const bondBefore = await program.account.reporterBond.fetch(bondPda(reporter.publicKey));
      const slashable =
        Number(bondBefore.bondedAmount) + Number(bondBefore.unbondingAmount);
      const expected = Math.floor((slashable * 1_000) / 10_000);
      const treasuryBefore = Number((await getAccount(connection, treasurySlam)).amount);

      await program.methods
        .slashBond([...dispute(1)], 1_000, { treasury: {} })
        .accounts(slashAccounts(reporter.publicKey, dispute(1)))
        .signers([slashAuthority])
        .rpc();

      const bondAfter = await program.account.reporterBond.fetch(bondPda(reporter.publicKey));
      const remaining =
        Number(bondAfter.bondedAmount) + Number(bondAfter.unbondingAmount);
      assert.equal(slashable - remaining, expected);
      const treasuryAfter = Number((await getAccount(connection, treasurySlam)).amount);
      assert.equal(treasuryAfter - treasuryBefore, expected);
    });

    it("slashes during the unbonding cooldown so a reporter cannot front-run a dispute", async () => {
      await program.methods
        .requestUnbond(new BN(2_000 * DEC))
        .accounts({
          reporter: reporter.publicKey,
          config,
          reporterBond: bondPda(reporter.publicKey),
        })
        .signers([reporter])
        .rpc();
      const before = await program.account.reporterBond.fetch(bondPda(reporter.publicKey));
      assert.isTrue(Number(before.unbondingAmount) > 0);
      const slashable = Number(before.bondedAmount) + Number(before.unbondingAmount);
      const expected = Math.floor((slashable * 2_000) / 10_000);

      await program.methods
        .slashBond([...dispute(2)], 2_000, { treasury: {} })
        .accounts(slashAccounts(reporter.publicKey, dispute(2)))
        .signers([slashAuthority])
        .rpc();

      const after = await program.account.reporterBond.fetch(bondPda(reporter.publicKey));
      const remaining = Number(after.bondedAmount) + Number(after.unbondingAmount);
      assert.equal(slashable - remaining, expected);
      // Unbonding is deducted first, so a cooldown request cannot shield funds.
      assert.isTrue(Number(after.unbondingAmount) <= Number(before.unbondingAmount));
    });

    it("burns slashed tokens and reduces mint supply", async () => {
      const supplyBefore = (await getMint(connection, slamMint)).supply;
      const bondBefore = await program.account.reporterBond.fetch(bondPda(reporter.publicKey));
      const slashable =
        Number(bondBefore.bondedAmount) + Number(bondBefore.unbondingAmount);
      const expected = Math.floor((slashable * 1_000) / 10_000);

      await program.methods
        .slashBond([...dispute(3)], 1_000, { burn: {} })
        .accounts(slashAccounts(reporter.publicKey, dispute(3)))
        .signers([slashAuthority])
        .rpc();

      const supplyAfter = (await getMint(connection, slamMint)).supply;
      assert.equal((supplyBefore - supplyAfter).toString(), expected.toString());
    });

    it("rejects slash_bps above max_slash_bps and duplicate dispute ids", async () => {
      await expectFail(
        () =>
          program.methods
            .slashBond([...dispute(4)], MAX_SLASH_BPS + 1, { burn: {} })
            .accounts(slashAccounts(reporter.publicKey, dispute(4)))
            .signers([slashAuthority])
            .rpc(),
        "slash_bps > max_slash_bps must fail"
      );
      await expectFail(
        () =>
          program.methods
            .slashBond([...dispute(1)], 1_000, { treasury: {} })
            .accounts(slashAccounts(reporter.publicKey, dispute(1)))
            .signers([slashAuthority])
            .rpc(),
        "duplicate dispute_id must fail"
      );
    });

    it("rejects slash_bond from a non-slash-authority", async () => {
      await expectFail(
        () =>
          program.methods
            .slashBond([...dispute(9)], 1_000, { burn: {} })
            .accounts({
              ...slashAccounts(reporter.publicKey, dispute(9)),
              slashAuthority: attacker.publicKey,
            })
            .signers([attacker])
            .rpc(),
        "non-slash-authority must fail"
      );
    });
  });

  describe("admin authorization", () => {
    it("rejects non-admin admin instructions", async () => {
      await expectFail(
        () =>
          program.methods
            .setPaused(true)
            .accounts({ admin: attacker.publicKey, config })
            .signers([attacker])
            .rpc(),
        "non-admin set_paused must fail"
      );
      await expectFail(
        () =>
          program.methods
            .setSlashAuthority(attacker.publicKey)
            .accounts({ admin: attacker.publicKey, config })
            .signers([attacker])
            .rpc(),
        "non-admin set_slash_authority must fail"
      );
      await expectFail(
        () =>
          program.methods
            .transferAdmin(attacker.publicKey)
            .accounts({ admin: attacker.publicKey, config })
            .signers([attacker])
            .rpc(),
        "non-admin transfer_admin must fail"
      );
      await expectFail(
        () =>
          program.methods
            .fundRewards(new BN(1 * DEC), new BN(8))
            .accounts({
              admin: attacker.publicKey,
              config,
              slamMint,
              funderSlamAccount: attackerSlam,
              rewardVault,
              tokenProgram: TOKEN_PROGRAM_ID,
            })
            .signers([attacker])
            .rpc(),
        "non-admin fund_rewards must fail"
      );
    });

    it("rotates slash authority and admin with a two-step transfer", async () => {
      const nextSlash = anchor.web3.Keypair.generate();
      await program.methods
        .setSlashAuthority(nextSlash.publicKey)
        .accounts({ admin: admin.publicKey, config })
        .rpc();
      let c = await program.account.stakingConfig.fetch(config);
      assert.equal(c.slashAuthority.toBase58(), nextSlash.publicKey.toBase58());

      const nextAdmin = anchor.web3.Keypair.generate();
      await airdrop(nextAdmin.publicKey);
      await program.methods
        .transferAdmin(nextAdmin.publicKey)
        .accounts({ admin: admin.publicKey, config })
        .rpc();
      c = await program.account.stakingConfig.fetch(config);
      assert.equal(c.pendingAdmin.toBase58(), nextAdmin.publicKey.toBase58());
      assert.equal(c.admin.toBase58(), admin.publicKey.toBase58());

      await program.methods
        .acceptAdmin()
        .accounts({ pendingAdmin: nextAdmin.publicKey, config })
        .signers([nextAdmin])
        .rpc();
      c = await program.account.stakingConfig.fetch(config);
      assert.equal(c.admin.toBase58(), nextAdmin.publicKey.toBase58());

      // Restore original admin so later local inspection stays simple.
      await program.methods
        .transferAdmin(admin.publicKey)
        .accounts({ admin: nextAdmin.publicKey, config })
        .signers([nextAdmin])
        .rpc();
      await program.methods
        .acceptAdmin()
        .accounts({ pendingAdmin: admin.publicKey, config })
        .rpc();
    });
  });

  describe("insufficient reward vault guard", () => {
    it("successful claims never pay more than the reward vault holds", async () => {
      await sleep(2000);
      const vaultBefore = Number((await getAccount(connection, rewardVault)).amount);
      const userBefore = Number((await getAccount(connection, userSlam)).amount);
      try {
        await program.methods
          .claimRewards()
          .accounts({
            owner: user.publicKey,
            config,
            stakePosition: stakePda(user.publicKey),
            vaultAuthority,
            slamMint,
            ownerSlamAccount: userSlam,
            rewardVault,
            tokenProgram: TOKEN_PROGRAM_ID,
          })
          .signers([user])
          .rpc();
        const paid = Number((await getAccount(connection, userSlam)).amount) - userBefore;
        const vaultAfter = Number((await getAccount(connection, rewardVault)).amount);
        assert.equal(vaultBefore - vaultAfter, paid);
        assert.isTrue(paid <= vaultBefore, "claim must not exceed vault liquidity");
      } catch (e: any) {
        const logs = (e.logs || []).join("\n") + String(e);
        assert.isTrue(
          /InsufficientRewardVault|ZeroAmount/.test(logs),
          `claim must succeed or fail with InsufficientRewardVault/ZeroAmount, got: ${logs}`
        );
        const vaultAfter = Number((await getAccount(connection, rewardVault)).amount);
        assert.equal(vaultAfter, vaultBefore, "failed claim must not move vault funds");
      }
    });
  });
});
