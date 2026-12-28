//! What was asked of this piece of work, as its journal tells it: the agent writes the list
//! with `fearlezz say asked` and `say part`, and where each part stands is derived from what
//! the checks showed on the code as it is now (the model and its rules are
//! `fearlezz_proof::asked`). It never holds the work.

use anyhow::{Context as _, Result, bail};
use fearlezz_proof::asked::{Asked, Link, MAX_LINES, MAX_PARTS, MAX_TEXT, Part, Seen, plain};
use fearlezz_proof::look::Look;
use fearlezz_proof::review::Picture;

use crate::Ctx;
use crate::journal::{Event, Journal};
use crate::proof::{self, Away};
use crate::state::{Next, Worktree, latest_ran};
use crate::store::{AgainstBase, Looked, Outcome};

/// How the agent says it, for `next:` and `fix:` lines.
pub(crate) const SAY: &str =
    "fearlezz say asked \"<what it is for>\" \"<what should change>\" ..., at most 5 parts";

/// The list `journal` holds, if the agent wrote one.
pub(crate) fn of(journal: &Journal) -> Option<Asked> {
    let mut list: Option<Asked> = None;
    for entry in &journal.entries {
        match &entry.event {
            Event::Asked { purpose, parts } => {
                list = Some(Asked {
                    purpose: purpose.clone(),
                    parts: parts.iter().map(|p| Part::new(p)).collect(),
                });
            }
            Event::PartAdded { text, by } => {
                if let Some(list) = &mut list {
                    list.parts.push(Part {
                        links: by.clone(),
                        ..Part::new(text)
                    });
                }
            }
            Event::PartChanged {
                part,
                text,
                by,
                dropped,
            } => {
                let found = list
                    .as_mut()
                    .and_then(|l| l.parts.get_mut(part.checked_sub(1)?));
                let Some(found) = found else { continue };
                if let Some(text) = text {
                    let was = std::mem::replace(&mut found.text, text.clone());
                    found.was.push(was);
                }
                if let Some(by) = by {
                    found.links.clone_from(by);
                }
                if dropped.is_some() {
                    found.dropped.clone_from(dropped);
                }
            }
            Event::Ran { .. }
            | Event::Stage { .. }
            | Event::Wait { .. }
            | Event::Note { .. }
            | Event::Pointed { .. }
            | Event::Read { .. }
            | Event::Yes { .. }
            | Event::Retired => {}
        }
    }
    list
}

/// `fearlezz say asked`: starts the list of this work.
pub(crate) fn say(ctx: &Ctx, purpose: &str, parts: &[String]) -> Result<()> {
    let mut journal = ctx.journal()?;
    if journal.name == ctx.config.base {
        bail!(
            "{} is the base branch, whose journal is no piece of work; start a branch first \
             (git switch -c <name>), then say what was asked there",
            journal.name
        );
    }
    if of(&journal).is_some() {
        bail!(
            "this work already says what was asked, and its old words stay visible; change a \
             part with fearlezz say part <number> --text \"<new words>\" or --drop \"<why>\", add \
             one with fearlezz say part \"<what should change>\""
        );
    }
    within(parts.len())?;
    let event = Event::Asked {
        purpose: worded(purpose)?,
        parts: parts.iter().map(|p| worded(p)).collect::<Result<_>>()?,
    };
    // Read before anything is kept, so what fails here can be said again.
    let ran = Ran::read(ctx, &journal)?;
    journal.append(ctx.now, event)?;
    ran.show(ctx, &journal);
    next(
        ctx,
        &journal,
        "show the developer this list in your own reply, then build it",
    )
}

/// How a part changes, as `fearlezz say part` was told.
pub(crate) struct Told {
    /// The number of a part, or the words of a new one.
    pub part: String,
    pub by: Vec<String>,
    pub text: Option<String>,
    pub drop: Option<String>,
}

