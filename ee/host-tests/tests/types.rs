//! The page's TypeScript types, `ee/app/src/proof.ts`, are generated from the proof model in
//! `crates/fearlezz-proof`, so the page and the host read one shape. This fails when the file
//! drifts from the model; `FEARLEZZ_WRITE_TYPES=1 cargo test --manifest-path ee/Cargo.toml
//! --test types` writes it again.

use std::fmt::Write as _;
use std::path::Path;

use fearlezz_proof::asked::{
    Link as AskedLink, LinkStands as AskedLinkStands, Shown as AskedShown,
    ShownPart as AskedShownPart, Standing as AskedStanding, Stands as AskedStands,
};
use fearlezz_proof::early::Early;
use fearlezz_proof::events::{
    Change, Home, Latest, Listed, Listing, Live, Run, RunCheck, RunState, Share, Snapshot, Source,
    Standing as ListedStanding, Turn, Waiting, Watched, Work, WorkChange,
};
use fearlezz_proof::findings::{Finding, Level};
use fearlezz_proof::floor::Weakening;
use fearlezz_proof::gone::{Gone, Renamed};
use fearlezz_proof::health::{
    CheckHealth, FailingTest, FlakyTest, Flip, Health, Lane, LaneCheck, Mark as HealthMark,
    RunHealth, Spend,
};
use fearlezz_proof::look::{
    Change as PictureChange, DiffLine, Films, Item as Picture, Look, Parts as PictureParts, Varies,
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
use fearlezz_proof::said::{
    Answer as SaidAnswer, Ask as SaidAsk, Mine, Named, NoteSeen, Refused, Said, Say, Saying, Undone,
};
use fearlezz_proof::starts::Start;
use fearlezz_proof::unshown::Unshown;
use fearlezz_proof::{Case, Check, Item, Pull, Ran, Red, Verdict};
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
        Start::decl(&cfg),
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
        Said::decl(&cfg),
        Named::decl(&cfg),
        Undone::decl(&cfg),
        Mine::decl(&cfg),
        SaidAsk::decl(&cfg),
        Saying::decl(&cfg),
        NoteSeen::decl(&cfg),
        Say::decl(&cfg),
        SaidAnswer::decl(&cfg),
        Refused::decl(&cfg),
        Review::decl(&cfg),
        AskedShown::decl(&cfg),
        AskedShownPart::decl(&cfg),
        AskedStands::decl(&cfg),
        AskedLinkStands::decl(&cfg),
        AskedLink::decl(&cfg),
        AskedStanding::decl(&cfg),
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
        Early::decl(&cfg),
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
        Turn::decl(&cfg),
        Source::decl(&cfg),
        RunCheck::decl(&cfg),
        Look::decl(&cfg),
        Picture::decl(&cfg),
        PictureChange::decl(&cfg),
        Varies::decl(&cfg),
        Films::decl(&cfg),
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
        Gone::decl(&cfg),
        Renamed::decl(&cfg),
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
    // The model's words the page says itself, so it never words them another way: the head over
    // what a proof does not show, and what a fix that is not proven does next.
    for (name, words) in [
        ("UNSHOWN_HEAD", Unshown::HEAD),
        ("RED_NEXT", fearlezz_proof::RED_NEXT),
        ("DID_NOT_RUN_FIX", fearlezz_proof::DID_NOT_RUN_FIX),
    ] {
        writeln!(text, "\nexport const {name} = {words:?};").unwrap();
    }
    let stands: Vec<String> = AskedStanding::ALL
        .iter()
        .map(|s| format!("{}: {:?}", serde_json::json!(s).as_str().unwrap(), s.word()))
        .collect();
    writeln!(
        text,
        "\nexport const ASKED_STANDS: Record<AskedStanding, string> = {{ {} }};",
        stands.join(", ")
    )
    .unwrap();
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
