//! The proof host, driven as CI and people use it: protocol version 2 with its OIDC check over
//! HTTP, the work pages and who may see them, the files origin, and the live page in headless
//! Chrome. One worker under `wrangler dev --local` and one fake GitHub serve every test; each
//! test uses its own branches, pull request numbers and file bytes, so they run side by side.
//! The worker answers on two origins, the app origin and the files origin, under two host names
//! for the same local port.

// Beside this file, not in tests/, where cargo would take each for a test of its own.
#[path = "host/access.rs"]
mod access;
#[path = "host/admin.rs"]
mod admin;
#[path = "host/asked.rs"]
mod asked;
#[path = "host/browser.rs"]
mod browser;
#[path = "host/conflicts.rs"]
mod conflicts;
#[path = "host/early.rs"]
mod early;
#[path = "host/fake_push.rs"]
mod fake_push;
#[path = "host/github.rs"]
mod github;
#[path = "host/home.rs"]
mod home;
#[path = "host/local.rs"]
mod local;
#[path = "host/media.rs"]
mod media;
#[path = "host/merge.rs"]
mod merge;
#[cfg(target_os = "linux")]
#[path = "host/network.rs"]
mod network;
#[path = "host/notes.rs"]
mod notes;
#[path = "host/owner.rs"]
mod owner;
#[path = "host/push.rs"]
mod push;
#[path = "host/reconcile.rs"]
mod reconcile;
#[path = "host/releases.rs"]
mod releases;
#[path = "host/repository.rs"]
mod repository;
#[path = "host/said.rs"]
mod said;
#[path = "host/share.rs"]
mod share;
#[path = "host/showcase.rs"]
mod showcase;
#[path = "host/starts.rs"]
mod starts;
#[path = "host/state.rs"]
mod state;
#[path = "host/varying.rs"]
mod varying;
#[path = "host/versions.rs"]
mod versions;
#[path = "host/worker.rs"]
mod worker;

use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use libtest_mimic::{Arguments, Failed, Trial};
use rsa::pkcs1::EncodeRsaPrivateKey as _;
use rsa::pkcs1v15::SigningKey;
use rsa::signature::{SignatureEncoding as _, Signer as _};
use rsa::{RsaPrivateKey, RsaPublicKey};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use github::FakeGitHub;
use worker::{AUDIENCE, INSTALL_URL, ISSUER, SIGNING_KEY, WEBHOOK_SECRET, Worker};

struct World {
    worker: Worker,
    github: FakeGitHub,
    /// Signs the OIDC tokens Actions would give CI.
    oidc: RsaPrivateKey,
    /// A key GitHub never published, for forged tokens.
    stranger: RsaPrivateKey,
    /// The host's VAPID key, which signs what it pushes (`VAPID_KEY`).
    vapid: p256::SecretKey,
    /// Held while a test ages a local run past an hour and runs the schedule (`Sweep`).
    sweep: std::sync::Mutex<()>,
}

static WORLD: OnceLock<World> = OnceLock::new();

