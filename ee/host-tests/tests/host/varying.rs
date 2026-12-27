//! A film that varies by itself asks nobody only while the three films its evidence was found in
//! are the very files the host holds: this run's before and after, and the one a push of the
//! default branch saved. Every film here is made up.

use super::*;

const SAVED: &[u8] = b"varying: the base, as main filmed it";

/// The three films evidence is found in.
struct Films {
    saved: &'static [u8],
    before: &'static [u8],
    after: &'static [u8],
}

impl Films {
    /// The files of the changed film.
    fn files(&self) -> [(&'static str, &'static [u8]); 2] {
        [(BEFORE, self.before), (AFTER, self.after)]
    }
}

const BEFORE: &str = "looks/screens/before/home.webm";
const AFTER: &str = "looks/screens/after/home.webm";

const FILMS: Films = Films {
    saved: SAVED,
    before: b"varying: the base, filmed by this run",
    after: b"varying: the change",
};

/// The films of the open page alone: what it hears depends on when the host first gets a file,
/// so no other test may send the same bytes meanwhile.
const LIVE: Films = Films {
    saved: b"varying live: the base, as main filmed it",
    before: b"varying live: the base, filmed by this run",
    after: b"varying live: the change",
};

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

/// What a case changes about the evidence.
type Edit = Box<dyn Fn(&mut Value)>;

/// The look of a film that changed against commit `base`, with evidence of main's run `run`
/// found in `films`, `edit` made to it.
fn look(films: &Films, base: &str, run: u64, edit: impl Fn(&mut Value)) -> Value {
    let mut film = film();
    film["before"] = json!(BEFORE);
    film["after"] = json!(AFTER);
    film["varies"]["run"] = json!(run);
    film["varies"]["commit"] = json!(base);
    film["varies"]["films"] = json!({
        "saved": sha256(films.saved),
        "before": sha256(films.before),
        "after": sha256(films.after),
    });
    edit(&mut film["varies"]);
    let mut look = look_of("screens", &[film]);
    look["base_commit"] = json!(base);
    look
}

/// The job that proves pull request `pull`.
fn job(pull: u64) -> Job {
    Job::pull("owner/review", pull, &format!("varying/{pull}"))
        .at(&commit(&format!("e{pull}")), 90_000 + pull)
}