/// `fearlezz say part`: adds a part, or changes, links or drops the one with that number.
pub(crate) fn say_part(ctx: &Ctx, told: &Told) -> Result<()> {
    let mut journal = ctx.journal()?;
    let list = of(&journal)
        .with_context(|| format!("this work does not say what was asked yet: {SAY}"))?;
    let open = list.parts.iter().filter(|p| p.dropped.is_none()).count();
    let by = told
        .by
        .iter()
        .map(|l| link(ctx, l))
        .collect::<Result<Vec<_>>>()?;
    if by.len() > MAX_LINES {
        bail!("a part takes at most {MAX_LINES} links; name what shows it best");
    }
    let text = told.text.as_deref().map(worded).transpose()?;
    let dropped = told.drop.as_deref().map(worded).transpose()?;
    // Only a link the developer need not hear of; the words are what they agreed to.
    let words_changed = text.is_some() || dropped.is_some() || told.part.parse::<usize>().is_err();
    let event = if let Ok(number) = told.part.parse::<usize>() {
        let part = number
            .checked_sub(1)
            .and_then(|i| list.parts.get(i))
            .with_context(|| {
                format!("there is no part {number}; fearlezz --asked shows them by number")
            })?;
        if part.dropped.is_some() {
            bail!(
                "part {number} was dropped and stays so; add it again with fearlezz say part \
                 \"{}\"",
                part.text
            );
        }
        if text.is_none() && dropped.is_none() && by.is_empty() {
            bail!(
                "say what changes about part {number}: --by \"<check>: <test or picture>\", \
                 --text \"<new words>\" or --drop \"<why>\""
            );
        }
        Event::PartChanged {
            part: number,
            text,
            by: (!by.is_empty()).then_some(by),
            dropped,
        }
    } else {
        if text.is_some() || dropped.is_some() {
            bail!(
                "--text and --drop change a part there is: name it by its number, which \
                 fearlezz --asked shows"
            );
        }
        within(open + 1)?;
        Event::PartAdded {
            text: worded(&told.part)?,
            by,
        }
    };
    let ran = Ran::read(ctx, &journal)?;
    journal.append(ctx.now, event)?;
    ran.show(ctx, &journal);
    if words_changed {
        return next(
            ctx,
            &journal,
            "tell the developer what changed in this list, then go on",
        );
    }
    println!("next: {}", ctx.view(&journal)?.next);
    Ok(())
}

/// Ends with `line`, unless the developer has a question to answer first.
fn next(ctx: &Ctx, journal: &Journal, line: &str) -> Result<()> {
    let shown = ctx.view(journal)?.next;
    if matches!(shown, Next::Waiting(_)) {
        println!("next: {shown}");
    } else {
        println!("next: {line}");
    }
    Ok(())
}

/// `fearlezz --asked`: where each part stands, and the block for the pull request.
pub(crate) fn see(ctx: &Ctx) -> Result<()> {
    let journal = ctx.journal()?;
    let Some(list) = Ran::read(ctx, &journal)?.show(ctx, &journal) else {
        println!("no list of what was asked");
        println!("next: {SAY}");
        return Ok(());
    };
    println!("\nfor the pull request's description:\n");
    print!("{}", list.block());
    println!(
        "next: keep that block in the pull request's description as it is; link what shows a \
         part with fearlezz say part <number> --by \"<check>: <test or picture>\""
    );
    Ok(())
}

/// What the latest run of every check showed of the code as it is now.
struct Ran {
    checks: Vec<proof::Check>,
    looks: Vec<Look>,
}

