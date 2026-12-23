//! The page's TypeScript types are generated from the models the host reads: `ee/app/src/proof.ts`
//! from the proof model in `crates/fearlezz-proof`, and `ee/app/src/track.ts` from the track
//! model in `crates/fearlezz-track`, so the page and the host read one shape. This fails when a
//! file drifts from its model; `FEARLEZZ_WRITE_TYPES=1 cargo test --manifest-path ee/Cargo.toml
//! --test types` writes them again.

use std::path::Path;

use fearlezz_proof::events::{
    Change, Home, Latest, Listed, Listing, Live, Run, RunCheck, RunState, Share, Snapshot, Source,
    Standing as ListedStanding, Waiting, Watched, Work, WorkChange,
};
use fearlezz_proof::findings::{Finding, Level};
use fearlezz_proof::floor::Weakening;
use fearlezz_proof::health::{
    CheckHealth, FailingTest, FlakyTest, Flip, Health, Lane, LaneCheck, Mark as HealthMark,
    RunHealth, Spend,
};
use fearlezz_proof::look::{
    Change as PictureChange, DiffLine, Item as Picture, Look, Parts as PictureParts,
};
use fearlezz_proof::media::{
    Comparison, Footage, Key as ChangeKey, Mark, Marks, Moment, Pair, Part as ChangePart, Section,
    Span, Spot, Timing, Verdict as Likeness,
};
use fearlezz_proof::notes::{Edit as NoteEdit, Note, NoteState, Region, Side as NoteSide};
use fearlezz_proof::review::{
    Accept, AskKind, ChangedSince, Job, LegJob, Merging, Missing as ReviewMissing,
    Picture as ReviewPicture, Review, Role, Standing as PictureStanding, State as ReviewState,
    Stuck, StuckCause, Title as ReviewTitle, Verdict as PictureVerdict, Viewer,
};
use fearlezz_proof::{Case, Check, Item, Pull, Ran, Red, Verdict};
use fearlezz_track as track;
use ts_rs::{Config, TS};

/// Every type the page reads, each declared once, those it uses after it.
fn declarations() -> String {
    // Every count and sequence number fits a JavaScript number by far.
    let cfg = Config::new().with_large_int("number");
    let decls = [
        Live::decl(&cfg),
        Listing::decl(&cfg),
        Home::decl(&cfg),
        Waiting::decl(&cfg),
        AskKind::decl(&cfg),
        Watched::decl(&cfg),
        Health::decl(&cfg),
        CheckHealth::decl(&cfg),
        RunHealth::decl(&cfg),
        HealthMark::decl(&cfg),
        Flip::decl(&cfg),
        FlakyTest::decl(&cfg),
        FailingTest::decl(&cfg),
        Spend::decl(&cfg),
        Lane::decl(&cfg),
        LaneCheck::decl(&cfg),
        fearlezz_proof::OnMain::decl(&cfg),
        Listed::decl(&cfg),
        ListedStanding::decl(&cfg),
        Latest::decl(&cfg),
        Snapshot::decl(&cfg),
        Change::decl(&cfg),
        WorkChange::decl(&cfg),
        Review::decl(&cfg),
        Stuck::decl(&cfg),
        Merging::decl(&cfg),
        StuckCause::decl(&cfg),
        ReviewState::decl(&cfg),
        ReviewTitle::decl(&cfg),
        ReviewPicture::decl(&cfg),
        ReviewMissing::decl(&cfg),
        LegJob::decl(&cfg),
        ChangedSince::decl(&cfg),
        PictureStanding::decl(&cfg),
        PictureVerdict::decl(&cfg),
        Accept::decl(&cfg),
        Note::decl(&cfg),
        NoteEdit::decl(&cfg),
        NoteSide::decl(&cfg),
        Region::decl(&cfg),
        NoteState::decl(&cfg),
        Weakening::decl(&cfg),
        Job::decl(&cfg),
        Viewer::decl(&cfg),
        Role::decl(&cfg),
        Share::decl(&cfg),
        Work::decl(&cfg),
        Pull::decl(&cfg),
        Run::decl(&cfg),
        RunState::decl(&cfg),
        Source::decl(&cfg),
        RunCheck::decl(&cfg),
        Look::decl(&cfg),
        Picture::decl(&cfg),
        PictureChange::decl(&cfg),
        PictureParts::decl(&cfg),
        DiffLine::decl(&cfg),
        Comparison::decl(&cfg),
        Likeness::decl(&cfg),
        Marks::decl(&cfg),
        Mark::decl(&cfg),
        Span::decl(&cfg),
        Timing::decl(&cfg),
        Moment::decl(&cfg),
        Pair::decl(&cfg),
        ChangePart::decl(&cfg),
        Spot::decl(&cfg),
        ChangeKey::decl(&cfg),
        Section::decl(&cfg),
        Footage::decl(&cfg),
        Check::decl(&cfg),
        Ran::decl(&cfg),
        Case::decl(&cfg),
        Finding::decl(&cfg),
        Level::decl(&cfg),
        Item::decl(&cfg),
        Red::decl(&cfg),
        Verdict::decl(&cfg),
    ];
    let mut text = String::from(
        "// Generated from crates/fearlezz-proof by ee/host-tests/tests/types.rs; do not edit.\n\
         // FEARLEZZ_WRITE_TYPES=1 cargo test --manifest-path ee/Cargo.toml --test types\n",
    );
    for decl in decls {
        text.push_str("\nexport ");
        text.push_str(&decl);
        text.push('\n');
    }
    text
}

