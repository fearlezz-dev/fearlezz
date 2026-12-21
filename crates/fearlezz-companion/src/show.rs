//! `show`: the last signals of the journal exactly as `sync` sends them, so a person can check
//! what leaves the machine.

use fearlezz_track::Batch;

use crate::{dirs, journal};

/// How many signals `show` prints unless asked for another number.
pub(crate) const LAST: usize = 20;

/// Prints the last `last` signals as the batch that would carry them.
pub(crate) fn run(last: usize) -> Result<(), String> {
    let state = dirs::state().ok_or("HOME is not set, so there is no journal")?;
    let (signals, accepted) =
        journal::all(&state).map_err(|e| format!("reading the journal: {e}"))?;
    let total = signals.len();
    let batch = Batch {
        signals: signals
            .into_iter()
            .skip(total.saturating_sub(last))
            .collect(),
    };
    let text = serde_json::to_string_pretty(&batch).map_err(|e| e.to_string())?;
    println!("{text}");
    println!(
        "{total} signals in the journal, {} not sent yet; the last {} above",
        total - accepted,
        batch.signals.len()
    );
    let host = dirs::host();
    if let Some(login) = dirs::login(&host) {
        println!(
            "signed in to {host} as {}: sync sends them there",
            login.login
        );
        println!("next: fearlezz-companion sync --once, to send them now");
    } else {
        println!("not signed in to {host}, so nothing is sent");
        println!("next: fearlezz setup login");
    }
    Ok(())
}
