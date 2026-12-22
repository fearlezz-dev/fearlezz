//! A question with something to look at (`fearlezz say ask "<question>" --show <picture>`):
//! what the journal says of the newest one, the files it keeps beside the journal, and the
//! notes a person left on it as the agent reads them. The person sees it through the gate
//! (`gate.rs`), which appends what they say to the same journal.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use fearlezz_proof::notes::Region;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::gate::{self, Address};
use crate::journal::{Entry, Event, Journal};

/// What a question shows, as its journal entry keeps it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Shown {
    /// The question's id, which each answer names.
    pub id: String,
    #[serde(flatten)]
    pub shows: Shows,
}

/// What the person looks at.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Shows {
    /// The copy of the picture made when it was asked, so it stays what the person was asked.
    Picture(PathBuf),
    /// The running app, as it is by the time they look.
    App(Address),
}

/// What a person said should change, and where.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Pointed {
    pub id: String,
    pub words: String,
    /// Where on the picture, or on what the app showed of itself, in fractions of it.
    pub region: Region,
    /// The page of the app the person was on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

/// A question that shows something, with what was said of it.
#[derive(Clone, Debug)]
pub(crate) struct Question {
    pub id: String,
    pub text: String,
    pub shows: Shows,
    pub asked: Timestamp,
    pub notes: Vec<Noted>,
    /// When the person said yes, if they did, and how many browsers were let in by then.
    pub yes: Option<(Timestamp, usize)>,
}

/// A note on a question.
#[derive(Clone, Debug)]
pub(crate) struct Noted {
    pub note: Pointed,
    /// Whether `fearlezz --notes` showed it. Nothing else says the agent knows it: a run or a
    /// new question may have been on its way when the note came.
    pub read: bool,
}

/// How long a question nobody answers stays open.
const OPEN_SECONDS: i64 = 12 * 60 * 60;

/// Every question of a journal that shows something, oldest first.
#[derive(Clone, Debug, Default)]
pub(crate) struct Questions(Vec<Question>);

impl Questions {
    pub(crate) fn of(entries: &[Entry]) -> Questions {
        let mut all = Questions::default();
        for entry in entries {
            match &entry.event {
                Event::Wait {
                    question,
                    shown: Some(shown),
                } => all.0.push(Question {
                    id: shown.id.clone(),
                    text: question.clone(),
                    shows: shown.shows.clone(),
                    asked: entry.at,
                    notes: Vec::new(),
                    yes: None,
                }),
                Event::Pointed { question, note } => {
                    if let Some(q) = all.0.iter_mut().find(|q| q.id == *question) {
                        q.notes.push(Noted {
                            note: note.clone(),
                            read: false,
                        });
                    }
                }
                Event::Yes { question, browsers } => {
                    if let Some(q) = all.0.iter_mut().find(|q| q.id == *question) {
                        q.yes.get_or_insert((entry.at, *browsers));
                    }
                }
                Event::Read { notes } => {
                    for noted in all.0.iter_mut().flat_map(|q| &mut q.notes) {
                        noted.read |= notes.contains(&noted.note.id);
                    }
                }
                Event::Wait { shown: None, .. }
                | Event::Ran { .. }
                | Event::Stage { .. }
                | Event::Note { .. }
                | Event::Asked { .. }
                | Event::PartAdded { .. }
                | Event::PartChanged { .. }
                | Event::Retired => {}
            }
        }
        all
    }

    pub(crate) fn newest(&self) -> Option<&Question> {
        self.0.last()
    }

    pub(crate) fn find(&self, id: &str) -> Option<&Question> {
        self.0.iter().find(|q| q.id == id)
    }

    pub(crate) fn note(&self, id: &str) -> Option<&Pointed> {
        let mut notes = self.0.iter().flat_map(|q| &q.notes);
        notes.find(|n| n.note.id == id).map(|n| &n.note)
    }

    /// How many notes the agent has not read yet.
    pub(crate) fn unread(&self) -> usize {
        let notes = self.0.iter().flat_map(|q| &q.notes);
        notes.filter(|n| !n.read).count()
    }

