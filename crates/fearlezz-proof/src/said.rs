//! What a person says of many pictures of one CI run at once: looks right, or that taken back, in
//! the order they said it. A page gathers quick presses into one ask, and a person may say it of
//! everything that is left, so the host reads, writes and derives the review once for all of them.
//!
//! What the sayings of one ask come to together is worked out here ([`Said::of`]): the same as each
//! said by itself, one after another.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::events::WorkChange;
use crate::notes::{Note, NoteState, words_key};
use crate::review::Verdict;

/// The most sayings one ask holds. A page with more sends them in several.
pub const MOST: usize = 1000;

/// The longest id of an ask.
pub const ID_MAX: usize = 64;

/// The most earlier asks one names in `after`.
pub const AFTER_MOST: usize = 20;

/// One thing a person said of one picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Say {
    /// It looks right.
    LooksRight,
    /// Every looks right on it is taken back, or on a film that varies by itself the person's own.
    TakeBack,
}

/// What a person said of a picture, and what the picture showed them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Saying {
    /// The check that took the picture.
    pub check: String,
    /// The picture's name in its look.
    pub picture: String,
    /// What was said.
    pub say: Say,
    /// What the picture showed the person (`review::key`): a looks right is refused when the run
    /// holds something else there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub key: Option<String>,
    /// Whether the person was shown that only their own looks right is taken back, as on a film that
    /// varies by itself: refused when the picture is no such film, whose every looks right would go.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
    /// Whether it is the person's Undo of what they said last: on any picture everything of their own
    /// goes ([`Mine`]), and nothing of anyone else. Sent with `own`, so a host that does not know it
    /// refuses it, or on a film that varies by itself takes back only their own too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mine: bool,
    /// The open notes the page showed on the picture as a looks right was pressed, with those the
    /// person had just answered there; empty when there was none. The looks right is refused when
    /// another is open there, or one of these in other words, since it would settle what the person
    /// never read. A page from before it could say this leaves it out, and its looks right settles
    /// whatever is open. With `rest` it settles no note, so there is nothing to say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub notes: Option<Vec<NoteSeen>>,
}

impl Saying {
    /// The first of the notes `open` on the picture that the page did not show as it is to `by`,
    /// who says this. None too when the page did not say what it showed.
    pub fn unseen<'a>(&self, open: &'a [Note], by: &str) -> Option<&'a Note> {
        let seen = self.notes.as_ref()?;
        open.iter()
            .filter(|note| note.on(&self.check, &self.picture))
            .find(|note| !seen.iter().any(|seen| seen.is(note, by)))
    }
}

/// An open note as a page showed it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NoteSeen {
    /// Its id. None for the person's own that the host had not named yet: their note in these
    /// words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub id: Option<String>,
    /// Its words, by their key (`notes::words_key`).
    pub words: String,
}

impl NoteSeen {
    /// Whether this is `note` as it stands, shown to `by`.
    fn is(&self, note: &Note, by: &str) -> bool {
        let named = match &self.id {
            Some(id) => *id == note.id,
            None => note.by == by,
        };
        named && self.words == words_key(&note.words)
    }
}

/// What a page asks: `POST /api/v2/runs/<run>/said`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "SaidAsk"))]
pub struct Ask {
    /// The sayings, in the order they were said, at most [`MOST`].
    pub said: Vec<Saying>,
    /// Whether they are everything that was left to look at: a looks right the person gave without
    /// opening each picture. It then settles no note, says nothing again of a picture that looks
    /// right already, and holds for the newest head only. Or, all of them [`Say::TakeBack`], that
    /// taken back: only the person's own word on what each shows, never another person's or an early
    /// yes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rest: bool,
    /// The page's own id of this ask, which a later one may name in `after`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub id: Option<String>,
    /// The asks this one was said after whose answer the page did not wait for or never got, at
    /// most [`AFTER_MOST`]. Each may arrive after this one, and then says nothing of the pictures
    /// named here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<String>,
}

/// A saying the host refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "SaidRefused"))]
pub struct Refused {
    /// Its place in the ask, from 0.
    pub at: usize,
    /// Why.
    pub error: String,
}

/// What the host answers an ask it took: every saying but these holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "SaidAnswer"))]
pub struct Answer {
    /// The sayings it refused, in order.
    pub refused: Vec<Refused>,
}

/// A picture of a check, by its name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "NamedPicture"))]
pub struct Named {
    /// The check that took it.
    pub check: String,
    /// Its name in the look.
    pub picture: String,
}

/// One person's verdict on what a picture shows, taken back by themselves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Undone {
    /// The check that took the picture.
    pub check: String,
    /// Its name in the look.
    pub picture: String,
    /// What it shows (`review::key`).
    pub key: String,
    /// Whose verdict it was.
    pub by: String,
}

