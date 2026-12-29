//! A film that varies by itself asks nobody only while the three films its evidence was found in
//! are the very files the host holds: this run's before and after, and the one a push of the
//! default branch saved. Every film here is made up.

use super::*;

use fearlezz_proof::asked::Asked;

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

/// A part of what was asked that a film should show stands by the evidence the host believes: a
/// film that varies by itself shows no part, and one a person is asked about waits for them, also
/// while its evidence only cannot be read.
pub(crate) fn a_part_linked_to_a_film_stands_by_the_evidence_the_host_believes() {
    let base = commit("ba5f7");
    let main = Job::push("owner/review", "main").at(&base, 90_024);
    saved(&main, "passed", SAVED);
    let body = Asked {
        purpose: "It moves".into(),
        parts: vec![asked::part("The card slides", &["screens: home.webm"])],
    }
    .block();
    let filmed = |pull: u64, edit: Edit| {
        let (head, branch) = (commit(&format!("e{pull}")), format!("varying/{pull}"));
        asked::described("opened", pull, &branch, &head, Some(&body));
        let run = changed(pull, &base, 90_024, edit);
        observed_again(pull);
        run
    };
    let part = |pull: u64, standing: &str, why: &str| {
        let asked = asked::asked_of(&format!("/owner/review/pull/{pull}"));
        assert_eq!(asked::stands(&asked), [standing], "{why}: {asked:#}");
    };

    filmed(954, Box::new(|_| {}));
    part(954, "weak", "the base shows the same by itself");
    unreadable(&base, || {
        observed_again(954);
        part(954, "waits", "nothing says it varies by itself");
    });
    observed_again(954);
    part(954, "weak", "the evidence is back");

    let another = |v: &mut Value| v["films"]["saved"] = json!(sha256(b"varying: another film"));
    let run = filmed(955, Box::new(another));
    part(955, "waits", "its evidence is of another film");
    let writer = sign_in("writer-code", "/");
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right("home.webm"),
    );
    assert_eq!(answer.status, 201, "{}", answer.text());
    part(955, "shown", "a person said it looks right");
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
    unreadable(&base, || {
        assert_eq!(
            heard(915, &base, |_| {}),
            (false, false, false),
            "films that cannot be read"
        );
    });
}

/// Does `then` while what main's run of `base` saved cannot be read, so asking for it fails.
fn unreadable(base: &str, then: impl FnOnce()) {
    let set = |look: &str| {
        let run = format!("SELECT id FROM runs WHERE head = '{base}' AND event = 'push'");
        let of = format!("UPDATE checks SET look = {look} WHERE run IN ({run})");
        world().worker.sql(&of);
    };
    set("'x' || look");
    then();
    set("substr(look, 2)");
}

/// Evidence only says that nobody needs to look. When the host cannot read what it is checked
/// against, the run is done all the same and a person is asked; once it can, the page has it back,
/// with the warning that nothing shows the claim.
pub(crate) fn a_run_is_done_and_asks_though_its_evidence_cannot_be_read() {
    let base = commit("ba5ee");
    let main = Job::push("owner/review", "main").at(&base, 90_014);
    saved(&main, "passed", SAVED);
    let warned = || {
        let shown = live("/owner/review/pull/914", &[]).json();
        assert_eq!(shown["runs"][0]["state"], "done", "{shown:#}");
        shown["runs"][0].get("unshown").is_some()
    };
    let head = commit("e914");
    let opened = pull_request("opened", 914, "varying/914", &head);
    webhook("pull_request", &opened);
    unreadable(&base, || {
        let files = FILMS.files().map(|(path, bytes)| (path, bytes.to_vec()));
        let look = look(&FILMS, &base, 90_014, |_| {});
        let claim = json!({"claim": "feature", "untested": ["src/lib.rs"]});
        proven(&job(914), &look, &files, &claim);
        assert_eq!(standing(914), (false, true), "a person is asked");
        assert!(!warned(), "that person may see the change");
        assert!(looks_again_soon(914), "it does not wait for the next hour");
    });
    assert!(standing(914).0, "the page has the evidence back");
    assert!(warned(), "and nothing shows the claim");
    observed_again(914);
    assert_eq!(standing(914), (true, false), "and nobody is asked any more");
}

