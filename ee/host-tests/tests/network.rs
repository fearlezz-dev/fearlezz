//! Which network the host tests run on (`host/network.rs`), asked of a program that settles it as
//! they do: this one, started with `SETTLE`.

#[cfg(target_os = "linux")]
#[path = "host/network.rs"]
mod network;

#[cfg(target_os = "linux")]
use std::process::ExitCode;

/// The first argument that starts this program to settle its network, no word a person filters
/// the tests by.
#[cfg(target_os = "linux")]
const SETTLE: &str = "__settle-network";

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some(SETTLE) {
        return settle();
    }
    let args = libtest_mimic::Arguments::from_args();
    let tests: [(&str, fn()); 2] = [
        (
            "it_is_their_own_where_the_machine_allows_it_and_it_says_which",
            linux::it_is_their_own_where_the_machine_allows_it_and_it_says_which,
        ),
        (
            "it_stays_the_machines_with_the_reason_when_that_allows_no_other",
            linux::it_stays_the_machines_with_the_reason_when_that_allows_no_other,
        ),
    ];
    let trials = tests.map(|(name, test)| {
        libtest_mimic::Trial::test(name, move || {
            test();
            Ok(())
        })
    });
    libtest_mimic::run(&args, trials.into()).exit_code()
}

/// Settles the network, says what came of it and ends with a code of its own.
#[cfg(target_os = "linux")]
fn settle() -> ExitCode {
    network::own(|| println!("prepared"));
    let args: Vec<String> = std::env::args().skip(2).collect();
    println!(
        "{:?} {:?} {:?} {}",
        network::settled(),
        network::interfaces(),
        args,
        std::process::id()
    );
    ExitCode::from(7)
}

#[cfg(target_os = "linux")]
mod linux {
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::Path;
    use std::process::{Command, Stdio};

    /// What the program said when `tools` were found before the machine's own: what it printed,
    /// its errors, and its process.
    fn settled(tools: Option<&Path>) -> (String, String, u32) {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args([super::SETTLE, "a b", "--c"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(tools) = tools {
            let path = std::env::var("PATH").unwrap();
            cmd.env("PATH", format!("{}:{path}", tools.display()));
        }
        let child = cmd.spawn().unwrap();
        let id = child.id();
        let ended = child.wait_with_output().unwrap();
        let said = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        assert_eq!(ended.status.code(), Some(7), "{}", said(&ended.stderr));
        (said(&ended.stdout), said(&ended.stderr), id)
    }

    /// Whether the machine lets this user make a network and start it, asked apart from the code.
    fn allowed() -> bool {
        [
            "unshare --map-current-user --net --keep-caps ip link set lo up",
            "setpriv --version",
        ]
        .iter()
        .all(|ask| {
            Command::new("sh")
                .args(["-c", ask])
                .output()
                .unwrap()
                .status
                .success()
        })
    }

    pub(crate) fn it_is_their_own_where_the_machine_allows_it_and_it_says_which() {
        let (printed, errors, id) = settled(None);
        if allowed() {
            assert!(errors.contains("a network of their own"), "{errors}");
            // Prepared once, before, and still the same program with its arguments and process.
            assert_eq!(
                printed,
                format!("prepared\nSome(Own) [\"lo\"] [\"a b\", \"--c\"] {id}\n"),
                "it is prepared once, then the same program on its own network"
            );
        } else {
            assert!(errors.contains("this machine's network"), "{errors}");
            assert!(printed.starts_with("Some(Shared)"), "{printed}");
        }
    }

    pub(crate) fn it_stays_the_machines_with_the_reason_when_that_allows_no_other() {
        let tools = tempfile::tempdir().unwrap();
        let unshare = tools.path().join("unshare");
        std::fs::write(
            &unshare,
            "#!/bin/sh\necho 'unshare: write failed: Operation not permitted' >&2\nexit 1\n",
        )
        .unwrap();
        std::fs::set_permissions(&unshare, std::fs::Permissions::from_mode(0o755)).unwrap();
        let (printed, errors, id) = settled(Some(tools.path()));
        assert!(errors.contains("this machine's network"), "{errors}");
        assert!(errors.contains("Operation not permitted"), "{errors}");
        assert!(printed.starts_with("Some(Shared)"), "{printed}");
        assert!(
            printed.ends_with(&format!("[\"a b\", \"--c\"] {id}\n")),
            "{printed}"
        );
    }
}