/// Everything a person said themselves of a picture, taken back by them: their verdicts on whatever it
/// showed, their early yes on it and those of theirs that lean on it, so none of it comes back later.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Mine {
    /// The check that took the picture.
    pub check: String,
    /// Its name in the look.
    pub picture: String,
    /// Whose it was.
    pub by: String,
}

/// What sayings on one work come to: first every looks right on `withdrawn`, those `undone` and all
/// of a person's own on `mine` go, then `verdicts` are kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Said {
    /// The verdicts given, one per picture.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verdicts: Vec<Verdict>,
    /// The pictures whose every verdict, and early yes, was taken back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub withdrawn: Vec<Named>,
    /// The verdicts a person took back of their own, with nothing else on those pictures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub undone: Vec<Undone>,
    /// The pictures of which a person took back everything of their own, and nothing else.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mine: Vec<Mine>,
    /// The notes the verdicts resolved, as they are now.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resolved: Vec<Note>,
    /// The notes that let go of a picture and stay open on the others, as they are now.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub narrowed: Vec<Note>,
}

/// One saying the host takes: the verdict it gives, or the picture it takes every verdict back of.
#[derive(Clone, Debug, PartialEq)]
pub enum Taken {
    /// Looks right.
    Right(Verdict),
    /// Taken back.
    Back(Named),
    /// The person's own taken back, and nothing else.
    Own(Undone),
    /// Everything of the person's own on the picture taken back, also what they said of it before in
    /// the same ask.
    Mine(Mine),
}

impl Said {
    /// What `taken` come to, in order, on a work whose open notes are `open`: a looks right settles
    /// the notes made on its picture and has the others on it let go of it
    /// (`Note::looks_right_on`), and one taken back later leaves them settled, as each said alone.
    pub fn of(taken: impl IntoIterator<Item = Taken>, mut open: Vec<Note>) -> Said {
        let mut verdicts = BTreeMap::new();
        let mut withdrawn = BTreeSet::new();
        let mut undone = Vec::new();
        let mut mine = BTreeSet::new();
        let mut resolved = Vec::new();
        let mut narrowed = BTreeSet::new();
        for one in taken {
            let verdict = match one {
                Taken::Back(named) => {
                    verdicts.remove(&named);
                    withdrawn.insert(named);
                    continue;
                }
                Taken::Own(own) => {
                    undone.push(own);
                    continue;
                }
                Taken::Mine(own) => {
                    // One ask is one person's, so what it said of the picture is theirs.
                    verdicts.remove(&Named {
                        check: own.check.clone(),
                        picture: own.picture.clone(),
                    });
                    mine.insert(own);
                    continue;
                }
                Taken::Right(verdict) => verdict,
            };
            open.retain_mut(|note| {
                if !note.on(&verdict.check, &verdict.picture) {
                    return true;
                }
                if let Some(left) = note.looks_right_on(&verdict.picture) {
                    narrowed.insert(left.id.clone());
                    *note = left;
                    return true;
                }
                note.state = NoteState::Resolved;
                note.resolved_by = Some(verdict.by.clone());
                narrowed.remove(&note.id);
                resolved.push(note.clone());
                false
            });
            let named = Named {
                check: verdict.check.clone(),
                picture: verdict.picture.clone(),
            };
            verdicts.insert(named, verdict);
        }
        Said {
            verdicts: verdicts.into_values().collect(),
            withdrawn: withdrawn.into_iter().collect(),
            undone,
            mine: mine.into_iter().collect(),
            resolved,
            narrowed: open
                .into_iter()
                .filter(|note| narrowed.contains(&note.id))
                .collect(),
        }
    }

    /// Whether nothing came of it.
    pub fn is_empty(&self) -> bool {
        self.verdicts.is_empty()
            && self.withdrawn.is_empty()
            && self.undone.is_empty()
            && self.mine.is_empty()
    }