/// Whether the work of pull request `pull` is due within ten minutes, not in an hour as one is
/// that waits for a person or for nothing.
fn looks_again_soon(pull: u64) -> bool {
    observed_pull(pull);
    let due = format!(
        "SELECT due - unixepoch() AS due FROM works WHERE repo = 'owner/review' AND pull = {pull}"
    );
    let due = world().worker.query(&due);
    due[0]["due"].as_f64().is_some_and(|due| due <= 600.0)
}

/// Observes the work of pull request `pull` now, which derives its review again.
fn observed_again(pull: u64) {
    let sweep = Sweep::hold();
    overdue_where(&format!("repo = 'owner/review' AND pull = {pull}"));
    let answer = sweep.run();
    assert_eq!(answer.status, 200, "{}", answer.text());
    observed_pull(pull);
}

/// A review that passed never rests on evidence the host cannot read: a person is asked, though
/// no yes is taken on what may ask nobody, and it passes again by the evidence alone.
pub(crate) fn a_passed_review_never_rests_on_evidence_that_cannot_be_read() {
    let base = commit("ba5ef");
    let main = Job::push("owner/review", "main").at(&base, 90_015);
    saved(&main, "passed", SAVED);
    let (head, branch) = (commit("e916"), "varying/916");
    webhook("pull_request", &pull_request("opened", 916, branch, &head));
    let run = changed(916, &base, 90_015, |_| {});
    observed_again(916);
    assert_eq!(review_of(916)["state"], "approved", "it varies by itself");
    assert!(!looks_again_soon(916), "nothing is wrong");
    let writer = sign_in("writer-code", "/");
    unreadable(&base, || {
        observed_again(916);
        assert_eq!(standing(916), (false, true), "a person is asked");
        assert!(looks_again_soon(916), "and it is read again soon");
        let right = looks_right("home.webm");
        let answer = say(&run, "verdicts", Some(&writer), &[], &right);
        assert_eq!(answer.status, 500, "no yes is taken: {}", answer.text());
        assert_eq!(standing(916), (false, true), "so it still waits");
    });
    observed_again(916);
    assert_eq!(standing(916), (true, false), "the page has it back");
    let shown = live("/owner/review/pull/916", &[]).json();
    assert!(
        shown.get("verdicts").is_none(),
        "nobody said yes: {shown:#}"
    );
    assert!(!looks_again_soon(916), "all is well again");
}

/// The done leg of pull request `pull`, whose film is as `look` says, and the job of its gate.
fn split(pull: u64, base: &str, run: u64, edit: impl Fn(&mut Value)) -> (String, Job) {
    let leg = job(pull).leg("linux", &["linux"]);
    let files = FILMS.files().map(|(path, bytes)| (path, bytes.to_vec()));
    let look = look(&FILMS, base, run, edit);
    let done = proven(&leg, &look, &files, &json!({"leg": "linux"}));
    (done, leg.gate(&["linux"]))
}