    /// Whether the newest question still waits for the person's first word.
    pub(crate) fn waits(&self, now: Timestamp) -> bool {
        self.newest()
            .is_some_and(|q| q.notes.is_empty() && q.is_open(now))
    }
}

impl Question {
    /// Whether the person may still say yes: they have not yet, and it is not too old.
    pub(crate) fn is_open(&self, now: Timestamp) -> bool {
        self.yes.is_none() && now.as_second() - self.asked.as_second() < OPEN_SECONDS
    }
}

/// The question the agent waits on: the last one asked, plain or with something to look at,
/// until the work goes on (a run, a stage) or an answer names it.
pub(crate) fn waiting(entries: &[Entry]) -> Option<String> {
    let mut waiting: Option<(&str, Option<&str>)> = None;
    for entry in entries {
        match &entry.event {
            Event::Wait { question, shown } => {
                waiting = Some((question, shown.as_ref().map(|s| s.id.as_str())));
            }
            Event::Ran { .. } | Event::Stage { .. } => waiting = None,
            Event::Pointed { question, .. } | Event::Yes { question, .. } => {
                waiting = waiting.filter(|(_, id)| *id != Some(question));
            }
            Event::Note { .. }
            | Event::Read { .. }
            | Event::Asked { .. }
            | Event::PartAdded { .. }
            | Event::PartChanged { .. }
            | Event::Retired => {}
        }
    }
    waiting.map(|(text, _)| text.to_owned())
}

/// The folder of a journal's questions: their pictures, and what the gate keeps.
pub(crate) fn folder(journal: &Journal) -> Result<PathBuf> {
    journal
        .dir()
        .map(|dir| dir.join("questions"))
        .context("this journal is kept in memory only, so nobody could answer a question in it")
}

/// Where the picture of the note `id` is kept: the picture as the person saw it, with the spot
/// drawn.
pub(crate) fn note_picture(folder: &Path, id: &str) -> PathBuf {
    folder.join(format!("note-{id}.png"))
}

/// Makes the folder at `path`, open to its user alone.
fn private(path: &Path) -> Result<()> {
    let mut folder = std::fs::DirBuilder::new();
    folder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    folder
        .create(path)
        .with_context(|| format!("making {}", path.display()))
}

/// What `show` names, checked and kept in `folder` as what the question `id` shows.
fn shows(show: &str, folder: &Path, id: &str) -> Result<Shows> {
    if show.contains("://") {
        let app = Address::try_from(show.to_owned())?;
        app.connect()?;
        return Ok(Shows::App(app));
    }
    let bytes = std::fs::read(show).with_context(|| {
        format!("reading the picture to show, {show} (a running app is an address, http://...)")
    })?;
    let Some(kind) = Picture::of(&bytes) else {
        bail!("{show} is no picture a question can show: give a PNG, JPEG or WebP");
    };
    let kept = folder.join(format!("{id}.{}", kind.extension()));
    crate::files::write_atomic(&kept, &bytes)?;
    Ok(Shows::Picture(kept))
}

/// Asks `question` with what `show` names, a picture's path or a running app's address, and
/// prints the link that opens it.
pub(crate) fn ask(journal: &mut Journal, at: Timestamp, question: &str, show: &str) -> Result<()> {
    let earlier = Questions::of(&journal.entries);
    let folder = folder(journal)?;
    let id = gate::secret(4)?;
    private(&folder)?;
    let shows = shows(show, &folder, &id)?;
    let keep = match shows {
        Shows::Picture(_) => "do only work that cannot change what they look at",
        Shows::App(_) => {
            "keep the app running while they try it, and do only work that does not break it"
        }
    };
    journal.append(
        at,
        Event::Wait {
            question: question.to_owned(),
            shown: Some(Shown { id, shows }),
        },
    )?;
    let link = gate::open(journal)?;
    // Asking may come before the agent looked at what was said last.
    if let Some((q, (_, browsers))) = earlier.newest().and_then(|q| Some((q, q.yes?))) {
        println!("before this, the developer said yes: {}", q.text);
        println!("{}", gate::let_in(browsers));
    }
    println!("asked the developer: {question}");
    println!("link: {link}");
    println!(
        "next: give the developer the link (it opens in one browser, on this machine only; their \
         harness may forward port {}), then {keep}; fearlezz says what they answered",
        link.port
    );
    Ok(())
}