/// Every type of the track model the board, inbox, efforts and recent pages read, each declared
/// once.
fn track_declarations() -> String {
    let cfg = Config::new().with_large_int("number");
    let decls = [
        track::Session::decl(&cfg),
        track::Standing::decl(&cfg),
        track::Need::decl(&cfg),
        track::SessionKey::decl(&cfg),
        track::Agent::decl(&cfg),
        track::Place::decl(&cfg),
        track::Report::decl(&cfg),
        track::Inbox::decl(&cfg),
        track::Group::decl(&cfg),
        track::Wait::decl(&cfg),
        track::Asker::decl(&cfg),
        track::WorkAsk::decl(&cfg),
        track::Taken::decl(&cfg),
        track::WaitKind::decl(&cfg),
        track::Question::decl(&cfg),
        track::Choice::decl(&cfg),
        track::Closes::decl(&cfg),
        track::Closed::decl(&cfg),
        track::Answer::decl(&cfg),
        track::Who::decl(&cfg),
        track::Where::decl(&cfg),
        track::Rule::decl(&cfg),
        track::FullSend::decl(&cfg),
        track::Requester::decl(&cfg),
        track::StatusAnswer::decl(&cfg),
        track::Tree::decl(&cfg),
        track::Row::decl(&cfg),
        track::Member::decl(&cfg),
        track::Rolled::decl(&cfg),
        track::Effort::decl(&cfg),
        track::Done::decl(&cfg),
        track::Finished::decl(&cfg),
        track::Source::decl(&cfg),
        track::Detail::decl(&cfg),
        track::Event::decl(&cfg),
        track::Happened::decl(&cfg),
        track::Link::decl(&cfg),
        track::LinkKind::decl(&cfg),
        track::LinkGroup::decl(&cfg),
        track::Attachment::decl(&cfg),
        track::Recent::decl(&cfg),
        track::Line::decl(&cfg),
        track::Station::decl(&cfg),
        track::StationKind::decl(&cfg),
        track::WorkFacts::decl(&cfg),
    ];
    let mut text = String::from(
        "// Generated from crates/fearlezz-track by ee/host-tests/tests/types.rs; do not edit.\n\
         // FEARLEZZ_WRITE_TYPES=1 cargo test --manifest-path ee/Cargo.toml --test types\n",
    );
    for decl in decls {
        text.push_str("\nexport ");
        text.push_str(&decl);
        text.push('\n');
    }
    text
}

/// Fails when the page's file `name` is not `wanted`, the declarations of `model`; writes it
/// instead with `FEARLEZZ_WRITE_TYPES` set.
fn written(name: &str, wanted: &str, model: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../app/src")
        .join(name);
    if std::env::var_os("FEARLEZZ_WRITE_TYPES").is_some() {
        std::fs::write(&path, wanted).unwrap();
        return;
    }
    let found = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        found == wanted,
        "{} drifted from the {model}; write it again with FEARLEZZ_WRITE_TYPES=1 cargo test \
         --manifest-path ee/Cargo.toml --test types",
        path.display()
    );
}

#[test]
fn the_pages_types_are_the_proof_model() {
    written("proof.ts", &declarations(), "proof model");
}

#[test]
fn the_board_pages_types_are_the_track_model() {
    written("track.ts", &track_declarations(), "track model");
}