/// A done run of pull request `pull` whose film is as `look` says.
fn changed(pull: u64, base: &str, run: u64, edit: impl Fn(&mut Value)) -> String {
    let files = FILMS.files().map(|(path, bytes)| (path, bytes.to_vec()));
    proven(
        &job(pull),
        &look(&FILMS, base, run, edit),
        &files,
        &json!({}),
    )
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
    // Main's run took the film, but it has not ended, so its proof may still say otherwise.
    let open = main.at(&base, 90_008);
    let run = open.open(&["screens"]);
    let path = "looks/screens/after/home.webm";
    let mut film = still("home.webm", "new", None, Some(path));
    film["kind"] = json!("film");
    let answer = open.finished_with_look(
        &run.id,
        &entry("screens", "passed"),
        &[(path, SAVED)],
        &look_of("screens", &[film]),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());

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
    let cases: Vec<(&str, Edit)> = vec![
        ("a film that run did not save", Box::new(of_file("saved"))),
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
    assert_eq!(standing(930), (true, false), "nobody is asked before");
    let writer = sign_in("writer-code", "/");
    let mut note = notes::ask("home.webm", "after", [0.1, 0.1, 0.2, 0.2], "Not this one");
    note["time"] = json!(1.5);
    let answer = say(&run, "notes", Some(&writer), &[], &note);
    assert_eq!(answer.status, 201, "{}", answer.text());
    let review = review_of(930);
    assert_eq!(review["state"], "needs_change", "{review:#}");
    assert_eq!(standing(930), (true, false), "it still varies by itself");
}

/// What an open page hears of the film of pull request `pull` as its check ends and as its run
/// is done: whether the evidence comes with each, and whether nothing shows the feature.
fn heard(pull: u64, base: &str, edit: impl Fn(&mut Value)) -> (bool, bool, bool) {
    let (job, look) = (job(pull), look(&LIVE, base, 90_010, edit));
    let files = LIVE.files();
    let run = job.open(&["screens"]);
    let mut browser = listening(pull);
    let ended = entry("screens", "passed");
    let answer = job.finished_with_look(&run.id, &ended, &files, &look);
    assert_eq!(answer.status, 200, "{}", answer.text());
    for (_, bytes) in files {
        job.send(bytes);
    }
    let claim = json!({"claim": "feature", "untested": ["src/lib.rs"]});
    let answer = job.close_with(&run.id, &[ended], &[look], &files, &claim);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let finished = hear(&mut browser, "c.kind === 'finished' && c.look");
    let done = hear(&mut browser, "c.kind === 'done'");
    let varies = |look: &Value| look["items"][0]["varies"].is_object();
    (
        varies(&finished["look"]),
        varies(&done["looks"][0]),
        done.get("unshown").is_some(),
    )
}

/// The page of pull request `pull`, open, which keeps what it hears.
fn listening(pull: u64) -> browser::Browser {
    let page = format!("/owner/review/pull/{pull}");
    let mut browser = browser::Browser::start();
    browser.open(&format!("{}{page}", world().worker.url));
    browser.wait_for(&format!(
        "location.pathname === '{page}' && document.readyState === 'complete'"
    ));
    browser.eval(&format!(
        "new Promise((done) => {{ window.seen = []; \
         const socket = new WebSocket(`ws://${{location.host}}/live{page}`); \
         socket.onmessage = (m) => window.seen.push(JSON.parse(m.data)); \
         socket.onopen = () => done(true); }})",
    ));
    browser.wait_for("window.seen.length > 0");
    browser
}

/// The first change `browser` heard, or still hears, that is as `which` says of `c`.
fn hear(browser: &mut browser::Browser, which: &str) -> Value {
    let event = format!("window.seen.map((m) => m.change ?? m).find((c) => {which})");
    browser.wait_for(&format!("!!{event}"));
    browser.eval(&event)
}

pub(crate) fn an_open_page_hears_only_evidence_of_files_the_host_knows() {
    let base = commit("ba5ea");
    let main = Job::push("owner/review", "main").at(&base, 90_010);
    saved(&main, "passed", LIVE.saved);
    // A film that varies by itself shows no feature; one a person looks at may.
    assert_eq!(
        heard(931, &base, |_| {}),
        (true, true, true),
        "the very same files"
    );
    let other = |v: &mut Value| v["films"]["saved"] = json!(sha256(b"varying live: another film"));
    assert_eq!(
        heard(932, &base, other),
        (false, false, false),
        "a film main did not save"
    );
}

/// A gate says that no picture shows its claim by the evidence its legs found, which it cannot
/// check. While the host believes it the page warns of the claim; where the host asks a person
/// to look at the film it does not, live and read later alike.
pub(crate) fn a_gate_warns_of_a_claim_only_while_the_host_believes_its_legs() {
    let base = commit("ba5eb");
    let main = Job::push("owner/review", "main").at(&base, 90_011);
    saved(&main, "passed", SAVED);
    let unknown = |v: &mut Value| v["films"]["saved"] = json!(sha256(b"varying: another film"));
    let cases: [(u64, Edit, bool); 2] = [
        (933, Box::new(|_| {}), true),
        (934, Box::new(unknown), false),
    ];
    for (pull, edit, warns) in cases {
        let leg = job(pull).leg("linux", &["linux"]);
        let files = FILMS.files().map(|(path, bytes)| (path, bytes.to_vec()));
        let look = look(&FILMS, &base, 90_011, edit);
        proven(&leg, &look, &files, &json!({"leg": "linux"}));
        let gate = leg.gate(&["linux"]);
        let run = gate.open(&[]);
        let mut browser = listening(pull);
        let claim = json!({"claim": "feature", "untested": ["src/lib.rs"], "seen": false});
        let answer = gate.close_with(&run.id, &[entry("screens", "passed")], &[], &[], &claim);
        assert_eq!(answer.status, 200, "{}", answer.text());
        let done = hear(&mut browser, "c.kind === 'done'");
        assert_eq!(done.get("unshown").is_some(), warns, "{pull}: {done:#}");
        let waits = review_of(pull)["state"] == "waits";
        assert_eq!(waits, !warns, "{pull}: a person is asked, or warned of");
        let shown = live(&format!("/owner/review/pull/{pull}"), &[]).json();
        assert_eq!(shown["runs"][0]["id"], run.id.as_str(), "{shown:#}");
        let said = shown["runs"][0].get("unshown").is_some();
        assert_eq!(said, warns, "{pull}: {shown:#}");
    }
}