    /// What pages hear of it. One saying alone is the event a page opened before asks held several
    /// knows too.
    pub fn change(mut self) -> WorkChange {
        match (self.verdicts.len(), self.withdrawn.len()) {
            _ if !self.undone.is_empty() || !self.mine.is_empty() => WorkChange::Said(self),
            (1, 0) => WorkChange::Verdict {
                verdict: self.verdicts.remove(0),
                resolved: self.resolved,
                narrowed: self.narrowed,
            },
            (0, 1) if self.resolved.is_empty() && self.narrowed.is_empty() => {
                let Named { check, picture } = self.withdrawn.remove(0);
                WorkChange::Withdrawn { check, picture }
            }
            _ => WorkChange::Said(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::{Region, Side};

    fn right(picture: &str, at: f64) -> Taken {
        Taken::Right(Verdict {
            check: "screens".into(),
            picture: picture.into(),
            key: format!("{picture} shows"),
            by: "writer".into(),
            at,
            run: "r1".into(),
            head: "aaa".into(),
        })
    }

    fn named(picture: &str) -> Named {
        Named {
            check: "screens".into(),
            picture: picture.into(),
        }
    }

    fn note(id: &str, picture: &str, also: &[&str]) -> Note {
        Note {
            id: id.into(),
            check: "screens".into(),
            picture: picture.into(),
            run: "r1".into(),
            head: "aaa".into(),
            side: Side::After,
            region: Region {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            time: None,
            words: "Too tight".into(),
            by: "writer".into(),
            at: 1.0,
            state: NoteState::Open,
            resolved_by: None,
            link: None,
            also: also.iter().map(|p| (*p).to_owned()).collect(),
        }
    }

    fn pictures(said: &Said) -> Vec<&str> {
        said.verdicts.iter().map(|v| v.picture.as_str()).collect()
    }

    #[test]
    fn a_looks_right_taken_back_leaves_no_verdict_and_its_note_settled() {
        let said = Said::of(
            [right("a", 1.0), Taken::Back(named("a"))],
            vec![note("n1", "a", &[])],
        );
        assert!(said.verdicts.is_empty(), "{said:?}");
        assert_eq!(said.withdrawn, [named("a")]);
        assert_eq!(said.resolved.len(), 1, "{said:?}");
        assert_eq!(said.resolved[0].resolved_by.as_deref(), Some("writer"));
    }

    #[test]
    fn taking_back_ones_own_is_of_that_verdict_alone() {
        let own = Undone {
            check: "screens".into(),
            picture: "a".into(),
            key: "a shows".into(),
            by: "writer".into(),
        };
        let said = Said::of([Taken::Own(own.clone())], vec![note("n1", "a", &[])]);
        assert_eq!(said.undone, [own]);
        assert!(!said.is_empty(), "{said:?}");
        // Neither every verdict on the picture, nor its early yes.
        assert!(said.withdrawn.is_empty(), "{said:?}");
        assert!(matches!(said.change(), WorkChange::Said(_)));
    }

    #[test]
    fn ones_own_taken_back_beside_one_other_saying_is_heard_too() {
        let own = Undone {
            check: "screens".into(),
            picture: "film".into(),
            key: "film showed".into(),
            by: "writer".into(),
        };
        for beside in [right("a", 1.0), Taken::Back(named("a"))] {
            let change = Said::of([beside, Taken::Own(own.clone())], vec![]).change();
            let WorkChange::Said(said) = change else {
                panic!("the film's is lost: {change:?}");
            };
            assert_eq!(said.undone, [own.clone()], "the film's own");
        }
    }

    #[test]
    fn a_looks_right_given_again_after_an_undo_stands() {
        let said = Said::of(
            [right("a", 1.0), Taken::Back(named("a")), right("a", 2.0)],
            vec![],
        );
        assert_eq!(pictures(&said), ["a"]);
        assert_eq!(said.verdicts[0].at, 2.0);
        // What stood before the ask goes first, on whatever content it was.
        assert_eq!(said.withdrawn, [named("a")]);
    }

    #[test]
    fn a_note_on_several_pictures_lets_go_of_each_and_is_settled_by_its_own() {
        let shared = || vec![note("n1", "a", &["b", "c"]), note("n2", "z", &[])];
        let said = Said::of([right("b", 1.0)], shared());
        assert_eq!(said.narrowed.len(), 1, "{said:?}");
        assert_eq!(said.narrowed[0].also, ["c"]);
        assert!(said.resolved.is_empty(), "{said:?}");

        let said = Said::of([right("b", 1.0), right("a", 1.0)], shared());
        assert!(said.narrowed.is_empty(), "{said:?}");
        assert_eq!(said.resolved.len(), 1, "{said:?}");
        assert_eq!(said.resolved[0].id, "n1");
    }

    #[test]
    fn one_saying_alone_is_the_event_older_pages_know() {
        let one = Said::of([right("a", 1.0)], vec![]).change();
        assert!(matches!(one, WorkChange::Verdict { .. }), "{one:?}");
        let back = Said::of([Taken::Back(named("a"))], vec![]).change();
        assert!(matches!(back, WorkChange::Withdrawn { .. }), "{back:?}");
        let two = Said::of([right("a", 1.0), right("b", 1.0)], vec![]).change();
        assert!(matches!(two, WorkChange::Said(_)), "{two:?}");
        // What it settled is said too.
        let settled = Said::of(
            [right("a", 1.0), Taken::Back(named("a"))],
            vec![note("n1", "a", &[])],
        );
        assert!(matches!(settled.change(), WorkChange::Said(_)));
    }
}