/// What someone else wrote, such as a note's words, as it is printed: each further line behind a
/// `|`, so none reads as a line of Fearlezz's own, and nothing in it that moves the terminal,
/// turns the text around or is there without being seen.
pub(crate) fn said(words: &str) -> String {
    let hidden = |c: &char| {
        c.is_control()
            || matches!(*c,
                // Marks and overrides of the writing direction.
                '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
                // Characters of no width, but for the joiners that scripts and emoji need.
                | '\u{ad}' | '\u{200b}' | '\u{2060}'..='\u{2064}' | '\u{206a}'..='\u{206f}' | '\u{feff}'
                // Tags and rare variation selectors: no screen shows them and a model still reads them.
                | '\u{e0000}'..='\u{e01ef}')
    };
    let lines: Vec<String> = words
        .replace("\r\n", "\n")
        .split(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}'])
        .map(|line| {
            line.replace('\t', " ")
                .chars()
                .filter(|c| !hidden(c))
                .collect()
        })
        .collect();
    lines.join("\n         | ")
}

/// Prints the notes nobody read yet, and again those on the newest question, and notes that they
/// are read. Gives what to do next, or none when there is no note to print.
pub(crate) fn print_notes(journal: &mut Journal, at: Timestamp) -> Result<Option<&'static str>> {
    let questions = Questions::of(&journal.entries);
    let Some(newest) = questions.newest() else {
        return Ok(None);
    };
    let folder = folder(journal)?;
    let mut unread = Vec::new();
    let mut n = 0;
    for q in &questions.0 {
        let shown: Vec<&Noted> = q
            .notes
            .iter()
            .filter(|noted| !noted.read || q.id == newest.id)
            .collect();
        if shown.is_empty() {
            continue;
        }
        println!("on your question \"{}\":", q.text);
        match &q.shows {
            Shows::Picture(picture) => println!("  {}  the picture it showed", picture.display()),
            Shows::App(app) => println!("  {app}  the app it showed"),
        }
        for Noted { note, read } in shown {
            n += 1;
            let before = if *read { "  (read before)" } else { "" };
            println!("note {n}  \"{}\"{before}", said(&note.words));
            if let Some(page) = &note.page {
                println!("  on {}", said(page));
            }
            let picture = note_picture(&folder, &note.id);
            if picture.exists() {
                println!("  {}  the picture, the spot drawn", picture.display());
            } else {
                let r = note.region;
                println!(
                    "  no picture of it yet (fearlezz --notes shows one that comes later); the spot is {:.0}% from the left and {:.0}% \
                     from the top, {:.0}% wide and {:.0}% high",
                    r.x * 100.0,
                    r.y * 100.0,
                    r.w * 100.0,
                    r.h * 100.0
                );
            }
            if !read {
                unread.push(note.id.clone());
            }
        }
    }
    let next = if newest.yes.is_some() {
        "settle each note; the developer said yes otherwise, so go on: fearlezz"
    } else {
        "settle each note, then ask again: fearlezz say ask \"<question>\" --show <picture or address>"
    };
    if !unread.is_empty() {
        journal.append(at, Event::Read { notes: unread })?;
    }
    Ok((n > 0).then_some(next))
}

/// The kinds of picture a browser shows and no script hides in, told by their first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Picture {
    Png,
    Jpeg,
    Webp,
}

impl Picture {
    pub(crate) fn of(bytes: &[u8]) -> Option<Picture> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Picture::Png)
        } else if bytes.starts_with(b"\xff\xd8\xff") {
            Some(Picture::Jpeg)
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            Some(Picture::Webp)
        } else {
            None
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Picture::Png => "png",
            Picture::Jpeg => "jpg",
            Picture::Webp => "webp",
        }
    }

    pub(crate) fn media_type(self) -> &'static str {
        match self {
            Picture::Png => "image/png",
            Picture::Jpeg => "image/jpeg",
            Picture::Webp => "image/webp",
        }
    }
}