impl Ran {
    /// Reads it from the runs in `journal`. One that ran on other inputs says nothing about
    /// the code as it is, so it counts as not run.
    fn read(ctx: &Ctx, journal: &Journal) -> Result<Ran> {
        let mut wt: Worktree = ctx.worktree()?;
        let mut checks = Vec::new();
        let mut looks = Vec::new();
        for check in &ctx.config.checks {
            let stage = ctx.config.stages.name(check.stage);
            let result = match latest_ran(journal, &check.id) {
                Some(ran) if ran.key == wt.inputs(check)?.key => ctx.store.get(ran.key, ran.result),
                _ => None,
            };
            let Some(result) = result.filter(|r| !r.may_be_unread(check)) else {
                let away = Away::Skipped("it has not run on this code".into());
                checks.push(proof::not_run(check, stage, &away));
                continue;
            };
            let against = AgainstBase::of(&result, &wt.base).unwrap_or_default();
            if result.outcome == Outcome::Passed
                && let Some(Looked::At(dir)) = &against.look
            {
                looks.extend(crate::look::saved(dir));
            }
            checks.push(proof::Check {
                unstable: ctx.store.unstable(check, &result.key),
                red: against.red.and_then(|m| m.red),
                ..proof::ran(check, stage, &result, None)
            });
        }
        Ok(Ran { checks, looks })
    }

    /// Prints the list in `journal` with where each part stands, and gives it back.
    fn show(&self, ctx: &Ctx, journal: &Journal) -> Option<Asked> {
        let list = of(journal)?;
        // The host is asked only when a part links to something a person can have looked at.
        let looked_at = list.parts.iter().any(|p| {
            p.dropped.is_none()
                && p.links
                    .iter()
                    .any(|l| self.looks.iter().any(|k| k.check == l.check))
        });
        let pictures = if looked_at { pictures(ctx) } else { Vec::new() };
        let seen = Seen {
            checks: &self.checks.iter().collect::<Vec<_>>(),
            looks: &self.looks.iter().collect::<Vec<_>>(),
            pictures: &pictures,
            pending: &[],
            lost: &[],
            going: false,
        };
        println!("asked: {}", list.purpose);
        for (i, part) in list.parts.iter().enumerate() {
            let stands = seen.part(part);
            let word = match (&stands, &part.dropped) {
                (Some(stands), _) => stands.standing.word().to_owned(),
                (None, why) => format!("dropped, {}", why.as_deref().unwrap_or_default()),
            };
            println!("  {}. {}: {word}", i + 1, part.text);
            for was in &part.was {
                println!("     was: {was}");
            }
            for link in stands.iter().flat_map(|s| &s.links) {
                println!("     {}: {}", link.link, link.why);
            }
        }
        Some(list)
    }
}

/// What a person said of the pictures of exactly this commit, when the CLI is signed in to
/// the proof host and it answers in time.
fn pictures(ctx: &Ctx) -> Vec<Picture> {
    let (Ok(head), Ok(true)) = (ctx.git.head(), ctx.git.committed()) else {
        return Vec::new();
    };
    crate::feedback::review(&ctx.git, &ctx.host_url())
        .filter(|r| r.head == head)
        .map(|r| r.pictures)
        .unwrap_or_default()
}

/// A link to a check this repository has.
fn link(ctx: &Ctx, text: &str) -> Result<Link> {
    let link = Link::parse(&worded(text)?).context("a link names a check")?;
    let ids: Vec<&str> = ctx.config.checks.iter().map(|c| c.id.as_str()).collect();
    if !ids.contains(&link.check.as_str()) {
        bail!(
            "there is no check \"{}\"; a link is \"<check>: <test or picture>\", and the checks \
             are {}",
            link.check,
            ids.join(", ")
        );
    }
    Ok(link)
}

/// `text` as the list keeps it: some words, short enough that none are cut.
fn worded(text: &str) -> Result<String> {
    let text = plain(text);
    if text.is_empty() {
        bail!("the words are empty; say it in one short line");
    }
    if text.chars().count() > MAX_TEXT {
        bail!("say it in one short line, {MAX_TEXT} characters at most: {text}");
    }
    Ok(text)
}

/// Refuses more parts than a person reads at a glance.
fn within(open: usize) -> Result<()> {
    if open > MAX_PARTS {
        bail!(
            "a list takes at most {MAX_PARTS} parts, so a person reads it at a glance; say it in \
             fewer, or drop one first with fearlezz say part <number> --drop \"<why>\""
        );
    }
    Ok(())
}
