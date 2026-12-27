//! A film that varies by itself asks nobody only while the three films its evidence was found in
//! are the very files the host holds: this run's before and after, and the one a push of the
//! default branch saved. Every film here is made up.

use super::*;

const BEFORE: &[u8] = b"varying: the base, filmed by this run";
const AFTER: &[u8] = b"varying: the change";
const SAVED: &[u8] = b"varying: the base, as main filmed it";

/// The film of the cases the proof model and the page answer too, which varies by itself.
fn film() -> Value {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/fearlezz/tests/fixtures/compare/varies.json"
    );
    let cases: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    cases["film"].clone()
}

/// A done run of `job` whose check `screens` ended `outcome` with film `home.webm` of `bytes`.
fn saved(job: &Job, outcome: &str, bytes: &[u8]) {
    let path = "looks/screens/after/home.webm";
    let mut film = still("home.webm", "new", None, Some(path));
    film["kind"] = json!("film");
    let look = look_of("screens", &[film]);
    let ended = entry("screens", outcome);
    let run = job.open(&["screens"]);
    let answer = job.finished_with_look(&run.id, &ended, &[(path, bytes)], &look);
    assert_eq!(answer.status, 200, "{}", answer.text());
    job.send(bytes);
    let answer = job.close(&run.id, &[ended], &[look], &[(path, bytes)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
}

/// A done run of pull request `pull` whose film changed against commit `base`, with evidence of
/// main's run `run`, `edit` made to it.
fn changed(pull: u64, base: &str, run: u64, edit: impl Fn(&mut Value)) -> String {
    let mut film = film();
    film["before"] = json!("looks/screens/before/home.webm");
    film["after"] = json!("looks/screens/after/home.webm");
    film["varies"]["run"] = json!(run);
    film["varies"]["commit"] = json!(base);
    film["varies"]["films"] = json!({
        "saved": sha256(SAVED), "before": sha256(BEFORE), "after": sha256(AFTER),
    });
    edit(&mut film["varies"]);
    let mut look = look_of("screens", &[film]);
    look["base_commit"] = json!(base);
    let files = [
        ("looks/screens/before/home.webm", BEFORE.to_vec()),
        ("looks/screens/after/home.webm", AFTER.to_vec()),
    ];
    let job = Job::pull("owner/review", pull, &format!("varying/{pull}"))
        .at(&commit(&format!("e{pull}")), 90_000 + pull);
    proven(&job, &look, &files, &json!({}))
}

/// Whether the page gets the evidence of the film of `pull`, and whether its review waits.
fn standing(pull: u64) -> (bool, bool) {
    let review = review_of(pull);
    let snapshot = live(&format!("/owner/review/pull/{pull}"), &[]).json();
    let film = &snapshot["runs"][0]["checks"][0]["look"]["items"][0];
    assert_eq!(film["name"], "home.webm", "{snapshot:#}");
    (film["varies"].is_object(), review["state"] == "waits")
}

pub(crate) fn a_film_varies_by_itself_only_as_the_very_files_the_host_knows() {
    let main = Job::push("owner/review", "main");
    let base = commit("ba5e1");
    saved(&main.at(&base, 90_001), "passed", SAVED);
    // The same film, but not one main's own passing proof of that commit saved.
    let side = Job::push("owner/review", "varying/side");
    saved(&side.at(&base, 90_002), "passed", SAVED);
    saved(&main.at(&base, 90_003), "failed", SAVED);
    saved(&main.at(&commit("ba5e2"), 90_004), "passed", SAVED);
    saved(
        &main.at(&base, 90_005).by("workflow_dispatch"),
        "passed",
        SAVED,
    );
    saved(
        &main.at(&base, 90_006).naming(&commit("ba5e3")),
        "passed",
        SAVED,
    );
    // Another film, as long and as large by what the evidence says of it.
    saved(&main.at(&base, 90_007), "passed", b"varying: another film");
    // Main's run that still runs has not shown its film yet.
    main.at(&base, 90_008).open(&["screens"]);

    let run = changed(901, &base, 90_001, |_| {});
    assert_eq!(standing(901), (true, false), "the very same three files");
    let writer = sign_in("writer-code", "/");
    let right = looks_right("home.webm");
    let answer = say(&run, "verdicts", Some(&writer), &[], &right);
    assert_eq!(answer.status, 409, "nobody is asked: {}", answer.text());

    let of_run = |run: u64| move |v: &mut Value| v["run"] = json!(run);
    let of_file = |which: &'static str| {
        move |v: &mut Value| v["films"][which] = json!(sha256(b"varying: another film"))
    };
    let cases: Vec<(&str, Box<dyn Fn(&mut Value)>)> = vec![
        ("a film main did not save", Box::new(of_file("saved"))),
        ("another before", Box::new(of_file("before"))),
        ("another after", Box::new(of_file("after"))),
        (
            "evidence that names no files",
            Box::new(|v| v["films"] = Value::Null),
        ),
        ("a run nobody knows", Box::new(of_run(90_099))),
        ("a run of another branch", Box::new(of_run(90_002))),
        ("a run whose check failed", Box::new(of_run(90_003))),
        ("a run of another commit", Box::new(of_run(90_004))),
        ("a run no push started", Box::new(of_run(90_005))),
        ("a run another commit started", Box::new(of_run(90_006))),
        ("a run that saved another film", Box::new(of_run(90_007))),
        ("a run that is not done", Box::new(of_run(90_008))),
    ];
    let mut wrong = Vec::new();
    for (pull, (what, edit)) in (902..).zip(cases) {
        let run = changed(pull, &base, 90_001, edit);
        let stands = standing(pull);
        let answer = say(&run, "verdicts", Some(&writer), &[], &right);
        if stands != (false, true) || answer.status != 201 {
            wrong.push(format!("{what}: {stands:?}, {}", answer.status));
        }
    }
    assert_eq!(wrong, [""; 0], "a person is asked");
}

pub(crate) fn an_open_note_holds_a_film_that_varies_by_itself() {
    let base = commit("ba5e9");
    let main = Job::push("owner/review", "main").at(&base, 90_009);
    saved(&main, "passed", SAVED);
    let run = changed(930, &base, 90_009, |_| {});
    let writer = sign_in("writer-code", "/");
    let mut note = notes::ask("home.webm", "after", [0.1, 0.1, 0.2, 0.2], "Not this one");
    note["time"] = json!(1.5);
    let answer = say(&run, "notes", Some(&writer), &[], &note);
    assert_eq!(answer.status, 201, "{}", answer.text());
    let review = review_of(930);
    assert_eq!(review["state"], "needs_change", "{review:#}");
}
