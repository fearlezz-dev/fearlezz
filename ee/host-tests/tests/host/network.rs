//! The network the host tests run on. Chrome gives up everything it is loading when the machine's
//! network changes, also what comes over loopback, and a container that starts or stops anywhere on
//! the machine changes it. On Linux a program may have a network with nothing but loopback, so the
//! tests, the worker, the fake GitHub and the browsers go there together, as the page tests do
//! (`crates/fearlezz/e2e/network.ts`).

use std::os::unix::process::CommandExt as _;
use std::process::Command;
use std::sync::OnceLock;

/// Says to the program that starts anew that it is on its own network.
const OWN: &str = "FEARLEZZ_HOST_TESTS_NETWORK";

/// Makes the network and runs a program on it.
const ENTER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../crates/fearlezz/e2e/own-network.sh"
);

/// Which network a run is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Network {
    /// Its own, with nothing but loopback.
    Own,
    /// The machine's, which allows no other.
    Shared,
}

static SETTLED: OnceLock<Network> = OnceLock::new();

/// Runs this program on a network of its own from here on: it starts anew in place, with its
/// arguments, process and exit code. `prepare` runs before, for what needs the internet. A machine
/// that allows no such network runs it on its own, and it says so with the reason.
pub(crate) fn own(prepare: impl FnOnce()) {
    if std::env::var_os(OWN).is_some() {
        SETTLED.get_or_init(|| Network::Own);
        return;
    }
    if let Err(why) = allowed() {
        eprintln!(
            "The host tests run on this machine's network, whose changes can blank a page: {why}"
        );
        SETTLED.get_or_init(|| Network::Shared);
        return;
    }
    prepare();
    eprintln!("The host tests run on a network of their own.");
    let error = Command::new("/bin/sh")
        .arg(ENTER)
        .arg(std::env::current_exe().unwrap())
        .args(std::env::args_os().skip(1))
        .env(OWN, "1")
        .exec();
    panic!("the tests did not start anew on their own network: {error}");
}

/// Why this machine allows no network of one's own, when it does not.
fn allowed() -> Result<(), String> {
    let tried = Command::new("/bin/sh")
        .args([ENTER, "true"])
        .output()
        .map_err(|error| error.to_string())?;
    if tried.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&tried.stderr).trim().to_owned();
    Err(if said.is_empty() {
        format!("{ENTER} ended with {}", tried.status)
    } else {
        said
    })
}

/// Which network `own` settled on, if it was asked.
pub(crate) fn settled() -> Option<Network> {
    SETTLED.get().copied()
}

/// The network interfaces this program sees.
pub(crate) fn interfaces() -> Vec<String> {
    std::fs::read_to_string("/proc/net/dev")
        .unwrap()
        .lines()
        .skip(2)
        .filter_map(|line| Some(line.split_once(':')?.0.trim().to_owned()))
        .collect()
}
