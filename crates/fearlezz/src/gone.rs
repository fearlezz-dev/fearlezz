//! The tests that passed on the base commit and no longer run (the model is
//! [`fearlezz_proof::gone`]), compared only with a pass of exactly the base commit's inputs
//! that is there already: the base branch's CI proof in the gate, an earlier result on this
//! machine otherwise. It starts no run, so without one nothing is said.

use anyhow::Result;

use crate::Ctx;
use crate::config::Check;
use crate::proof;
use crate::state::Worktree;
use crate::store::Outcome;
use fearlezz_proof::Ran;
use fearlezz_proof::gone::{Gone, Named};

/// The key of `check`'s inputs on the base commit.
fn base_key(ctx: &Ctx, wt: &Worktree, check: &Check) -> Result<String> {
    let base = ctx.bases.at(&wt.git, &wt.base)?;
    Ok(base.plain(&ctx.config)?.wt.inputs(check)?.key)
}

/// Notes in `entry`, a pass of `check` that ran for this change, which tests are gone since the
/// base branch's CI proof, when that proof read the base commit's inputs on its platform.
pub(crate) fn in_gate(
    ctx: &Ctx,
    wt: &Worktree,
    reuse: &crate::legs::Reuse,
    check: &Check,
    entry: &mut proof::Check,
) -> Result<()> {
    // A reused pass is the base branch's own, so it lost nothing.
    // One that failed may have stopped before it ran them all.
    if entry.outcome != Ran::Passed || entry.cases.is_empty() || entry.reused.is_some() {
        return Ok(());
    }
    let key = base_key(ctx, wt, check)?;
    // The same inputs run the same tests.
    if entry.key.as_ref() == Some(&key) {
        return Ok(());
    }
    if let Some(before) = reuse.pass(&check.id, entry.platform.as_deref(), &key) {
        let before = Named {
            count: before.tests,
            cases: &before.cases,
            skipped: &before.skipped,
        };
        note(entry, before);
    }
    Ok(())
}

/// The same for a run on this machine, against its newest pass of the base commit's inputs.
pub(crate) fn here(
    ctx: &Ctx,
    wt: &Worktree,
    check: &Check,
    proof: &mut proof::Proof,
) -> Result<()> {
    let Some(entry) = proof.check_mut(&check.id).filter(|c| !c.cases.is_empty()) else {
        return Ok(());
    };
    let key = base_key(ctx, wt, check)?;
    // The same inputs run the same tests, and an unstable check does not say which those are.
    if entry.key.as_ref() == Some(&key) || ctx.store.unstable(check, &key) {
        return Ok(());
    }
    // One that may hide an unread report still names tests that ran.
    let results = ctx.store.stored(&key);
    let newest = results.iter().rev().find(|r| r.outcome == Outcome::Passed);
    if let Some(before) = newest {
        let before = Named {
            count: before.tests,
            cases: &before.cases,
            skipped: &before.skipped,
        };
        note(entry, before);
    }
    Ok(())
}

fn note(entry: &mut proof::Check, before: Named<'_>) {
    let now = Named {
        count: entry.tests,
        cases: &entry.cases,
        skipped: &entry.skipped,
    };
    entry.gone = Gone::of(before, now);
    for line in entry.gone.iter().flat_map(|g| g.renames(&entry.name())) {
        println!("{line}");
    }
}
