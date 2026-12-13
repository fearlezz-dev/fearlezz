//! The Fearlezz companion: installed once per machine, apart from the proving CLI, it turns the
//! hooks of agent tools into signals about agent sessions (`fearlezz_track::Signal`), keeps
//! them in a local journal and sends them to the person's own space on the proof host.
//!
//! Its faces: `hook <agent>`, which an agent tool runs on each of its hooks and which never
//! fails and answers only what the tool asks of it (`hook.rs`); `sync`, which one process per
//! machine runs to send the journal and hear back what the person said on the host;
//! `setup`, the hook entries for each agent tool; and `show`, what would leave the machine.

mod ask;
mod dirs;
mod down;
mod hook;
mod journal;
mod place;
mod setup;
mod show;
mod socket;
mod sync;
mod transcript;

use std::process::ExitCode;

/// This companion's version, named in every call to the host.
const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "usage: fearlezz-companion <hook <agent> | sync [--once] | setup [--write] | show [--last <n>]>";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["hook", agent] => {
            if let Some(answer) = hook::run(agent) {
                println!("{answer}");
            }
            ExitCode::SUCCESS
        }
        ["hook", ..] => ExitCode::SUCCESS,
        ["sync"] => report(sync::run(sync::Mode::Background)),
        ["sync", "--once"] => report(sync::run(sync::Mode::Once)),
        ["setup"] => report(setup::run(false)),
        ["setup", "--write"] => report(setup::run(true)),
        ["show"] => report(show::run(show::LAST)),
        ["show", "--last", n] => match n.parse() {
            Ok(n) => report(show::run(n)),
            Err(_) => usage(),
        },
        ["--version"] => {
            println!("fearlezz-companion {VERSION}");
            ExitCode::SUCCESS
        }
        _ => usage(),
    }
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

/// Exits 0 for done, else prints what went wrong, which says what to do.
fn report(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("fearlezz-companion: {e}");
            ExitCode::FAILURE
        }
    }
}