/// Ends run `run` of `gate`, which says that no picture and no test shows its claim.
fn unseen(gate: &Job, run: &str) {
    let claim = json!({"claim": "feature", "untested": ["src/lib.rs"], "seen": false});
    let answer = gate.close_with(run, &[entry("screens", "passed")], &[], &[], &claim);
    assert_eq!(answer.status, 200, "{}", answer.text());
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
        let (_, gate) = split(pull, &base, 90_011, edit);
        let run = gate.open(&[]);
        let mut browser = listening(pull);
        unseen(&gate, &run.id);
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

/// What the legs' looks say is for a warning alone: when they do not read back, the gate's
/// result is kept all the same, with the warning as the gate gave it.
pub(crate) fn a_gate_is_done_though_its_legs_cannot_be_read() {
    let base = commit("ba5ec");
    saved(
        &Job::push("owner/review", "main").at(&base, 90_012),
        "passed",
        SAVED,
    );
    let another = |v: &mut Value| v["films"]["saved"] = json!(sha256(b"varying: another film"));
    let (leg, gate) = split(935, &base, 90_012, another);
    let run = gate.open(&[]);
    let mut browser = listening(935);
    let sql = |set: &str| {
        let of = format!("UPDATE checks SET look = {set} WHERE run = '{leg}'");
        world().worker.sql(&of);
    };
    // A look of another shape, as a host that cannot read it would find it.
    sql("json_object('was', look)");
    unseen(&gate, &run.id);
    let done = hear(&mut browser, "c.kind === 'done'");
    assert!(done.get("unshown").is_some(), "the gate's word: {done:#}");
    sql("json_extract(look, '$.was')");
    let shown = live("/owner/review/pull/935", &[]).json();
    assert_eq!(shown["runs"][0]["id"], run.id.as_str(), "{shown:#}");
    assert_eq!(shown["runs"][0]["state"], "done", "{shown:#}");
    assert!(shown["runs"][0].get("unshown").is_none(), "{shown:#}");

    // Nor is its word taken back by evidence that only could not be checked.
    let (_, gate) = split(938, &base, 90_012, |_| {});
    let run = gate.open(&[]);
    let mut browser = listening(938);
    unreadable(&base, || unseen(&gate, &run.id));
    let done = hear(&mut browser, "c.kind === 'done'");
    assert!(done.get("unshown").is_some(), "it may yet hold: {done:#}");
}

/// A page shows a work's newest runs only. A gate of an earlier head whose legs are no longer
/// among them is still judged by them: its warning neither comes back nor goes.
pub(crate) fn a_gate_hears_legs_its_page_no_longer_shows() {
    let base = commit("ba5ed");
    saved(
        &Job::push("owner/review", "main").at(&base, 90_013),
        "passed",
        SAVED,
    );
    let another = |v: &mut Value| v["films"]["saved"] = json!(sha256(b"varying: another film"));
    let cases: [(u64, Edit, bool); 2] = [
        (936, Box::new(|_| {}), true),
        (937, Box::new(another), false),
    ];
    for (pull, edit, warns) in cases {
        let (leg, gate) = split(pull, &base, 90_013, edit);
        let run = gate.open(&[]);
        unseen(&gate, &run.id);
        // With the gate, exactly as many as a page shows, all of a later head.
        let later = job(pull).at(&commit(&format!("f{pull}")), 91_000 + pull);
        for _ in 0..19 {
            later.open(&["screens"]);
        }
        let shown = live(&format!("/owner/review/pull/{pull}"), &[]).json();
        let runs = shown["runs"].as_array().unwrap();
        assert_eq!(runs.len(), 20, "{shown:#}");
        assert!(runs.iter().all(|r| r["id"] != leg.as_str()), "{shown:#}");
        let last = runs.last().unwrap();
        assert_eq!(last["id"], run.id.as_str(), "{shown:#}");
        assert_eq!(last.get("unshown").is_some(), warns, "{pull}: {last:#}");
    }
}

/// Has the room of pull request `pull` look again now while GitHub does not answer for it, and
/// waits until it did. Answers in how many seconds it looks next.
fn looked_without_github(pull: u64) -> f64 {
    let work = format!("repo = 'owner/review' AND pull = {pull}");
    let asked = format!("/repos/owner/review/pulls/{pull}");
    let _down = world().github.fail(&asked, github::Failure::Down);
    let sweep = Sweep::hold();
    overdue_where(&work);
    let answer = sweep.run();
    assert_eq!(answer.status, 200, "{}", answer.text());
    observed_where(&work);
    let due = format!("SELECT due - unixepoch() AS due FROM works WHERE {work}");
    world().worker.query(&due)[0]["due"].as_f64().unwrap()
}

/// GitHub failing says nothing of the films: they are read again within ten minutes all the
/// same, a person is asked until they can be, and nobody once they are.
pub(crate) fn films_that_cannot_be_read_are_read_again_soon_though_github_fails() {
    let base = commit("ba5f0");
    let main = Job::push("owner/review", "main").at(&base, 90_016);
    saved(&main, "passed", SAVED);
    let (head, branch) = (commit("e917"), "varying/917");
    webhook("pull_request", &pull_request("opened", 917, branch, &head));
    changed(917, &base, 90_016, |_| {});
    observed_again(917);
    assert_eq!(review_of(917)["state"], "approved", "it varies by itself");
    unreadable(&base, || {
        observed_again(917);
        assert_eq!(standing(917), (false, true), "a person is asked");
        // GitHub did answer, whatever the films say.
        let writer = sign_in("writer-code", "/");
        let said = admin::check_again(&writer, branch).json();
        assert_eq!(said["checked"], true, "{said:#}");
        assert_eq!(said["review"]["state"], "waits", "{said:#}");
        // Each look doubles the wait, which never passes ten minutes.
        for look in 1..=6 {
            let due = looked_without_github(917);
            assert!(due <= 600.0, "look {look}: again only in {due} seconds");
            assert_eq!(
                review_of(917)["state"],
                "waits",
                "look {look}: never passed"
            );
        }
    });
    let due = looked_without_github(917);
    assert_eq!(standing(917), (true, false), "nobody is asked any more");
    assert!(due > 600.0, "nothing is wrong any more: {due} seconds");
}

/// A merge asked for is withdrawn when its film's evidence cannot be read, and whoever asked is
/// told so and why, until someone asks for it again.
pub(crate) fn a_merge_withdrawn_over_films_that_cannot_be_read_says_so() {
    let base = commit("ba5f1");
    let main = Job::push("owner/review", "main").at(&base, 90_017);
    saved(&main, "passed", SAVED);
    let (head, branch) = (commit("e918"), "varying/918");
    webhook("pull_request", &pull_request("opened", 918, branch, &head));
    changed(918, &base, 90_017, |_| {});
    observed_again(918);
    merge::merging(918, "ready");
    let writer = sign_in("writer-code", "/");
    let github = &world().github;
    // GitHub fails for now, so the merge stays owed.
    github.refuse_merge("owner/review", 918, 502, "Server Error");
    assert_eq!(merge::press(&writer, 918).status, 202, "asked");
    unreadable(&base, || {
        observed_again(918);
        let review = review_of(918);
        assert_eq!(review["state"], "waits", "{review:#}");
        merge::says_withdrawn(918, &head, "its films could not be checked");
    });
    github.merges_again("owner/review", 918);
    observed_again(918);
    // It passes again, and still says that nothing merges by the old yes.
    merge::merging(918, "ready");
    merge::says_withdrawn(918, &head, "its films could not be checked");
    assert_eq!(
        github.merges("owner/review", 918),
        [json!(null); 0],
        "none merged"
    );
    assert_eq!(merge::press(&writer, 918).status, 202, "asked again");
    merge::merging(918, "merged");
    assert_eq!(
        review_of(918)["merge_withdrawn"],
        Value::Null,
        "all is said"
    );
    assert_eq!(github.merges("owner/review", 918).len(), 1, "merged once");
}

/// A person may take back their own looks right on a film that asks nobody any more, never
/// someone else's.
pub(crate) fn a_yes_on_a_film_that_varies_by_itself_is_only_its_givers_to_take_back() {
    let base = commit("ba5f2");
    let main = Job::push("owner/review", "main").at(&base, 90_018);
    saved(&main, "passed", SAVED);
    let (writer, admin) = (sign_in("writer-code", "/"), sign_in("admin-code", "/"));
    let right = looks_right("home.webm");
    let shown = |attempt: &Job, films: &Films, run: u64| {
        let files = films.files().map(|(path, bytes)| (path, bytes.to_vec()));
        let id = proven(
            attempt,
            &look(films, &base, run, |_| {}),
            &files,
            &json!({}),
        );
        // GitHub names the job, so a newer attempt of it replaces this one.
        attempt.picked_up("proof");
        id
    };
    let yes = |run: &str, who: &str| {
        let answer = say(run, "verdicts", Some(who), &[], &right);
        assert_eq!(answer.status, 201, "{}", answer.text());
    };
    let given = || {
        let page = live("/owner/review/pull/919", &[]).json();
        let verdicts = page["verdicts"].as_array().cloned().unwrap_or_default();
        let mut by: Vec<Value> = verdicts.iter().map(|v| v["by"].clone()).collect();
        by.sort_by_key(Value::to_string);
        by
    };
    // An admin's yes on what it showed first, then a writer's on what it shows now. Neither
    // names a run that saved the base's film, so a person was asked.
    let first = job(919);
    let earlier = Films {
        after: b"varying: an earlier change",
        ..FILMS
    };
    let run = shown(&first, &earlier, 90_099);
    yes(&run, &admin);
    // A page that takes it for one that varies by itself takes back nobody's.
    let mut own = right.clone();
    own["own"] = json!(true);
    let answer = withdraw(&run, Some(&writer), &own);
    assert_eq!(answer.status, 409, "not only theirs: {}", answer.text());
    assert_eq!(given(), [json!("admin")], "it stands");
    let second = first.again();
    yes(&shown(&second, &FILMS, 90_099), &writer);
    // The same film again, now with its evidence.
    let run = shown(&second.again(), &FILMS, 90_018);
    assert_eq!(standing(919), (true, false), "it varies by itself");
    assert_eq!(given(), [json!("admin"), json!("writer")], "both said yes");

    let reader = sign_in("reader-code", "/");
    assert_eq!(withdraw(&run, None, &right).status, 401, "nobody");
    assert_eq!(
        withdraw(&run, Some(&reader), &right).status,
        403,
        "a reader"
    );
    unreadable(&base, || {
        let answer = withdraw(&run, Some(&writer), &right);
        assert_eq!(answer.status, 500, "not known: {}", answer.text());
    });
    assert_eq!(given(), [json!("admin"), json!("writer")], "all stand");

    // Undo of the last looks right, given before it was found to vary, needs the same access.
    let mine = json!({"said": [{"check": "screens", "picture": "home.webm", "say": "take_back", "own": true, "mine": true}]});
    let answer = say(&run, "said", Some(&reader), &[], &mine);
    assert_eq!(answer.status, 403, "a reader: {}", answer.text());

    let answer = withdraw(&run, Some(&writer), &own);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(given(), [json!("admin")], "only the writer's own");
    let answer = withdraw(&run, Some(&writer), &right);
    assert_eq!(answer.status, 409, "none of theirs: {}", answer.text());
    assert_eq!(given(), [json!("admin")], "never the admin's");
    // Undo of the last looks right is of one's own here as well, on whatever it showed.
    let none: [u64; 0] = [];
    let undo = |who: &str| refused(&say(&run, "said", Some(who), &[], &mine));
    assert_eq!(undo(&writer), none, "nothing of theirs is left");
    assert_eq!(given(), [json!("admin")], "never the admin's");
    assert_eq!(undo(&admin), none, "the admin's own");
    assert_eq!(given(), [Value::Null; 0], "their own");
    assert_eq!(standing(919), (true, false), "it still asks nobody");
    let answer = say(&run, "verdicts", Some(&writer), &[], &right);
    assert_eq!(answer.status, 409, "no new yes: {}", answer.text());
}

const STILL: &str = "card/light.png";

/// A done run of pull request `pull` with a changed still beside its film, which is as `look` says.
fn with_still(pull: u64, base: &str, run: u64, edit: impl Fn(&mut Value)) -> String {
    still_beside(&job(pull), &FILMS, base, run, edit)
}

/// As `with_still`, a run of `attempt` whose films are `films`.
fn still_beside(
    attempt: &Job,
    films: &Films,
    base: &str,
    run: u64,
    edit: impl Fn(&mut Value),
) -> String {
    let mut look = look(films, base, run, edit);
    let (stills, more) = one_still(b"varying: a still before", b"varying: a still after");
    look["items"]
        .as_array_mut()
        .unwrap()
        .push(stills["items"][0].clone());
    let mut files = films
        .files()
        .map(|(path, bytes)| (path, bytes.to_vec()))
        .to_vec();
    files.extend(more);
    proven(attempt, &look, &files, &json!({}))
}

/// A looks right on the film and then on the still of `with_still`, each with the key of what it
/// showed, as everything that was left when `rest`.
fn both_right(rest: bool) -> Value {
    let right = |picture: &str, after: &[u8]| json!({"check": "screens", "picture": picture, "say": "looks_right", "key": sha256(after)});
    json!({
        "said": [right("home.webm", FILMS.after), right(STILL, b"varying: a still after")],
        "rest": rest,
    })
}

/// The sayings of an ask the host refused, by their place in it.
fn refused(answer: &Answer) -> Vec<u64> {
    assert_eq!(answer.status, 200, "{}", answer.text());
    let answer = answer.json();
    let refused = answer["refused"].as_array().into_iter().flatten();
    refused.filter_map(|r| r["at"].as_u64()).collect()
}

/// The pictures that look right on pull request `pull`, by name, and how many notes are open.
fn said_of(pull: u64) -> (Vec<String>, usize) {
    let shown = live(&format!("/owner/review/pull/{pull}"), &[]).json();
    let all = |what: &str| shown[what].as_array().cloned().unwrap_or_default();
    let mut names: Vec<String> = all("verdicts")
        .iter()
        .filter_map(|v| v["picture"].as_str().map(str::to_owned))
        .collect();
    names.sort();
    let open = all("notes").iter().filter(|n| n["state"] == "open").count();
    (names, open)
}

fn note_on_film(run: &str, cookie: &str) {
    let mut note = notes::ask("home.webm", "after", [0.1, 0.1, 0.2, 0.2], "Not this one");
    note["time"] = json!(1.5);
    let answer = say(run, "notes", Some(cookie), &[], &note);
    assert_eq!(answer.status, 201, "{}", answer.text());
}

/// Whoever says many at once, no yes lands on a film that asks nobody, and its note stays open.
pub(crate) fn many_at_once_never_reach_a_film_that_varies_by_itself() {
    let base = commit("ba5f3");
    saved(
        &Job::push("owner/review", "main").at(&base, 90_020),
        "passed",
        SAVED,
    );
    let writer = sign_in("writer-code", "/");
    let still = || vec![STILL.to_owned()];
    for (pull, rest, noted) in [
        (944, true, false),
        (945, true, true),
        (946, false, false),
        (947, false, true),
    ] {
        let what = format!("everything left: {rest}, a note on the film: {noted}");
        let run = with_still(pull, &base, 90_020, |_| {});
        assert_eq!(standing(pull), (true, true), "only the still waits, {what}");
        if noted {
            note_on_film(&run, &writer);
        }
        let answer = say(&run, "said", Some(&writer), &[], &both_right(rest));
        assert_eq!(refused(&answer), [0], "the film, {what}");
        assert_eq!(said_of(pull), (still(), usize::from(noted)), "{what}");
        let stands = if noted { "needs_change" } else { "approved" };
        let review = review_of(pull);
        assert_eq!(review["state"], stands, "{what}: {review:#}");
    }
}

/// Evidence that was read and is not of the films the host knows explains nothing: the film is one
/// to look at as any other, so a person's yes on it is taken, by the same rules.
pub(crate) fn many_at_once_take_a_film_whose_evidence_is_of_another_file() {
    let base = commit("ba5f4");
    saved(
        &Job::push("owner/review", "main").at(&base, 90_021),
        "passed",
        SAVED,
    );
    let other = |v: &mut Value| v["films"]["saved"] = json!(sha256(b"varying: another film"));
    let writer = sign_in("writer-code", "/");
    let reader = sign_in("reader-code", "/");
    let still = || vec![STILL.to_owned()];
    for (pull, rest) in [(948, true), (949, false)] {
        let run = with_still(pull, &base, 90_021, other);
        assert_eq!(standing(pull), (false, true), "a person is asked");
        let answer = say(&run, "said", Some(&reader), &[], &both_right(rest));
        assert_eq!(answer.status, 403, "without write access");
        assert_eq!(said_of(pull), (vec![], 0), "nothing was said");
        let answer = say(&run, "said", Some(&writer), &[], &both_right(rest));
        assert_eq!(refused(&answer), [0; 0], "{}", answer.text());
        let both = vec![STILL.to_owned(), "home.webm".to_owned()];
        assert_eq!(said_of(pull), (both, 0), "everything left: {rest}");
        let review = review_of(pull);
        assert_eq!(review["state"], "approved", "{review:#}");
    }
    // Everything that is left never settles a note, on this film as on any.
    let run = with_still(950, &base, 90_021, other);
    note_on_film(&run, &writer);
    let answer = say(&run, "said", Some(&writer), &[], &both_right(true));
    assert_eq!(refused(&answer), [0], "{}", answer.text());
    assert_eq!(said_of(950), (still(), 1), "the note stays open");
    let review = review_of(950);
    assert_eq!(review["state"], "needs_change", "{review:#}");
}

/// While the evidence cannot be read, whether the film asks anybody is not known: no yes that
/// names it is saved, and it is no other film for that once it can be read again.
pub(crate) fn many_at_once_save_nothing_while_evidence_cannot_be_read() {
    let base = commit("ba5f5");
    saved(
        &Job::push("owner/review", "main").at(&base, 90_022),
        "passed",
        SAVED,
    );
    let run = with_still(951, &base, 90_022, |_| {});
    let writer = sign_in("writer-code", "/");
    // Asserted once the evidence reads again, so a failure here leaves nothing broken behind.
    let mut answers = Vec::new();
    unreadable(&base, || {
        let right = looks_right("home.webm");
        answers.push(say(&run, "verdicts", Some(&writer), &[], &right));
        for rest in [false, true] {
            answers.push(say(&run, "said", Some(&writer), &[], &both_right(rest)));
        }
        let back = json!({"said": [{"check": "screens", "picture": "home.webm", "say": "take_back", "own": true}]});
        answers.push(say(&run, "said", Some(&writer), &[], &back));
    });
    let statuses: Vec<_> = answers.iter().map(|a| a.status).collect();
    assert_eq!(
        statuses, [500; 4],
        "one, quick presses, all left, taken back"
    );
    assert_eq!(said_of(951), (vec![], 0), "nothing was saved");
    let answer = say(&run, "said", Some(&writer), &[], &both_right(true));
    assert_eq!(refused(&answer), [0], "the film asks nobody again");
    let still = vec![STILL.to_owned()];
    assert_eq!(said_of(951), (still, 0), "only the still looks right");
}

/// Several taken back at once: everyone's looks right on the still, and on the film that asks nobody
/// only the person's own, whatever it showed; as all that was left, only their own on either.
pub(crate) fn many_taken_back_at_once_leave_anothers_on_a_film_that_varies_by_itself() {
    let base = commit("ba5f6");
    saved(
        &Job::push("owner/review", "main").at(&base, 90_023),
        "passed",
        SAVED,
    );
    let (writer, admin) = (sign_in("writer-code", "/"), sign_in("admin-code", "/"));
    let earlier = Films {
        after: b"varying: an earlier change",
        ..FILMS
    };
    let shown = |attempt: &Job, films: &Films, run: u64| {
        let id = still_beside(attempt, films, &base, run, |_| {});
        // GitHub names the job, so a newer attempt of it replaces this one.
        attempt.picked_up("proof");
        id
    };
    let yes = |run: &str, who: &str, picture: &str| {
        let answer = say(run, "verdicts", Some(who), &[], &looks_right(picture));
        assert_eq!(answer.status, 201, "{picture}: {}", answer.text());
    };
    let back = |picture: &str, own: bool| json!({"check": "screens", "picture": picture, "say": "take_back", "own": own});
    let film = || "home.webm".to_owned();
    for (pull, rest, not, left) in [
        (952, false, vec![], vec![film()]),
        (953, true, vec![0], vec![STILL.to_owned(), film()]),
    ] {
        // The admin's on the still and on what the film showed first, the writer's on the film now.
        let first = job(pull);
        let run = shown(&first, &earlier, 90_099);
        yes(&run, &admin, STILL);
        yes(&run, &admin, "home.webm");
        let second = first.again();
        yes(&shown(&second, &FILMS, 90_099), &writer, "home.webm");
        let run = shown(&second.again(), &FILMS, 90_023);
        assert_eq!(standing(pull), (true, false), "the film varies by itself");

        let both = json!({"said": [back(STILL, false), back("home.webm", true)], "rest": rest});
        let answer = say(&run, "said", Some(&writer), &[], &both);
        assert_eq!(refused(&answer), not, "all left: {rest}, {}", answer.text());
        assert_eq!(said_of(pull), (left, 0), "all left: {rest}");
        let page = live(&format!("/owner/review/pull/{pull}"), &[]).json();
        let by: Vec<_> = page["verdicts"].as_array().unwrap().iter().collect();
        assert!(by.iter().all(|v| v["by"] == "admin"), "{by:#?}");

        // Nothing of theirs is left on the film, and a page that takes the still for a film that
        // varies by itself takes back nobody's.
        let again = json!({"said": [back("home.webm", true), back(STILL, true)]});
        let answer = say(&run, "said", Some(&writer), &[], &again);
        assert_eq!(refused(&answer), [0, 1], "{}", answer.text());
    }
}