/// The scheduled sweep, to run alone: it closes every quiet local run on the host, so a test
/// that ages its runs and sweeps must not sweep another such test's runs midway. Only a held
/// `Sweep` runs the schedule. A test that failed holding it leaves nothing to undo.
struct Sweep(#[allow(dead_code, reason = "held, never read")] std::sync::MutexGuard<'static, ()>);

impl Sweep {
    fn hold() -> Sweep {
        Sweep(
            world()
                .sweep
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    /// The host's scheduled event, as the every ten minutes cron fires it.
    fn run(&self) -> Answer {
        get("/__scheduled?cron=*/10+*+*+*+*", &[])
    }
}

fn world() -> &'static World {
    WORLD.get_or_init(|| {
        let mut rng = rand::thread_rng();
        let oidc = RsaPrivateKey::new(&mut rng, 2048).unwrap();
        let app = RsaPrivateKey::new(&mut rng, 2048).unwrap();
        let stranger = RsaPrivateKey::new(&mut rng, 2048).unwrap();
        let github = FakeGitHub::start(RsaPublicKey::from(&oidc), RsaPublicKey::from(&app));
        // GitHub hands out app keys as PKCS#1 PEM; the host takes them as they come.
        let pem = app.to_pkcs1_pem(rsa::pkcs8::LineEnding::LF).unwrap();
        // A VAPID key as `openssl genpkey` makes one: PKCS#8 PEM.
        let vapid = p256::SecretKey::random(&mut rng);
        let vapid_pem =
            p256::pkcs8::EncodePrivateKey::to_pkcs8_pem(&vapid, p256::pkcs8::LineEnding::LF)
                .unwrap();
        let worker = Worker::start(&github.url, &pem, &vapid_pem);
        let world = World {
            worker,
            github,
            oidc,
            stranger,
            vapid,
            sweep: std::sync::Mutex::new(()),
        };
        // Fills the host's JWKS cache before any test runs, so the only fetches of GitHub's keys
        // after this are the refetches a test asks for.
        let auth = format!("Bearer {}", sign(&world.oidc, &claims("owner/repo", 1)));
        let headers = [("Authorization", auth.as_str())];
        let answer = request_to(
            &world.worker.url,
            "GET",
            "/api/v2/installed",
            &headers,
            None,
        );
        if answer.status != 200 {
            // The world never gets stored, so main cannot stop the worker: stop it here.
            world.worker.stop();
            panic!(
                "warming the JWKS cache answered {}: {}\nwrangler dev said:\n{}",
                answer.status,
                answer.text(),
                world.worker.log()
            );
        }
        // Stores the repositories the app is installed on, as the schedule does every ten
        // minutes, so pages know each one's default branch from the first test.
        let answer = request_to(
            &world.worker.url,
            "GET",
            "/__scheduled?cron=*/10+*+*+*+*",
            &[],
            None,
        );
        if answer.status != 200 {
            world.worker.stop();
            panic!(
                "the first schedule answered {}: {}\nwrangler dev said:\n{}",
                answer.status,
                answer.text(),
                world.worker.log()
            );
        }
        world
    })
}

/// How many tests run at once, at most. One host serves them all, and it gives up on a call to
/// GitHub after 10 seconds: with a test for each core of a large machine that is busy with other
/// work, the fake GitHub's answers reached it later than that and it answered 500. That 4 prevents
/// it is likely, not proven: 16 at once failed one of two measured rounds and 4 neither, under a
/// load that differed, with no clear difference in time.
const AT_ONCE: usize = 4;

fn main() {
    let mut args = Arguments::from_args();
    // Before anything starts, so all of it is on it. A list starts nothing.
    #[cfg(target_os = "linux")]
    if !args.list {
        network::own(worker::build);
    }
    // `--test-threads` still decides, to measure with another number.
    args.test_threads.get_or_insert_with(|| {
        std::thread::available_parallelism().map_or(AT_ONCE, |cores| cores.get().min(AT_ONCE))
    });
    let tests: &[(&str, fn())] = &[
        (
            "a_browser_that_never_answers_fails_its_test",
            browser::a_browser_that_never_answers_fails_its_test,
        ),
        (
            "installed_says_yes_for_a_repository_with_the_app",
            installed_says_yes_for_a_repository_with_the_app,
        ),
        (
            "installed_says_no_with_the_install_link",
            installed_says_no_with_the_install_link,
        ),
        (
            "a_call_without_a_token_is_refused",
            a_call_without_a_token_is_refused,
        ),
        (
            "a_token_signed_by_another_key_is_refused",
            a_token_signed_by_another_key_is_refused,
        ),
        ("an_expired_token_is_refused", an_expired_token_is_refused),
        (
            "a_token_for_another_audience_is_refused",
            a_token_for_another_audience_is_refused,
        ),
        (
            "a_token_from_another_issuer_is_refused",
            a_token_from_another_issuer_is_refused,
        ),
        (
            "a_run_is_refused_unless_the_app_is_installed",
            a_run_is_refused_unless_the_app_is_installed,
        ),
        (
            "a_run_for_another_repository_is_refused",
            a_run_for_another_repository_is_refused,
        ),
        (
            "a_run_for_another_pull_request_is_refused",
            a_run_for_another_pull_request_is_refused,
        ),
        (
            "a_run_for_another_branch_is_refused",
            a_run_for_another_branch_is_refused,
        ),
        (
            "a_run_opens_and_answers_the_page_of_its_work",
            a_run_opens_and_answers_the_page_of_its_work,
        ),
        ("checks_stream_into_the_run", checks_stream_into_the_run),
        (
            "a_finished_check_asks_only_for_the_files_the_repository_lacks",
            a_finished_check_asks_only_for_the_files_the_repository_lacks,
        ),
        (
            "a_blob_whose_bytes_do_not_hash_to_its_name_is_refused",
            a_blob_whose_bytes_do_not_hash_to_its_name_is_refused,
        ),
        (
            "a_blob_no_run_names_is_refused",
            a_blob_no_run_names_is_refused,
        ),
        (
            "a_run_keeps_a_row_per_check_not_per_file",
            a_run_keeps_a_row_per_check_not_per_file,
        ),
        (
            "done_is_refused_while_a_file_is_missing",
            done_is_refused_while_a_file_is_missing,
        ),
        (
            "a_run_takes_calls_only_from_its_own_repository_and_ref",
            a_run_takes_calls_only_from_its_own_repository_and_ref,
        ),
        (
            "a_run_is_written_only_by_its_own_workflow_run_and_attempt",
            owner::a_run_is_written_only_by_its_own_workflow_run_and_attempt,
        ),
        (
            "a_run_opens_only_as_the_workflow_run_and_attempt_of_its_token",
            owner::a_run_opens_only_as_the_workflow_run_and_attempt_of_its_token,
        ),
        (
            "legs_the_gate_and_a_retry_write_their_own_runs",
            owner::legs_the_gate_and_a_retry_write_their_own_runs,
        ),
        (
            "a_closed_run_takes_nothing_more",
            a_closed_run_takes_nothing_more,
        ),
        (
            "done_refuses_a_proof_of_an_unknown_schema",
            done_refuses_a_proof_of_an_unknown_schema,
        ),
        (
            "the_work_page_is_served_for_a_navigation",
            the_work_page_is_served_for_a_navigation,
        ),
        ("an_unknown_work_is_not_found", an_unknown_work_is_not_found),
        (
            "the_app_origin_serves_no_files_and_the_files_origin_no_pages",
            the_app_origin_serves_no_files_and_the_files_origin_no_pages,
        ),
        (
            "a_private_work_sends_a_stranger_to_sign_in",
            a_private_work_sends_a_stranger_to_sign_in,
        ),
        (
            "a_reader_signs_in_and_sees_a_private_work",
            a_reader_signs_in_and_sees_a_private_work,
        ),
        (
            "a_signed_in_person_without_access_gets_not_found",
            a_signed_in_person_without_access_gets_not_found,
        ),
        (
            "an_unknown_repository_looks_like_a_private_one",
            an_unknown_repository_looks_like_a_private_one,
        ),
        (
            "a_forged_session_counts_as_none",
            a_forged_session_counts_as_none,
        ),
        (
            "sign_in_refuses_a_state_it_did_not_give",
            sign_in_refuses_a_state_it_did_not_give,
        ),
        (
            "a_sign_in_that_did_not_finish_leads_back_to_where_it_began",
            a_sign_in_that_did_not_finish_leads_back_to_where_it_began,
        ),
        (
            "sign_in_never_sends_anyone_to_another_site",
            sign_in_never_sends_anyone_to_another_site,
        ),
        ("logout_ends_the_session", logout_ends_the_session),
        (
            "the_session_cookie_holds_only_a_random_id",
            the_session_cookie_holds_only_a_random_id,
        ),
        (
            "a_second_view_does_not_ask_github_who_may_read",
            a_second_view_does_not_ask_github_who_may_read,
        ),
        (
            "a_second_view_does_not_ask_github_whether_public",
            a_second_view_does_not_ask_github_whether_public,
        ),
        (
            "an_unknown_key_id_refetches_the_jwks_once",
            an_unknown_key_id_refetches_the_jwks_once,
        ),
        (
            "a_file_is_served_in_ranges_under_a_grant",
            a_file_is_served_in_ranges_under_a_grant,
        ),
        (
            "a_file_the_browser_holds_is_not_sent_again",
            a_file_the_browser_holds_is_not_sent_again,
        ),
        (
            "the_files_origin_refuses_a_missing_tampered_or_expired_grant",
            the_files_origin_refuses_a_missing_tampered_or_expired_grant,
        ),
        (
            "the_files_origin_refuses_a_grant_for_another_run",
            the_files_origin_refuses_a_grant_for_another_run,
        ),
        (
            "the_files_origin_ignores_cookies_and_sets_none",
            the_files_origin_ignores_cookies_and_sets_none,
        ),
        (
            "the_files_origin_serves_only_pictures_films_and_plain_text",
            the_files_origin_serves_only_pictures_films_and_plain_text,
        ),
        (
            "the_page_gets_a_grant_for_the_files_of_a_run_it_shows",
            the_page_gets_a_grant_for_the_files_of_a_run_it_shows,
        ),
        (
            "a_finished_check_brings_its_look_to_the_page",
            a_finished_check_brings_its_look_to_the_page,
        ),
        (
            "a_look_of_another_check_is_refused",
            a_look_of_another_check_is_refused,
        ),
        (
            "a_page_shows_a_check_move_from_running_to_passed_live",
            a_page_shows_a_check_move_from_running_to_passed_live,
        ),
        (
            "a_page_opened_mid_run_shows_the_current_state",
            a_page_opened_mid_run_shows_the_current_state,
        ),
        ("two_pages_both_update", two_pages_both_update),
        (
            "the_page_shows_a_changed_picture_with_its_before_and_after",
            the_page_shows_a_changed_picture_with_its_before_and_after,
        ),
        (
            "the_compare_modes_switch_by_click_and_by_key",
            the_compare_modes_switch_by_click_and_by_key,
        ),
        (
            "a_film_shows_its_lanes_on_one_clock",
            a_film_shows_its_lanes_on_one_clock,
        ),
        (
            "a_flaky_picture_is_shown_and_marked",
            a_flaky_picture_is_shown_and_marked,
        ),
        (
            "the_page_shows_a_changed_text_as_its_diff",
            the_page_shows_a_changed_text_as_its_diff,
        ),
        (
            "a_look_that_arrives_shows_without_a_reload",
            a_look_that_arrives_shows_without_a_reload,
        ),
        (
            "a_look_shows_only_once_its_pictures_have_arrived",
            a_look_shows_only_once_its_pictures_have_arrived,
        ),
        (
            "pictures_group_by_the_parts_of_their_names",
            pictures_group_by_the_parts_of_their_names,
        ),
        (
            "a_verdict_needs_a_session_write_access_the_app_origin_and_json",
            a_verdict_needs_a_session_write_access_the_app_origin_and_json,
        ),
        (
            "a_verdict_is_taken_back_by_someone_with_write_access",
            a_verdict_is_taken_back_by_someone_with_write_access,
        ),
        (
            "a_burst_is_one_write_that_holds_after_a_reload",
            said::a_burst_is_one_write_that_holds_after_a_reload,
        ),
        (
            "sayings_hold_in_order_and_settle_notes_as_each_alone",
            said::sayings_hold_in_order_and_settle_notes_as_each_alone,
        ),
        (
            "a_saying_that_no_longer_fits_is_refused_by_itself",
            said::a_saying_that_no_longer_fits_is_refused_by_itself,
        ),
        (
            "everything_left_leaves_notes_and_others_words_alone",
            said::everything_left_leaves_notes_and_others_words_alone,
        ),
        (
            "everything_left_is_of_the_newest_head_only",
            said::everything_left_is_of_the_newest_head_only,
        ),
        (
            "many_at_once_need_what_one_verdict_needs",
            said::many_at_once_need_what_one_verdict_needs,
        ),
        (
            "a_local_run_takes_no_verdicts_at_once",
            said::a_local_run_takes_no_verdicts_at_once,
        ),
        (
            "taking_everything_back_leaves_what_another_person_said",
            said::taking_everything_back_leaves_what_another_person_said,
        ),
        (
            "everything_left_and_notes_at_once_never_settle_a_note",
            said::everything_left_and_notes_at_once_never_settle_a_note,
        ),
        (
            "taking_everything_back_leaves_words_on_other_content",
            said::taking_everything_back_leaves_words_on_other_content,
        ),
        (
            "undoing_ones_last_leaves_everyone_elses_and_nothing_of_ones_own",
            said::undoing_ones_last_leaves_everyone_elses_and_nothing_of_ones_own,
        ),
        (
            "a_looks_right_and_its_undo_in_one_ask_come_to_nothing",
            said::a_looks_right_and_its_undo_in_one_ask_come_to_nothing,
        ),
        (
            "a_looks_right_settles_only_the_notes_it_was_shown",
            said::a_looks_right_settles_only_the_notes_it_was_shown,
        ),
        (
            "a_looks_right_takes_no_picture_from_a_note_it_was_not_shown",
            said::a_looks_right_takes_no_picture_from_a_note_it_was_not_shown,
        ),
        (
            "a_looks_right_settles_ones_own_note_on_its_way_but_never_others_words_in_it",
            said::a_looks_right_settles_ones_own_note_on_its_way_but_never_others_words_in_it,
        ),
        (
            "a_looks_right_and_notes_at_once_never_meet_on_a_picture",
            said::a_looks_right_and_notes_at_once_never_meet_on_a_picture,
        ),
        (
            "a_late_ask_never_undoes_what_was_said_after_it",
            said::a_late_ask_never_undoes_what_was_said_after_it,
        ),
        (
            "a_page_that_does_not_know_many_at_once_opens_again",
            said::a_page_that_does_not_know_many_at_once_opens_again,
        ),
        (
            "a_bearer_token_never_gives_a_verdict_or_an_accept",
            a_bearer_token_never_gives_a_verdict_or_an_accept,
        ),
        (
            "a_verdict_carries_over_to_a_later_run_with_the_same_pictures",
            a_verdict_carries_over_to_a_later_run_with_the_same_pictures,
        ),
        (
            "a_verdict_holds_on_the_same_inputs_until_it_is_taken_back",
            a_verdict_holds_on_the_same_inputs_until_it_is_taken_back,
        ),
        (
            "a_verdict_follows_what_the_run_found_comparing_with_the_approved_picture",
            a_verdict_follows_what_the_run_found_comparing_with_the_approved_picture,
        ),
        (
            "accept_needs_an_admin_and_runs_the_failed_proof_job_again",
            accept_needs_an_admin_and_runs_the_failed_proof_job_again,
        ),
        (
            "a_run_asks_whether_exactly_its_weakenings_of_its_head_are_accepted",
            a_run_asks_whether_exactly_its_weakenings_of_its_head_are_accepted,
        ),
        (
            "a_pull_request_of_a_repository_no_proof_reached_gets_no_review",
            a_pull_request_of_a_repository_no_proof_reached_gets_no_review,
        ),
        (
            "a_pull_request_reopened_before_the_first_proof_gets_its_review",
            a_pull_request_reopened_before_the_first_proof_gets_its_review,
        ),
        (
            "the_check_run_follows_the_review_through_a_whole_flow",
            the_check_run_follows_the_review_through_a_whole_flow,
        ),
        (
            "one_comment_is_created_then_edited",
            one_comment_is_created_then_edited,
        ),
        (
            "the_comment_and_the_page_name_the_preview_the_proof_deployed",
            the_comment_and_the_page_name_the_preview_the_proof_deployed,
        ),
        (
            "a_webhook_with_a_wrong_signature_is_refused",
            a_webhook_with_a_wrong_signature_is_refused,
        ),
        (
            "a_job_that_ends_without_done_cancels_its_run",
            a_job_that_ends_without_done_cancels_its_run,
        ),
        (
            "a_matrix_leg_ending_leaves_its_siblings_running",
            a_matrix_leg_ending_leaves_its_siblings_running,
        ),
        (
            "a_planned_leg_that_never_opens_ends_with_its_attempt",
            a_planned_leg_that_never_opens_ends_with_its_attempt,
        ),
        (
            "a_missing_leg_is_named_with_its_job",
            a_missing_leg_is_named_with_its_job,
        ),
        (
            "several_missing_legs_are_each_named",
            several_missing_legs_are_each_named,
        ),
        (
            "a_cancelled_attempt_beside_a_queued_run_loses_nothing",
            a_cancelled_attempt_beside_a_queued_run_loses_nothing,
        ),
        (
            "an_attempt_that_waited_for_approval_holds_nothing",
            an_attempt_that_waited_for_approval_holds_nothing,
        ),
        (
            "an_attempt_waiting_for_approval_keeps_its_head_waiting",
            reconcile::an_attempt_waiting_for_approval_keeps_its_head_waiting,
        ),
        (
            "a_proof_workflow_that_ends_without_a_run_cancels_the_review",
            a_proof_workflow_that_ends_without_a_run_cancels_the_review,
        ),
        (
            "a_gate_with_nothing_to_run_proves_the_head",
            a_gate_with_nothing_to_run_proves_the_head,
        ),
        (
            "what_a_proof_does_not_show_reaches_its_page_once",
            what_a_proof_does_not_show_reaches_its_page_once,
        ),
        (
            "what_was_asked_stands_on_what_the_newest_head_showed",
            asked::what_was_asked_stands_on_what_the_newest_head_showed,
        ),
        (
            "a_leg_that_runs_again_keeps_what_the_gate_showed_of_its_other_checks",
            asked::a_leg_that_runs_again_keeps_what_the_gate_showed_of_its_other_checks,
        ),
        (
            "a_leg_that_stopped_shows_no_part_until_it_proved_again",
            asked::a_leg_that_stopped_shows_no_part_until_it_proved_again,
        ),
        (
            "an_edited_description_moves_what_was_asked_and_never_where_it_stands",
            asked::an_edited_description_moves_what_was_asked_and_never_where_it_stands,
        ),
        (
            "what_was_asked_is_seen_by_whoever_sees_the_work",
            asked::what_was_asked_is_seen_by_whoever_sees_the_work,
        ),
        (
            "a_rerun_whose_gate_plans_nothing_proves_the_head",
            a_rerun_whose_gate_plans_nothing_proves_the_head,
        ),
        (
            "a_fork_workflow_run_never_moves_the_review",
            a_fork_workflow_run_never_moves_the_review,
        ),
        (
            "another_workflow_ending_leaves_the_review_waiting",
            another_workflow_ending_leaves_the_review_waiting,
        ),
        (
            "a_closed_pull_request_keeps_its_check_run_but_not_its_comment",
            a_closed_pull_request_keeps_its_check_run_but_not_its_comment,
        ),
        (
            "every_leg_is_reviewed_and_a_new_attempt_replaces_them",
            every_leg_is_reviewed_and_a_new_attempt_replaces_them,
        ),
        (
            "a_partial_rerun_replaces_only_the_legs_it_ran",
            a_partial_rerun_replaces_only_the_legs_it_ran,
        ),
        (
            "accepting_a_split_proof_runs_its_failed_jobs_again",
            accepting_a_split_proof_runs_its_failed_jobs_again,
        ),
        (
            "a_run_whose_leg_is_not_known_keeps_its_pictures",
            a_run_whose_leg_is_not_known_keeps_its_pictures,
        ),
        (
            "a_cancelled_rerun_of_a_leg_keeps_its_older_run_in_review",
            a_cancelled_rerun_of_a_leg_keeps_its_older_run_in_review,
        ),
        (
            "a_job_its_workflow_names_is_matched_and_its_rerun_replaces_it",
            a_job_its_workflow_names_is_matched_and_its_rerun_replaces_it,
        ),
        (
            "writes_at_once_reach_a_live_page_in_the_order_of_their_numbers",
            writes_at_once_reach_a_live_page_in_the_order_of_their_numbers,
        ),
        (
            "github_hanging_or_failing_never_fails_a_write_nor_drops_a_page",
            github_hanging_or_failing_never_fails_a_write_nor_drops_a_page,
        ),
        (
            "runs_opening_at_once_write_one_comment_and_one_check_run",
            runs_opening_at_once_write_one_comment_and_one_check_run,
        ),
        (
            "a_verdict_and_done_at_once_leave_the_newest_review_on_github",
            a_verdict_and_done_at_once_leave_the_newest_review_on_github,
        ),
        (
            "a_queued_job_shows_as_waiting_for_a_runner",
            a_queued_job_shows_as_waiting_for_a_runner,
        ),
        (
            "a_verdict_given_in_one_tab_shows_in_another",
            a_verdict_given_in_one_tab_shows_in_another,
        ),
        (
            "the_page_says_what_each_person_can_do",
            the_page_says_what_each_person_can_do,
        ),
        (
            "a_long_line_scrolls_inside_its_box",
            a_long_line_scrolls_inside_its_box,
        ),
        (
            "a_note_needs_a_session_write_access_and_a_picture_of_the_run",
            notes::a_note_needs_a_session_write_access_and_a_picture_of_the_run,
        ),
        (
            "an_open_note_makes_its_picture_need_change_and_fails_the_check_run",
            notes::an_open_note_makes_its_picture_need_change_and_fails_the_check_run,
        ),
        (
            "resolving_the_last_note_brings_a_picture_back_to_not_looked_at",
            notes::resolving_the_last_note_brings_a_picture_back_to_not_looked_at,
        ),
        (
            "an_open_note_follows_the_work_until_a_writer_resolves_it",
            notes::an_open_note_follows_the_work_until_a_writer_resolves_it,
        ),
        (
            "a_note_is_edited_alone_or_with_the_notes_made_from_it",
            notes::a_note_is_edited_alone_or_with_the_notes_made_from_it,
        ),
        (
            "looks_right_resolves_the_pictures_open_notes",
            notes::looks_right_resolves_the_pictures_open_notes,
        ),
        (
            "a_note_on_a_change_is_one_note_on_each_of_its_pictures",
            notes::a_note_on_a_change_is_one_note_on_each_of_its_pictures,
        ),
        (
            "looks_right_on_a_picture_split_off_a_note_leaves_it_on_the_others",
            notes::looks_right_on_a_picture_split_off_a_note_leaves_it_on_the_others,
        ),
        (
            "a_note_takes_back_the_looks_right_on_its_picture",
            notes::a_note_takes_back_the_looks_right_on_its_picture,
        ),
        (
            "resolving_a_note_with_linked_resolves_the_notes_made_from_it",
            notes::resolving_a_note_with_linked_resolves_the_notes_made_from_it,
        ),
        (
            "a_cli_token_reads_but_never_writes",
            notes::a_cli_token_reads_but_never_writes,
        ),
        (
            "the_cli_signs_in_through_the_host_with_githubs_device_flow",
            notes::the_cli_signs_in_through_the_host_with_githubs_device_flow,
        ),
        (
            "the_cli_reads_open_notes_with_their_pictures",
            notes::the_cli_reads_open_notes_with_their_pictures,
        ),
        (
            "a_note_drawn_on_the_page_is_saved_and_shows_in_another_tab",
            notes::a_note_drawn_on_the_page_is_saved_and_shows_in_another_tab,
        ),
        (
            "a_film_note_takes_the_moment_of_the_film_clock",
            notes::a_film_note_takes_the_moment_of_the_film_clock,
        ),
        (
            "an_old_note_shows_dashed_with_its_run_on_a_later_run",
            notes::an_old_note_shows_dashed_with_its_run_on_a_later_run,
        ),
        (
            "an_early_yes_counts_once_ci_takes_the_same_picture",
            early::an_early_yes_counts_once_ci_takes_the_same_picture,
        ),
        (
            "an_early_yes_never_counts_for_what_ci_shows_otherwise",
            early::an_early_yes_never_counts_for_what_ci_shows_otherwise,
        ),
        (
            "an_early_yes_needs_write_access_again_when_ci_ends",
            early::an_early_yes_needs_write_access_again_when_ci_ends,
        ),
        (
            "an_early_yes_never_counts_for_a_fork_or_another_event",
            early::an_early_yes_never_counts_for_a_fork_or_another_event,
        ),
        (
            "an_early_yes_taken_back_counts_no_more",
            early::an_early_yes_taken_back_counts_no_more,
        ),
        (
            "undoing_ones_last_takes_ones_own_early_yeses_too",
            early::undoing_ones_last_takes_ones_own_early_yeses_too,
        ),
        (
            "a_note_outweighs_an_early_yes",
            early::a_note_outweighs_an_early_yes,
        ),
        (
            "an_early_yes_is_only_a_persons_on_a_finished_still",
            early::an_early_yes_is_only_a_persons_on_a_finished_still,
        ),
        (
            "an_early_yes_on_a_group_needs_ci_to_take_the_still_looked_at_too",
            early::an_early_yes_on_a_group_needs_ci_to_take_the_still_looked_at_too,
        ),
        (
            "a_local_run_never_changes_what_it_showed_before_an_early_yes",
            early::a_local_run_never_changes_what_it_showed_before_an_early_yes,
        ),
        (
            "an_early_yes_is_never_on_a_picture_shown_in_the_place_of_another",
            early::an_early_yes_is_never_on_a_picture_shown_in_the_place_of_another,
        ),
        (
            "giving_an_early_yes_asks_github_and_not_the_cache",
            early::giving_an_early_yes_asks_github_and_not_the_cache,
        ),
        (
            "a_run_ends_once_so_an_early_yes_is_settled_once",
            early::a_run_ends_once_so_an_early_yes_is_settled_once,
        ),
        (
            "an_early_yes_counts_only_when_each_leg_took_the_picture_seen",
            early::an_early_yes_counts_only_when_each_leg_took_the_picture_seen,
        ),
        (
            "a_cli_token_opens_a_local_run_only_with_write_access",
            local::a_cli_token_opens_a_local_run_only_with_write_access,
        ),
        (
            "many_local_runs_never_hide_the_ci_run_whose_pictures_wait",
            local::many_local_runs_never_hide_the_ci_run_whose_pictures_wait,
        ),
        (
            "a_local_run_before_the_push_never_keeps_the_work_at_an_older_commit",
            local::a_local_run_before_the_push_never_keeps_the_work_at_an_older_commit,
        ),
        (
            "a_local_run_takes_notes_but_never_an_accept",
            local::a_local_run_takes_notes_but_never_an_accept,
        ),
        (
            "a_local_run_never_touches_the_check_run_or_the_comment",
            local::a_local_run_never_touches_the_check_run_or_the_comment,
        ),
        (
            "a_note_on_a_local_run_shows_on_a_later_ci_run_of_the_work",
            local::a_note_on_a_local_run_shows_on_a_later_ci_run_of_the_work,
        ),
        (
            "a_silent_local_run_is_cancelled_after_an_hour",
            local::a_silent_local_run_is_cancelled_after_an_hour,
        ),
        (
            "a_local_run_uploading_its_files_is_not_silent",
            local::a_local_run_uploading_its_files_is_not_silent,
        ),
        (
            "the_host_renews_an_expired_github_token",
            local::the_host_renews_an_expired_github_token,
        ),
        (
            "a_cli_token_unused_for_30_days_is_refused",
            local::a_cli_token_unused_for_30_days_is_refused,
        ),
        (
            "the_page_marks_a_local_run_unproven_and_offers_only_notes",
            local::the_page_marks_a_local_run_unproven_and_offers_only_notes,
        ),
        (
            "a_share_link_shows_the_live_work_and_follows_a_new_run",
            share::a_share_link_shows_the_live_work_and_follows_a_new_run,
        ),
        (
            "a_share_link_never_writes",
            share::a_share_link_never_writes,
        ),
        (
            "a_revoked_share_link_is_not_found_and_names_no_repository",
            share::a_revoked_share_link_is_not_found_and_names_no_repository,
        ),
        (
            "a_writer_makes_lists_and_revokes_share_links_and_a_reader_cannot",
            share::a_writer_makes_lists_and_revokes_share_links_and_a_reader_cannot,
        ),
        (
            "an_open_work_is_listed_before_any_closed_one",
            repository::an_open_work_is_listed_before_any_closed_one,
        ),
        (
            "the_repository_page_lists_its_works_with_what_waits",
            repository::the_repository_page_lists_its_works_with_what_waits,
        ),
        (
            "a_private_repository_page_needs_a_reader",
            repository::a_private_repository_page_needs_a_reader,
        ),
        (
            "a_person_merges_what_is_ready_on_its_page",
            merge::a_person_merges_what_is_ready_on_its_page,
        ),
        (
            "only_who_may_merge_merges_and_only_what_is_ready",
            merge::only_who_may_merge_merges_and_only_what_is_ready,
        ),
        (
            "a_merge_the_app_may_not_make_says_what_it_needs_and_waits_for_its_person",
            merge::a_merge_the_app_may_not_make_says_what_it_needs_and_waits_for_its_person,
        ),
        (
            "a_merge_whose_answer_was_lost_is_merged_and_not_refused",
            merge::a_merge_whose_answer_was_lost_is_merged_and_not_refused,
        ),
        (
            "a_merge_still_owed_is_withdrawn_once_its_proof_fails",
            merge::a_merge_still_owed_is_withdrawn_once_its_proof_fails,
        ),
        (
            "a_merge_githubs_rules_refuse_says_githubs_own_reason",
            merge::a_merge_githubs_rules_refuse_says_githubs_own_reason,
        ),
        (
            "a_draft_is_not_merged_until_it_is_ready_for_review",
            merge::a_draft_is_not_merged_until_it_is_ready_for_review,
        ),
        (
            "a_merge_still_owed_is_withdrawn_once_its_pull_request_is_a_draft",
            merge::a_merge_still_owed_is_withdrawn_once_its_pull_request_is_a_draft,
        ),
        (
            "a_merge_asked_of_a_draft_the_host_did_not_hear_of_says_it_is_one",
            merge::a_merge_asked_of_a_draft_the_host_did_not_hear_of_says_it_is_one,
        ),
        (
            "a_merge_withdrawn_by_a_newer_push_says_so_until_the_pull_request_closes",
            merge::a_merge_withdrawn_by_a_newer_push_says_so_until_the_pull_request_closes,
        ),
        (
            "the_home_page_is_for_anyone_and_its_data_needs_a_sign_in",
            home::the_home_page_is_for_anyone_and_its_data_needs_a_sign_in,
        ),
        (
            "the_list_of_works_and_repositories_is_a_page",
            home::the_list_of_works_and_repositories_is_a_page,
        ),
        (
            "nothing_of_agent_session_tracking_is_served",
            home::nothing_of_agent_session_tracking_is_served,
        ),
        (
            "the_home_page_shows_what_waits_for_each_person_and_their_own_work",
            home::the_home_page_shows_what_waits_for_each_person_and_their_own_work,
        ),
        (
            "what_github_does_not_say_is_never_nothing_waiting",
            home::what_github_does_not_say_is_never_nothing_waiting,
        ),
        (
            "someone_new_is_told_while_their_repositories_are_still_found",
            home::someone_new_is_told_while_their_repositories_are_still_found,
        ),
        (
            "a_held_workflow_is_shown_to_who_may_start_it_until_it_moves",
            starts::a_held_workflow_is_shown_to_who_may_start_it_until_it_moves,
        ),
        (
            "only_a_workflow_that_waits_to_start_is_shown",
            starts::only_a_workflow_that_waits_to_start_is_shown,
        ),
        (
            "a_held_workflow_github_no_longer_answers_for_is_said_to_be_unknown",
            starts::a_held_workflow_github_no_longer_answers_for_is_said_to_be_unknown,
        ),
        (
            "a_held_workflow_only_a_webhook_told_of_is_said_to_be_unknown",
            starts::a_held_workflow_only_a_webhook_told_of_is_said_to_be_unknown,
        ),
        (
            "a_started_workflow_does_not_settle_the_others_of_its_commit",
            starts::a_started_workflow_does_not_settle_the_others_of_its_commit,
        ),
        (
            "a_read_without_the_app_does_not_say_that_nothing_is_held",
            starts::a_read_without_the_app_does_not_say_that_nothing_is_held,
        ),
        (
            "a_held_workflow_is_read_again_before_repositories_never_read",
            starts::a_held_workflow_is_read_again_before_repositories_never_read,
        ),
        (
            "a_repository_a_webhook_named_gets_its_turn_however_often_others_are",
            starts::a_repository_a_webhook_named_gets_its_turn_however_often_others_are,
        ),
        (
            "a_webhook_during_a_read_wins_over_what_it_found",
            starts::a_webhook_during_a_read_wins_over_what_it_found,
        ),
        (
            "one_read_looks_at_so_many_pull_requests_and_runs_only",
            starts::one_read_looks_at_so_many_pull_requests_and_runs_only,
        ),
        (
            "the_overview_asks_each_person_only_what_they_may_do",
            home::the_overview_asks_each_person_only_what_they_may_do,
        ),
        (
            "the_health_of_a_repository_counts_its_ci_runs",
            home::the_health_of_a_repository_counts_its_ci_runs,
        ),
        (
            "the_home_page_finds_a_persons_repositories_a_few_at_a_time",
            home::the_home_page_finds_a_persons_repositories_a_few_at_a_time,
        ),
        (
            "a_home_page_load_asks_github_nothing_while_its_word_is_fresh",
            home::a_home_page_load_asks_github_nothing_while_its_word_is_fresh,
        ),
        (
            "the_default_branch_follows_the_apps_installations",
            home::the_default_branch_follows_the_apps_installations,
        ),
        (
            "an_installation_webhook_lists_the_installations_at_once",
            home::an_installation_webhook_lists_the_installations_at_once,
        ),
        (
            "listing_queries_are_bounded_and_indexed",
            home::listing_queries_are_bounded_and_indexed,
        ),
        (
            "a_listed_work_stands_where_its_review_says",
            repository::a_listed_work_stands_where_its_review_says,
        ),
        (
            "a_listed_local_run_says_that_ci_failed_the_newest_head",
            repository::a_listed_local_run_says_that_ci_failed_the_newest_head,
        ),
        (
            "a_listed_local_run_says_that_ci_failed_since_it_opened",
            repository::a_listed_local_run_says_that_ci_failed_since_it_opened,
        ),
        (
            "the_repository_page_draws_with_its_listing_inline",
            repository::the_repository_page_draws_with_its_listing_inline,
        ),
        (
            "the_home_page_draws_with_its_data_inline",
            home::the_home_page_draws_with_its_data_inline,
        ),
        (
            "the_landing_page_shows_the_showcase_repository_to_anyone",
            home::the_landing_page_shows_the_showcase_repository_to_anyone,
        ),
        (
            "the_repository_page_names_its_default_branch_and_closed_pull_requests",
            repository::the_repository_page_names_its_default_branch_and_closed_pull_requests,
        ),
        (
            "a_live_page_of_a_private_repository_ends_with_its_access",
            repository::a_live_page_of_a_private_repository_ends_with_its_access,
        ),
        (
            "the_repository_page_updates_live",
            repository::the_repository_page_updates_live,
        ),
        (
            "a_deleted_branch_closes_its_work",
            repository::a_deleted_branch_closes_its_work,
        ),
        (
            "a_branch_said_gone_as_its_run_opens_stays_open",
            repository::a_branch_said_gone_as_its_run_opens_stays_open,
        ),
        (
            "the_schedule_closes_a_work_whose_branch_is_gone",
            repository::the_schedule_closes_a_work_whose_branch_is_gone,
        ),
        (
            "the_schedule_closes_a_work_whose_pull_request_closed_unheard",
            repository::the_schedule_closes_a_work_whose_pull_request_closed_unheard,
        ),
        (
            "a_film_varies_by_itself_only_as_the_very_files_the_host_knows",
            varying::a_film_varies_by_itself_only_as_the_very_files_the_host_knows,
        ),
        (
            "an_open_note_holds_a_film_that_varies_by_itself",
            varying::an_open_note_holds_a_film_that_varies_by_itself,
        ),
        (
            "an_open_page_hears_only_evidence_of_files_the_host_knows",
            varying::an_open_page_hears_only_evidence_of_files_the_host_knows,
        ),
        (
            "a_part_linked_to_a_film_stands_by_the_evidence_the_host_believes",
            varying::a_part_linked_to_a_film_stands_by_the_evidence_the_host_believes,
        ),
        (
            "a_gate_warns_of_a_claim_only_while_the_host_believes_its_legs",
            varying::a_gate_warns_of_a_claim_only_while_the_host_believes_its_legs,
        ),
        (
            "a_gate_is_done_though_its_legs_cannot_be_read",
            varying::a_gate_is_done_though_its_legs_cannot_be_read,
        ),
        (
            "a_gate_hears_legs_its_page_no_longer_shows",
            varying::a_gate_hears_legs_its_page_no_longer_shows,
        ),
        (
            "a_run_is_done_and_asks_though_its_evidence_cannot_be_read",
            varying::a_run_is_done_and_asks_though_its_evidence_cannot_be_read,
        ),
        (
            "a_passed_review_never_rests_on_evidence_that_cannot_be_read",
            varying::a_passed_review_never_rests_on_evidence_that_cannot_be_read,
        ),
        (
            "films_that_cannot_be_read_are_read_again_soon_though_github_fails",
            varying::films_that_cannot_be_read_are_read_again_soon_though_github_fails,
        ),
        (
            "a_merge_withdrawn_over_films_that_cannot_be_read_says_so",
            varying::a_merge_withdrawn_over_films_that_cannot_be_read_says_so,
        ),
        (
            "a_yes_on_a_film_that_varies_by_itself_is_only_its_givers_to_take_back",
            varying::a_yes_on_a_film_that_varies_by_itself_is_only_its_givers_to_take_back,
        ),
        (
            "many_at_once_never_reach_a_film_that_varies_by_itself",
            varying::many_at_once_never_reach_a_film_that_varies_by_itself,
        ),
        (
            "many_at_once_take_a_film_whose_evidence_is_of_another_file",
            varying::many_at_once_take_a_film_whose_evidence_is_of_another_file,
        ),
        (
            "many_at_once_save_nothing_while_evidence_cannot_be_read",
            varying::many_at_once_save_nothing_while_evidence_cannot_be_read,
        ),
        (
            "many_taken_back_at_once_leave_anothers_on_a_film_that_varies_by_itself",
            varying::many_taken_back_at_once_leave_anothers_on_a_film_that_varies_by_itself,
        ),
        (
            "a_showcase_picture_is_the_newest_proven_push_to_the_default_branch",
            showcase::a_showcase_picture_is_the_newest_proven_push_to_the_default_branch,
        ),
        (
            "a_showcase_picture_never_comes_from_another_branch_or_a_pull_request",
            showcase::a_showcase_picture_never_comes_from_another_branch_or_a_pull_request,
        ),
        (
            "a_showcase_picture_of_a_check_in_a_folder_names_the_check_then_the_picture",
            showcase::a_showcase_picture_of_a_check_in_a_folder_names_the_check_then_the_picture,
        ),
        (
            "a_showcase_picture_of_a_private_repository_with_the_app_is_served",
            showcase::a_showcase_picture_of_a_private_repository_with_the_app_is_served,
        ),
        (
            "an_unknown_showcase_picture_is_not_found",
            showcase::an_unknown_showcase_picture_is_not_found,
        ),
        (
            "a_showcase_picture_comes_only_from_a_run_a_push_started",
            showcase::a_showcase_picture_comes_only_from_a_run_a_push_started,
        ),
        (
            "a_rerun_of_an_older_push_never_takes_the_showcase_picture_back",
            showcase::a_rerun_of_an_older_push_never_takes_the_showcase_picture_back,
        ),
        (
            "a_showcase_picture_counts_a_weakening_only_once_an_admin_accepted_it",
            showcase::a_showcase_picture_counts_a_weakening_only_once_an_admin_accepted_it,
        ),
        (
            "a_picture_the_newest_proven_push_no_longer_takes_is_not_found",
            showcase::a_picture_the_newest_proven_push_no_longer_takes_is_not_found,
        ),
        (
            "a_showcase_picture_names_the_longest_check_of_its_run",
            showcase::a_showcase_picture_names_the_longest_check_of_its_run,
        ),
        (
            "a_showcase_film_answers_a_range",
            showcase::a_showcase_film_answers_a_range,
        ),
        (
            "a_showcase_picture_waits_for_a_newer_push_to_finish",
            showcase::a_showcase_picture_waits_for_a_newer_push_to_finish,
        ),
        (
            "a_showcase_serves_no_text_and_no_name_github_could_not_have",
            showcase::a_showcase_serves_no_text_and_no_name_github_could_not_have,
        ),
        (
            "a_showcase_picture_outlasts_many_newer_pushes_that_did_not_prove_it",
            showcase::a_showcase_picture_outlasts_many_newer_pushes_that_did_not_prove_it,
        ),
        (
            "a_films_webp_address_serves_its_animated_copy",
            showcase::a_films_webp_address_serves_its_animated_copy,
        ),
        (
            "a_still_named_like_a_films_copy_wins",
            showcase::a_still_named_like_a_films_copy_wins,
        ),
        (
            "the_policy_decides_who_reads_a_private_repository",
            access::the_policy_decides_who_reads_a_private_repository,
        ),
        (
            "an_answer_github_never_finishes_is_no_answer",
            access::an_answer_github_never_finishes_is_no_answer,
        ),
        (
            "github_failing_is_no_answer",
            access::github_failing_is_no_answer,
        ),
        (
            "the_policy_decides_who_reads_a_file_with_the_cli",
            access::the_policy_decides_who_reads_a_file_with_the_cli,
        ),
        (
            "the_policy_decides_who_says_a_verdict_or_accepts",
            access::the_policy_decides_who_says_a_verdict_or_accepts,
        ),
        (
            "the_policy_decides_who_writes_notes",
            access::the_policy_decides_who_writes_notes,
        ),
        (
            "releases_are_the_published_ones_newest_first",
            releases::releases_are_the_published_ones_newest_first,
        ),
        (
            "a_private_repositorys_releases_show_only_to_who_may_read_it",
            releases::a_private_repositorys_releases_show_only_to_who_may_read_it,
        ),
        (
            "releases_github_does_not_give_are_never_called_none",
            releases::releases_github_does_not_give_are_never_called_none,
        ),
        (
            "releases_behind_many_drafts_are_still_found",
            releases::releases_behind_many_drafts_are_still_found,
        ),
        (
            "kept_releases_that_no_longer_read_are_asked_again",
            releases::kept_releases_that_no_longer_read_are_asked_again,
        ),
        (
            "releases_are_read_only_as_far_as_they_are_needed",
            releases::releases_are_read_only_as_far_as_they_are_needed,
        ),
        (
            "the_cli_is_told_the_newest_release_and_the_lowest_version_taken",
            versions::the_cli_is_told_the_newest_release_and_the_lowest_version_taken,
        ),
        (
            "a_run_from_a_cli_older_than_the_host_takes_is_refused",
            versions::a_run_from_a_cli_older_than_the_host_takes_is_refused,
        ),
        (
            "push_encryption_matches_the_rfc_8291_example",
            push::push_encryption_matches_the_rfc_8291_example,
        ),
        (
            "each_push_is_encrypted_with_a_fresh_key_and_salt",
            push::each_push_is_encrypted_with_a_fresh_key_and_salt,
        ),
        (
            "a_push_is_signed_with_the_host_vapid_key",
            push::a_push_is_signed_with_the_host_vapid_key,
        ),
        (
            "anyone_reads_the_hosts_public_push_key",
            push::anyone_reads_the_hosts_public_push_key,
        ),
        (
            "a_browser_turns_push_on_and_off",
            push::a_browser_turns_push_on_and_off,
        ),
        (
            "push_takes_only_a_push_service_and_real_keys",
            push::push_takes_only_a_push_service_and_real_keys,
        ),
        (
            "a_test_push_reaches_each_browser_encrypted_and_signed",
            push::a_test_push_reaches_each_browser_encrypted_and_signed,
        ),
        (
            "a_browser_its_push_service_says_is_gone_is_forgotten",
            push::a_browser_its_push_service_says_is_gone_is_forgotten,
        ),
        ("which_kinds_push_is_kept", push::which_kinds_push_is_kept),
        (
            "choices_sent_as_the_page_goes_outlast_an_earlier_save_that_ends_last",
            push::choices_sent_as_the_page_goes_outlast_an_earlier_save_that_ends_last,
        ),
        (
            "only_an_earlier_save_of_the_same_page_comes_too_late",
            push::only_an_earlier_save_of_the_same_page_comes_too_late,
        ),
        (
            "a_save_of_a_page_left_behind_comes_too_late_once_the_next_page_saved",
            push::a_save_of_a_page_left_behind_comes_too_late_once_the_next_page_saved,
        ),
        (
            "turns_older_than_a_day_go_with_the_persons_next_save",
            push::turns_older_than_a_day_go_with_the_persons_next_save,
        ),
        (
            "the_service_worker_and_manifest_are_served_from_the_root",
            push::the_service_worker_and_manifest_are_served_from_the_root,
        ),
        (
            "a_work_that_waits_tells_its_author_once_until_it_is_handled",
            push::a_work_that_waits_tells_its_author_once_until_it_is_handled,
        ),
        (
            "a_work_nobody_can_be_told_as_author_tells_everyone_who_may_act",
            push::a_work_nobody_can_be_told_as_author_tells_everyone_who_may_act,
        ),
        (
            "an_author_who_turned_a_kind_off_hands_it_to_nobody",
            push::an_author_who_turned_a_kind_off_hands_it_to_nobody,
        ),
        (
            "a_push_no_browser_took_is_sent_again",
            push::a_push_no_browser_took_is_sent_again,
        ),
        (
            "an_author_whose_last_browser_is_gone_hands_it_to_the_others_at_once",
            push::an_author_whose_last_browser_is_gone_hands_it_to_the_others_at_once,
        ),
        (
            "a_conflicting_pull_request_says_so_once_its_ci_never_came",
            conflicts::a_conflicting_pull_request_says_so_once_its_ci_never_came,
        ),
        (
            "an_approved_head_says_its_base_moved_into_a_conflict_and_stays_approved",
            conflicts::an_approved_head_says_its_base_moved_into_a_conflict_and_stays_approved,
        ),
        (
            "a_head_with_a_workflow_attempt_is_not_asked_about",
            conflicts::a_head_with_a_workflow_attempt_is_not_asked_about,
        ),
        (
            "a_closed_pull_request_whose_webhook_never_came_closes_its_work",
            reconcile::a_closed_pull_request_whose_webhook_never_came_closes_its_work,
        ),
        (
            "a_workflow_run_whose_end_never_came_ends_the_review",
            reconcile::a_workflow_run_whose_end_never_came_ends_the_review,
        ),
        (
            "a_job_whose_end_never_came_cancels_its_run",
            reconcile::a_job_whose_end_never_came_cancels_its_run,
        ),
        ("check_again_settles_a_review_stuck_on_ci_whose_job_ended", admin::check_again_settles_a_review_stuck_on_ci_whose_job_ended),
        ("check_again_needs_write_access", admin::check_again_needs_write_access),
        ("a_stuck_review_shows_in_the_admin_section_and_checking_again_twice_changes_nothing", admin::a_stuck_review_shows_in_the_admin_section_and_checking_again_twice_changes_nothing),
        ("a_weaker_proof_is_listed_with_its_ci_run_also_after_a_local_run", admin::a_weaker_proof_is_listed_with_its_ci_run_also_after_a_local_run),
        ("an_accept_of_anything_but_what_its_run_weakens_records_nothing", admin::an_accept_of_anything_but_what_its_run_weakens_records_nothing),
        ("an_accept_of_a_commit_the_work_moved_on_from_records_nothing", admin::an_accept_of_a_commit_the_work_moved_on_from_records_nothing),
        ("an_accept_of_a_newer_run_replaces_the_one_before", admin::an_accept_of_a_newer_run_replaces_the_one_before),
        ("an_accept_holds_after_a_local_run_of_another_commit", admin::an_accept_holds_after_a_local_run_of_another_commit),
        ("an_accept_of_a_run_a_newer_one_replaced_records_nothing", admin::an_accept_of_a_run_a_newer_one_replaced_records_nothing),
        ("an_accept_of_an_older_split_proof_records_nothing", admin::an_accept_of_an_older_split_proof_records_nothing),
        ("a_late_gate_of_an_older_split_proof_is_neither_offered_nor_accepted", admin::a_late_gate_of_an_older_split_proof_is_neither_offered_nor_accepted),
        ("an_older_run_whose_first_runner_came_late_is_neither_offered_nor_accepted", admin::an_older_run_whose_first_runner_came_late_is_neither_offered_nor_accepted),
        ("an_accept_of_a_job_renamed_or_split_since_records_nothing", admin::an_accept_of_a_job_renamed_or_split_since_records_nothing),
        ("an_accept_records_nothing_while_github_does_not_order_two_ci_runs", admin::an_accept_records_nothing_while_github_does_not_order_two_ci_runs),
        ("send_now_needs_write_access", admin::send_now_needs_write_access),
        ("a_person_sees_and_ends_only_their_own_sign_ins", admin::a_person_sees_and_ends_only_their_own_sign_ins),
        ("settings_list_the_share_links_a_person_made", admin::settings_list_the_share_links_a_person_made),
        ("a_sign_in_from_before_user_ids_learns_its_id_once", admin::a_sign_in_from_before_user_ids_learns_its_id_once),
        ("the_settings_page_asks_to_sign_in_first", admin::the_settings_page_asks_to_sign_in_first),
        ("a_share_whose_repository_its_maker_lost_is_hidden_and_still_revocable", admin::a_share_whose_repository_its_maker_lost_is_hidden_and_still_revocable),
        ("a_login_someone_gave_up_never_shows_their_shares_or_sign_ins", admin::a_login_someone_gave_up_never_shows_their_shares_or_sign_ins),
        ("rows_from_before_user_ids_learn_them_from_the_same_login", admin::rows_from_before_user_ids_learn_them_from_the_same_login),
        (
            "the_schedule_wakes_only_works_that_are_due",
            reconcile::the_schedule_wakes_only_works_that_are_due,
        ),
        (
            "an_older_job_state_never_overwrites_a_newer_one",
            reconcile::an_older_job_state_never_overwrites_a_newer_one,
        ),
        (
            "a_publish_whose_answer_was_lost_stays_owed_and_writes_once",
            reconcile::a_publish_whose_answer_was_lost_stays_owed_and_writes_once,
        ),
        (
            "a_publish_github_refuses_is_blocked_with_its_reason",
            reconcile::a_publish_github_refuses_is_blocked_with_its_reason,
        ),
        (
            "a_person_s_comment_quoting_the_marker_is_never_taken",
            reconcile::a_person_s_comment_quoting_the_marker_is_never_taken,
        ),
        (
            "a_work_closed_over_a_week_ago_is_observed_only_when_a_hint_names_it",
            reconcile::a_work_closed_over_a_week_ago_is_observed_only_when_a_hint_names_it,
        ),
        (
            "an_installation_given_back_sends_what_was_refused_meanwhile",
            reconcile::an_installation_given_back_sends_what_was_refused_meanwhile,
        ),
        (
            "observing_an_unchanged_pull_request_asks_with_its_etag",
            reconcile::observing_an_unchanged_pull_request_asks_with_its_etag,
        ),
        #[cfg(unix)]
        (
            "stopping_waits_for_every_process_of_the_worker",
            worker::stopping_waits_for_every_process_of_the_worker,
        ),
        #[cfg(target_os = "linux")]
        (
            "the_tests_settled_which_network_they_run_on",
            the_tests_settled_which_network_they_run_on,
        ),
        #[cfg(target_os = "linux")]
        (
            "the_workers_state_lies_in_memory",
            worker::the_workers_state_lies_in_memory,
        ),
        #[cfg(target_os = "linux")]
        (
            "the_state_goes_to_disk_when_memory_cannot_hold_it",
            state::the_state_goes_to_disk_when_memory_cannot_hold_it,
        ),
        #[cfg(target_os = "linux")]
        (
            "only_the_state_of_an_ended_run_is_cleared",
            state::only_the_state_of_an_ended_run_is_cleared,
        ),
    ];
    let mut trials: Vec<Trial> = tests
        .iter()
        .map(|&(name, test)| Trial::test(name, move || run(test)))
        .collect();
    trials.push(Trial::test("pictures", || run(pictures)).with_ignored_flag(true));
    trials.push(
        Trial::test("long_line_pictures", || run(long_line_pictures)).with_ignored_flag(true),
    );
    let conclusion = libtest_mimic::run(&args, trials);
    if let Some(world) = WORLD.get() {
        if conclusion.has_failed() {
            eprintln!("wrangler dev said:\n{}", world.worker.log());
        }
        world.worker.stop();
        world.worker.clear(conclusion.has_failed());
    }
    conclusion.exit();
}

/// Their own has only loopback; the machine's is used only when it allows no other, which is said.
#[cfg(target_os = "linux")]
fn the_tests_settled_which_network_they_run_on() {
    let settled = network::settled().expect("main settles it before any test");
    if settled == network::Network::Own {
        assert_eq!(
            network::interfaces(),
            ["lo"],
            "their own network has only loopback"
        );
    }
}

/// Runs one test once the world is up. Starting the worker builds it, which can take minutes,
/// so a test must never read the clock before: a token it signed would expire while it waits.
fn run(test: fn()) -> Result<(), Failed> {
    std::panic::catch_unwind(|| {
        world();
        test();
    })
    .map_err(|panic| {
        let message = panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
            .unwrap_or_default();
        Failed::from(message)
    })
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        .try_into()
        .unwrap()
}

// The protocol.

fn installed_says_yes_for_a_repository_with_the_app() {
    let answer = api("GET", "/api/v2/installed", &ci("owner/repo", 1), None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json(), json!({"installed": true}));
}

fn installed_says_no_with_the_install_link() {
    let answer = api("GET", "/api/v2/installed", &ci("owner/bare", 1), None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json(),
        json!({"installed": false, "install": INSTALL_URL})
    );
}

fn a_call_without_a_token_is_refused() {
    let answer = request("GET", "/api/v2/installed", &[], None);
    assert_eq!(answer.status, 401, "{}", answer.text());
    let answer = request("POST", "/api/v2/runs", &[], Some(b"{}".to_vec()));
    assert_eq!(answer.status, 401, "{}", answer.text());
}

fn a_token_signed_by_another_key_is_refused() {
    let token = sign(&world().stranger, &claims("owner/repo", 1));
    let answer = api("GET", "/api/v2/installed", &token, None);
    assert_eq!(answer.status, 401, "{}", answer.text());
}

fn an_expired_token_is_refused() {
    let mut claims = claims("owner/repo", 1);
    claims["iat"] = json!(now() - 900);
    claims["nbf"] = json!(now() - 900);
    claims["exp"] = json!(now() - 300);
    let answer = api("GET", "/api/v2/installed", &oidc(&claims), None);
    assert_eq!(answer.status, 401, "{}", answer.text());
}

fn a_token_for_another_audience_is_refused() {
    let mut claims = claims("owner/repo", 1);
    claims["aud"] = json!("https://elsewhere.test");
    let answer = api("GET", "/api/v2/installed", &oidc(&claims), None);
    assert_eq!(answer.status, 401, "{}", answer.text());
}

fn a_token_from_another_issuer_is_refused() {
    let mut claims = claims("owner/repo", 1);
    claims["iss"] = json!("https://issuer.elsewhere.test");
    let answer = api("GET", "/api/v2/installed", &oidc(&claims), None);
    assert_eq!(answer.status, 401, "{}", answer.text());
}

fn a_run_is_refused_unless_the_app_is_installed() {
    let job = Job::push("owner/bare", "bare");
    let answer = job.open_answer(&job.opening(&["tests"]));
    assert_eq!(answer.status, 403, "{}", answer.text());
    assert!(answer.text().contains(INSTALL_URL), "{}", answer.text());
}

fn a_run_for_another_repository_is_refused() {
    let job = Job::push("owner/repo", "theirs");
    let mut body = job.opening(&["tests"]);
    body["repository"] = json!("other/repo");
    let answer = job.open_answer(&body);
    assert_eq!(answer.status, 403, "{}", answer.text());
}

fn a_run_for_another_pull_request_is_refused() {
    // A pull request's token names its merge ref; it opens no run of another pull request.
    let job = Job::pull("owner/repo", 4, "four");
    let mut body = job.opening(&["tests"]);
    body["pull"]["number"] = json!(5);
    let answer = job.open_answer(&body);
    assert_eq!(answer.status, 403, "{}", answer.text());
    // Nor of a push.
    let mut body = job.opening(&["tests"]);
    body.as_object_mut().unwrap().remove("pull");
    let answer = job.open_answer(&body);
    assert_eq!(answer.status, 403, "{}", answer.text());
}

fn a_run_for_another_branch_is_refused() {
    // A push of one branch opens no run of another.
    let job = Job::push("owner/repo", "mine");
    let mut body = job.opening(&["tests"]);
    body["branch"] = json!("main");
    let answer = job.open_answer(&body);
    assert_eq!(answer.status, 403, "{}", answer.text());
    // A pull request's run is of its own head branch.
    let job = Job::pull("owner/repo", 6, "six");
    let mut body = job.opening(&["tests"]);
    body["branch"] = json!("main");
    let answer = job.open_answer(&body);
    assert_eq!(answer.status, 403, "{}", answer.text());
}

fn a_run_opens_and_answers_the_page_of_its_work() {
    let app = &world().worker.url;
    let push = Job::push("owner/repo", "feat/opens");
    let opened = push.open(&["tests"]);
    assert_eq!(opened.url, format!("{app}/owner/repo/work/feat/opens"));
    assert_eq!(opened.id.len(), 32, "{}", opened.id);
    // A pull request's work shows at the pull request.
    let pull = Job::pull("owner/repo", 7, "feat/seven");
    let opened = pull.open(&["tests"]);
    assert_eq!(opened.url, format!("{app}/owner/repo/pull/7"));
    // Once the branch has a pull request, its branch page is the same page.
    let snapshot = live("/owner/repo/work/feat/seven", &[]);
    assert_eq!(snapshot.status, 200, "{}", snapshot.text());
    assert_eq!(snapshot.json()["work"]["pull"]["number"], 7);
    // A branch with characters a path gives a meaning to is escaped.
    let odd = Job::push("owner/repo", "odd#branch?");
    let opened = odd.open(&["tests"]);
    assert_eq!(opened.url, format!("{app}/owner/repo/work/odd%23branch%3F"));
    let snapshot = live("/owner/repo/work/odd%23branch%3F", &[]);
    assert_eq!(snapshot.status, 200, "{}", snapshot.text());
    assert_eq!(snapshot.json()["work"]["branch"], "odd#branch?");
}

fn checks_stream_into_the_run() {
    let job = Job::push("owner/repo", "feat/stream");
    let run = job.open(&["fmt", "tests", "lint"]);
    let path = "/owner/repo/work/feat/stream";
    let first = live(path, &[]).json();
    assert_eq!(first["kind"], "snapshot");
    assert_eq!(first["work"]["repository"], "owner/repo");
    assert_eq!(first["work"]["branch"], "feat/stream");
    let ids: Vec<&str> = first["runs"][0]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        ["fmt", "tests", "lint"],
        "the planned checks, in order"
    );
    assert_eq!(first["runs"][0]["state"], "running");
    assert_eq!(first["runs"][0]["source"]["job"], "proof");

    assert_eq!(job.started(&run.id, "fmt").status, 200);
    let answer = job.finished(&run.id, &entry("fmt", "passed"), &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json(), json!({"missing": []}));
    assert_eq!(job.started(&run.id, "tests").status, 200);
    // A check the run did not plan joins at the end.
    assert_eq!(job.started(&run.id, "extra").status, 200);

    let now = live(path, &[]).json();
    let checks = &now["runs"][0]["checks"];
    assert_eq!(checks[0]["entry"]["outcome"], "passed", "{now:#}");
    assert_eq!(checks[0]["entry"]["seconds"], 1.5, "{now:#}");
    assert!(checks[1]["started"].is_number(), "{now:#}");
    assert!(checks[1].get("entry").is_none(), "{now:#}");
    assert!(
        checks[2].get("started").is_none(),
        "lint has not started: {now:#}"
    );
    assert_eq!(checks[3]["id"], "extra", "{now:#}");
    // Each event counts: the snapshot says which one it holds.
    assert_eq!(
        now["seq"].as_u64().unwrap(),
        first["seq"].as_u64().unwrap() + 4,
        "{now:#}"
    );
}

fn a_finished_check_asks_only_for_the_files_the_repository_lacks() {
    let log: &[u8] = b"the output of tests, which does not change";
    let job = Job::push("owner/repo", "feat/lacks");
    let run = job.open(&["tests"]);
    let answer = job.finished(
        &run.id,
        &entry("tests", "passed"),
        &[("outputs/tests.log", log)],
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json(), json!({"missing": [sha256(log)]}));
    assert_eq!(job.send(log).status, 204);

    // The next run of the repository holds it already.
    let run = job.open(&["tests"]);
    let answer = job.finished(
        &run.id,
        &entry("tests", "passed"),
        &[("outputs/tests.log", log)],
    );
    assert_eq!(answer.json(), json!({"missing": []}));

    // Blobs are kept per repository: another repository sends its own.
    let other = Job::push("other/repo", "feat/lacks");
    let run = other.open(&["tests"]);
    let answer = other.finished(
        &run.id,
        &entry("tests", "passed"),
        &[("outputs/tests.log", log)],
    );
    assert_eq!(answer.json(), json!({"missing": [sha256(log)]}));
}

fn a_blob_whose_bytes_do_not_hash_to_its_name_is_refused() {
    let honest: &[u8] = b"<p>honest bytes</p>";
    let job = Job::push("owner/repo", "feat/honest");
    let run = job.open(&["tests"]);
    job.finished(
        &run.id,
        &entry("tests", "passed"),
        &[("outputs/tests.log", honest)],
    );
    // As long as the honest bytes, so only their hash tells them apart.
    let forged: &[u8] = b"<p>forged bytes</p>";
    assert_eq!(forged.len(), honest.len());
    let path = format!("/api/v2/blobs/{}", sha256(honest));
    let answer = api("PUT", &path, &job.token(), Some(forged.to_vec()));
    assert_eq!(answer.status, 400, "{}", answer.text());
    assert!(answer.text().contains("hash"), "{}", answer.text());
    // Nothing was kept: the honest bytes are still asked for, and still taken.
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 409, "{}", answer.text());
    assert_eq!(job.send(honest).status, 204);
}

