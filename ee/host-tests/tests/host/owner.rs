//! A CI run belongs to the attempt of the workflow run that opened it: a token of any other
//! one, though for the same repository and ref, neither opens a run in its name nor writes it.

use std::slice;

use super::*;

/// What the page shows of the runs of pull request `pull`.
fn runs(pull: u64) -> Value {
    live(&format!("/owner/review/pull/{pull}"), &[]).json()["runs"].clone()
}

pub(crate) fn a_run_is_written_only_by_its_own_workflow_run_and_attempt() {
    let head = commit("e940");
    let first = Job::pull("owner/review", 940, "owner/written").at(&head, 94_000);
    let job = first.again();
    let run = job.open(&["tests"]);
    assert_eq!(job.started(&run.id, "tests").status, 200, "its own job");
    let before = runs(940);
    assert_eq!(before[0]["state"], "running", "{before:#}");

    let ended = entry("tests", "failed");
    let others = [
        (
            "another workflow run of the same commit",
            job.at(&head, 94_001),
        ),
        (
            "a workflow run another event started",
            job.at(&head, 94_002).by("pull_request_review"),
        ),
        ("a later push", job.at(&commit("e941"), 94_003)),
        ("the attempt before", first),
        ("the attempt after", job.again()),
    ];
    for (what, other) in others {
        for (call, answer) in [
            ("start", other.started(&run.id, "other")),
            ("end", other.finished(&run.id, &ended, &[])),
            ("done", other.done(&run.id, slice::from_ref(&ended), &[])),
        ] {
            assert_eq!(answer.status, 403, "{what}, {call}: {}", answer.text());
        }
        assert_eq!(runs(940), before, "{what} changed the run");
    }

    // Each call of the job carries a token made afresh.
    let passed = entry("tests", "passed");
    let answer = job.finished(&run.id, &passed, &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let answer = job.done(&run.id, &[passed], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(runs(940)[0]["state"], "done", "its own job closes it");
}

pub(crate) fn a_run_opens_only_as_the_workflow_run_and_attempt_of_its_token() {
    let job = Job::pull("owner/review", 942, "owner/opened").at(&commit("e942"), 94_200);
    let kept = job.open(&["tests"]);
    let log: &[u8] = b"owner: what the tests printed";
    let ended = entry("tests", "passed");
    let answer = job.finished(&kept.id, &ended, &[("outputs/tests.log", log)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let before = runs(942);
    assert_eq!(before[0]["state"], "running", "{before:#}");

    for (claim, value) in [("run_id", 94_201), ("run_attempt", 2)] {
        let mut body = job.opening(&["tests"]);
        body["source"][claim] = json!(value);
        let answer = job.open_answer(&body);
        assert_eq!(answer.status, 403, "another {claim}: {}", answer.text());
    }

    let send = |claims: &Value, path: &str, body: &Value| {
        let body = body.to_string().into_bytes();
        api("POST", path, &oidc(claims), Some(body)).status
    };
    let checks = format!("/api/v2/runs/{}/checks", kept.id);
    let started = json!({"started": {"check": "other"}});
    let done = format!("/api/v2/runs/{}/done", kept.id);
    let closing = job.closing(slice::from_ref(&ended), &[], &[]);
    // GitHub writes both as strings, so even the right one as a bare number is malformed.
    for (claim, right) in [("run_id", 94_200), ("run_attempt", 1)] {
        let words = ["", "one", "-1", "1.5", "99999999999999999999999"].map(Value::from);
        let malformed = words.into_iter().chain([json!(right), Value::Null]);
        for value in malformed.map(Some).chain([None]) {
            let mut claims = job.claims();
            match &value {
                Some(value) => claims[claim] = value.clone(),
                None => drop(claims.as_object_mut().unwrap().remove(claim)),
            }
            let answers = [
                send(&claims, "/api/v2/runs", &job.opening(&["tests"])),
                send(&claims, &checks, &started),
                send(&claims, &done, &closing),
            ];
            assert_eq!(answers, [401; 3], "{claim} {value:?}");
        }
    }
    assert_eq!(runs(942), before, "a refused call changes nothing");

    // Only opening and writing a run ask for them: what a token reads of a run goes by its
    // repository and ref, the files it sends by its repository.
    let (missing, mut malformed) = (without(&job.claims()), job.claims());
    malformed["run_id"] = json!("one");
    malformed["run_attempt"] = json!(["two"]);
    let run = format!("/api/v2/runs/{}", kept.id);
    let blob = sha256(log);
    for claims in [missing, malformed] {
        let call = |method: &str, path: &str, body: Option<&[u8]>| {
            api(method, path, &oidc(&claims), body.map(<[u8]>::to_vec)).status
        };
        let answers = [
            call("GET", "/api/v2/installed", None),
            call("PUT", &format!("/api/v2/blobs/{blob}"), Some(log)),
            call("GET", &format!("{run}/blobs/{blob}"), None),
            call("GET", &format!("{run}/approved"), None),
            call(
                "POST",
                &format!("{run}/weakenings"),
                Some(br#"{"weakened": []}"#),
            ),
        ];
        assert_eq!(answers, [200, 204, 200, 200, 200], "{claims:#}");
    }
}

/// `claims` without the workflow run and attempt.
fn without(claims: &Value) -> Value {
    let mut claims = claims.clone();
    let named = claims.as_object_mut().unwrap();
    named.remove("run_id");
    named.remove("run_attempt");
    claims
}

pub(crate) fn legs_the_gate_and_a_retry_write_their_own_runs() {
    let planned = ["linux", "macos"];
    let job = Job::pull("owner/review", 943, "owner/legs").at(&commit("e943"), 94_300);
    let linux = job.leg("linux", &planned).on("runner-linux");
    let macos = job.leg("macos", &planned).on("runner-macos");
    // The whole proof, then only a leg that failed and the gate, which depends on it.
    let retried = [
        macos.again().on("runner-macos-2"),
        job.again().gate(&planned),
    ];
    for job in [linux, macos, job.gate(&planned)].iter().chain(&retried) {
        let is_gate = job.gate.is_some();
        let checks: &[&str] = if is_gate { &[] } else { &["tests"] };
        let run = job.open(checks);
        let ended: Vec<Value> = checks.iter().map(|c| entry(c, "passed")).collect();
        for check in &ended {
            let answer = job.finished(&run.id, check, &[]);
            assert_eq!(answer.status, 200, "{}", answer.text());
        }
        if is_gate {
            let answer = job.weakenings(&run.id, &json!([]));
            assert_eq!(answer.status, 200, "{}", answer.text());
        }
        let answer = job.done(&run.id, &ended, &[]);
        assert_eq!(answer.status, 200, "{}", answer.text());
    }
}