fn a_blob_no_run_names_is_refused() {
    let job = Job::push("owner/repo", "feat/nobody");
    let answer = job.send(b"bytes nobody asked for");
    assert_eq!(answer.status, 409, "{}", answer.text());
}

fn a_run_keeps_a_row_per_check_not_per_file() {
    // Many pictures of the same bytes, as a run of pictures that did not change has: D1 bills
    // each row a run keeps per file as a write, every index of it too.
    let picture: &[u8] = b"\x89PNG a picture that did not change";
    let log: &[u8] = b"the output of screens";
    let paths: Vec<String> = (0..40)
        .map(|n| format!("looks/screens/after/{n}.png"))
        .collect();
    let mut files: Vec<(&str, &[u8])> = paths.iter().map(|p| (p.as_str(), picture)).collect();
    files.push(("outputs/screens.log", log));
    let job = Job::push("owner/repo", "feat/rows");
    let run = job.open(&["screens", "tests"]);
    let answer = job.finished(&run.id, &entry("screens", "passed"), &files);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(job.send(picture).status, 204, "the picture is taken");
    assert_eq!(job.send(log).status, 204, "the log is taken");
    job.finished(&run.id, &entry("tests", "passed"), &[]);
    let checks = [entry("screens", "passed"), entry("tests", "passed")];
    let answer = job.done(&run.id, &checks, &files);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        world().worker.rows(&run.id),
        2,
        "one row for each of the two checks, none for its 41 files"
    );
}

fn done_is_refused_while_a_file_is_missing() {
    let log: &[u8] = b"the output of a check whose bytes never came";
    let picture: &[u8] = b"\x89PNG a picture only done names";
    let job = Job::push("owner/repo", "feat/missing");
    let run = job.open(&["tests"]);
    job.finished(
        &run.id,
        &entry("tests", "passed"),
        &[("outputs/tests.log", log)],
    );
    // Done names the files the bundle holds besides; it lacks both, and says which.
    let files: &[(&str, &[u8])] = &[
        ("outputs/tests.log", log),
        ("looks/screens/after.png", picture),
    ];
    let answer = job.done(&run.id, &[entry("tests", "passed")], files);
    assert_eq!(answer.status, 409, "{}", answer.text());
    let mut wanted = vec![sha256(log), sha256(picture)];
    wanted.sort();
    assert_eq!(answer.json()["missing"], json!(wanted), "{}", answer.text());
    let path = "/owner/repo/work/feat/missing";
    assert_eq!(live(path, &[]).json()["runs"][0]["state"], "running");

    assert_eq!(job.send(log).status, 204);
    assert_eq!(job.send(picture).status, 204);
    // The proof's entries are the final word on each check.
    let mut last = entry("tests", "passed");
    last["unstable"] = json!(true);
    let answer = job.done(&run.id, &[last], files);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let url = format!("{}{path}", world().worker.url);
    assert_eq!(answer.json(), json!({"url": url}));
    let now = live(path, &[]).json();
    assert_eq!(now["runs"][0]["state"], "done", "{now:#}");
    assert_eq!(now["runs"][0]["checks"][0]["entry"]["unstable"], true);
}

fn a_run_takes_calls_only_from_its_own_repository_and_ref() {
    let job = Job::pull("owner/repo", 8, "feat/eight");
    let run = job.open(&["tests"]);
    // Another repository's token does not find it.
    let stranger = Job::pull("other/repo", 8, "feat/eight");
    assert_eq!(stranger.started(&run.id, "tests").status, 404);
    assert_eq!(stranger.done(&run.id, &[], &[]).status, 404);
    // A token of the same repository for another pull request may not write it.
    let other = Job::pull("owner/repo", 9, "feat/eight");
    let answer = other.started(&run.id, "tests");
    assert_eq!(answer.status, 403, "{}", answer.text());
    assert_eq!(other.done(&run.id, &[], &[]).status, 403);
    // Nor may a push of the same branch.
    let push = Job::push("owner/repo", "feat/eight");
    assert_eq!(push.started(&run.id, "tests").status, 403);
    // Its own job may.
    assert_eq!(job.started(&run.id, "tests").status, 200);
}

fn a_closed_run_takes_nothing_more() {
    let job = Job::push("owner/repo", "feat/closed");
    let run = job.open(&["tests"]);
    assert_eq!(
        job.done(&run.id, &[entry("tests", "passed")], &[]).status,
        200
    );
    let answer = job.started(&run.id, "tests");
    assert_eq!(answer.status, 409, "{}", answer.text());
    assert_eq!(
        job.done(&run.id, &[entry("tests", "passed")], &[]).status,
        409
    );
}

fn done_refuses_a_proof_of_an_unknown_schema() {
    let job = Job::push("owner/repo", "feat/schema");
    let run = job.open(&["tests"]);
    let mut body = job.closing(&[], &[], &[]);
    body["proof"]["schema"] = json!(99);
    let path = format!("/api/v2/runs/{}/done", run.id);
    let answer = api("POST", &path, &job.token(), Some(body.to_string().into()));
    assert_eq!(answer.status, 400, "{}", answer.text());
    assert!(answer.text().contains("99"), "{}", answer.text());
}

// The pages.

fn the_work_page_is_served_for_a_navigation() {
    let job = Job::pull("owner/repo", 20, "feat/page");
    job.open(&["tests"]);
    for path in ["/owner/repo/work/feat/page", "/owner/repo/pull/20"] {
        let answer = navigate(path, &[]);
        assert_eq!(answer.status, 200, "{path}: {}", answer.text());
        assert!(
            answer
                .header("content-type")
                .unwrap()
                .starts_with("text/html"),
            "{path}"
        );
        let html = answer.text();
        assert!(html.contains(r#"<div id="app">"#), "{path}: {html}");
        // The app's script is served beside it, from the same origin.
        let start = html.find("/assets/").unwrap();
        let end = start + html[start..].find('"').unwrap();
        let script = get(&html[start..end], &[]);
        assert_eq!(script.status, 200, "{}", &html[start..end]);
        // Scripts under /assets come without the page's policy, so the comparing worker, a
        // script there, runs its wasm under no policy and the page's needs no 'wasm-unsafe-eval'.
        assert_eq!(
            script.header("content-security-policy"),
            None,
            "assets carry no policy"
        );
        let policy = answer.header("content-security-policy").unwrap();
        assert!(policy.contains("frame-ancestors 'none'"), "{policy}");
        // Pictures, films and texts load from the files origin only; the page reads a text
        // there to diff it.
        let files = &world().worker.files;
        for directive in [
            format!("img-src {files}"),
            format!("media-src {files}"),
            format!("connect-src 'self' {files};"),
        ] {
            assert!(policy.contains(&directive), "{policy}");
        }
        // No page shows a picture from anywhere else.
        assert!(
            policy.contains(&format!("img-src {files} 'self' data:;")),
            "{policy}"
        );
    }
}

fn an_unknown_work_is_not_found() {
    for path in [
        "/owner/repo/work/no-such-branch",
        "/owner/repo/pull/999",
        "/owner/repo/elsewhere/x",
    ] {
        assert_eq!(navigate(path, &[]).status, 404, "{path}");
    }
    assert_eq!(live("/owner/repo/work/no-such-branch", &[]).status, 404);
}

fn the_app_origin_serves_no_files_and_the_files_origin_no_pages() {
    let log: &[u8] = b"<script>steal(document.cookie)</script>";
    let job = Job::push("owner/repo", "feat/origins");
    let run = job.open(&["tests"]);
    job.finished(
        &run.id,
        &entry("tests", "passed"),
        &[("looks/tests/home.png", log)],
    );
    job.send(log);
    let page = "/owner/repo/work/feat/origins";
    let answer = navigate(page, &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(!answer.text().contains("steal"));
    let answer = get(&format!("{page}/looks/tests/home.png"), &[]);
    assert_eq!(answer.status, 404, "{}", answer.text());
    // The files origin answers none of the app's paths.
    for path in [
        page,
        "/login",
        "/api/v2/installed",
        "/live/owner/repo/work/feat/origins",
    ] {
        let answer = get_url(&format!("{}{path}", world().worker.files), &[]);
        assert_eq!(answer.status, 404, "{path}: {}", answer.text());
    }
    // Under a grant, the file is there, as the picture its name says and nothing else.
    let grant = files_base("owner/repo", &run.id, &[]);
    let answer = get_url(&format!("{grant}looks/tests/home.png"), &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.body, log);
    assert_eq!(answer.header("content-type").unwrap(), "image/png");
    assert_eq!(answer.header("x-content-type-options").unwrap(), "nosniff");
    let policy = answer.header("content-security-policy").unwrap();
    assert!(
        policy.contains(&format!("frame-ancestors {}", world().worker.url)),
        "{policy}"
    );
}

// Who sees a page.

fn a_private_work_sends_a_stranger_to_sign_in() {
    Job::push("owner/secret", "feat/stranger").open(&["tests"]);
    let path = "/owner/secret/work/feat/stranger";
    let answer = navigate(path, &[]);
    assert_eq!(answer.status, 302, "{}", answer.text());
    assert_eq!(
        answer.header("location").unwrap(),
        format!("/login?next={}", path.replace('/', "%2F"))
    );
    // Its live connection answers without a sign in, and says nothing of the work.
    let answer = live(path, &[]);
    assert_eq!(answer.status, 401, "{}", answer.text());
    assert!(
        !answer.text().contains("feat/stranger"),
        "{}",
        answer.text()
    );
}

fn a_reader_signs_in_and_sees_a_private_work() {
    Job::pull("owner/secret", 31, "feat/reader").open(&["tests"]);
    let path = "/owner/secret/pull/31";
    let session = sign_in("reader-code", path);
    let answer = navigate(path, &[("Cookie", &session)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let answer = live(path, &[("Cookie", &session)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json()["work"]["branch"], "feat/reader");
}

fn a_signed_in_person_without_access_gets_not_found() {
    Job::push("owner/secret", "feat/no-access").open(&["tests"]);
    let path = "/owner/secret/work/feat/no-access";
    let session = sign_in("stranger-code", path);
    assert_eq!(navigate(path, &[("Cookie", &session)]).status, 404);
    assert_eq!(live(path, &[("Cookie", &session)]).status, 404);
}

fn an_unknown_repository_looks_like_a_private_one() {
    let path = "/nobody/nothing/work/main";
    let answer = navigate(path, &[]);
    assert_eq!(answer.status, 302, "{}", answer.text());
    let session = sign_in("stranger-code", path);
    assert_eq!(navigate(path, &[("Cookie", &session)]).status, 404);
}

fn a_forged_session_counts_as_none() {
    Job::push("owner/secret", "feat/forged").open(&["tests"]);
    let path = "/owner/secret/work/feat/forged";
    let session = sign_in("reader-code", path);
    let mut forged = session.clone();
    let last = forged.pop().unwrap();
    forged.push(if last == 'A' { 'B' } else { 'A' });
    let answer = navigate(path, &[("Cookie", &forged)]);
    assert_eq!(answer.status, 302, "{}", answer.text());
}

fn sign_in_refuses_a_state_it_did_not_give() {
    let answer = get("/login?next=%2F", &[]);
    let cookie = cookie(&answer, "signin").unwrap();
    let answer = get(
        "/callback?code=reader-code&state=not-the-state",
        &[("Cookie", &cookie)],
    );
    assert_eq!(answer.status, 400, "{}", answer.text());
    assert!(cookie_set(&answer, "session").is_none());
}

fn a_sign_in_that_did_not_finish_leads_back_to_where_it_began() {
    let started = get("/login?next=%2Fsettings", &[]);
    let signin = cookie(&started, "signin").unwrap();
    let state = started
        .header("location")
        .unwrap()
        .split(['?', '&'])
        .find_map(|pair| pair.strip_prefix("state="))
        .unwrap()
        .to_owned();
    // The person pressed Cancel on GitHub; what the address says is nobody's word to show.
    let answer = navigate(
        &format!("/callback?error=access_denied&error_description=pay%20here&state={state}"),
        &[("Cookie", &signin)],
    );
    assert_eq!(answer.status, 400, "{}", answer.text());
    assert_eq!(
        answer.header("content-type").unwrap(),
        "text/html; charset=utf-8",
        "a page, not bare text"
    );
    assert_eq!(
        answer.header("cache-control").unwrap(),
        "no-store",
        "each answer is its own"
    );
    let policy = answer.header("content-security-policy").unwrap();
    assert!(policy.contains("default-src 'self'"), "{policy}");
    assert!(
        cookie_set(&answer, "session").is_none(),
        "nobody is signed in"
    );
    assert_eq!(
        inline(&answer),
        json!({"kind": "sign-in-failed", "why": "you stopped the sign in on GitHub", "next": "/settings"}),
        "the host's own words, and where the sign in began"
    );
    assert!(!answer.text().contains("pay"), "{}", answer.text());
    assert!(!answer.text().contains(&state), "{}", answer.text());

    // Without the cookie of a sign in, which a browser drops once it is too old, nothing says
    // where it began, nor which of the two it is.
    let answer = navigate(
        "/callback?code=reader-code&state=x&next=https://evil.example",
        &[],
    );
    assert_eq!(answer.status, 400, "{}", answer.text());
    assert_eq!(
        inline(&answer),
        json!({"kind": "sign-in-failed", "why": "this sign in can no longer be finished", "next": "/"}),
        "neither the address's `next` nor a guess"
    );

    // GitHub did not answer while its code was traded: it is not the host that failed.
    let failing = world().github.fail("unsteady-code", github::Failure::Down);
    let answer = access::callback_of("unsteady-code");
    drop(failing);
    assert_eq!(answer.status, 502, "{}", answer.text());
    assert_eq!(
        inline(&answer)["why"],
        "GitHub could not finish the sign in",
        "it is not the host that failed"
    );
}

/// What the host put in the page for its first paint.
fn inline(page: &Answer) -> Value {
    let text = page.text();
    let block = text
        .split_once(r#"<script type="application/json" id="data">"#)
        .and_then(|(_, rest)| rest.split_once("</script>"))
        .unwrap_or_else(|| panic!("no data in the page: {text}"));
    serde_json::from_str(block.0).unwrap()
}

fn sign_in_never_sends_anyone_to_another_site() {
    // Browsers drop tabs and line breaks from a URL, so `/\t/evil.example` would lead to
    // `//evil.example`, another site; a backslash reads as a slash.
    for next in [
        "%2F%09%2Fevil.example",
        "%2F%0A%2Fevil.example",
        "%2F%0D%2Fevil.example",
        "%2F%2Fevil.example",
        "%2F%5Cevil.example",
        "https%3A%2F%2Fevil.example",
    ] {
        let answer = get(&format!("/login?next={next}"), &[]);
        assert_eq!(answer.status, 302, "{next}: {}", answer.text());
        let authorize = answer.header("location").unwrap();
        let state = authorize
            .split(['?', '&'])
            .find_map(|pair| pair.strip_prefix("state="))
            .unwrap()
            .to_owned();
        let signin = cookie(&answer, "signin").unwrap();
        let answer = get(
            &format!("/callback?code=reader-code&state={state}"),
            &[("Cookie", &signin)],
        );
        assert_eq!(answer.status, 302, "{next}: {}", answer.text());
        assert_eq!(answer.header("location").unwrap(), "/", "{next}");
    }
}

fn logout_ends_the_session() {
    Job::push("owner/secret", "feat/logout").open(&["tests"]);
    let path = "/owner/secret/work/feat/logout";
    let session = sign_in("reader-code", path);
    assert_eq!(navigate(path, &[("Cookie", &session)]).status, 200);
    let answer = get("/logout", &[("Cookie", &session)]);
    assert_eq!(answer.status, 302, "{}", answer.text());
    let cleared = cookie_set(&answer, "session").unwrap();
    assert!(cleared.contains("Max-Age=0"), "{cleared}");
    // The host forgot the session: the old cookie, sent again, is no sign in.
    let answer = navigate(path, &[("Cookie", &session)]);
    assert_eq!(answer.status, 302, "{}", answer.text());
    let location = answer.header("location").unwrap();
    assert!(location.starts_with("/login?"), "{location}");
}

fn the_session_cookie_holds_only_a_random_id() {
    let answer = sign_in_answer("reader-code", "/");
    let set = cookie_set(&answer, "session").unwrap();
    for attribute in ["HttpOnly", "Secure", "SameSite=Lax"] {
        assert!(set.contains(attribute), "{set}");
    }
    let session = cookie(&answer, "session").unwrap();
    let value = session.strip_prefix("session=").unwrap();
    // 128 random bits or more, and nothing else: no login, no GitHub token.
    assert!(value.len() >= 32, "{value}");
    assert!(value.bytes().all(|b| b.is_ascii_hexdigit()), "{value}");
    // Each sign in gets its own.
    let again = sign_in("reader-code", "/");
    assert_ne!(again, session);
}

// Caching GitHub's answers.

fn a_second_view_does_not_ask_github_who_may_read() {
    Job::push("owner/cached", "feat/cached").open(&["tests"]);
    let path = "/owner/cached/work/feat/cached";
    let session = sign_in("reader-code", path);
    let github = &world().github;
    // Only what this reader's views ask counts: another person's home page may ask about the
    // repository with their own token meanwhile.
    let asked = || github.asked_for("GET", "/repos/owner/cached", Some("reader"));
    let before = asked();
    assert_eq!(navigate(path, &[("Cookie", &session)]).status, 200);
    assert_eq!(navigate(path, &[("Cookie", &session)]).status, 200);
    assert_eq!(live(path, &[("Cookie", &session)]).status, 200);
    assert_eq!(
        asked(),
        before + 1,
        "the reader's word is asked once, then kept"
    );
}

fn a_second_view_does_not_ask_github_whether_public() {
    Job::push("owner/open", "feat/open").open(&["tests"]);
    // Its room observes the work as the run opens, which asks GitHub as the app too.
    observed_work("owner/open", "feat/open");
    let path = "/owner/open/work/feat/open";
    let github = &world().github;
    let installation = "/repos/owner/open/installation";
    // Only what these anonymous views ask counts: another person's home page may ask about the
    // repository with their own token meanwhile.
    let asked = || github.asked_for("GET", "/repos/owner/open", None);
    let (repo, install) = (asked(), github.asked("GET", installation));
    assert_eq!(navigate(path, &[]).status, 200);
    assert_eq!(navigate(path, &[]).status, 200);
    assert_eq!(live(path, &[]).status, 200);
    assert_eq!(
        asked(),
        repo + 1,
        "whether it is public is asked once, then kept"
    );
    // At most once: the app's installation token may already be kept from observing the work.
    assert!(
        github.asked("GET", installation) <= install + 1,
        "the installation is asked for at most once more"
    );
}

fn an_unknown_key_id_refetches_the_jwks_once() {
    let github = &world().github;
    let jwks = "/.well-known/jwks";
    let before = github.asked("GET", jwks);
    // Known keys come from the cache.
    for _ in 0..2 {
        let answer = api("GET", "/api/v2/installed", &ci("owner/repo", 1), None);
        assert_eq!(answer.status, 200, "{}", answer.text());
    }
    assert_eq!(github.asked("GET", jwks), before);

    // A key id GitHub never published: one refetch, then refused.
    let mut rng = rand::thread_rng();
    let rotated = RsaPrivateKey::new(&mut rng, 2048).unwrap();
    let token = sign_with_kid(&rotated, "rotated-key", &claims("owner/repo", 1));
    let answer = api("GET", "/api/v2/installed", &token, None);
    assert_eq!(answer.status, 401, "{}", answer.text());
    assert_eq!(github.asked("GET", jwks), before + 1);

    // Once GitHub publishes it, the next token naming it refetches and passes, and later ones
    // find it in the cache.
    github.publish("rotated-key", RsaPublicKey::from(&rotated));
    let answer = api("GET", "/api/v2/installed", &token, None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(github.asked("GET", jwks), before + 2);
    let answer = api("GET", "/api/v2/installed", &token, None);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(github.asked("GET", jwks), before + 2);
}

// The files origin.

/// A run of `owner/repo` holding `bytes` at `path`, sent; its id.
fn run_with_file(branch: &str, path: &str, bytes: &[u8]) -> String {
    let job = Job::push("owner/repo", branch);
    let run = job.open(&["tests"]);
    job.finished(&run.id, &entry("tests", "passed"), &[(path, bytes)]);
    assert_eq!(job.send(bytes).status, 204);
    run.id
}

fn a_file_is_served_in_ranges_under_a_grant() {
    let film: &[u8] = b"0123456789 a film of eleven and more bytes";
    let run = run_with_file("feat/film", "looks/screens/run.mp4", film);
    let path = format!(
        "{}looks/screens/run.mp4",
        files_base("owner/repo", &run, &[])
    );

    let answer = get_url(&path, &[("Range", "bytes=2-5")]);
    assert_eq!(answer.status, 206, "{}", answer.text());
    assert_eq!(answer.body, b"2345");
    assert_eq!(
        answer.header("content-range").unwrap(),
        format!("bytes 2-5/{}", film.len())
    );
    assert_eq!(answer.header("content-type").unwrap(), "video/mp4");

    let answer = get_url(&path, &[("Range", "bytes=-5")]);
    assert_eq!(answer.status, 206, "{}", answer.text());
    assert_eq!(answer.body, &film[film.len() - 5..]);

    let answer = get_url(&path, &[("Range", "bytes=40-")]);
    assert_eq!(answer.status, 206, "{}", answer.text());
    assert_eq!(answer.body, &film[40..]);

    let answer = get_url(&path, &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.header("accept-ranges").unwrap(), "bytes");
    let base = files_base("owner/repo", &run, &[]);
    assert_eq!(get_url(&format!("{base}looks/none.png"), &[]).status, 404);
}

// A picture is asked for again each time it shows; its bytes' SHA-256 is its tag, so a browser
// that holds it gets only a 304, not the bytes again from far away.
fn a_file_the_browser_holds_is_not_sent_again() {
    let still: &[u8] = b"a still the browser holds";
    let run = run_with_file("feat/held", "looks/screens/held.png", still);
    let path = format!(
        "{}looks/screens/held.png",
        files_base("owner/repo", &run, &[])
    );
    let tag = format!("\"{}\"", sha256(still));

    let answer = get_url(&path, &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.header("etag"),
        Some(tag.as_str()),
        "tagged by its bytes"
    );

    let answer = get_url(&path, &[("If-None-Match", tag.as_str())]);
    assert_eq!(
        answer.status,
        304,
        "held, so not sent again: {}",
        answer.text()
    );
    assert!(answer.body.is_empty(), "no bytes with a 304");

    let answer = get_url(&path, &[("If-None-Match", "\"other\"")]);
    assert_eq!(answer.status, 200, "other bytes held: {}", answer.text());
    assert_eq!(answer.body, still, "the bytes again");
}

fn the_files_origin_refuses_a_missing_tampered_or_expired_grant() {
    let run = run_with_file("feat/grant", "looks/tests/home.png", b"granted bytes");
    let files = &world().worker.files;
    for path in [
        "/looks/tests/home.png".to_owned(),
        format!("/{run}/looks/tests/home.png"),
    ] {
        let answer = get_url(&format!("{files}{path}"), &[]);
        assert_eq!(answer.status, 404, "{path}: {}", answer.text());
    }
    let fresh = files_base("owner/repo", &run, &[]);
    assert_eq!(
        get_url(&format!("{fresh}looks/tests/home.png"), &[]).status,
        200
    );
    let expired = files_base("owner/repo", &run, &[("exp", json!(now() - 1))]);
    assert_eq!(
        get_url(&format!("{expired}looks/tests/home.png"), &[]).status,
        404
    );
    // A later expiry under the old seal, and a seal changed by one character.
    let grant = fresh
        .strip_prefix(&format!("{files}/"))
        .unwrap()
        .strip_suffix('/')
        .unwrap();
    let (payload, mac) = grant.split_once('.').unwrap();
    let decoded = URL_SAFE_NO_PAD.decode(payload).unwrap();
    let mut claims: Value = serde_json::from_slice(&decoded).unwrap();
    claims["exp"] = json!(claims["exp"].as_i64().unwrap() + 86400);
    let longer = URL_SAFE_NO_PAD.encode(claims.to_string());
    let answer = get_url(&format!("{files}/{longer}.{mac}/looks/tests/home.png"), &[]);
    assert_eq!(answer.status, 404, "{}", answer.text());
    let mut mac = mac.to_owned();
    let last = mac.pop().unwrap();
    mac.push(if last == 'A' { 'B' } else { 'A' });
    let answer = get_url(
        &format!("{files}/{payload}.{mac}/looks/tests/home.png"),
        &[],
    );
    assert_eq!(answer.status, 404, "{}", answer.text());
}

fn the_files_origin_refuses_a_grant_for_another_run() {
    let mine = run_with_file("feat/mine", "looks/tests/home.png", b"mine");
    let job = Job::push("owner/secret", "feat/theirs");
    let theirs = job.open(&["tests"]);
    job.finished(
        &theirs.id,
        &entry("tests", "passed"),
        &[("looks/tests/home.png", b"theirs")],
    );
    job.send(b"theirs");
    let base = files_base("owner/repo", &mine, &[]);
    assert_eq!(
        get_url(&format!("{base}looks/tests/home.png"), &[]).body,
        b"mine"
    );
    // A grant naming a run of another repository than its own opens nothing.
    let crossed = files_base("owner/repo", &theirs.id, &[]);
    let answer = get_url(&format!("{crossed}looks/tests/home.png"), &[]);
    assert_eq!(answer.status, 404, "{}", answer.text());
    let unknown = files_base("owner/repo", "0123456789abcdef0123456789abcdef", &[]);
    assert_eq!(
        get_url(&format!("{unknown}looks/tests/home.png"), &[]).status,
        404
    );
}

fn the_files_origin_ignores_cookies_and_sets_none() {
    let run = run_with_file("feat/cookies", "looks/tests/home.png", b"cookies");
    let session = sign_in("reader-code", "/");
    let base = files_base("owner/repo", &run, &[]);
    for headers in [vec![("Cookie", session.as_str())], vec![]] {
        let answer = get_url(&format!("{base}looks/tests/home.png"), &headers);
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert!(answer.header("set-cookie").is_none());
    }
    // A session is no grant.
    let files = &world().worker.files;
    let answer = get_url(
        &format!("{files}/owner/repo/work/feat/cookies"),
        &[("Cookie", &session)],
    );
    assert_eq!(answer.status, 404, "{}", answer.text());
}

fn the_files_origin_serves_only_pictures_films_and_plain_text() {
    let job = Job::push("owner/repo", "feat/types");
    let run = job.open(&["screens"]);
    let served: &[(&str, &[u8], &str)] = &[
        ("looks/s/a.png", b"types: a png", "image/png"),
        ("looks/s/b.JPG", b"types: a jpg", "image/jpeg"),
        ("looks/s/c.jpeg", b"types: a jpeg", "image/jpeg"),
        ("looks/s/d.webp", b"types: a webp", "image/webp"),
        ("looks/s/e.gif", b"types: a gif", "image/gif"),
        ("looks/s/f.avif", b"types: an avif", "image/avif"),
        ("looks/s/g.mp4", b"types: an mp4", "video/mp4"),
        ("looks/s/h.webm", b"types: a webm", "video/webm"),
        // A text of a look, kept as `.txt` whatever it was: plain text a browser never runs.
        (
            "looks/s/i.yaml.txt",
            b"types: a text",
            "text/plain; charset=utf-8",
        ),
    ];
    // What CI wrote is content of a pull request: anything a browser could run, or guess at,
    // is never served.
    let refused: &[(&str, &[u8])] = &[
        ("looks/s/evil.svg", b"<svg onload=alert(1)></svg>"),
        ("looks/s/evil.html", b"<script>alert(1)</script> html"),
        ("looks/s/evil.htm", b"<script>alert(1)</script> htm"),
        ("looks/s/evil.xml", b"<x/> xml"),
        ("outputs/screens.log", b"types: a log"),
        ("looks/s/clip.mov", b"types: a mov"),
        ("looks/s/blob.bin", b"types: a bin"),
        ("looks/s/noextension", b"types: none"),
    ];
    let mut files: Vec<(&str, &[u8])> = served.iter().map(|(p, b, _)| (*p, *b)).collect();
    files.extend_from_slice(refused);
    job.finished(&run.id, &entry("screens", "passed"), &files);
    for (_, bytes) in &files {
        assert_eq!(job.send(bytes).status, 204);
    }
    let base = files_base("owner/repo", &run.id, &[]);
    for (path, bytes, kind) in served {
        let answer = get_url(&format!("{base}{path}"), &[]);
        assert_eq!(answer.status, 200, "{path}: {}", answer.text());
        assert_eq!(answer.body, *bytes, "{path}");
        assert_eq!(answer.header("content-type").unwrap(), *kind, "{path}");
        assert_eq!(
            answer.header("x-content-type-options").unwrap(),
            "nosniff",
            "{path}"
        );
    }
    // The page reads a text to diff it, across origins.
    let answer = get_url(&format!("{base}looks/s/i.yaml.txt"), &[]);
    assert_eq!(
        answer.header("access-control-allow-origin"),
        Some(world().worker.url.as_str()),
        "the app origin may read a text"
    );
    assert_eq!(
        answer.header("cross-origin-resource-policy"),
        None,
        "only showcase pictures are for other sites"
    );
    for (path, _) in refused {
        let answer = get_url(&format!("{base}{path}"), &[]);
        assert_eq!(answer.status, 404, "{path}: {}", answer.text());
        assert!(answer.body.len() < 40, "{path}: {}", answer.text());
    }
}

fn the_page_gets_a_grant_for_the_files_of_a_run_it_shows() {
    let still: &[u8] = b"a still of a public work";
    let mine = run_with_file("feat/granted", "looks/s/home.png", still);
    let answer = get(&format!("/api/v2/runs/{mine}/grant"), &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.header("cache-control").unwrap(), "no-store");
    let grant = answer.json();
    let files = grant["files"].as_str().unwrap();
    assert!(
        files.starts_with(&format!("{}/", world().worker.files)) && files.ends_with('/'),
        "{grant}"
    );
    let expires = grant["expires"].as_i64().unwrap();
    assert!(
        (now() + 3000..=now() + 3700).contains(&expires),
        "an hour: {grant}"
    );
    let answer = get_url(&format!("{files}looks/s/home.png"), &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.body, still);

    // The grant opens its own run only.
    let other: &[u8] = b"a still of another run";
    let theirs = run_with_file("feat/granted-other", "looks/s/home.png", other);
    let answer = get_url(&format!("{files}looks/s/home.png"), &[]);
    assert_eq!(answer.body, still);
    let answer = get(&format!("/api/v2/runs/{theirs}/grant"), &[]);
    let files = answer.json()["files"].as_str().unwrap().to_owned();
    assert_eq!(
        get_url(&format!("{files}looks/s/home.png"), &[]).body,
        other
    );

    // A private work's grant goes only to someone who may read it.
    let job = Job::push("owner/secret", "feat/granted");
    let secret = job.open(&["screens"]);
    let path = format!("/api/v2/runs/{}/grant", secret.id);
    assert_eq!(get(&path, &[]).status, 401);
    let stranger = sign_in("stranger-code", "/");
    assert_eq!(get(&path, &[("Cookie", &stranger)]).status, 404);
    let reader = sign_in("reader-code", "/");
    let answer = get(&path, &[("Cookie", &reader)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        get("/api/v2/runs/0123456789abcdef0123456789abcdef/grant", &[]).status,
        404
    );
}

// Looks.

fn a_finished_check_brings_its_look_to_the_page() {
    let job = Job::push("owner/repo", "feat/look");
    let run = job.open(&["fmt", "screens"]);
    let before: &[u8] = b"look: the before";
    let after: &[u8] = b"look: the after";
    let look = look_of(
        "screens",
        &[still(
            "home.png",
            "changed",
            Some("looks/screens/before/home.png"),
            Some("looks/screens/after/home.png"),
        )],
    );
    let answer = job.finished_with_look(
        &run.id,
        &entry("screens", "passed"),
        &[
            ("looks/screens/before/home.png", before),
            ("looks/screens/after/home.png", after),
        ],
        &look,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    job.send(before);
    job.send(after);
    let page = "/owner/repo/work/feat/look";
    let snapshot = live(page, &[]).json();
    let checks = &snapshot["runs"][0]["checks"];
    assert!(checks[0].get("look").is_none(), "{snapshot:#}");
    assert_eq!(
        checks[1]["look"]["items"][0]["name"], "home.png",
        "{snapshot:#}"
    );

    // Done's looks are the final word.
    let mut last = look.clone();
    last["items"][0]["flaky"] = json!(true);
    let answer = job.close(
        &run.id,
        &[entry("fmt", "passed"), entry("screens", "passed")],
        &[last],
        &[
            ("looks/screens/before/home.png", before),
            ("looks/screens/after/home.png", after),
        ],
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let snapshot = live(page, &[]).json();
    let look = &snapshot["runs"][0]["checks"][1]["look"];
    assert_eq!(look["items"][0]["flaky"], true, "{snapshot:#}");
}

fn a_look_of_another_check_is_refused() {
    let job = Job::push("owner/repo", "feat/look-other");
    let run = job.open(&["screens"]);
    let answer = job.finished_with_look(
        &run.id,
        &entry("screens", "passed"),
        &[],
        &look_of("tests", &[]),
    );
    assert_eq!(answer.status, 400, "{}", answer.text());
}

// The live page, in a browser.

/// Whether check `id` of the newest run shows in state `state` on the page.
fn shows(id: &str, state: &str) -> String {
    format!(
        r#"document.querySelector('[data-checks] [data-check="{id}"]')?.dataset.state === "{state}""#
    )
}

fn a_page_shows_a_check_move_from_running_to_passed_live() {
    let job = Job::push("owner/repo", "feat/live");
    let run = job.open(&["fmt", "tests"]);
    let mut browser = browser::Browser::start();
    browser.open(&format!("{}/owner/repo/work/feat/live", world().worker.url));
    browser.wait_for(&shows("fmt", "planned"));
    assert_eq!(
        browser.eval("document.querySelector('[data-title]').textContent"),
        json!("feat/live")
    );
    // A mark on the page itself, which a reload would lose.
    browser.eval("window.stayed = true");

    job.started(&run.id, "fmt");
    browser.wait_for(&shows("fmt", "running"));
    job.finished(&run.id, &entry("fmt", "passed"), &[]);
    browser.wait_for(&shows("fmt", "passed"));
    browser
        .wait_for(r#"document.querySelector('[data-check="fmt"] .wk-time').textContent === "2s""#);
    job.done(
        &run.id,
        &[entry("fmt", "passed"), entry("tests", "failed")],
        &[],
    );
    browser.wait_for(&shows("tests", "failed"));
    browser.wait_for(r#"document.querySelector('[data-run]').dataset.state === "done""#);
    assert_eq!(
        browser.eval("window.stayed === true"),
        json!(true),
        "no reload"
    );
}

fn a_page_opened_mid_run_shows_the_current_state() {
    let job = Job::pull("owner/repo", 40, "feat/midway");
    let run = job.open(&["fmt", "tests", "lint"]);
    job.started(&run.id, "fmt");
    job.finished(&run.id, &entry("fmt", "passed"), &[]);
    job.started(&run.id, "tests");
    let mut browser = browser::Browser::start();
    browser.open(&format!("{}/owner/repo/pull/40", world().worker.url));
    browser.wait_for(&shows("fmt", "passed"));
    assert_eq!(browser.eval(&shows("tests", "running")), json!(true));
    assert_eq!(browser.eval(&shows("lint", "planned")), json!(true));
    assert_eq!(
        browser.eval("document.querySelector('[data-title]').textContent"),
        json!("Pull request 40"),
        "the title is the pull request's own"
    );
    // Its number stands above the title, where the page says which repository it is in.
    assert_eq!(
        browser.eval("document.querySelector('[data-repository]').textContent"),
        json!("owner/repo · pull 40"),
        "the line above the title names the repository and the pull request"
    );
    // And it goes on live from there.
    job.finished(&run.id, &entry("tests", "passed"), &[]);
    browser.wait_for(&shows("tests", "passed"));
}

fn two_pages_both_update() {
    let job = Job::push("owner/repo", "feat/two");
    let run = job.open(&["tests"]);
    let url = format!("{}/owner/repo/work/feat/two", world().worker.url);
    let mut browser = browser::Browser::start();
    let first = browser.open(&url);
    browser.wait_for(&shows("tests", "planned"));
    let second = browser.open(&url);
    browser.wait_for(&shows("tests", "planned"));

    job.started(&run.id, "tests");
    for page in [&first, &second] {
        browser.on(page);
        browser.wait_for(&shows("tests", "running"));
    }
    // A second run shows on both, newest first.
    let next = job.open(&["tests"]);
    job.started(&next.id, "tests");
    job.finished(&next.id, &entry("tests", "passed"), &[]);
    for page in [&first, &second] {
        browser.on(page);
        browser.wait_for(&format!(
            r#"document.querySelector('[data-run]').dataset.run === "{}""#,
            next.id
        ));
        browser.wait_for(&shows("tests", "passed"));
        assert_eq!(
            browser.eval("document.querySelectorAll('[data-run]').length"),
            json!(2),
            "both runs listed"
        );
    }
}

// Pictures on the page, in a browser.

/// A look of check `screens`: two changed stills of a card, a new one, a flaky one, one that
/// stayed the same, and a changed film, with the files they name.
struct Shots {
    look: Value,
    files: Vec<(String, Vec<u8>)>,
}

static SHOTS: OnceLock<Shots> = OnceLock::new();

fn shots() -> &'static Shots {
    SHOTS.get_or_init(|| {
        let green = "0x2f9e6e";
        let blue = "0x3366d6";
        let mut files = Vec::new();
        let mut file = |path: &str, bytes: Vec<u8>| -> Value {
            files.push((format!("looks/screens/{path}"), bytes));
            json!(format!("looks/screens/{path}"))
        };
        let changed_still = |area: [u32; 4]| {
            json!({
                "verdict": "changed", "still": true,
                "size_before": [640, 400], "size_after": [640, 400],
                "total_before": 0.0, "total_after": 0.0, "max_shift": 0.0, "max_shift_at": null,
                "states_before": 1, "states_after": 1,
                "moments": [{"before": [0.0, 0.0], "after": [0.0, 0.0], "box": area, "px": 4000}],
                "pairs": [],
            })
        };
        let mut items = Vec::new();
        for theme in ["light", "dark"] {
            let name = format!("card/{theme}.png");
            items.push(json!({
                "name": name, "kind": "still", "change": "changed",
                "summary": "4000 pixels differ",
                "before": file(&format!("before/{name}"), media::still(&media::card(160, green))),
                "after": file(&format!("after/{name}"), media::still(&media::card(96, green))),
                "comparison": changed_still([72, 280, 232, 328]),
            }));
        }
        items.push(json!({
            "name": "settings/light.png", "kind": "still", "change": "new", "summary": "new",
            "before": null,
            "after": file("after/settings/light.png", media::still(&media::card(200, blue))),
            "comparison": null,
        }));
        items.push(json!({
            "name": "menu/light.png", "kind": "still", "change": "changed", "flaky": true,
            "summary": "a clock in the corner",
            "before": file("before/menu/light.png", media::still(&media::card(120, blue))),
            "after": file("after/menu/light.png", media::still(&media::card(124, blue))),
            "comparison": changed_still([72, 280, 196, 328]),
        }));
        let about = media::still(&media::card(140, green));
        items.push(json!({
            "name": "about/light.png", "kind": "still", "change": "same", "summary": "same",
            "before": file("before/about/light.png", about.clone()),
            "after": file("after/about/light.png", about),
            "comparison": null,
        }));
        let area = [72, 280, 292, 328];
        let pair = |state: usize, before_at: f64, after_at: f64, px: usize| {
            let boxes = if px > 0 { json!([area]) } else { json!([]) };
            json!({
                "before": state, "after": state, "before_frame": 0, "after_frame": 0,
                "before_at": before_at, "after_at": after_at, "px": px, "boxes": boxes,
            })
        };
        items.push(json!({
            "name": "checkout.webm", "kind": "film", "change": "changed",
            "summary": "changes at 1.00 s",
            "before": file("before/checkout.webm", media::film(&[
                (1.0, media::card(160, green)),
                (1.0, media::card(160, blue)),
                (1.0, media::card(160, green)),
            ])),
            "after": file("after/checkout.webm", media::film(&[
                (1.0, media::card(160, green)),
                (1.4, media::card(220, blue)),
                (1.0, media::card(220, green)),
            ])),
            "comparison": {
                "verdict": "changed", "still": false,
                "size_before": [640, 400], "size_after": [640, 400],
                "total_before": 3.0, "total_after": 3.4, "max_shift": 0.4, "max_shift_at": 2.0,
                "states_before": 3, "states_after": 3,
                "moments": [{"before": [1.0, 3.0], "after": [1.0, 3.4], "box": area, "px": 2880}],
                "pairs": [pair(0, 0.0, 0.0, 0), pair(1, 1.0, 1.0, 2880), pair(2, 2.0, 2.4, 2880)],
            },
        }));
        Shots {
            look: look_of("screens", &items),
            files,
        }
    })
}

/// A run of `branch` whose `screens` check ended with the look of `shots`, all its files sent.
fn run_with_pictures(job: &Job, run: &str) {
    let shots = shots();
    let files: Vec<(&str, &[u8])> = shots
        .files
        .iter()
        .map(|(p, b)| (p.as_str(), b.as_slice()))
        .collect();
    let answer = job.finished_with_look(run, &entry("screens", "passed"), &files, &shots.look);
    assert_eq!(answer.status, 200, "{}", answer.text());
    for (_, bytes) in &files {
        job.send(bytes);
    }
}

/// Opens the page of a work whose run shows the pictures of `shots`.
fn page_with_pictures(branch: &str) -> browser::Browser {
    let job = Job::push("owner/repo", branch);
    let run = job.open(&["screens"]);
    run_with_pictures(&job, &run.id);
    let mut browser = browser::Browser::start();
    browser.open(&format!(
        "{}/owner/repo/work/{branch}#review",
        world().worker.url
    ));
    browser.wait_for("!!document.querySelector('[data-stage]')");
    browser
}

/// Whether the stage shows `side` of the current picture, loaded from the files origin.
fn loaded(tag: &str, side: &str) -> String {
    let files = &world().worker.files;
    let ready = if tag == "img" {
        "m.complete && m.naturalWidth > 0"
    } else {
        "m.readyState >= 1"
    };
    format!(
        r#"[...document.querySelectorAll('[data-stage] {tag}[data-side="{side}"]')].some(m => m.src.startsWith("{files}/") && {ready})"#
    )
}

fn current() -> &'static str {
    "document.querySelector('[data-stage]').dataset.key"
}

fn the_page_shows_a_changed_picture_with_its_before_and_after() {
    let mut browser = page_with_pictures("feat/pictures");
    // The first changed picture is open, its two sides loaded from the files origin.
    assert_eq!(browser.eval(current()), json!("screens/card/light.png"));
    browser.wait_for(&loaded("img", "before"));
    browser.wait_for(&loaded("img", "after"));
    // Its outline of where it differs sits on the picture.
    assert_eq!(
        browser.eval("document.querySelectorAll('[data-stage] .bp-change').length > 0"),
        json!(true),
        "where it differs, outlined"
    );
    // A new picture has only its after.
    browser
        .eval(r#"document.querySelector('[data-picture="screens/settings/light.png"]').click()"#);
    browser.wait_for(&loaded("img", "after"));
    assert_eq!(
        browser.eval(r#"document.querySelectorAll('[data-stage] [data-side="before"]').length"#),
        json!(0)
    );
    // The work page under the review opens with the first of them, large, both sides loaded.
    assert_eq!(
        browser.eval("document.querySelector('[data-first]').dataset.glance"),
        json!("screens/card/light.png"),
        "the first changed picture, large"
    );
    browser.wait_for(
        "(() => { const all = [...document.querySelectorAll('[data-first] img')]; \
         return all.length === 2 && all.every((e) => e.naturalWidth > 0); })()",
    );
    // What has nothing to look at is in the review too, folded.
    assert_eq!(
        browser.eval("document.querySelector('[data-sidebar] [data-fold-quiet]').ariaExpanded"),
        json!("false"),
        "nothing to look at, folded"
    );
}

fn the_compare_modes_switch_by_click_and_by_key() {
    let mut browser = page_with_pictures("feat/modes");
    let mode = "document.querySelector('[data-stage]').dataset.mode";
    assert_eq!(browser.eval(mode), json!("side"));
    browser.eval(r#"document.querySelector('button[data-mode="slider"]').click()"#);
    browser.wait_for(&format!(r#"{mode} === "slider""#));
    assert_eq!(
        browser.eval(
            r#"document.querySelector('button[data-mode="slider"]').getAttribute('aria-pressed')"#
        ),
        json!("true")
    );
    for (key, want) in [("3", "onion"), ("4", "diff"), ("5", "blink"), ("1", "side")] {
        browser.press(key);
        browser.wait_for(&format!(r#"{mode} === "{want}""#));
    }
    // j and k step between pictures, in the order shown.
    browser.press("j");
    browser.wait_for(&format!(r#"{} === "screens/card/dark.png""#, current()));
    browser.press("k");
    browser.wait_for(&format!(r#"{} === "screens/card/light.png""#, current()));
    // The mode stays as the person moves on.
    browser.press("2");
    browser.press("j");
    browser.wait_for(&format!(r#"{} === "screens/card/dark.png""#, current()));
    assert_eq!(browser.eval(mode), json!("slider"));
}

fn a_film_shows_its_lanes_on_one_clock() {
    let mut browser = page_with_pictures("feat/film");
    browser.eval(r#"document.querySelector('[data-picture="screens/checkout.webm"]').click()"#);
    browser.wait_for(&loaded("video", "before"));
    browser.wait_for(&loaded("video", "after"));
    let lane = |side: &str| {
        format!(
            r#"[...document.querySelectorAll('[data-lane="{side}"] i')].map(i => i.dataset.differs)"#
        )
    };
    // Three states each: the first the same, the other two differing.
    assert_eq!(
        browser.eval(&lane("before")),
        json!(["false", "true", "true"])
    );
    assert_eq!(
        browser.eval(&lane("after")),
        json!(["false", "true", "true"])
    );
    // A jump to where they differ moves both films there.
    browser.eval(r#"document.querySelector('[data-seek]').click()"#);
    browser.wait_for(
        r#"[...document.querySelectorAll('[data-stage] video')].every(v => Math.abs(v.currentTime - 1) < 0.05)"#,
    );
    assert_eq!(
        browser.eval("document.querySelector('[data-clock]').textContent.trim()"),
        json!("1.00 s")
    );
}

fn a_flaky_picture_is_shown_and_marked() {
    let mut browser = page_with_pictures("feat/flaky");
    let flaky = r#"document.querySelector('[data-picture="screens/menu/light.png"]')"#;
    assert_eq!(
        browser.eval(&format!("{flaky}.dataset.flaky")),
        json!("true")
    );
    // After the changed pictures to look at, with those folded apart.
    assert_eq!(
        browser.eval(
            r#"[...document.querySelectorAll('[data-sidebar] [data-picture][data-change="changed"]')].map(b => b.dataset.picture)"#
        ),
        json!([
            "screens/card/light.png",
            "screens/card/dark.png",
            "screens/checkout.webm",
            "screens/menu/light.png"
        ]),
        "the changed pictures in the sidebar"
    );
    browser.eval(&format!("{flaky}.click()"));
    browser.wait_for(r#"document.querySelector('[data-stage]').dataset.flaky === "true""#);
    assert_eq!(
        browser.eval("document.querySelector('[data-stage] [data-flaky-note]') !== null"),
        json!(true)
    );
}

fn the_page_shows_a_changed_text_as_its_diff() {
    let job = Job::push("owner/repo", "feat/texts");
    let run = job.open(&["render"]);
    let before: &[u8] = b"kind: ConfigMap\nname: app\ncolor: red\n";
    let after: &[u8] = b"kind: ConfigMap\nname: app\ncolor: blue\n";
    let files = [
        ("looks/render/media/before-app.yaml.txt", before),
        ("looks/render/media/after-app.yaml.txt", after),
    ];
    let look = look_of(
        "render",
        &[json!({
            "name": "app", "kind": "text", "change": "changed",
            "summary": "1 line added, 1 removed",
            "before": files[0].0, "after": files[1].0, "comparison": null,
        })],
    );
    let answer = job.finished_with_look(&run.id, &entry("render", "passed"), &files, &look);
    assert_eq!(answer.status, 200, "{}", answer.text());
    for (_, bytes) in &files {
        job.send(bytes);
    }
    let mut browser = browser::Browser::start();
    browser.open(&format!(
        "{}/owner/repo/work/feat/texts#review",
        world().worker.url
    ));
    browser.wait_for("!!document.querySelector('[data-stage] [data-diff]')");
    browser.wait_for(
        r#"[...document.querySelectorAll('[data-stage] [data-line="now"]')].some(l => l.textContent.includes("color: blue"))"#,
    );
    assert_eq!(
        browser.eval(
            r#"[...document.querySelectorAll('[data-stage] [data-line="was"]')].map(l => l.textContent)"#
        ),
        json!(["-color: red"]),
        "the removed line"
    );
    // A text has no picture modes.
    assert_eq!(
        browser.eval("document.querySelectorAll('[data-stage] button[data-mode]').length"),
        json!(0),
        "no picture modes"
    );
}

fn a_look_that_arrives_shows_without_a_reload() {
    let job = Job::push("owner/repo", "feat/arrives");
    let run = job.open(&["fmt", "screens"]);
    let mut browser = browser::Browser::start();
    browser.open(&format!(
        "{}/owner/repo/work/feat/arrives#review",
        world().worker.url
    ));
    browser.wait_for(&shows("screens", "planned"));
    browser.eval("window.stayed = true");
    run_with_pictures(&job, &run.id);
    browser.wait_for(r#"!!document.querySelector('[data-picture="screens/card/light.png"]')"#);
    browser.wait_for(&loaded("img", "after"));
    assert_eq!(
        browser.eval("window.stayed === true"),
        json!(true),
        "no reload"
    );
}

fn a_look_shows_only_once_its_pictures_have_arrived() {
    // CI sends a check's end with its look, then the pictures the host lacks. Until the last
    // one is in, a page could only show them broken, so the look waits for them.
    let job = Job::push("owner/repo", "feat/waits");
    let run = job.open(&["screens"]);
    let page = "/owner/repo/work/feat/waits#review";
    let mut browser = browser::Browser::start();
    browser.open(&format!("{}{page}", world().worker.url));
    browser.wait_for(&shows("screens", "planned"));
    browser.eval("window.stayed = true");
    // Bytes no other test sends, since the host keeps files per repository.
    let before = media::still(&media::card(150, "0x8a4fbf"));
    let after = media::still(&media::card(190, "0x8a4fbf"));
    let files: Vec<(&str, &[u8])> = vec![
        ("looks/screens/before/card/light.png", &before),
        ("looks/screens/after/card/light.png", &after),
    ];
    let look = look_of(
        "screens",
        &[still(
            "card/light.png",
            "changed",
            Some(files[0].0),
            Some(files[1].0),
        )],
    );
    let answer = job.finished_with_look(&run.id, &entry("screens", "passed"), &files, &look);
    assert_eq!(answer.status, 200, "{}", answer.text());
    browser.wait_for(&shows("screens", "passed"));
    let pictures = "document.querySelectorAll('[data-picture]').length";
    assert_eq!(
        browser.eval(pictures),
        json!(0),
        "no picture before its files"
    );
    let snapshot = live(page, &[]).json();
    assert!(
        snapshot["runs"][0]["checks"][0].get("look").is_none(),
        "{snapshot:#}"
    );
    // Every file but the last: still nothing.
    let (last, rest) = files.split_last().unwrap();
    for (_, bytes) in rest {
        assert_eq!(job.send(bytes).status, 204);
    }
    assert!(
        live(page, &[]).json()["runs"][0]["checks"][0]
            .get("look")
            .is_none()
    );
    assert_eq!(browser.eval(pictures), json!(0));
    // The last one shows the look, live, every picture loaded.
    assert_eq!(job.send(last.1).status, 204);
    browser.wait_for(r#"!!document.querySelector('[data-picture="screens/card/light.png"]')"#);
    browser.wait_for(&loaded("img", "before"));
    browser.wait_for(&loaded("img", "after"));
    assert_eq!(
        browser.eval("window.stayed === true"),
        json!(true),
        "no reload"
    );
    let snapshot = live(page, &[]).json();
    assert_eq!(
        snapshot["runs"][0]["checks"][0]["look"]["check"], "screens",
        "{snapshot:#}"
    );
}

fn pictures_group_by_the_parts_of_their_names() {
    let mut browser = page_with_pictures("feat/groups");
    // Each screen with its variants, in the tool's order; what has nothing to look at (the flaky
    // menu) folded apart.
    let screens = "[...document.querySelectorAll('[data-sidebar] [data-screen]')].filter(s => !s.closest('[hidden]')).map(s => s.dataset.screen)";
    assert_eq!(
        browser.eval(screens),
        json!(["screens/card", "screens/settings", "screens/checkout"]),
        "the screens to look at"
    );
}

// Review: verdicts and accepts on the page, the check run and comment the app writes, and
// GitHub's webhooks. Every review test works on `owner/review`, where `writer` has write
// access and `admin` admin rights, each on its own pull request.

/// A commit of forty hex digits, from a short name.
fn commit(name: &str) -> String {
    format!("{name:0<40}")
}

/// The look of check `screens` with one changed still, and its files, by their bytes.
fn one_still(before: &[u8], after: &[u8]) -> (Value, Vec<(&'static str, Vec<u8>)>) {
    let files = vec![
        ("looks/screens/before/card/light.png", before.to_vec()),
        ("looks/screens/after/card/light.png", after.to_vec()),
    ];
    let look = look_of(
        "screens",
        &[still(
            "card/light.png",
            "changed",
            Some(files[0].0),
            Some(files[1].0),
        )],
    );
    (look, files)
}

/// A run of `job` whose check `screens` ends with `look` and its files, every file sent, and
/// then done with `extra` over its proof.
fn proven(job: &Job, look: &Value, files: &[(&str, Vec<u8>)], extra: &Value) -> String {
    let run = job.open(&["screens"]);
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    let answer = job.finished_with_look(&run.id, &entry("screens", "passed"), &files, look);
    assert_eq!(answer.status, 200, "{}", answer.text());
    for (_, bytes) in &files {
        job.send(bytes);
    }
    let answer = job.close_with(
        &run.id,
        &[entry("screens", "passed")],
        std::slice::from_ref(look),
        &files,
        extra,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    run.id
}

/// The work's review as its page gets it, once its room observed what a run's opening or a
/// webhook made due.
fn review_of(pull: u64) -> Value {
    observed_pull(pull);
    live(&format!("/owner/review/pull/{pull}"), &[]).json()["review"].clone()
}

/// What the page sends to say something about run `run` (`verdicts` or `accept`): JSON from
/// the app origin with the session `cookie`, and `headers` besides or instead.
fn say(
    run: &str,
    what: &str,
    cookie: Option<&str>,
    headers: &[(&str, &str)],
    body: &Value,
) -> Answer {
    let origin = world().worker.url.clone();
    let mut all: Vec<(&str, &str)> =
        vec![("Origin", &origin), ("Content-Type", "application/json")];
    for (name, value) in headers {
        all.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        all.push((name, value));
    }
    if let Some(cookie) = cookie {
        all.push(("Cookie", cookie));
    }
    let path = format!("/api/v2/runs/{run}/{what}");
    request("POST", &path, &all, Some(body.to_string().into_bytes()))
}

/// What the page sends to take back the verdict on a picture of run `run`.
fn withdraw(run: &str, cookie: Option<&str>, body: &Value) -> Answer {
    let origin = world().worker.url.clone();
    let mut headers = vec![
        ("Origin", origin.as_str()),
        ("Content-Type", "application/json"),
    ];
    if let Some(cookie) = cookie {
        headers.push(("Cookie", cookie));
    }
    let path = format!("/api/v2/runs/{run}/verdicts");
    request(
        "DELETE",
        &path,
        &headers,
        Some(body.to_string().into_bytes()),
    )
}

fn looks_right(picture: &str) -> Value {
    json!({"check": "screens", "picture": picture, "kind": "looks_right"})
}

/// What a CI run's change weakens, as its proof shows it.
fn weakenings() -> Value {
    json!([{
        "check": "tests",
        "hows": ["it runs another command"],
        "was": "[check.tests]\nrun = \"cargo test\"\n",
        "now": "[check.tests]\nrun = \"cargo test --lib\"\n",
    }])
}

/// What a page sends to accept `weakenings()` of commit `head`: exactly what it showed.
fn shown(head: &str) -> Value {
    json!({ "head": head, "weakened": weakenings() })
}

/// A proof that weakens `weakenings()`, which fails it while no admin accepted it.
fn weakened() -> Value {
    json!({ "weakened": weakenings() })
}

/// The proof of a rerun that weakens the same and names the accept the host answered.
fn weakened_and_accepted(accept: &Value) -> Value {
    json!({ "weakened": weakenings(), "accepted": accept })
}

/// Sends a GitHub webhook of `event`, signed with the app's webhook secret, once GitHub's state
/// moved as it says, as GitHub changes its state before it tells of the change.
fn webhook(event: &str, payload: &Value) -> Answer {
    world().github.saw(event, payload);
    let body = payload.to_string().into_bytes();
    let signature = github::signature(WEBHOOK_SECRET, &body);
    let headers = [
        ("X-GitHub-Event", event),
        ("X-Hub-Signature-256", signature.as_str()),
        ("Content-Type", "application/json"),
    ];
    let answer = request("POST", "/api/github/webhook", &headers, Some(body));
    if answer.status == 202 {
        observed(payload);
    }
    answer
}

/// Waits until the work of the branch a webhook named was observed after it: the webhook only
/// made it due now, and its room asks GitHub, then sets when it is due next.
fn observed(payload: &Value) {
    let repo = payload["repository"]["full_name"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase();
    let branch = [
        &payload["pull_request"]["head"]["ref"],
        &payload["workflow_run"]["head_branch"],
        &payload["workflow_job"]["head_branch"],
        &payload["ref"],
    ]
    .into_iter()
    .find_map(Value::as_str)
    .unwrap_or_default()
    .to_owned();
    observed_work(&repo, &branch);
}

/// Waits until the work of branch `branch` of `repo` (lowercased) was observed since it was last
/// made due, if there is such a work.
fn observed_work(repo: &str, branch: &str) {
    let branch = branch.replace('\'', "''");
    observed_where(&format!("repo = '{repo}' AND branch = '{branch}'"));
}

/// Waits until the room of pull request `pull` of `owner/review` observed it.
fn observed_pull(pull: u64) {
    observed_where(&format!("repo = 'owner/review' AND pull = {pull}"));
}

/// Makes the works `which` names due long ago, as if their rooms' alarms never ran, so the
/// schedule wakes their rooms. It counts as a hint (`works.hinted`), as everything that makes a
/// work due does: a room observing one of them meanwhile then keeps this due time instead of
/// storing its own over it, and observes it again.
fn overdue_where(which: &str) {
    world().worker.sql(&format!(
        "UPDATE works SET due = 1, hinted = hinted + 1 WHERE {which}"
    ));
}

/// Waits until no work `which` names is due: its room observed it and set when it looks again.
fn observed_where(which: &str) {
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        let due = world().worker.query(&format!(
            "SELECT due FROM works WHERE {which} AND due IS NOT NULL AND due <= unixepoch() + 1"
        ));
        if due.is_empty() {
            return;
        }
        assert!(Instant::now() < until, "{which} is never observed: {due:?}");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The `pull_request` webhook of `action` for pull request `number` of `owner/review` at `head`.
fn pull_request(action: &str, number: u64, branch: &str, head: &str) -> Value {
    json!({
        "action": action,
        "number": number,
        "pull_request": {
            "number": number,
            "title": format!("Pull request {number}"),
            "html_url": format!("https://github.com/owner/review/pull/{number}"),
            "head": {"sha": head, "ref": branch, "repo": {"full_name": "owner/review"}},
            "base": {"ref": "main", "repo": {"full_name": "owner/review"}},
        },
        "repository": {"full_name": "owner/review"},
        "installation": {"id": 6},
    })
}

/// The `workflow_job` webhook of `action` for job `name` of the first attempt of workflow run
/// `run`, on `runner` once one took it.
fn workflow_job(
    action: &str,
    run: u64,
    name: &str,
    runner: Option<&str>,
    branch: &str,
    head: &str,
) -> Value {
    // A job id of its own for each job name of the run.
    let id = run * 1000 + name.bytes().map(u64::from).sum::<u64>() % 1000;
    json!({
        "action": action,
        "workflow_job": {
            "id": id,
            "run_id": run,
            "run_attempt": 1,
            "runner_name": runner,
            "name": name,
            "head_sha": head,
            "head_branch": branch,
            "status": action,
            "conclusion": if action == "completed" { json!("cancelled") } else { Value::Null },
            "html_url": format!("https://github.com/owner/review/actions/runs/{run}/job/{id}"),
        },
        "repository": {"full_name": "owner/review"},
        "installation": {"id": 6},
    })
}

/// The work's review once GitHub holds it: the work's room publishes it just after the write
/// that moved it, so this waits until the check run of its head says its state, the comment of
/// an open pull request says its title once a run made one (a later publish can write it, so the
/// check run alone does not say it is in), and nothing more reaches GitHub for the pull request
/// for a moment.
fn published(pull: u64) -> Value {
    let github = &world().github;
    let written = |head: &str| {
        let checks: usize = github
            .check_runs("owner/review", head)
            .iter()
            .map(|c| c.writes.len())
            .sum();
        let comments: usize = github
            .comments("owner/review", pull)
            .iter()
            .map(|c| c.bodies.len())
            .sum();
        (checks, comments)
    };
    eventually(|| {
        let snapshot = live(&format!("/owner/review/pull/{pull}"), &[]).json();
        let review = snapshot["review"].clone();
        let head = review["head"].as_str().unwrap_or_default().to_owned();
        let before = written(&head);
        let runs = github.check_runs("owner/review", &head);
        let state = runs.last().map(github::CheckRun::state);
        if state.as_deref() != Some(conclusion(&review["state"])) {
            return Err(format!("{review:#} is {state:?} on GitHub"));
        }
        // A closed pull request's comment is left as it was; an open one's is created by a run
        // and then follows the review.
        let comments = github.comments("owner/review", pull);
        let said = comments.first().and_then(|c| c.bodies.last());
        let title = review["title"]["read"].as_str().unwrap_or_default();
        let owed =
            snapshot["work"]["closed"] != true && (said.is_some() || review["state"] != "ci");
        if owed && !said.is_some_and(|b| b.contains(&format!(": {title}. "))) {
            return Err(format!(
                "{review:#} is not yet said by the comment {said:?}"
            ));
        }
        std::thread::sleep(Duration::from_millis(300));
        if written(&head) != before || review_of(pull) != review {
            return Err(format!("{review:#} is still being published"));
        }
        Ok(review)
    })
}

/// Makes sure a CI proof of `owner/review` reached the host, once for every test: only a
/// repository a proof reached gets a review on its pull requests before their own CI runs.
fn review_proven() {
    static PROVEN: std::sync::Once = std::sync::Once::new();
    PROVEN.call_once(|| {
        let job = Job::push("owner/review", "review/proven");
        let run = job.open(&["tests"]);
        let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
        assert_eq!(answer.status, 200, "{}", answer.text());
    });
}

/// The latest check run the app wrote for `head` of `owner/review`.
fn check_run(head: &str) -> github::CheckRun {
    let runs = world().github.check_runs("owner/review", head);
    runs.last()
        .cloned()
        .unwrap_or_else(|| panic!("no check run for {head}"))
}

fn a_verdict_needs_a_session_write_access_the_app_origin_and_json() {
    let job = Job::pull("owner/review", 101, "review/guarded").at(&commit("a101"), 1101);
    let (look, files) = one_still(b"guarded before", b"guarded after");
    let run = proven(&job, &look, &files, &json!({}));
    let body = looks_right("card/light.png");
    let writer = sign_in("writer-code", "/");
    let reader = sign_in("reader-code", "/");

    let answer = say(&run, "verdicts", None, &[], &body);
    assert_eq!(answer.status, 401, "without a session: {}", answer.text());
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[("Origin", "https://elsewhere.test")],
        &body,
    );
    assert_eq!(answer.status, 403, "from another site: {}", answer.text());
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[("Origin", "null")],
        &body,
    );
    assert_eq!(answer.status, 403, "from no site: {}", answer.text());
    let form = [("Content-Type", "application/x-www-form-urlencoded")];
    let answer = say(&run, "verdicts", Some(&writer), &form, &body);
    assert_eq!(answer.status, 415, "a form: {}", answer.text());
    let answer = say(&run, "verdicts", Some(&reader), &[], &body);
    assert_eq!(answer.status, 403, "a reader: {}", answer.text());
    assert!(answer.text().contains("write access"), "{}", answer.text());
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right("nothing.png"),
    );
    assert_eq!(
        answer.status,
        409,
        "a picture the run lacks: {}",
        answer.text()
    );
    assert_eq!(review_of(101)["state"], "waits");

    let answer = say(&run, "verdicts", Some(&writer), &[], &body);
    assert_eq!(answer.status, 201, "{}", answer.text());
    let review = review_of(101);
    assert_eq!(review["state"], "approved", "{review:#}");
    let verdict = &review["pictures"][0]["verdict"];
    assert_eq!(verdict["by"], "writer", "{review:#}");
    assert_eq!(
        review["pictures"][0]["standing"], "looks_right",
        "{review:#}"
    );
    assert_eq!(verdict["run"], run.as_str(), "{review:#}");
}

fn a_verdict_is_taken_back_by_someone_with_write_access() {
    let job = Job::pull("owner/review", 142, "review/undo").at(&commit("a142"), 1142);
    let (look, files) = one_still(b"undo before", b"undo after");
    let run = proven(&job, &look, &files, &json!({}));
    let body = looks_right("card/light.png");
    let writer = sign_in("writer-code", "/");
    let reader = sign_in("reader-code", "/");
    let answer = say(&run, "verdicts", Some(&writer), &[], &body);
    assert_eq!(answer.status, 201, "{}", answer.text());
    let state = |review: &Value| review.pointer("/state").cloned();
    assert_eq!(
        state(&review_of(142)),
        Some(json!("approved")),
        "the verdict approves it"
    );

    let answer = withdraw(&run, None, &body);
    assert_eq!(answer.status, 401, "without a session: {}", answer.text());
    let answer = withdraw(&run, Some(&reader), &body);
    assert_eq!(answer.status, 403, "a reader: {}", answer.text());
    assert_eq!(
        state(&review_of(142)),
        Some(json!("approved")),
        "a reader takes nothing back"
    );

    let answer = withdraw(&run, Some(&writer), &body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let review = review_of(142);
    assert_eq!(state(&review), Some(json!("waits")), "{review:#}");
    assert_eq!(
        review.pointer("/pictures/0/standing"),
        Some(&json!("waits")),
        "{review:#}"
    );
    // A work with no verdicts leaves them out of its snapshot.
    let snapshot = live("/owner/review/pull/142", &[]).json();
    let verdicts = snapshot
        .pointer("/verdicts")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    assert_eq!(verdicts, 0, "{snapshot:#}");
}

fn a_bearer_token_never_gives_a_verdict_or_an_accept() {
    // A token is how programs speak to the host (CI's OIDC token now, the CLI's own later);
    // only a person in a browser gives a verdict or an accept.
    let job = Job::pull("owner/review", 102, "review/bearer").at(&commit("a102"), 1102);
    let (look, files) = one_still(b"bearer before", b"bearer after");
    let run = proven(&job, &look, &files, &weakened());
    let auth = format!("Bearer {}", job.token());
    let bearer = [("Authorization", auth.as_str())];
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    let body = looks_right("card/light.png");
    for cookie in [None, Some(writer.as_str())] {
        let answer = say(&run, "verdicts", cookie, &bearer, &body);
        assert_eq!(answer.status, 403, "{}", answer.text());
    }
    let answer = say(&run, "accept", Some(&admin), &bearer, &json!({}));
    assert_eq!(answer.status, 403, "{}", answer.text());
    let review = review_of(102);
    assert!(review["pictures"][0]["verdict"].is_null(), "{review:#}");
    assert!(review["accept"].is_null(), "{review:#}");
}

fn a_verdict_carries_over_to_a_later_run_with_the_same_pictures() {
    let first = Job::pull("owner/review", 104, "review/carries").at(&commit("a104"), 1104);
    let (look, files) = one_still(b"carries before", b"carries after");
    let run = proven(&first, &look, &files, &json!({}));
    let writer = sign_in("writer-code", "/");
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right("card/light.png"),
    );
    assert_eq!(answer.status, 201, "{}", answer.text());

    // A later push whose picture is the same keeps the verdict, and says where it came from.
    let second = first.at(&commit("b104"), 2104);
    let later = proven(&second, &look, &files, &json!({}));
    let review = review_of(104);
    assert_eq!(review["head"], commit("b104"), "{review:#}");
    assert_eq!(review["state"], "approved", "{review:#}");
    let verdict = &review["pictures"][0]["verdict"];
    assert_eq!(verdict["head"], commit("a104"), "{review:#}");
    assert_eq!(verdict["run"], run.as_str(), "{review:#}");
    assert_ne!(verdict["run"], later.as_str());

    // Another after loses it.
    let third = first.at(&commit("c104"), 3104);
    let (changed, changed_files) = one_still(b"carries before", b"carries after, changed");
    proven(&third, &changed, &changed_files, &json!({}));
    let review = review_of(104);
    assert_eq!(review["state"], "waits", "{review:#}");
    assert!(review["pictures"][0]["verdict"].is_null(), "{review:#}");
}

/// Like [`proven`], with the check `screens` having read inputs hashed to `inputs`.
fn proven_on(job: &Job, look: &Value, files: &[(&str, Vec<u8>)], inputs: &str) -> String {
    let mut screens = entry("screens", "passed");
    screens["key"] = json!(inputs);
    let run = job.open(&["screens"]);
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    let answer = job.finished_with_look(&run.id, &screens, &files, look);
    assert_eq!(answer.status, 200, "{}", answer.text());
    for (_, bytes) in &files {
        job.send(bytes);
    }
    let answer = job.close_with(
        &run.id,
        std::slice::from_ref(&screens),
        std::slice::from_ref(look),
        &files,
        &json!({}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    run.id
}

fn a_verdict_holds_on_the_same_inputs_until_it_is_taken_back() {
    let first = Job::pull("owner/review", 143, "review/inputs").at(&commit("a143"), 1143);
    let (look, files) = one_still(b"inputs before", b"inputs after, recording 1");
    let run = proven_on(&first, &look, &files, "inputs-1");
    let writer = sign_in("writer-code", "/");
    let body = looks_right("card/light.png");
    let answer = say(&run, "verdicts", Some(&writer), &[], &body);
    assert_eq!(answer.status, 201, "{}", answer.text());

    // A later push that changed nothing the check reads records the picture otherwise: the
    // looks right from the earlier push holds, and the picture is marked unstable.
    let second = first.at(&commit("b143"), 2143);
    let (again, again_files) = one_still(b"inputs before", b"inputs after, recording 2");
    let later = proven_on(&second, &again, &again_files, "inputs-1");
    let review = review_of(143);
    assert_eq!(review["head"], commit("b143"), "{review:#}");
    assert_eq!(review["state"], "approved", "{review:#}");
    assert_eq!(review["pictures"][0]["unstable"], true, "{review:#}");
    assert_eq!(
        review["pictures"][0]["verdict"]["run"],
        run.as_str(),
        "{review:#}"
    );

    // Taking it back on the later run takes back the verdict that holds there.
    let answer = withdraw(&later, Some(&writer), &body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let review = review_of(143);
    assert_eq!(review["state"], "waits", "{review:#}");
    assert!(review["pictures"][0]["verdict"].is_null(), "{review:#}");
}

/// A changed film whose states named in `changed` differ, recorded as `bytes`.
fn film_look(bytes: &[u8], changed: &[usize]) -> (Value, Vec<(&'static str, Vec<u8>)>) {
    let files = vec![
        (
            "looks/screens/before/checkout.webm",
            b"film before".to_vec(),
        ),
        ("looks/screens/after/checkout.webm", bytes.to_vec()),
    ];
    let pairs: Vec<Value> = (0..3)
        .map(|state| {
            let px = if changed.contains(&state) { 900 } else { 0 };
            json!({
                "before": state, "after": state, "before_frame": 0, "after_frame": 0,
                "before_at": state as f64, "after_at": state as f64, "px": px, "boxes": [],
            })
        })
        .collect();
    let item = json!({
        "name": "checkout.webm", "kind": "film", "change": "changed", "summary": "changes",
        "before": files[0].0, "after": files[1].0,
        "comparison": {
            "verdict": "changed", "still": false,
            "size_before": [640, 400], "size_after": [640, 400],
            "total_before": 3.0, "total_after": 3.0, "max_shift": 0.0, "max_shift_at": null,
            "states_before": 3, "states_after": 3, "moments": [], "pairs": pairs,
        },
    });
    (look_of("screens", &[item]), files)
}

fn a_verdict_follows_what_the_run_found_comparing_with_the_approved_picture() {
    let first = Job::pull("owner/review", 105, "review/film").at(&commit("a105"), 1105);
    let recording = b"film after, recording 1";
    let (look, files) = film_look(recording, &[1]);
    let run = proven(&first, &look, &files, &json!({}));
    let writer = sign_in("writer-code", "/");
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right("checkout.webm"),
    );
    assert_eq!(answer.status, 201, "{}", answer.text());

    // A later run asks which pictures a person said something about, and fetches each.
    let second = first.at(&commit("b105"), 2105);
    let opened = second.open(&["screens"]);
    let approved = api(
        "GET",
        &format!("/api/v2/runs/{}/approved", opened.id),
        &second.token(),
        None,
    );
    assert_eq!(approved.status, 200, "{}", approved.text());
    let then = sha256(recording);
    assert_eq!(
        approved.json()["screens"]["checkout.webm"],
        json!({ &then: null }),
        "{}",
        approved.text()
    );
    let fetched = api(
        "GET",
        &format!("/api/v2/runs/{}/blobs/{then}", opened.id),
        &second.token(),
        None,
    );
    assert_eq!(fetched.status, 200, "{}", fetched.text());
    assert_eq!(fetched.body, recording.to_vec(), "the approved recording");
    let stranger = Job::pull("owner/other", 1, "x").at(&commit("a1"), 1);
    let refused = api(
        "GET",
        &format!("/api/v2/runs/{}/blobs/{then}", opened.id),
        &stranger.token(),
        None,
    );
    assert_eq!(refused.status, 404, "another repository's run");

    // Recorded again its bytes differ; the run found it the same, so the look holds.
    let (again, again_files) = film_look(b"film after, recording 2", &[1]);
    let found = |same: bool| json!({ "checkout.webm": { (then.clone()): same } });
    finish_with_since(&second, &opened.id, &again, &again_files, &found(true));
    let review = review_of(105);
    assert_eq!(review["state"], "approved", "{review:#}");
    assert_eq!(
        review["pictures"][0]["verdict"]["run"],
        run.as_str(),
        "{review:#}"
    );

    // Found changed (a film whose timing alone changed is too): look again.
    let third = first.at(&commit("c105"), 3105);
    let opened = third.open(&["screens"]);
    let (other, other_files) = film_look(b"film after, recording 3", &[1]);
    finish_with_since(&third, &opened.id, &other, &other_files, &found(false));
    let review = review_of(105);
    assert_eq!(review["state"], "waits", "{review:#}");
    assert_eq!(
        review["pictures"][0]["changed_since"]["verdict"]["run"],
        run.as_str(),
        "{review:#}"
    );
}

/// Ends check `screens` of run `run` of `job` with `look`, its files and what the run found
/// comparing its pictures with the approved ones (`since`), then closes the run.
fn finish_with_since(job: &Job, run: &str, look: &Value, files: &[(&str, Vec<u8>)], since: &Value) {
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    let finished = json!({
        "check": entry("screens", "passed"),
        "files": manifest(&files),
        "look": look,
        "since": since,
    });
    let answer = job.step(run, &json!({ "finished": finished }));
    assert_eq!(answer.status, 200, "{}", answer.text());
    for (_, bytes) in &files {
        job.send(bytes);
    }
    let answer = job.close_with(
        run,
        &[entry("screens", "passed")],
        std::slice::from_ref(look),
        &files,
        &json!({}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
}

fn accept_needs_an_admin_and_runs_the_failed_proof_job_again() {
    let head = commit("a106");
    let job = Job::pull("owner/review", 106, "review/accept").at(&head, 1106);
    // The workflow run's jobs: this proof job, a matrix leg, failed; a sibling leg passed and
    // another failed on its own runner; another job failed for its own reasons.
    let job = job.on("runner-linux");
    let github = &world().github;
    let jobs = [
        (11061, "proof (linux)", "runner-linux", "failure"),
        (11062, "proof (macos-latest)", "runner-macos", "success"),
        (11063, "lint", "runner-lint", "failure"),
        (11064, "proof (windows)", "runner-windows", "failure"),
    ];
    let (look, files) = one_still(b"accept before", b"accept before");
    let mut look = look;
    look["items"][0]["change"] = json!("same");
    let run = proven(&job, &look, &files, &weakened());
    // Each job ends once the run inside it said done.
    for (id, name, runner, conclusion) in jobs {
        github.job_ended("owner/review", 1106, id, name, runner, conclusion);
    }
    let review = review_of(106);
    assert_eq!(review["state"], "failed", "the job holds it: {review:#}");
    assert_eq!(review["weakened"][0]["check"], "tests", "{review:#}");

    let writer = sign_in("writer-code", "/");
    let answer = say(&run, "accept", Some(&writer), &[], &json!({}));
    assert_eq!(answer.status, 403, "{}", answer.text());
    assert!(answer.text().contains("admin"), "{}", answer.text());
    assert!(github.reruns("owner/review", 1106).is_empty());
    let admin = sign_in("admin-code", "/");
    let answer = say(&run, "accept", Some(&admin), &[], &shown(&head));
    assert_eq!(answer.status, 201, "{}", answer.text());
    let accept = answer.json()["accept"].clone();
    assert_eq!(accept["by"], "admin", "{accept:#}");
    assert_eq!(accept["weakened"], weakenings(), "{accept:#}");
    assert_eq!(
        github.reruns("owner/review", 1106),
        [(11061, "installation-6".to_owned())],
        "only the run's own failed job runs again, as the app"
    );
    let review = review_of(106);
    assert_eq!(review["accept"]["by"], "admin", "{review:#}");
    assert_eq!(
        review["state"], "approved",
        "the host holds its own accept: {review:#}"
    );

    // The job runs again, in the workflow run's next attempt: it asks, gets the accept, and its
    // proof passes.
    let job = job.again();
    let rerun = job.open(&["screens"]);
    let answer = job.weakenings(&rerun.id, &weakenings());
    assert_eq!(answer.status, 200, "{}", answer.text());
    let accepted = answer.json()["accepted"].clone();
    assert_eq!(accepted["by"], "admin", "{accepted:#}");
    let listed: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    job.finished_with_look(&rerun.id, &entry("screens", "passed"), &listed, &look);
    let answer = job.close_with(
        &rerun.id,
        &[entry("screens", "passed")],
        std::slice::from_ref(&look),
        &listed,
        &weakened_and_accepted(&accepted),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(review_of(106)["state"], "approved");

    // A run that weakens nothing has nothing to accept.
    let plain = job.at(&commit("b106"), 2106);
    let other = proven(&plain, &look, &files, &json!({}));
    let answer = say(&other, "accept", Some(&admin), &[], &json!({}));
    assert_eq!(answer.status, 409, "{}", answer.text());
}

/// A proof Fearlezz split over legs fails in its gate, a job that streams nothing: the legs
/// report what the change weakens and pass. Accepting it runs the failed jobs of the workflow
/// run again, the gate among them, which asks the host through a leg's run.
fn accepting_a_split_proof_runs_its_failed_jobs_again() {
    let head = commit("a147");
    let job = Job::pull("owner/review", 147, "review/split")
        .at(&head, 1147)
        .on("runner-linux")
        .leg("linux", &["linux"]);
    let github = &world().github;
    let (look, files) = one_still(b"split before", b"split before");
    let mut look = look;
    look["items"][0]["change"] = json!("same");
    let run = proven(&job, &look, &files, &weakened());
    // The leg's job ends once its run said done, and the gate's job fails after it.
    github.job_ended(
        "owner/review",
        1147,
        11471,
        "leg linux",
        "runner-linux",
        "success",
    );
    github.job_ended(
        "owner/review",
        1147,
        11472,
        "proof",
        "runner-gate",
        "failure",
    );
    let review = review_of(147);
    assert_eq!(review["state"], "failed", "{review:#}");
    let admin = sign_in("admin-code", "/");
    let answer = say(&run, "accept", Some(&admin), &[], &shown(&head));
    assert_eq!(answer.status, 201, "{}", answer.text());
    assert_eq!(
        github.reruns("owner/review", 1147),
        [],
        "no leg's own job runs again: the legs passed"
    );
    assert_eq!(
        github.failed_reruns("owner/review"),
        [(1147, "installation-6".to_owned())],
        "the workflow run's failed jobs run again, as the app"
    );
    // The gate asks through the leg's run, and gets the accept.
    let answer = job.weakenings(&run, &weakenings());
    assert_eq!(answer.status, 200, "{}", answer.text());
    let accepted = answer.json();
    assert_eq!(accepted["accepted"]["by"], "admin", "{accepted:#}");
}

fn a_run_asks_whether_exactly_its_weakenings_of_its_head_are_accepted() {
    let head = commit("a114");
    let job = Job::pull("owner/review", 114, "review/asks").at(&head, 1114);
    let first = job.open(&["tests"]);
    let answer = job.weakenings(&first.id, &weakenings());
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(answer.json()["accepted"].is_null(), "nothing accepted yet");
    job.close_with(
        &first.id,
        &[entry("tests", "passed")],
        &[],
        &[],
        &weakened(),
    );
    world()
        .github
        .job_ended("owner/review", 1114, 11141, "proof", RUNNER, "failure");
    let admin = sign_in("admin-code", "/");
    let answer = say(&first.id, "accept", Some(&admin), &[], &shown(&head));
    assert_eq!(answer.status, 201, "{}", answer.text());

    let job = job.again();
    let again = job.open(&["tests"]);
    let answer = job.weakenings(&again.id, &weakenings());
    assert_eq!(
        answer.json()["accepted"]["by"],
        "admin",
        "{}",
        answer.text()
    );
    let more = json!([
        {"check": "tests", "hows": ["it runs another command"]},
        {"check": "lint", "hows": ["it is gone"]},
    ]);
    let answer = job.weakenings(&again.id, &more);
    assert!(
        answer.json()["accepted"].is_null(),
        "more: {}",
        answer.text()
    );
    let answer = job.weakenings(&again.id, &json!([]));
    assert!(
        answer.json()["accepted"].is_null(),
        "less: {}",
        answer.text()
    );

    // Another head of the same pull request has no accept.
    let later = job.at(&commit("b114"), 2114);
    let run = later.open(&["tests"]);
    let answer = later.weakenings(&run.id, &weakenings());
    assert!(answer.json()["accepted"].is_null(), "{}", answer.text());

    // Only the run's own token asks, and only for a CI run.
    let stranger = Job::pull("owner/review", 115, "review/other").at(&head, 1114);
    let answer = stranger.weakenings(&again.id, &weakenings());
    assert_eq!(answer.status, 403, "{}", answer.text());
}

fn a_pull_request_of_a_repository_no_proof_reached_gets_no_review() {
    // The app is installed on a repository that does not prove with Fearlezz.
    let head = commit("a190");
    let mut event = pull_request("opened", 190, "plain/feature", &head);
    event["pull_request"]["head"]["repo"]["full_name"] = json!("owner/plain");
    event["repository"]["full_name"] = json!("owner/plain");
    let answer = webhook("pull_request", &event);
    assert_eq!(answer.status, 202, "{}", answer.text());
    // A review would reach GitHub at once (the work room's alarm publishes it right away).
    std::thread::sleep(Duration::from_millis(1000));
    assert!(
        world().github.check_runs("owner/plain", &head).is_empty(),
        "no check run on a repository without Fearlezz"
    );
}

fn a_pull_request_reopened_before_the_first_proof_gets_its_review() {
    // Closed and opened again (to start CI again) before any proof of the repository.
    let head = commit("a191");
    for action in ["opened", "closed", "reopened"] {
        let mut event = pull_request(action, 191, "fresh/feature", &head);
        event["pull_request"]["head"]["repo"]["full_name"] = json!("owner/fresh");
        event["repository"]["full_name"] = json!("owner/fresh");
        let answer = webhook("pull_request", &event);
        assert_eq!(answer.status, 202, "{}", answer.text());
    }
    // Its first proof makes the work, which is open: the check run and the comment come.
    let job = Job::pull("owner/fresh", 191, "fresh/feature").at(&head, 1191);
    job.open(&["tests"]);
    let github = &world().github;
    eventually(|| {
        let runs = github.check_runs("owner/fresh", &head);
        let comments = github.comments("owner/fresh", 191);
        let state = runs.last().map(github::CheckRun::state);
        (state.as_deref() == Some("in_progress") && comments.len() == 1)
            .then_some(())
            .ok_or(format!("{runs:?} {comments:?}"))
    });
}

fn the_check_run_follows_the_review_through_a_whole_flow() {
    review_proven();
    let page = format!("{}/owner/review/pull/107", world().worker.url);
    let first = commit("a107");
    // A push to the pull request: its head waits for CI.
    let answer = webhook(
        "pull_request",
        &pull_request("synchronize", 107, "review/flow", &first),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    published(107);
    let check = check_run(&first);
    assert_eq!(check.field("name"), "Fearlezz review");
    assert_eq!(check.state(), "queued");
    assert_eq!(check.field("details_url"), page.as_str());
    assert!(
        check.field("output")["title"]
            .as_str()
            .unwrap()
            .contains("Waiting for CI"),
        "{:?}",
        check.writes
    );

    // CI opens its run: in progress.
    let job = Job::pull("owner/review", 107, "review/flow").at(&first, 1107);
    let run = job.open(&["screens"]);
    published(107);
    assert_eq!(check_run(&first).state(), "in_progress");

    // Done, with a changed picture and a weakening: the proof fails on the weakening, and its
    // summary says it waits for an admin's accept besides the picture.
    let (look, files) = one_still(b"flow before", b"flow after");
    let listed: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    job.finished_with_look(&run.id, &entry("screens", "passed"), &listed, &look);
    for (_, bytes) in &listed {
        job.send(bytes);
    }
    let answer = job.close_with(
        &run.id,
        &[entry("screens", "passed")],
        &[look],
        &listed,
        &weakened(),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    // The job fails once its run said done.
    world()
        .github
        .job_ended("owner/review", 1107, 11071, "proof", RUNNER, "failure");
    published(107);
    let check = check_run(&first);
    assert_eq!(check.state(), "failure", "{:?}", check.writes);
    let summary = check.field("output")["summary"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(summary.contains("card/light.png"), "{summary}");
    assert!(summary.contains("check `tests` is weaker"), "{summary}");
    assert!(summary.contains("waits for an admin's accept"), "{summary}");

    // A writer's verdict leaves the weakening failing the proof; an admin's accept runs the job
    // again, which passes with it.
    let writer = sign_in("writer-code", "/");
    let answer = say(
        &run.id,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right("card/light.png"),
    );
    assert_eq!(answer.status, 201, "{}", answer.text());
    published(107);
    assert_eq!(check_run(&first).state(), "failure");
    let admin = sign_in("admin-code", "/");
    let answer = say(&run.id, "accept", Some(&admin), &[], &shown(&first));
    assert_eq!(answer.status, 201, "{}", answer.text());
    assert_eq!(
        world()
            .github
            .reruns("owner/review", 1107)
            .last()
            .map(|r| r.0),
        Some(11071)
    );
    // GitHub runs the job again as the workflow run's next attempt.
    let job = job.again();
    let rerun = job.open(&["screens"]);
    published(107);
    assert_eq!(check_run(&first).state(), "in_progress");
    let accepted = job.weakenings(&rerun.id, &weakenings()).json()["accepted"].clone();
    let look = one_still(b"flow before", b"flow after").0;
    job.finished_with_look(&rerun.id, &entry("screens", "passed"), &listed, &look);
    let answer = job.close_with(
        &rerun.id,
        &[entry("screens", "passed")],
        &[look],
        &listed,
        &weakened_and_accepted(&accepted),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    published(107);
    let check = check_run(&first);
    assert_eq!(check.state(), "success", "{:?}", check.writes);
    assert!(
        check.tokens.iter().all(|t| t == "installation-6"),
        "the app writes it: {:?}",
        check.tokens
    );

    // The next push gets a check run of its own, which fails with its proof.
    let second = commit("b107");
    webhook(
        "pull_request",
        &pull_request("synchronize", 107, "review/flow", &second),
    );
    published(107);
    assert_eq!(check_run(&second).state(), "queued");
    let next = job.at(&second, 2107);
    let run = next.open(&["tests"]);
    next.done(&run.id, &[entry("tests", "failed")], &[]);
    published(107);
    assert_eq!(check_run(&second).state(), "failure");
    assert_eq!(
        check_run(&first).state(),
        "success",
        "the first head keeps its own"
    );
}

fn the_comment_and_the_page_name_the_preview_the_proof_deployed() {
    let first = commit("a175");
    webhook(
        "pull_request",
        &pull_request("opened", 175, "review/preview", &first),
    );
    let job = Job::pull("owner/review", 175, "review/preview").at(&first, 1175);
    let run = job.open(&["tests"]);
    let mut body = job.closing(&[entry("tests", "passed")], &[], &[]);
    body["proof"]["preview"] = json!("https://review-preview.example.dev/");
    let path = format!("/api/v2/runs/{}/done", run.id);
    let answer = api("POST", &path, &job.token(), Some(body.to_string().into()));
    assert_eq!(answer.status, 200, "{}", answer.text());
    published(175);
    let comments = world().github.comments("owner/review", 175);
    assert!(
        comments[0]
            .bodies
            .last()
            .is_some_and(|last| last.contains("Preview: https://review-preview.example.dev/")),
        "{comments:?}"
    );
    let review = &live("/owner/review/pull/175", &[]).json()["review"];
    assert_eq!(
        review["preview"], "https://review-preview.example.dev/",
        "{review}"
    );
}

fn one_comment_is_created_then_edited() {
    let first = commit("a108");
    webhook(
        "pull_request",
        &pull_request("opened", 108, "review/comment", &first),
    );
    assert!(
        world().github.comments("owner/review", 108).is_empty(),
        "no hosted run yet"
    );
    let job = Job::pull("owner/review", 108, "review/comment").at(&first, 1108);
    let run = job.open(&["tests"]);
    published(108);
    let comments = world().github.comments("owner/review", 108);
    assert_eq!(comments.len(), 1, "{comments:?}");
    let page = format!("{}/owner/review/pull/108", world().worker.url);
    assert!(comments[0].bodies[0].contains(&page), "{comments:?}");
    assert!(comments[0].bodies[0].contains("proving"), "{comments:?}");

    job.done(&run.id, &[entry("tests", "passed")], &[]);
    published(108);
    let next = job.at(&commit("b108"), 2108);
    let run = next.open(&["tests"]);
    published(108);
    next.done(&run.id, &[entry("tests", "failed")], &[]);
    published(108);
    let comments = world().github.comments("owner/review", 108);
    assert_eq!(comments.len(), 1, "one comment, edited: {comments:?}");
    let bodies = &comments[0].bodies;
    assert!(bodies.len() >= 3, "{bodies:?}");
    assert!(bodies.last().unwrap().contains("failed"), "{bodies:?}");
    assert!(
        bodies.iter().all(|b| b.lines().count() == 1),
        "one line: {bodies:?}"
    );
    assert!(
        comments[0].tokens.iter().all(|t| t == "installation-6"),
        "as the app: {comments:?}"
    );
}

fn a_webhook_with_a_wrong_signature_is_refused() {
    let body = json!({"zen": "Keep it logically awesome.", "hook_id": 1}).to_string();
    let wrong = github::signature("another secret", body.as_bytes());
    for headers in [
        vec![("X-GitHub-Event", "ping")],
        vec![
            ("X-GitHub-Event", "ping"),
            ("X-Hub-Signature-256", wrong.as_str()),
        ],
        vec![
            ("X-GitHub-Event", "ping"),
            ("X-Hub-Signature-256", "sha256=00"),
        ],
    ] {
        let answer = request(
            "POST",
            "/api/github/webhook",
            &headers,
            Some(body.clone().into_bytes()),
        );
        assert_eq!(answer.status, 401, "{headers:?}: {}", answer.text());
    }
    // A forged push to a pull request writes nothing to GitHub.
    let head = commit("a109");
    let payload = pull_request("synchronize", 109, "review/forged", &head).to_string();
    let wrong = github::signature("another secret", payload.as_bytes());
    let headers = [
        ("X-GitHub-Event", "pull_request"),
        ("X-Hub-Signature-256", wrong.as_str()),
    ];
    let answer = request(
        "POST",
        "/api/github/webhook",
        &headers,
        Some(payload.into_bytes()),
    );
    assert_eq!(answer.status, 401, "{}", answer.text());
    assert!(world().github.check_runs("owner/review", &head).is_empty());
    let answer = webhook(
        "ping",
        &json!({"zen": "Keep it logically awesome.", "hook_id": 1}),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
}

fn a_job_that_ends_without_done_cancels_its_run() {
    let head = commit("a110");
    let job = Job::pull("owner/review", 110, "review/cancel").at(&head, 1110);
    let run = job.open(&["tests"]);
    job.started(&run.id, "tests");
    let answer = webhook(
        "workflow_job",
        &workflow_job(
            "in_progress",
            1110,
            "proof",
            Some(RUNNER),
            "review/cancel",
            &head,
        ),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    // Another job of the same workflow run ending on the same runner, as a self hosted one
    // runs several, leaves it running: the names tell the two apart.
    let answer = webhook(
        "workflow_job",
        &workflow_job(
            "completed",
            1110,
            "build",
            Some(RUNNER),
            "review/cancel",
            &head,
        ),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    let snapshot = live("/owner/review/pull/110", &[]).json();
    assert_eq!(snapshot["runs"][0]["state"], "running", "{snapshot:#}");
    // Its own job ending without done closes it as cancelled.
    webhook(
        "workflow_job",
        &workflow_job(
            "completed",
            1110,
            "proof",
            Some(RUNNER),
            "review/cancel",
            &head,
        ),
    );
    let snapshot = live("/owner/review/pull/110", &[]).json();
    assert_eq!(snapshot["runs"][0]["state"], "cancelled", "{snapshot:#}");
    assert_eq!(snapshot["review"]["state"], "cancelled", "{snapshot:#}");
    published(110);
    assert_eq!(check_run(&head).state(), "cancelled");
    let answer = job.finished(&run.id, &entry("tests", "passed"), &[]);
    assert_eq!(
        answer.status,
        409,
        "a closed run takes nothing more: {}",
        answer.text()
    );
}

fn a_matrix_leg_ending_leaves_its_siblings_running() {
    let head = commit("a116");
    let linux = Job::pull("owner/review", 116, "review/matrix")
        .at(&head, 1116)
        .on("runner-linux");
    let macos = linux.on("runner-macos");
    let (linux_run, macos_run) = (linux.open(&["tests"]), macos.open(&["tests"]));
    let answer = linux.done(&linux_run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let answer = webhook(
        "workflow_job",
        &workflow_job(
            "completed",
            1116,
            "proof (linux)",
            Some("runner-linux"),
            "review/matrix",
            &head,
        ),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    let state = |id: &str| {
        let snapshot = live("/owner/review/pull/116", &[]).json();
        let runs = snapshot["runs"].as_array().unwrap().clone();
        runs.into_iter().find(|r| r["id"] == id).unwrap()["state"].clone()
    };
    assert_eq!(state(&macos_run.id), "running", "its sibling still proves");
    let answer = macos.started(&macos_run.id, "tests");
    assert_eq!(answer.status, 200, "{}", answer.text());
    // The sibling's own job ending without done closes it.
    webhook(
        "workflow_job",
        &workflow_job(
            "completed",
            1116,
            "proof (macos-latest)",
            Some("runner-macos"),
            "review/matrix",
            &head,
        ),
    );
    assert_eq!(state(&macos_run.id), "cancelled");
    assert_eq!(state(&linux_run.id), "done");
}

/// The `workflow_run` webhook of `action` for attempt `attempt` of workflow run `run`.
fn workflow_run(action: &str, run: u64, attempt: u32, branch: &str, head: &str) -> Value {
    workflow_run_of(PROOF_WORKFLOW, action, run, attempt, branch, head)
}

/// The workflow file the tests' repository proves with.
const PROOF_WORKFLOW: &str = ".github/workflows/proof.yml";

/// The `workflow_run` webhook of `action` for attempt `attempt` of workflow run `run` of the
/// workflow file `path`, ending `success` once completed.
fn workflow_run_of(
    path: &str,
    action: &str,
    run: u64,
    attempt: u32,
    branch: &str,
    head: &str,
) -> Value {
    let conclusion = if action == "completed" {
        json!("success")
    } else {
        Value::Null
    };
    workflow_run_ending(path, action, conclusion, (run, attempt), branch, head)
}

/// The `workflow_run` webhook of `action` for `(run, attempt)` of workflow file `path`, with
/// its `conclusion`.
fn workflow_run_ending(
    path: &str,
    action: &str,
    conclusion: Value,
    (run, attempt): (u64, u32),
    branch: &str,
    head: &str,
) -> Value {
    json!({
        "action": action,
        "workflow_run": {
            "id": run,
            "run_attempt": attempt,
            "name": "proof",
            "path": path,
            "head_sha": head,
            "head_branch": branch,
            "status": action,
            "conclusion": conclusion,
            "html_url": format!("https://github.com/owner/review/actions/runs/{run}"),
            "head_repository": {"full_name": "owner/review"},
        },
        "repository": {"full_name": "owner/review"},
        "installation": {"id": 6},
    })
}

/// Sends a `workflow_run` webhook, which the host takes.
fn send_run(payload: &Value) {
    let answer = webhook("workflow_run", payload);
    assert_eq!(answer.status, 202, "{}", answer.text());
}

/// The review's title for a reader.
fn title_of(review: &Value) -> Option<&Value> {
    review.get("title").and_then(|t| t.get("read"))
}

/// A leg the plan made whose job never opened a run (the host answered `503` when it asked
/// whether the app is installed) holds the review only until its workflow run attempt ends.
fn a_planned_leg_that_never_opens_ends_with_its_attempt() {
    let head = commit("a148");
    webhook(
        "pull_request",
        &pull_request("opened", 148, "review/unopened", &head),
    );
    let linux = Job::pull("owner/review", 148, "review/unopened")
        .at(&head, 1148)
        .on("runner-linux")
        .leg("linux", &["linux", "macos"]);
    let run = linux.open(&["tests"]);
    let answer = linux.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let review = published(148);
    assert_eq!(
        review.get("state"),
        Some(&json!("running")),
        "the macos leg is to come: {review:#}"
    );

    // Another workflow run's attempt ending, while this one runs, leaves it waiting.
    send_run(&workflow_run(
        "completed",
        2148,
        1,
        "review/unopened",
        &head,
    ));
    send_run(&workflow_run(
        "in_progress",
        1148,
        1,
        "review/unopened",
        &head,
    ));
    let review = published(148);
    assert_eq!(
        review.get("state"),
        Some(&json!("running")),
        "another attempt ended: {review:#}"
    );

    send_run(&workflow_run(
        "completed",
        1148,
        1,
        "review/unopened",
        &head,
    ));
    let review = published(148);
    assert_eq!(review.get("state"), Some(&json!("cancelled")), "{review:#}");
    assert_eq!(
        check_run(&head).state(),
        "cancelled",
        "the check run completes"
    );
}

/// A leg that never reached the host is named with its job and the job to run again, whatever
/// its attempt concluded; the host runs nothing again itself.
fn a_missing_leg_is_named_with_its_job() {
    let head = commit("a150");
    let branch = "review/missing";
    webhook("pull_request", &pull_request("opened", 150, branch, &head));
    let github = &world().github;
    github.job_ended(
        "owner/review",
        1150,
        11502,
        "leg macos",
        "runner-macos",
        "failure",
    );
    let linux = Job::pull("owner/review", 150, branch)
        .at(&head, 1150)
        .on("runner-linux")
        .leg("linux", &["linux", "macos"]);
    linux.picked_up("leg linux");
    linux.on("runner-macos").ended("leg macos");
    let run = linux.open(&["tests"]);
    let answer = linux.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    // The gate failed the workflow run: the leg it misses is still the cause named.
    send_run(&workflow_run_ending(
        PROOF_WORKFLOW,
        "completed",
        json!("failure"),
        (1150, 1),
        branch,
        &head,
    ));
    let review = published(150);
    assert_eq!(review.get("state"), Some(&json!("cancelled")), "{review:#}");
    assert_eq!(
        title_of(&review),
        Some(&json!(format!(
            "leg macos of {} never reached the host: re-run job \"leg macos\"",
            head.get(..7).unwrap_or_default()
        ))),
        "{review:#}"
    );
    assert_eq!(
        review
            .get("missing")
            .and_then(|m| m.get(0))
            .and_then(|m| m.get("cause")),
        Some(&json!("unopened")),
        "{review:#}"
    );
    assert_eq!(
        check_run(&head).state(),
        "cancelled",
        "the required check completes"
    );
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(
        github.reruns("owner/review", 1150),
        [],
        "a person or an agent runs it again, not the host"
    );
}

/// Several legs of one attempt that never reached the host are each named.
fn several_missing_legs_are_each_named() {
    let head = commit("a153");
    let branch = "review/several";
    webhook("pull_request", &pull_request("opened", 153, branch, &head));
    let linux = Job::pull("owner/review", 153, branch)
        .at(&head, 1153)
        .on("runner-linux")
        .leg("linux", &["linux", "macos", "windows"]);
    linux.picked_up("leg linux");
    linux.on("runner-macos").ended("leg macos");
    linux.on("runner-windows").ended("leg windows");
    let run = linux.open(&["tests"]);
    let answer = linux.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    send_run(&workflow_run("completed", 1153, 1, branch, &head));
    let review = published(153);
    assert_eq!(
        title_of(&review),
        Some(&json!(format!(
            "legs macos, windows of {} never reached the host: re-run jobs \"leg macos\", \"leg windows\"",
            head.get(..7).unwrap_or_default()
        ))),
        "{review:#}"
    );
}

/// An attempt cancelled while a newer run of the same head is queued (an edited title starts
/// one) loses nothing: the review waits for the newer run, which proves the head.
fn a_cancelled_attempt_beside_a_queued_run_loses_nothing() {
    let head = commit("a154");
    let branch = "review/edited";
    webhook("pull_request", &pull_request("opened", 154, branch, &head));
    let first = Job::pull("owner/review", 154, branch)
        .at(&head, 1154)
        .on("runner-linux")
        .leg("linux", &["linux", "macos"]);
    let run = first.open(&["tests"]);
    let answer = first.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    send_run(&workflow_run("requested", 2154, 1, branch, &head));
    send_run(&workflow_run_ending(
        PROOF_WORKFLOW,
        "completed",
        json!("cancelled"),
        (1154, 1),
        branch,
        &head,
    ));
    let review = published(154);
    assert_eq!(review.get("state"), Some(&json!("running")), "{review:#}");

    let second = first.at(&head, 2154);
    for (job, leg) in [
        (second.clone(), "linux"),
        (second.on("runner-macos"), "macos"),
    ] {
        let job = job.leg(leg, &["linux", "macos"]);
        let run = job.open(&["tests"]);
        let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
        assert_eq!(answer.status, 200, "{}", answer.text());
    }
    send_run(&workflow_run("completed", 2154, 1, branch, &head));
    let review = published(154);
    assert_eq!(review.get("state"), Some(&json!("approved")), "{review:#}");
}

/// An attempt that waits for a person to approve it holds the head waiting for CI, and ends
/// once approving it runs the next attempt: GitHub says it only `requested` (the run already
/// `completed` as `action_required`) and never sends a `completed` for it. Once the next
/// attempt proves the head, nothing is left going.
fn an_attempt_that_waited_for_approval_holds_nothing() {
    // The host keeps attempts only of a workflow a run of the repository came from.
    review_proven();
    let head = commit("a159");
    let branch = "review/approval";
    webhook("pull_request", &pull_request("opened", 159, branch, &head));
    let mut waits = workflow_run_ending(
        PROOF_WORKFLOW,
        "requested",
        json!("action_required"),
        (1159, 1),
        branch,
        &head,
    );
    waits["workflow_run"]["status"] = json!("completed");
    send_run(&waits);
    let review = published(159);
    assert_eq!(review.get("state"), Some(&json!("ci")), "{review:#}");

    let approved = Job::pull("owner/review", 159, branch)
        .at(&head, 1159)
        .again();
    for (job, leg) in [
        (approved.on("runner-linux"), "linux"),
        (approved.on("runner-macos"), "macos"),
    ] {
        let job = job.leg(leg, &["linux", "macos"]);
        let run = job.open(&["tests"]);
        let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
        assert_eq!(answer.status, 200, "{}", answer.text());
    }
    send_run(&workflow_run("completed", 1159, 2, branch, &head));
    let review = published(159);
    assert_eq!(review.get("state"), Some(&json!("approved")), "{review:#}");
}

/// A head no run of reached the host waits for CI until a run of the repository's proof
/// workflow ends for it: the host knows that workflow from the runs that came from it, so for
/// a repository's first proof the review keeps waiting.
fn a_proof_workflow_that_ends_without_a_run_cancels_the_review() {
    review_proven();
    let first = ".github/workflows/proves-first.yml";
    let branch = "review/no-run";
    // The repository's first proof of this workflow: no run came from it yet.
    let unknown = commit("a151");
    webhook(
        "pull_request",
        &pull_request("opened", 151, branch, &unknown),
    );
    send_run(&workflow_run_of(
        first,
        "completed",
        1151,
        1,
        branch,
        &unknown,
    ));
    let review = published(151);
    assert_eq!(review.get("state"), Some(&json!("ci")), "{review:#}");

    // A run of it reaches the host: it is one of the repository's proof workflows.
    let proven = commit("b151");
    webhook(
        "pull_request",
        &pull_request("synchronize", 151, branch, &proven),
    );
    let job = Job::pull("owner/review", 151, branch)
        .at(&proven, 2151)
        .from(first);
    let run = job.open(&["tests"]);
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    send_run(&workflow_run_of(
        first,
        "completed",
        2151,
        1,
        branch,
        &proven,
    ));
    let review = published(151);
    assert_eq!(review.get("state"), Some(&json!("approved")), "{review:#}");

    // The next head's proof never reaches the host, and its workflow run ends.
    let lost = commit("c151");
    webhook(
        "pull_request",
        &pull_request("synchronize", 151, branch, &lost),
    );
    let review = published(151);
    assert_eq!(review.get("state"), Some(&json!("ci")), "{review:#}");
    send_run(&workflow_run_of(first, "requested", 3151, 1, branch, &lost));
    assert_eq!(
        published(151).get("state"),
        Some(&json!("ci")),
        "a requested attempt keeps it waiting"
    );
    send_run(&workflow_run_of(first, "completed", 3151, 1, branch, &lost));
    let review = published(151);
    assert_eq!(review.get("state"), Some(&json!("cancelled")), "{review:#}");
    assert_eq!(
        title_of(&review),
        Some(&json!(format!(
            "The proof workflow of {} ended without reaching the host: re-run it",
            lost.get(..7).unwrap_or_default()
        ))),
        "{review:#}"
    );
    assert_eq!(
        check_run(&lost).state(),
        "cancelled",
        "the required check completes"
    );
}

/// The gate of a split proof whose plan needed no leg opens a run of its own with no checks:
/// it proves the head.
fn a_gate_with_nothing_to_run_proves_the_head() {
    let head = commit("a156");
    let branch = "review/nothing";
    webhook("pull_request", &pull_request("opened", 156, branch, &head));
    let gate = Job::pull("owner/review", 156, branch).at(&head, 1156);
    let run = gate.open(&[]);
    let answer = gate.done(&run.id, &[], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    send_run(&workflow_run("completed", 1156, 1, branch, &head));
    let review = published(156);
    assert_eq!(review.get("state"), Some(&json!("approved")), "{review:#}");
    assert_eq!(
        check_run(&head).state(),
        "success",
        "the gate proves the head"
    );
}

/// What a proof does not show reaches its page in the proof model's words, live and in the
/// snapshot, from the gate of a split proof alone: a leg says nothing for the whole. The gate
/// sends no pictures, so that no test shows a claim is said only when it says none changed. A
/// proof written before proofs named a claim says only what it holds.
fn what_a_proof_does_not_show_reaches_its_page_once() {
    let head = commit("a165");
    let branch = "review/unshown";
    let page = "/owner/review/pull/165";
    webhook("pull_request", &pull_request("opened", 165, branch, &head));
    let linux = Job::pull("owner/review", 165, branch)
        .at(&head, 1165)
        .on("runner-linux")
        .leg("linux", &["linux"]);
    let window = json!({
        "id": "window", "run": "run window", "stage": "look", "outcome": "not_run", "seconds": 0.0,
        "not_run": "nothing here can record it",
    });
    let leg = linux.open(&["tests"]);
    let checks = [entry("tests", "passed"), window];
    let answer = linux.close_with(&leg.id, &checks, &[], &[], &json!({"leg": "linux"}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let shown = live(page, &[]).json();
    assert!(shown["runs"][0].get("unshown").is_none(), "{shown:#}");

    let gate = linux.gate(&["linux"]);
    let run = gate.open(&[]);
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
    browser.wait_for("window.seen.length === 1");
    let mut weak = entry("tests", "passed");
    weak["red"] = json!({"verdict": "not_red", "tests": ["saves"]});
    let answer = gate.close_with(
        &run.id,
        &[weak],
        &[],
        &[],
        &json!({"claim": "feature", "seen": false}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let said = json!([{
        "what": "no test shows the new behavior",
        "why": "the changed tests of `tests` pass on the base commit too: `saves`",
        "fix": "add a test that runs on the base commit and fails there",
    }]);
    // An open page hears it with the run's end, and one opened later reads the same.
    let done = "window.seen.map((m) => m.change ?? m).find((c) => c.kind === 'done')";
    browser.wait_for(&format!("!!{done}"));
    let event = browser.eval(done);
    assert_eq!(event["unshown"], said, "{event:#}");
    let shown = live(page, &[]).json();
    assert_eq!(shown["runs"][0]["id"], run.id.as_str(), "{shown:#}");
    assert_eq!(shown["runs"][0]["unshown"], said, "{shown:#}");
    assert!(shown["runs"][1].get("unshown").is_none(), "{shown:#}");

    // A picture that changed on a leg may show it, and an older Fearlezz's gate does not say
    // whether one did; what else is not shown is said all the same.
    for (n, more) in [
        json!({"claim": "feature", "seen": true}),
        json!({"claim": "feature"}),
        json!({"claim": "feature", "untested": ["src/more.rs"]}),
    ]
    .into_iter()
    .enumerate()
    {
        let branch = format!("review/unshown-{n}");
        let gate = Job::push("owner/review", &branch).gate(&["linux"]);
        let run = gate.open(&[]);
        let mut weak = entry("tests", "passed");
        if more.get("untested").is_none() {
            weak["red"] = json!({"verdict": "not_red", "tests": ["saves"]});
        }
        weak["gone"] = json!({"lost": ["loads"]});
        let answer = gate.close_with(&run.id, &[weak], &[], &[], &more);
        assert_eq!(answer.status, 200, "{}", answer.text());
        let shown = live(&format!("/owner/review/work/{branch}"), &[]).json();
        let said = shown["runs"][0]["unshown"].as_array().unwrap();
        assert_eq!(said.len(), 1, "{more}: {shown:#}");
        assert_eq!(
            said[0]["what"], "1 test of `tests` no longer runs",
            "{more}"
        );
    }

    // Without a claim, as an older Fearlezz writes its proof, the same tests say nothing of one.
    let old = Job::push("owner/review", "review/unshown-old");
    let run = old.open(&["tests"]);
    let mut weak = entry("tests", "passed");
    weak["red"] = json!({"verdict": "not_red", "tests": ["saves"]});
    let answer = old.done(&run.id, &[weak], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let shown = live("/owner/review/work/review/unshown-old", &[]).json();
    assert_eq!(shown["runs"][0]["state"], "done", "{shown:#}");
    assert!(shown["runs"][0].get("unshown").is_none(), "{shown:#}");
}

/// The gate's run, which the host keeps with every check of its proof once done, failing for a
/// leg that never opened leaves that leg named. Running every job again plans anew: when the
/// new attempt reuses every pass, only its gate runs, and its empty plan proves the head.
fn a_rerun_whose_gate_plans_nothing_proves_the_head() {
    let head = commit("a157");
    let branch = "review/rerun-reuses";
    webhook("pull_request", &pull_request("opened", 157, branch, &head));
    let linux = Job::pull("owner/review", 157, branch)
        .at(&head, 1157)
        .on("runner-linux")
        .leg("linux", &["linux", "macos"]);
    linux.picked_up("leg linux");
    linux.on("runner-macos").ended("leg macos");
    let run = linux.open(&["tests"]);
    let answer = linux.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let gate = linux.gate(&["linux", "macos"]);
    gate.picked_up("proof");
    let run = gate.open(&[]);
    let unproven = [entry("tests", "passed"), entry("ui", "failed")];
    let answer = gate.done(&run.id, &unproven, &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    send_run(&workflow_run("completed", 1157, 1, branch, &head));
    let review = published(157);
    assert_eq!(review.get("state"), Some(&json!("cancelled")), "{review:#}");
    assert_eq!(
        title_of(&review),
        Some(&json!(format!(
            "leg macos of {} never reached the host: re-run job \"leg macos\"",
            head.get(..7).unwrap_or_default()
        ))),
        "{review:#}"
    );

    let again = gate.again().gate(&[]);
    again.picked_up("proof");
    let run = again.open(&[]);
    let answer = again.done(
        &run.id,
        &[entry("tests", "passed"), entry("ui", "passed")],
        &[],
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    send_run(&workflow_run("completed", 1157, 2, branch, &head));
    let review = published(157);
    assert_eq!(review.get("state"), Some(&json!("approved")), "{review:#}");
}

/// A fork's workflow run of the same commit and branch name never moves the review: only the
/// repository's own runs prove its pull requests.
fn a_fork_workflow_run_never_moves_the_review() {
    let branch = "review/forked";
    let proven = commit("a158");
    webhook(
        "pull_request",
        &pull_request("opened", 158, branch, &proven),
    );
    let job = Job::pull("owner/review", 158, branch).at(&proven, 1158);
    let run = job.open(&["tests"]);
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let next = commit("b158");
    webhook(
        "pull_request",
        &pull_request("synchronize", 158, branch, &next),
    );
    let mut forked = workflow_run("completed", 2158, 1, branch, &next);
    forked["workflow_run"]["head_repository"] = json!({"full_name": "someone/review"});
    send_run(&forked);
    std::thread::sleep(Duration::from_secs(1));
    let review = published(158);
    assert_eq!(review.get("state"), Some(&json!("ci")), "{review:#}");
}

/// Another workflow of a head ending never ends its wait for the proof.
fn another_workflow_ending_leaves_the_review_waiting() {
    let branch = "review/other-workflow";
    let proven = commit("a152");
    webhook(
        "pull_request",
        &pull_request("opened", 152, branch, &proven),
    );
    let job = Job::pull("owner/review", 152, branch).at(&proven, 1152);
    let run = job.open(&["tests"]);
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    send_run(&workflow_run("completed", 1152, 1, branch, &proven));
    published(152);
    let head = commit("b152");
    webhook(
        "pull_request",
        &pull_request("synchronize", 152, branch, &head),
    );
    send_run(&workflow_run_of(
        ".github/workflows/lint.yml",
        "completed",
        2152,
        1,
        branch,
        &head,
    ));
    let review = published(152);
    assert_eq!(review.get("state"), Some(&json!("ci")), "{review:#}");
    assert_eq!(check_run(&head).state(), "queued", "still waiting for CI");
}

/// A pull request merged while CI still proves it (a release pull request) gets its check run
/// finished, but its comment is left as it was, also when a leg never reached the host.
fn a_closed_pull_request_keeps_its_check_run_but_not_its_comment() {
    let head = commit("a149");
    webhook(
        "pull_request",
        &pull_request("opened", 149, "review/merged", &head),
    );
    let job = Job::pull("owner/review", 149, "review/merged").at(&head, 1149);
    let run = job.open(&["tests"]);
    published(149);
    let comments = world().github.comments("owner/review", 149);
    assert_eq!(comments.len(), 1, "{comments:?}");
    let answer = webhook(
        "pull_request",
        &pull_request("closed", 149, "review/merged", &head),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());

    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let review = published(149);
    assert_eq!(review.get("state"), Some(&json!("approved")), "{review:#}");
    assert_eq!(
        check_run(&head).state(),
        "success",
        "a closed pull request's check run is finished"
    );
    let bodies = |c: &[github::Comment]| c.first().map(|c| c.bodies.clone());
    let after = world().github.comments("owner/review", 149);
    assert_eq!(
        bodies(&after),
        bodies(&comments),
        "a closed pull request's comment is not edited"
    );

    // A closed pull request whose leg never reached the host: cancelled, nothing run again.
    let head = commit("a155");
    let branch = "review/closed-missing";
    webhook("pull_request", &pull_request("opened", 155, branch, &head));
    let linux = Job::pull("owner/review", 155, branch)
        .at(&head, 1155)
        .on("runner-linux")
        .leg("linux", &["linux", "macos"]);
    let run = linux.open(&["tests"]);
    published(155);
    let comments = world().github.comments("owner/review", 155);
    webhook("pull_request", &pull_request("closed", 155, branch, &head));
    let answer = linux.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    send_run(&workflow_run("completed", 1155, 1, branch, &head));
    let review = published(155);
    assert_eq!(review.get("state"), Some(&json!("cancelled")), "{review:#}");
    assert_eq!(
        check_run(&head).state(),
        "cancelled",
        "the check run still completes"
    );
    let after = world().github.comments("owner/review", 155);
    assert_eq!(
        bodies(&after),
        bodies(&comments),
        "its comment is not edited"
    );
    assert_eq!(
        world().github.reruns("owner/review", 1155),
        [],
        "a closed pull request runs nothing again"
    );
}

/// The content keys of a review's pictures, in its order.
fn keys(review: &Value) -> Vec<String> {
    let pictures = review["pictures"].as_array().unwrap();
    pictures
        .iter()
        .map(|p| p["key"].as_str().unwrap().to_owned())
        .collect()
}

fn every_leg_is_reviewed_and_a_new_attempt_replaces_them() {
    let linux = Job::pull("owner/review", 134, "review/legs")
        .at(&commit("a134"), 1134)
        .on("runner-linux");
    let macos = linux.on("runner-macos");
    linux.picked_up("proof (linux)");
    macos.picked_up("proof (macos-latest)");
    let (linux_look, linux_files) = one_still(b"legs before", b"legs after on linux");
    let (macos_look, macos_files) = one_still(b"legs before", b"legs after on macos");
    let linux_run = proven(&linux, &linux_look, &linux_files, &json!({}));
    let macos_run = proven(&macos, &macos_look, &macos_files, &json!({}));
    let review = review_of(134);
    assert_eq!(keys(&review).len(), 2, "each leg's picture: {review:#}");
    assert_eq!(review["state"], "waits", "{review:#}");

    // A verdict on one leg's picture leaves the other's waiting.
    let writer = sign_in("writer-code", "/");
    let picture = looks_right("card/light.png");
    let answer = say(&linux_run, "verdicts", Some(&writer), &[], &picture);
    assert_eq!(answer.status, 201, "{}", answer.text());
    let review = review_of(134);
    assert_eq!(review["state"], "waits", "{review:#}");
    let answer = say(&macos_run, "verdicts", Some(&writer), &[], &picture);
    assert_eq!(answer.status, 201, "{}", answer.text());
    assert_eq!(review_of(134)["state"], "approved");
    let first = keys(&review_of(134));

    // The whole workflow runs again, on other runners: its legs replace both.
    let (linux_again, macos_again) = (
        linux.again().on("runner-linux-2"),
        macos.again().on("runner-macos-2"),
    );
    linux_again.picked_up("proof (linux)");
    macos_again.picked_up("proof (macos-latest)");
    let (linux_look, linux_files) = one_still(b"legs before", b"legs after on linux, again");
    let (macos_look, macos_files) = one_still(b"legs before", b"legs after on macos, again");
    proven(&linux_again, &linux_look, &linux_files, &json!({}));
    proven(&macos_again, &macos_look, &macos_files, &json!({}));
    let review = review_of(134);
    let again = keys(&review);
    assert_eq!(again.len(), 2, "each leg's picture: {review:#}");
    assert!(again.iter().all(|k| !first.contains(k)), "{review:#}");
    assert_eq!(review["state"], "waits", "{review:#}");
}

fn a_partial_rerun_replaces_only_the_legs_it_ran() {
    let head = commit("a135");
    let linux = Job::pull("owner/review", 135, "review/rerun")
        .at(&head, 1135)
        .on("runner-linux");
    let macos = linux.on("runner-macos");
    let github = &world().github;
    linux.picked_up("proof (linux)");
    macos.picked_up("proof (macos-latest)");
    let (linux_look, linux_files) = one_still(b"rerun before", b"rerun after on linux");
    let (macos_look, macos_files) = one_still(b"rerun before", b"rerun after on macos");
    let linux_run = proven(&linux, &linux_look, &linux_files, &weakened());
    let linux_key = keys(&review_of(135)).remove(0);
    proven(&macos, &macos_look, &macos_files, &weakened());
    // Each leg's job fails once its run said done: the proof weakens what it requires.
    github.job_ended(
        "owner/review",
        1135,
        11351,
        "proof (linux)",
        "runner-linux",
        "failure",
    );
    github.job_ended(
        "owner/review",
        1135,
        11352,
        "proof (macos-latest)",
        "runner-macos",
        "failure",
    );
    let first = keys(&review_of(135));
    assert_eq!(first.len(), 2, "{first:?}");
    let macos_key = first.iter().find(|k| **k != linux_key).unwrap().clone();

    // The accept runs only the linux leg again, in a new attempt on another runner.
    let admin = sign_in("admin-code", "/");
    let answer = say(&linux_run, "accept", Some(&admin), &[], &shown(&head));
    assert_eq!(answer.status, 201, "{}", answer.text());
    let accept = answer.json()["accept"].clone();
    assert_eq!(github.reruns("owner/review", 1135).len(), 1);
    let rerun = linux.again().on("runner-linux-2");
    rerun.picked_up("proof (linux)");
    let (look, files) = one_still(b"rerun before", b"rerun after on linux, again");
    proven(&rerun, &look, &files, &weakened_and_accepted(&accept));
    let review = review_of(135);
    let after = keys(&review);
    assert_eq!(
        after.len(),
        2,
        "the macos leg keeps its picture: {review:#}"
    );
    assert!(
        after.contains(&macos_key),
        "the macos leg's picture: {review:#}"
    );
    assert!(
        !after.contains(&linux_key),
        "the linux leg's old picture: {review:#}"
    );
    assert_eq!(review["state"], "waits", "{review:#}");
}

fn a_run_whose_leg_is_not_known_keeps_its_pictures() {
    let linux = Job::pull("owner/review", 136, "review/unknown")
        .at(&commit("a136"), 1136)
        .on("runner-linux");
    // No webhook named the first run's job: which leg it is stays unknown.
    let (look, files) = one_still(b"unknown before", b"unknown after");
    proven(&linux, &look, &files, &json!({}));
    let first = keys(&review_of(136));
    let again = linux.again().on("runner-linux-2");
    again.picked_up("proof (linux)");
    let (look, files) = one_still(b"unknown before", b"unknown after, again");
    proven(&again, &look, &files, &json!({}));
    let review = review_of(136);
    let after = keys(&review);
    assert_eq!(after.len(), 2, "{review:#}");
    assert!(after.contains(&first[0]), "{review:#}");

    // Once the webhook names it, the newer run of its leg replaces it.
    linux.picked_up("proof (linux)");
    let review = review_of(136);
    assert_eq!(keys(&review).len(), 1, "{review:#}");
    assert!(!keys(&review).contains(&first[0]), "{review:#}");
}

fn a_cancelled_rerun_of_a_leg_keeps_its_older_run_in_review() {
    let head = commit("a138");
    let linux = Job::pull("owner/review", 138, "review/cancelled-rerun")
        .at(&head, 1138)
        .on("runner-linux");
    let macos = linux.on("runner-macos");
    linux.picked_up("proof (linux)");
    macos.picked_up("proof (macos-latest)");
    let (look, files) = one_still(b"rerun before", b"rerun after on linux");
    proven(&linux, &look, &files, &json!({}));
    let (mut same, files) = one_still(b"rerun same", b"rerun same");
    same["items"][0]["change"] = json!("same");
    proven(&macos, &same, &files, &json!({}));
    let first = keys(&review_of(138));
    assert_eq!(first.len(), 1, "the linux leg's picture");

    // The linux leg runs again and its job is cancelled before it says done.
    let again = linux.again().on("runner-linux-2");
    again.picked_up("proof (linux)");
    let run = again.open(&["screens"]);
    assert_eq!(review_of(138)["state"], "running");
    again.ended("proof (linux)");
    let snapshot = live("/owner/review/pull/138", &[]).json();
    let state = snapshot["runs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == run.id.as_str())
        .unwrap()["state"]
        .clone();
    assert_eq!(state, "cancelled", "{snapshot:#}");
    let review = snapshot["review"].clone();
    assert_eq!(
        keys(&review),
        first,
        "the older run's picture stays: {review:#}"
    );
    assert_eq!(review["state"], "waits", "{review:#}");
    published(138);
    assert_eq!(check_run(&head).state(), "action_required");
}

fn a_job_its_workflow_names_is_matched_and_its_rerun_replaces_it() {
    // The workflow names the job `Proof` with `name:`; its GITHUB_JOB is `proof`.
    let job = Job::pull("owner/review", 137, "review/named")
        .at(&commit("a137"), 1137)
        .on("runner-named");
    job.picked_up("Proof");
    let (mut look, files) = one_still(b"named", b"named");
    look["items"][0]["change"] = json!("same");
    proven(&job, &look, &files, &weakened());
    assert_eq!(review_of(137)["state"], "failed");

    // Run again on GitHub, the job proves without the weakening: it replaces the failed run.
    let again = job.again().on("runner-named-2");
    again.picked_up("Proof");
    proven(&again, &look, &files, &json!({}));
    let review = review_of(137);
    assert_eq!(review["state"], "approved", "{review:#}");
}

fn writes_at_once_reach_a_live_page_in_the_order_of_their_numbers() {
    let job = Job::pull("owner/review", 117, "review/order").at(&commit("a117"), 1117);
    let checks: Vec<String> = (0..16).map(|i| format!("check-{i}")).collect();
    let planned: Vec<&str> = checks.iter().map(String::as_str).collect();
    let run = job.open(&planned);
    let mut browser = browser::Browser::start();
    browser.open(&format!("{}/owner/review/pull/117", world().worker.url));
    browser.wait_for(
        "location.pathname === '/owner/review/pull/117' && document.readyState === 'complete'",
    );
    // A live connection of its own, keeping every message's number as it arrives.
    browser.eval(
        "new Promise((done) => { window.seen = []; \
         const socket = new WebSocket(`ws://${location.host}/live/owner/review/pull/117`); \
         socket.onmessage = (m) => window.seen.push(JSON.parse(m.data).seq); \
         socket.onopen = () => done(true); })",
    );
    browser.wait_for("window.seen.length === 1");
    // Every check ends at once, each with a look, which the host reads its pictures for
    // before it tells pages.
    let (look, files) = one_still(b"order before", b"order after");
    let listed: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    std::thread::scope(|scope| {
        for check in &planned {
            let (job, run, listed) = (&job, &run.id, &listed);
            let mut look = look.clone();
            look["check"] = json!(check);
            scope.spawn(move || {
                let answer = job.finished_with_look(run, &entry(check, "passed"), listed, &look);
                assert_eq!(answer.status, 200, "{}", answer.text());
            });
        }
    });
    browser.wait_for("window.seen.length === 17");
    let seen: Vec<u64> = serde_json::from_value(browser.eval("window.seen")).unwrap();
    let first = seen[0];
    assert_eq!(
        seen,
        (first..=first + 16).collect::<Vec<_>>(),
        "the snapshot, then each event once, one more than the one before"
    );
}

/// The conclusion, or the status while it runs, of the check run of a review in `state`.
fn conclusion(state: &Value) -> &'static str {
    match state.as_str().unwrap() {
        "ci" => "queued",
        "running" => "in_progress",
        "failed" | "needs_change" | "conflict" => "failure",
        "cancelled" => "cancelled",
        "waits" => "action_required",
        "approved" => "success",
        other => panic!("no review state {other}"),
    }
}

fn github_hanging_or_failing_never_fails_a_write_nor_drops_a_page() {
    let github = &world().github;
    let head = commit("a139");
    let job = Job::pull("owner/stalled", 139, "stalled/work").at(&head, 1139);
    let mut browser = browser::Browser::start();
    // A page of the host's origin, which opens the work's live connection once a run made it.
    browser.open(&format!("{}/", world().worker.url));
    browser.wait_for("document.readyState === 'complete'");
    // A write that waited for GitHub would answer only once the host gave up on a hanging
    // write it made after the call came: no such write may end between the call and its answer.
    // How long the call took says nothing, as a busy machine makes any call slow. A failing
    // GitHub answers at once, so only a hanging one could hold a call.
    let unwaited = |what: &str, sent: Instant, stall: github::Stall| {
        let answered = Instant::now();
        let waited: Vec<_> = github
            .given_up("owner/stalled")
            .into_iter()
            .filter(|(came, gone)| *came >= sent && *gone <= answered)
            .collect();
        assert!(
            waited.is_empty(),
            "{what} answered only after the host gave up on GitHub ({stall:?}): {waited:?}"
        );
    };
    for stall in [github::Stall::Hang, github::Stall::Fail] {
        github.stall("owner/stalled", Some(stall));
        let quick = |what: &str, answer: Answer, sent: Instant| {
            assert_eq!(answer.status, 200, "{what}: {}", answer.text());
            unwaited(what, sent, stall);
        };
        let sent = Instant::now();
        let answer = job.open_answer(&job.opening(&["tests"]));
        assert_eq!(answer.status, 201, "{}", answer.text());
        unwaited("open", sent, stall);
        let run = answer.json()["run"].as_str().unwrap().to_owned();
        browser.eval(
            "new Promise((done) => { window.seen = []; window.socket = new WebSocket(\
             `ws://${location.host}/live/owner/stalled/pull/139`); \
             window.socket.onmessage = (m) => window.seen.push(JSON.parse(m.data)); \
             window.socket.onopen = () => done(true); })",
        );
        browser.wait_for("window.seen.length === 1");
        let sent = Instant::now();
        quick("started", job.started(&run, "tests"), sent);
        let sent = Instant::now();
        quick(
            "done",
            job.done(&run, &[entry("tests", "passed")], &[]),
            sent,
        );
        browser.wait_for("window.seen.some((m) => m.kind === 'event' && m.change.kind === 'done')");
        assert_eq!(
            browser.eval("window.socket.readyState"),
            json!(1),
            "the page stays open ({stall:?})"
        );
        browser.eval("window.socket.close()");
        if matches!(stall, github::Stall::Hang) {
            // The host gives up on a hanging write, which the fake sees: what the check above
            // looks for does happen.
            eventually_within(Duration::from_secs(60), || {
                let given_up = github.given_up("owner/stalled");
                (!given_up.is_empty()).then_some(()).ok_or(format!(
                    "no hanging write given up of {}",
                    github.stalled("owner/stalled")
                ))
            });
        }
    }

    // A publish GitHub failed stays owed: the host asks again while it keeps failing. Three
    // more failed writes than at the last write: the publish that write asked for, one the
    // hanging round may still have been making, and at least one more.
    let failed = github.stalled("owner/stalled");
    eventually_within(Duration::from_secs(60), || {
        let now = github.stalled("owner/stalled");
        (now >= failed + 3)
            .then_some(())
            .ok_or(format!("{now} failed writes, {failed} at the last write"))
    });
    // Once GitHub writes again, the review it was owed reaches it with no other write: the
    // check run, and the comment the run's first word asked for.
    github.stall("owner/stalled", None);
    eventually_within(Duration::from_secs(60), || {
        let runs = github.check_runs("owner/stalled", &head);
        let state = runs.last().map(github::CheckRun::state);
        (state.as_deref() == Some("success"))
            .then_some(())
            .ok_or(format!("{runs:?}"))
    });
    eventually(|| {
        let comments = github.comments("owner/stalled", 139);
        (comments.len() == 1)
            .then_some(())
            .ok_or(format!("{comments:?}"))
    });
}

/// What `what` gives once it gives it, asked again for up to 20 seconds: GitHub hears of a
/// review just after the write that moved it.
fn eventually<T>(what: impl Fn() -> Result<T, String>) -> T {
    eventually_within(Duration::from_secs(20), what)
}

/// What `what` gives once it gives it, asked again for up to `wait`.
fn eventually_within<T>(wait: Duration, what: impl Fn() -> Result<T, String>) -> T {
    let until = Instant::now() + wait;
    loop {
        match what() {
            Ok(value) => return value,
            Err(why) if Instant::now() > until => panic!("never came: {why}"),
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn runs_opening_at_once_write_one_comment_and_one_check_run() {
    let head = commit("a118");
    let job = Job::pull("owner/review", 118, "review/together").at(&head, 1118);
    let legs: Vec<Job> = (0..4).map(|i| job.on(&format!("runner-{i}"))).collect();
    std::thread::scope(|scope| {
        for leg in &legs {
            scope.spawn(move || leg.open(&["tests"]));
        }
    });
    published(118);
    assert_eq!(
        world().github.comments("owner/review", 118).len(),
        1,
        "one comment on the pull request"
    );
    let runs = world().github.check_runs("owner/review", &head);
    assert_eq!(runs.len(), 1, "one check run of the head: {runs:?}");
    assert_eq!(runs[0].state(), "in_progress");
}

fn a_verdict_and_done_at_once_leave_the_newest_review_on_github() {
    for number in [119, 129, 133] {
        let head = commit(&format!("a{number}"));
        let job = Job::pull("owner/review", number, &format!("review/race-{number}"))
            .at(&head, 1000 + number);
        let run = job.open(&["screens"]);
        let before = format!("race {number} before");
        let after = format!("race {number} after");
        let (look, files) = one_still(before.as_bytes(), after.as_bytes());
        let listed: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
        job.finished_with_look(&run.id, &entry("screens", "passed"), &listed, &look);
        for (_, bytes) in &listed {
            job.send(bytes);
        }
        let writer = sign_in("writer-code", "/");
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let answer = say(
                    &run.id,
                    "verdicts",
                    Some(&writer),
                    &[],
                    &looks_right("card/light.png"),
                );
                assert_eq!(answer.status, 201, "{}", answer.text());
            });
            scope.spawn(|| {
                let looks = std::slice::from_ref(&look);
                let answer = job.close_with(
                    &run.id,
                    &[entry("screens", "passed")],
                    looks,
                    &listed,
                    &json!({}),
                );
                assert_eq!(answer.status, 200, "{}", answer.text());
            });
        });
        let review = published(number);
        assert_eq!(review["state"], "approved", "{review:#}");
        let check = check_run(&head);
        assert_eq!(
            check.state(),
            conclusion(&review["state"]),
            "{:?}",
            check.writes
        );
    }
}

fn a_queued_job_shows_as_waiting_for_a_runner() {
    // The work and its job are known from an earlier run.
    let job = Job::pull("owner/review", 111, "review/queued").at(&commit("a111"), 1111);
    let run = job.open(&["tests"]);
    job.done(&run.id, &[entry("tests", "passed")], &[]);
    let head = commit("b111");
    let page = "/owner/review/pull/111";
    // GitHub starts the workflow run before it queues its jobs.
    send_run(&workflow_run("queued", 2111, 1, "review/queued", &head));
    webhook(
        "workflow_job",
        &workflow_job("queued", 2111, "proof", None, "review/queued", &head),
    );
    // A job that never ran Fearlezz is not shown.
    webhook(
        "workflow_job",
        &workflow_job("queued", 2111, "lint", None, "review/queued", &head),
    );
    let snapshot = live(page, &[]).json();
    let waiting = snapshot["waiting"].as_array().cloned().unwrap_or_default();
    assert_eq!(waiting.len(), 1, "{snapshot:#}");
    assert_eq!(waiting[0]["name"], "proof", "{snapshot:#}");
    assert_eq!(waiting[0]["head"], head.as_str(), "{snapshot:#}");
    let mut browser = browser::Browser::start();
    browser.open(&format!("{}{page}", world().worker.url));
    browser.wait_for(r#"!!document.querySelector('[data-waiting="proof"]')"#);
    // Once a runner takes it, it no longer waits.
    webhook(
        "workflow_job",
        &workflow_job(
            "in_progress",
            2111,
            "proof",
            Some(RUNNER),
            "review/queued",
            &head,
        ),
    );
    browser.wait_for(r#"!document.querySelector('[data-waiting="proof"]')"#);
    let snapshot = live(page, &[]).json();
    assert!(
        snapshot
            .get("waiting")
            .is_none_or(|w| w.as_array().unwrap().is_empty()),
        "{snapshot:#}"
    );
}

/// A pull request of `owner/review` whose run shows the pictures of `shots`, done with `extra`
/// over its proof.
fn review_with_pictures(number: u64, branch: &str, extra: &Value) -> (Job, String) {
    let job = Job::pull("owner/review", number, branch).at(&commit(&format!("a{number}")), number);
    let run = job.open(&["screens"]);
    run_with_pictures(&job, &run.id);
    let shots = shots();
    let files: Vec<(&str, &[u8])> = shots
        .files
        .iter()
        .map(|(p, b)| (p.as_str(), b.as_slice()))
        .collect();
    let answer = job.close_with(
        &run.id,
        &[entry("screens", "passed")],
        std::slice::from_ref(&shots.look),
        &files,
        extra,
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    (job, run.id)
}

/// Whether the picture on the stage shows the verdict `state`.
fn verdict_shows(state: &str) -> String {
    format!(r#"document.querySelector('[data-said]')?.dataset.said === "{state}""#)
}

fn a_verdict_given_in_one_tab_shows_in_another() {
    review_with_pictures(112, "review/tabs", &json!({}));
    let url = format!("{}/owner/review/pull/112#review", world().worker.url);
    let mut browser = browser::Browser::start();
    browser.sign_in(&world().worker.url, &sign_in("writer-code", "/"));
    let first = browser.open(&url);
    browser.wait_for(&verdict_shows("none"));
    let second = browser.open(&url);
    browser.wait_for(&verdict_shows("none"));
    browser.eval("window.stayed = true");
    // The headline says what waits for this person, once the host says who they are.
    browser.wait_for(
        "document.querySelector('[data-standing]').textContent.includes('Waits for you')",
    );

    browser.on(&first);
    // Each tab learns who is looking on its own, so the button shows here in its own time.
    browser.wait_for(r#"!!document.querySelector('button[data-say="looks_right"]')"#);
    browser.wait_for_picture();
    browser.eval(r#"document.querySelector('button[data-say="looks_right"]').click()"#);
    // The stage here moves on to the next picture that waits, so the tile carries the verdict.
    browser.wait_for(r#"document.querySelector('[data-picture="screens/card/light.png"]').dataset.verdict === "looks_right""#);
    browser.on(&second);
    browser.wait_for(&verdict_shows("looks_right"));
    assert_eq!(
        browser.eval("document.querySelector('[data-said]').textContent.includes('writer')"),
        json!(true)
    );
    browser.wait_for(r#"document.querySelector('[data-picture="screens/card/light.png"]').dataset.verdict === "looks_right""#);
    assert_eq!(
        browser.eval("window.stayed === true"),
        json!(true),
        "no reload"
    );
}

fn the_page_says_what_each_person_can_do() {
    review_with_pictures(113, "review/roles", &weakened());
    let url = format!("{}/owner/review/pull/113#review", world().worker.url);
    let app = world().worker.url.clone();
    // Signed out: a way to sign in.
    let mut browser = browser::Browser::start();
    browser.open(&url);
    browser.wait_for(&verdict_shows("none"));
    browser.wait_for(r#"!!document.querySelector('[data-said] a[data-sign-in]')"#);
    assert_eq!(
        browser.eval("!!document.querySelector('button[data-say]')"),
        json!(false)
    );
    // A reader: why there is nothing to press.
    let mut reader = browser::Browser::start();
    reader.sign_in(&app, &sign_in("reader-code", "/"));
    reader.open(&url);
    reader.wait_for(r#"!!document.querySelector('[data-said] [data-cannot]')"#);
    assert_eq!(
        reader.eval("document.querySelector('[data-said] [data-cannot]').textContent.includes('write access')"),
        json!(true)
    );
    reader.wait_for("!!document.querySelector('[data-now] [data-cannot]')");
    // A writer gives verdicts but cannot accept.
    let mut writer = browser::Browser::start();
    writer.sign_in(&app, &sign_in("writer-code", "/"));
    writer.open(&url);
    writer.wait_for(r#"!!document.querySelector('button[data-say="looks_right"]')"#);
    writer.wait_for("!!document.querySelector('[data-now] [data-cannot]')");
    assert_eq!(
        writer.eval("!!document.querySelector('button[data-accept]')"),
        json!(false)
    );
    // An admin accepts beside what it weakens.
    let mut admin = browser::Browser::start();
    admin.sign_in(&app, &sign_in("admin-code", "/"));
    admin.open(&url);
    admin.wait_for("!!document.querySelector('[data-now] button[data-accept]')");
    assert_eq!(
        admin.eval("document.querySelector('[data-weakenings]').textContent.includes('runs another command')"),
        json!(true)
    );
    // What changed shows on request: the check on the base and on the head, the words that
    // differ marked.
    assert_eq!(
        admin.eval("!!document.querySelector('[data-diff]')"),
        json!(false)
    );
    admin.eval("document.querySelector('button[data-show-change]').click()");
    admin.wait_for("!!document.querySelector('[data-diff]')");
    assert_eq!(
        admin.eval("[...document.querySelectorAll('[data-diff] [data-line=now] mark')].some((m) => m.textContent.includes('--lib'))"),
        json!(true)
    );
    assert_eq!(
        admin.eval("[...document.querySelectorAll('[data-diff] [data-line]')].map((l) => l.dataset.line).join(' ')"),
        json!("same was now")
    );
    // The button only asks: nothing is accepted before Accept in the question.
    admin.eval("document.querySelector('button[data-accept]').click()");
    admin.wait_for("!!document.querySelector('[data-accept-yes]')");
    admin.eval("document.querySelector('[data-accept-yes]').click()");
    admin.wait_for(r#"document.querySelector('[data-weakenings]').dataset.accepted === "true""#);
    reader.wait_for(r#"document.querySelector('[data-weakenings]').dataset.accepted === "true""#);
}

/// A part of the config with a line far wider than the page, as a weakening shows it.
fn long_weakenings() -> Value {
    let globs: Vec<String> = (0..24)
        .map(|i| format!("\"crates/part{i}/**/*.rs\""))
        .collect();
    let inputs = format!("inputs = [{}]", globs.join(", "));
    json!([{
        "check": "tests",
        "hows": ["it no longer runs on macos"],
        "was": format!("[check.tests]\n{inputs}\non = [\"linux\", \"macos\"]\nrun = \"cargo test\"\n"),
        "now": format!("[check.tests]\n{inputs}\nrun = \"cargo test\"\n"),
    }])
}

/// Whether the code box `code` keeps inside the card `card` and the page never scrolls
/// sideways, beside the runs column when the page is wide enough to show it there.
fn fits(code: &str, card: &str) -> String {
    format!(
        "(() => {{
            const code = document.querySelector('{code}').getBoundingClientRect();
            const card = document.querySelector('{card}').getBoundingClientRect();
            const runs = document.querySelector('aside.wk-side').getBoundingClientRect();
            const page = document.documentElement;
            const beside = runs.top < card.bottom && runs.left > card.left;
            return JSON.stringify({{
                inCard: code.right <= card.right + 0.5,
                pageScrolls: page.scrollWidth > page.clientWidth,
                underRuns: beside && card.right > runs.left,
            }});
        }})()"
    )
}

fn fitted() -> Value {
    json!(r#"{"inCard":true,"pageScrolls":false,"underRuns":false}"#)
}

/// Pull request `number`'s page, its weakening of `long_weakenings()` opened to show the change.
fn long_weakening_page(number: u64) -> browser::Browser {
    let branch = format!("review/long-{number}");
    review_with_pictures(number, &branch, &json!({ "weakened": long_weakenings() }));
    let mut browser = browser::Browser::start();
    browser.open(&format!(
        "{}/owner/review/pull/{number}",
        world().worker.url
    ));
    browser.wait_for("!!document.querySelector('button[data-show-change]')");
    browser.eval("document.querySelector('button[data-show-change]').click()");
    browser.wait_for("!!document.querySelector('[data-weakenings] [data-diff]')");
    browser
}

fn a_long_line_scrolls_inside_its_box() {
    // A weakening's part of the config, shown on request.
    let mut browser = long_weakening_page(192);
    for (width, height, mobile) in [(1280, 900, false), (390, 844, true)] {
        browser.view(width, height, mobile, false);
        assert_eq!(
            browser.eval(&fits("[data-weakenings] [data-diff]", "[data-weakenings]")),
            fitted(),
            "the weakening at {width} wide"
        );
    }
    drop(browser);
    // A text of a look, in the same box. Its column already keeps its width, so this guards
    // against a wrapper of the box that widens it; only the weakening above went red before.
    let job = Job::push("owner/repo", "feat/long-text");
    let run = job.open(&["render"]);
    let line = format!("args: [{}]\n", vec!["\"--flag\""; 60].join(", "));
    let before = format!("kind: ConfigMap\n{line}color: red\n").into_bytes();
    let after = format!("kind: ConfigMap\n{line}color: blue\n").into_bytes();
    let files = [
        ("looks/render/media/before-long.yaml.txt", before.as_slice()),
        ("looks/render/media/after-long.yaml.txt", after.as_slice()),
    ];
    let look = look_of(
        "render",
        &[json!({
            "name": "long", "kind": "text", "change": "changed",
            "summary": "1 line added, 1 removed",
            "before": files[0].0, "after": files[1].0, "comparison": null,
        })],
    );
    let answer = job.finished_with_look(&run.id, &entry("render", "passed"), &files, &look);
    assert_eq!(answer.status, 200, "{}", answer.text());
    for (_, bytes) in &files {
        job.send(bytes);
    }
    let mut browser = browser::Browser::start();
    browser.open(&format!(
        "{}/owner/repo/work/feat/long-text#review",
        world().worker.url
    ));
    browser.wait_for("!!document.querySelector('[data-stage] [data-diff]')");
    // The review fills the window, so the text keeps within the stage and nothing scrolls sideways.
    let kept = "(() => {
        const code = document.querySelector('[data-stage] [data-diff]').getBoundingClientRect();
        const stage = document.querySelector('[data-stage]').getBoundingClientRect();
        const page = document.documentElement;
        return code.right <= stage.right + 0.5 && page.scrollWidth <= page.clientWidth;
    })()";
    for (width, height, mobile) in [(1280, 900, false), (390, 844, true)] {
        browser.view(width, height, mobile, false);
        assert_eq!(browser.eval(kept), json!(true), "the text at {width} wide");
    }
}

/// Not a test of behaviour: pictures of a work page whose weakening has a line far wider than
/// the page, wide and at phone width, written to `ee/target/tmp` for a person to look at.
/// `cargo test --manifest-path ee/Cargo.toml --test host -- --ignored long_line_pictures`.
fn long_line_pictures() {
    let mut browser = long_weakening_page(193);
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    for (view, (width, height, mobile)) in
        [("wide", (1280, 900, false)), ("phone", (390, 844, true))]
    {
        browser.view(width, height, mobile, false);
        // Motion settles before the picture.
        std::thread::sleep(Duration::from_millis(900));
        let path = dir.join(format!("page-long-line-{view}.png"));
        let written = std::fs::write(&path, browser.screenshot());
        assert!(written.is_ok(), "{}: {written:?}", path.display());
        eprintln!("{}", path.display());
    }
}

/// Not a test of behaviour: pictures of the page with a changed still, a new still and a
/// changed film, light and dark and at phone width, written to `ee/target/tmp` for a person
/// to look at. `cargo test --manifest-path ee/Cargo.toml --test host -- --ignored pictures`.
fn pictures() {
    let mut browser = page_with_pictures("feat/shots");
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let shoot = |browser: &mut browser::Browser, name: &str| {
        // Motion settles before the picture.
        std::thread::sleep(Duration::from_millis(900));
        let path = dir.join(format!("page-{name}.png"));
        std::fs::write(&path, browser.screenshot()).unwrap();
        eprintln!("{}", path.display());
    };
    for (view, (width, height, mobile)) in
        [("wide", (1280, 900, false)), ("phone", (390, 844, true))]
    {
        for dark in [false, true] {
            browser.view(width, height, mobile, dark);
            let scheme = if dark { "dark" } else { "light" };
            browser.eval(
                r#"document.querySelector('[data-picture="screens/card/light.png"]').click()"#,
            );
            browser.wait_for(&loaded("img", "after"));
            shoot(&mut browser, &format!("{view}-{scheme}-still"));
            browser.eval(
                r#"document.querySelector('[data-picture="screens/settings/light.png"]').click()"#,
            );
            browser.wait_for(&loaded("img", "after"));
            shoot(&mut browser, &format!("{view}-{scheme}-new"));
            browser.eval(
                r#"document.querySelector('[data-picture="screens/checkout.webm"]').click()"#,
            );
            browser.wait_for(&loaded("video", "after"));
            browser.eval(r#"document.querySelector('[data-seek]').click()"#);
            shoot(&mut browser, &format!("{view}-{scheme}-film"));
        }
    }
    browser.view(1280, 900, false, false);
    for mode in ["slider", "onion", "diff"] {
        browser
            .eval(r#"document.querySelector('[data-picture="screens/card/light.png"]').click()"#);
        browser.eval(&format!(
            r#"document.querySelector('button[data-mode="{mode}"]').click()"#
        ));
        browser.wait_for(&loaded("img", "after"));
        shoot(&mut browser, &format!("wide-light-{mode}"));
    }

    // Review: what waits for an admin, before and after their verdict, then a reader's view.
    review_with_pictures(190, "review/shots", &weakened());
    let url = format!("{}/owner/review/pull/190#review", world().worker.url);
    let mut admin = browser::Browser::start();
    admin.sign_in(&world().worker.url, &sign_in("admin-code", "/"));
    admin.open(&url);
    for dark in [false, true] {
        admin.view(1280, 900, false, dark);
        admin.wait_for(&verdict_shows("none"));
        admin.wait_for(&loaded("img", "after"));
        let scheme = if dark { "dark" } else { "light" };
        shoot(&mut admin, &format!("review-{scheme}-waits"));
    }
    // What the change weakens, opened to show the change.
    admin.eval("document.querySelector('button[data-show-change]').click()");
    admin.wait_for("!!document.querySelector('[data-diff]')");
    for dark in [false, true] {
        admin.view(1280, 900, false, dark);
        let scheme = if dark { "dark" } else { "light" };
        admin.eval("window.scrollTo(0, 0)");
        shoot(&mut admin, &format!("review-{scheme}-weakening"));
    }
    admin.eval("document.querySelector('button[data-show-change]').click()");
    admin.wait_for_picture();
    admin.eval(r#"document.querySelector('button[data-say="looks_right"]').click()"#);
    admin.wait_for(&verdict_shows("looks_right"));
    for dark in [false, true] {
        admin.view(1280, 900, false, dark);
        let scheme = if dark { "dark" } else { "light" };
        shoot(&mut admin, &format!("review-{scheme}-looks-right"));
    }
    admin.view(390, 844, true, false);
    shoot(&mut admin, "review-phone-light");
    let mut reader = browser::Browser::start();
    reader.sign_in(&world().worker.url, &sign_in("reader-code", "/"));
    reader.open(&url);
    reader.view(1280, 900, false, false);
    reader.wait_for("!!document.querySelector('[data-now] [data-cannot]')");
    reader.wait_for(&loaded("img", "after"));
    shoot(&mut reader, "review-light-reader");

    notes::pictures(&shoot);
    local::pictures(&shoot);
    share::pictures(&shoot);
    repository::pictures(&shoot);
}

// Helpers.

/// A CI job of one repository: a pull request's run from its head branch, or a push of a
/// branch. It speaks protocol version 2 with the OIDC token Actions would give it.
#[derive(Clone)]
struct Job {
    repository: &'static str,
    branch: String,
    pull: Option<u64>,
    /// The commit it proves.
    head: String,
    /// The workflow run it is a job of, as its run page names it.
    workflow_run: u64,
    /// The workflow run's attempt, 1 until it is run again.
    attempt: u32,
    /// The runner that took it, which tells the legs of a matrix apart.
    runner: String,
    /// A developer's CLI token instead of CI's: the run is a local one.
    cli: Option<String>,
    /// The leg of a split proof it runs, and every leg of its plan.
    leg: Option<(String, Vec<String>)>,
    /// The event its token names instead of the one its pull request or push gives.
    event: Option<&'static str>,
    /// The commit its token names instead of the one it proves.
    sha: Option<String>,
    /// The workflow file its workflow run came from.
    workflow: &'static str,
    /// Its workflow run's number, by default its id.
    number: Option<u64>,
    /// Its token names no run number, as of a run from before the host kept it.
    unnumbered: bool,
    /// When it is the gate of a split proof, the plan of its attempt.
    gate: Option<Vec<String>>,
}

/// The runner a job runs on unless a test names another.
const RUNNER: &str = "GitHub Actions 1";

/// A run the host opened.
struct Opened {
    id: String,
    url: String,
}

impl Job {
    fn pull(repository: &'static str, number: u64, branch: &str) -> Job {
        Job {
            repository,
            branch: branch.to_owned(),
            pull: Some(number),
            head: HEAD.to_owned(),
            workflow_run: 1,
            attempt: 1,
            runner: RUNNER.to_owned(),
            cli: None,
            leg: None,
            event: None,
            sha: None,
            workflow: PROOF_WORKFLOW,
            number: None,
            unnumbered: false,
            gate: None,
        }
    }

    fn push(repository: &'static str, branch: &str) -> Job {
        Job {
            repository,
            branch: branch.to_owned(),
            pull: None,
            head: HEAD.to_owned(),
            workflow_run: 1,
            attempt: 1,
            runner: RUNNER.to_owned(),
            cli: None,
            leg: None,
            event: None,
            sha: None,
            workflow: PROOF_WORKFLOW,
            number: None,
            unnumbered: false,
            gate: None,
        }
    }

    /// A developer's local run of `branch`, sent with their CLI `token`: no pull request, and
    /// no job.
    fn local(repository: &'static str, branch: &str, token: &str) -> Job {
        Job {
            cli: Some(token.to_owned()),
            ..Job::push(repository, branch)
        }
    }

    /// The same job proving another commit, as a later push brings, in workflow run `run`.
    fn at(&self, head: &str, workflow_run: u64) -> Job {
        Job {
            head: head.to_owned(),
            workflow_run,
            ..self.clone()
        }
    }

    /// The same job in a workflow `event` started, which carries the same ref: a
    /// `pull_request_target` run on the default branch, say.
    fn by(&self, event: &'static str) -> Job {
        Job {
            event: Some(event),
            ..self.clone()
        }
    }

    /// The same job whose token names `sha` as the commit of its event, while it proves its own.
    fn naming(&self, sha: &str) -> Job {
        Job {
            sha: Some(sha.to_owned()),
            ..self.clone()
        }
    }

    /// The same job in a workflow run of the workflow file `path`.
    fn from(&self, path: &'static str) -> Job {
        Job {
            workflow: path,
            ..self.clone()
        }
    }

    /// The same job in the workflow's `number`th run.
    fn numbered(&self, number: u64) -> Job {
        Job {
            number: Some(number),
            ..self.clone()
        }
    }

    /// The same job in the next attempt of its workflow run, as running it again starts.
    fn again(&self) -> Job {
        Job {
            attempt: self.attempt + 1,
            ..self.clone()
        }
    }

    /// GitHub's `workflow_job` webhook saying the job's runner took it, under its display
    /// `name` (`proof (macos-latest)` for a matrix leg).
    fn picked_up(&self, name: &str) {
        self.job_event("in_progress", name);
    }

    /// GitHub's `workflow_job` webhook saying the job, under its display `name`, ended
    /// cancelled.
    fn ended(&self, name: &str) {
        self.job_event("completed", name);
    }

    fn job_event(&self, action: &str, name: &str) {
        let id = self.workflow_run * 1000
            + u64::from(self.attempt) * 100
            + self.runner.bytes().map(u64::from).sum::<u64>() % 100;
        let conclusion = if action == "completed" {
            json!("cancelled")
        } else {
            Value::Null
        };
        let payload = json!({
            "action": action,
            "workflow_job": {
                "id": id,
                "run_id": self.workflow_run,
                "run_attempt": self.attempt,
                "runner_name": self.runner,
                "name": name,
                "head_sha": self.head,
                "head_branch": self.branch,
                "status": action,
                "conclusion": conclusion,
                "html_url": format!("https://github.com/{}/actions/runs/{}/job/{id}", self.repository, self.workflow_run),
            },
            "repository": {"full_name": self.repository},
            "installation": {"id": 6},
        });
        let answer = webhook("workflow_job", &payload);
        assert_eq!(answer.status, 202, "{}", answer.text());
    }

    /// The job as leg `leg` of a proof Fearlezz split over the legs `planned`.
    fn leg(&self, leg: &str, planned: &[&str]) -> Job {
        Job {
            leg: Some((
                leg.to_owned(),
                planned.iter().map(|l| (*l).to_owned()).collect(),
            )),
            ..self.clone()
        }
    }

    /// The gate of the same workflow run, whose attempt planned the legs `planned`.
    fn gate(&self, planned: &[&str]) -> Job {
        Job {
            leg: None,
            gate: Some(planned.iter().map(|l| (*l).to_owned()).collect()),
            runner: "runner-gate".to_owned(),
            ..self.clone()
        }
    }

    /// Another leg of the same matrix job, which `runner` took.
    fn on(&self, runner: &str) -> Job {
        Job {
            runner: runner.to_owned(),
            ..self.clone()
        }
    }

    /// The claims Actions puts in the job's token.
    fn claims(&self) -> Value {
        let now = now();
        let (git_ref, head_ref, event) = match self.pull {
            Some(n) => (
                format!("refs/pull/{n}/merge"),
                self.branch.clone(),
                "pull_request",
            ),
            None => (format!("refs/heads/{}", self.branch), String::new(), "push"),
        };
        let event = self.event.unwrap_or(event);
        let mut claims = json!({
            "iss": ISSUER,
            "aud": AUDIENCE,
            "sub": format!("repo:{}:{event}", self.repository),
            "repository": self.repository,
            "repository_owner": self.repository.split('/').next().unwrap(),
            "ref": git_ref,
            "head_ref": head_ref,
            "event_name": event,
            "sha": self.sha.as_deref().unwrap_or(&self.head),
            "run_id": self.workflow_run.to_string(),
            "run_attempt": self.attempt.to_string(),
            "run_number": self.number.unwrap_or(self.workflow_run).to_string(),
            "workflow_ref": format!("{}/{}@{git_ref}", self.repository, self.workflow),
            "iat": now,
            "nbf": now,
            "exp": now + 300,
        });
        if let (true, Some(claims)) = (self.unnumbered, claims.as_object_mut()) {
            claims.remove("run_number");
        }
        claims
    }

    fn token(&self) -> String {
        match &self.cli {
            Some(token) => token.clone(),
            None => oidc(&self.claims()),
        }
    }

    /// What the job sends to open a run of `checks`.
    fn opening(&self, checks: &[&str]) -> Value {
        let mut body = json!({
            "repository": self.repository,
            "branch": self.branch,
            "head": self.head,
            "base": "main",
            "source": {
                "kind": "ci",
                "job": "proof",
                "run_url": format!("https://github.com/{}/actions/runs/{}", self.repository, self.workflow_run),
                "run_id": self.workflow_run,
                "run_attempt": self.attempt,
                "runner_name": self.runner,
                "workflow": self.workflow,
            },
            "checks": checks,
        });
        if let Some(n) = self.pull {
            body["pull"] = json!({"number": n, "title": format!("Pull request {n}")});
        }
        if let Some((leg, planned)) = &self.leg {
            body["source"]["leg"] = json!(leg);
            body["source"]["planned"] = json!(planned);
        }
        if let Some(planned) = &self.gate {
            body["source"]["gate"] = json!(true);
            body["source"]["planned"] = json!(planned);
        }
        if self.cli.is_some() {
            body["source"] = json!({"kind": "local"});
        }
        body
    }

    fn open_answer(&self, body: &Value) -> Answer {
        // CI proves the head its pull request is at on GitHub.
        if let (None, Some(number)) = (&self.cli, self.pull) {
            world()
                .github
                .proving(self.repository, number, &self.branch, &self.head);
        }
        api(
            "POST",
            "/api/v2/runs",
            &self.token(),
            Some(body.to_string().into_bytes()),
        )
    }

    /// Opens a run of `checks`.
    fn open(&self, checks: &[&str]) -> Opened {
        let answer = self.open_answer(&self.opening(checks));
        assert_eq!(answer.status, 201, "{}", answer.text());
        let opened = answer.json();
        Opened {
            id: opened["run"].as_str().unwrap().to_owned(),
            url: opened["url"].as_str().unwrap().to_owned(),
        }
    }

    fn step(&self, run: &str, step: &Value) -> Answer {
        let path = format!("/api/v2/runs/{run}/checks");
        api(
            "POST",
            &path,
            &self.token(),
            Some(step.to_string().into_bytes()),
        )
    }

    fn started(&self, run: &str, check: &str) -> Answer {
        self.step(run, &json!({"started": {"check": check}}))
    }

    fn finished(&self, run: &str, check: &Value, files: &[(&str, &[u8])]) -> Answer {
        self.step(
            run,
            &json!({"finished": {"check": check, "files": manifest(files)}}),
        )
    }

    /// A check that took pictures ends, with its look.
    fn finished_with_look(
        &self,
        run: &str,
        check: &Value,
        files: &[(&str, &[u8])],
        look: &Value,
    ) -> Answer {
        let finished = json!({"check": check, "files": manifest(files), "look": look});
        self.step(run, &json!({ "finished": finished }))
    }

    /// The bytes of one file, by content.
    fn send(&self, bytes: &[u8]) -> Answer {
        let path = format!("/api/v2/blobs/{}", sha256(bytes));
        api("PUT", &path, &self.token(), Some(bytes.to_vec()))
    }

    /// What the job sends to close a run whose checks came out as `checks`, with `looks`.
    fn closing(&self, checks: &[Value], looks: &[Value], files: &[(&str, &[u8])]) -> Value {
        let mut proof = json!({
            "schema": 1,
            "repository": self.repository,
            "commit": &self.head[..7],
            "head": self.head,
            "base": "main",
            "checks": checks,
            "weakened": [],
            "looks": looks,
        });
        if let Some(n) = self.pull {
            proof["pull"] = json!({"number": n, "title": format!("Pull request {n}")});
        }
        json!({"proof": proof, "files": manifest(files)})
    }

    /// Closes a run as `close` does, with `extra` laid over its proof.
    fn close_with(
        &self,
        run: &str,
        checks: &[Value],
        looks: &[Value],
        files: &[(&str, &[u8])],
        extra: &Value,
    ) -> Answer {
        let path = format!("/api/v2/runs/{run}/done");
        let mut body = self.closing(checks, looks, files);
        for (name, value) in extra.as_object().unwrap() {
            body["proof"][name] = value.clone();
        }
        api(
            "POST",
            &path,
            &self.token(),
            Some(body.to_string().into_bytes()),
        )
    }

    /// Asks whether an admin accepted exactly `weakened` at the run's head, as CI does before it
    /// judges what its change weakens.
    fn weakenings(&self, run: &str, weakened: &Value) -> Answer {
        let path = format!("/api/v2/runs/{run}/weakenings");
        let body = json!({ "weakened": weakened });
        api(
            "POST",
            &path,
            &self.token(),
            Some(body.to_string().into_bytes()),
        )
    }

    fn done(&self, run: &str, checks: &[Value], files: &[(&str, &[u8])]) -> Answer {
        self.close(run, checks, &[], files)
    }

    fn close(
        &self,
        run: &str,
        checks: &[Value],
        looks: &[Value],
        files: &[(&str, &[u8])],
    ) -> Answer {
        let path = format!("/api/v2/runs/{run}/done");
        let body = self.closing(checks, looks, files);
        api(
            "POST",
            &path,
            &self.token(),
            Some(body.to_string().into_bytes()),
        )
    }
}

/// The commit a job proves unless it says another.
const HEAD: &str = "abc1234abc1234abc1234abc1234abc1234abc1";

/// A check's entry in the proof, as it ended.
fn entry(id: &str, outcome: &str) -> Value {
    json!({
        "id": id,
        "run": format!("run {id}"),
        "stage": "working",
        "outcome": outcome,
        "seconds": 1.5,
    })
}

/// A check's look: its pictures compared with the base commit.
fn look_of(check: &str, items: &[Value]) -> Value {
    json!({
        "check": check,
        "base_commit": "0123456789abcdef0123456789abcdef01234567",
        "base_result": "passed",
        "items": items,
    })
}

/// One still of a look, compared as `change`.
fn still(name: &str, change: &str, before: Option<&str>, after: Option<&str>) -> Value {
    json!({
        "name": name,
        "kind": "still",
        "change": change,
        "summary": format!("{name} {change}"),
        "before": before,
        "after": after,
        "comparison": null,
    })
}

/// Files as a call names them: `{path: {sha256, size}}`.
fn manifest(files: &[(&str, &[u8])]) -> Value {
    files
        .iter()
        .map(|(path, bytes)| {
            let file = json!({"sha256": sha256(bytes), "size": bytes.len()});
            ((*path).to_owned(), file)
        })
        .collect::<serde_json::Map<String, Value>>()
        .into()
}

/// The claims of a pull request run's token.
fn claims(repository: &'static str, pull: u64) -> Value {
    Job::pull(repository, pull, &format!("pull-{pull}")).claims()
}

fn ci(repository: &'static str, pull: u64) -> String {
    oidc(&claims(repository, pull))
}

fn oidc(claims: &Value) -> String {
    sign(&world().oidc, claims)
}

fn sign(key: &RsaPrivateKey, claims: &Value) -> String {
    sign_with_kid(key, github::KID, claims)
}

fn sign_with_kid(key: &RsaPrivateKey, kid: &str, claims: &Value) -> String {
    let header = json!({"alg": "RS256", "typ": "JWT", "kid": kid});
    let signed = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(header.to_string()),
        URL_SAFE_NO_PAD.encode(claims.to_string())
    );
    let signature = SigningKey::<Sha256>::new(key.clone()).sign(signed.as_bytes());
    format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature.to_bytes()))
}

/// A page as a browser navigates to it.
fn navigate(path: &str, headers: &[(&str, &str)]) -> Answer {
    let mut all = vec![("Sec-Fetch-Mode", "navigate"), ("Accept", "text/html")];
    all.extend_from_slice(headers);
    get(path, &all)
}

/// The live snapshot of the work at a page's path, asked without upgrading.
fn live(path: &str, headers: &[(&str, &str)]) -> Answer {
    get(&format!("/live{path}"), headers)
}

/// The folder of a run on the files origin under a grant sealed here with the host's key, as
/// the host seals them: `base64url(json).base64url(HMAC-SHA256("grant." + payload))`. `changes`
/// overrides its claims.
fn files_base(repo: &str, run: &str, changes: &[(&str, Value)]) -> String {
    use hmac::Mac as _;
    let mut claims = json!({"repo": repo, "run": run, "exp": now() + 3600});
    for (name, value) in changes {
        claims[*name] = value.clone();
    }
    let payload = URL_SAFE_NO_PAD.encode(claims.to_string());
    let mut mac = hmac::Hmac::<Sha256>::new_from_slice(SIGNING_KEY.as_bytes()).unwrap();
    mac.update(format!("grant.{payload}").as_bytes());
    let mac = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    format!("{}/{payload}.{mac}/", world().worker.files)
}

/// Signs in with a GitHub OAuth code, starting from `next`; the session cookie.
fn sign_in(code: &str, next: &str) -> String {
    cookie(&sign_in_answer(code, next), "session").unwrap()
}

/// Signs in with a GitHub OAuth code, starting from `next`; the callback's answer.
fn sign_in_answer(code: &str, next: &str) -> Answer {
    let answer = get(&format!("/login?next={}", next.replace('/', "%2F")), &[]);
    assert_eq!(answer.status, 302, "{}", answer.text());
    let authorize = answer.header("location").unwrap().to_owned();
    let github = &world().github.url;
    assert!(
        authorize.starts_with(&format!("{github}/login/oauth/authorize?")),
        "{authorize}"
    );
    assert!(
        authorize.contains(&format!("client_id={}", github::CLIENT_ID)),
        "{authorize}"
    );
    let state = authorize
        .split(['?', '&'])
        .find_map(|pair| pair.strip_prefix("state="))
        .unwrap()
        .to_owned();
    let signin = cookie(&answer, "signin").unwrap();
    let answer = get(
        &format!("/callback?code={code}&state={state}"),
        &[("Cookie", &signin)],
    );
    assert_eq!(answer.status, 302, "{}", answer.text());
    assert_eq!(answer.header("location").unwrap(), next);
    answer
}

struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|_| panic!("not JSON: {}", self.text()))
    }
}

/// The `Set-Cookie` header that sets a cookie, as it came.
fn cookie_set(answer: &Answer, name: &str) -> Option<String> {
    answer
        .headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("set-cookie"))
        .map(|(_, v)| v.clone())
        .find(|v| v.starts_with(&format!("{name}=")))
}

/// A cookie set by an answer, as a `Cookie` header sends it back.
fn cookie(answer: &Answer, name: &str) -> Option<String> {
    cookie_set(answer, name).map(|v| v.split(';').next().unwrap().to_owned())
}

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(60)))
        // A CLI new enough for any lowest version the tests give the host.
        .user_agent("fearlezz/99.0.0")
        .build()
        .new_agent()
}

fn request(method: &str, path: &str, headers: &[(&str, &str)], body: Option<Vec<u8>>) -> Answer {
    request_to(&world().worker.url, method, path, headers, body)
}

fn request_to(
    origin: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<Vec<u8>>,
) -> Answer {
    let url = format!("{origin}{path}");
    let mut builder = ureq::http::Request::builder().method(method).uri(url);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let agent = agent();
    let response = match body {
        Some(body) => agent.run(builder.body(body).unwrap()),
        None if method == "GET" => agent.run(builder.body(()).unwrap()),
        None => agent.run(builder.body(Vec::new()).unwrap()),
    }
    .unwrap();
    let status = response.status().as_u16();
    let headers = response
        .headers()
        .iter()
        .map(|(n, v)| {
            (
                n.as_str().to_owned(),
                v.to_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    let body = response.into_body().read_to_vec().unwrap();
    Answer {
        status,
        headers,
        body,
    }
}

fn api(method: &str, path: &str, token: &str, body: Option<Vec<u8>>) -> Answer {
    let auth = format!("Bearer {token}");
    request(method, path, &[("Authorization", &auth)], body)
}

fn get(path: &str, headers: &[(&str, &str)]) -> Answer {
    request("GET", path, headers, None)
}

/// A GET of a whole URL, such as one on the files origin.
fn get_url(url: &str, headers: &[(&str, &str)]) -> Answer {
    request_to(url, "GET", "", headers, None)
}

fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
