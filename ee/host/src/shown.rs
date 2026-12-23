//! What a local run showed stays as it was: a person may be looking at it, at this run or beside
//! another one, and a local run is the agent's word. So a check's end and the run's done are
//! written only when they say nothing else of what the run already said, asked in the work's room
//! by the queries here. The same end sent again, as a retry does, says nothing else.

use std::collections::BTreeMap;

use fearlezz_proof::early::STILL;
use fearlezz_proof::events::Files;
use fearlezz_proof::look::{Item, Look};

use crate::work::{self, Statement};

/// The paths at which run `?1` named other content than the files in parameter `files` do. Grouped
/// rather than joined: a run names thousands of files, neither side has an index, and the work's
/// room waits meanwhile.
fn swapped(files: &str) -> String {
    format!(
        "SELECT path FROM (SELECT path, sha256 FROM ({}) UNION ALL \
         SELECT key, json_extract(value, '$.sha256') FROM json_each({files})) \
         GROUP BY path HAVING COUNT(DISTINCT sha256) > 1",
        work::files_of("r.id = ?1")
    )
}

/// Answers a row while local run `run` still runs and check `check` may end with `look` and
/// `files`: it did not end before with others, and no other check's end named one of the files
/// with other content.
pub(crate) fn check_keeps(
    run: &str,
    check: &str,
    look: Option<&Look>,
    files: &Files,
) -> worker::Result<Statement> {
    Ok(Statement::new(
        format!(
            "SELECT 1 FROM runs WHERE id = ?1 AND state = 'running' AND NOT EXISTS (SELECT 1 FROM checks \
             WHERE run = ?1 AND id = ?2 AND entry IS NOT NULL AND (look IS NOT ?3 OR files IS NOT ?4)) \
             AND NOT EXISTS ({})",
            swapped("?4")
        ),
        [
            run.into(),
            check.into(),
            look.map(serde_json::to_string).transpose()?.into(),
            serde_json::to_string(files)?.into(),
        ],
    ))
}

/// Answers a row while local run `run` still runs and may end with `looks` and `files`: they have
/// the stills it showed of each check, and the content it showed of every picture. Of the looks
/// only the stills are compared, since a film's many times are read and written again on the way
/// to done, which may move their last digit.
pub(crate) fn done_keeps(run: &str, looks: &[Look], files: &Files) -> worker::Result<Statement> {
    let looks = looks
        .iter()
        .map(|look| {
            let stills: Vec<&Item> = look.items.iter().filter(|i| i.kind == STILL).collect();
            (look.check.as_str(), stills)
        })
        .collect::<BTreeMap<_, _>>();
    Ok(Statement::new(
        format!(
            "SELECT 1 FROM runs WHERE id = ?1 AND state = 'running' AND NOT EXISTS (SELECT 1 FROM checks c \
             JOIN json_each(?2) n ON n.key = c.id \
             WHERE c.run = ?1 AND c.look IS NOT NULL AND json(n.value) IS NOT \
             (SELECT json_group_array(json(value)) FROM json_each(c.look, '$.items') \
             WHERE json_extract(value, '$.kind') = '{STILL}')) \
             AND NOT EXISTS ({} AND path IN (\
             SELECT json_extract(i.value, '$.before') FROM checks c, json_each(c.look, '$.items') i WHERE c.run = ?1 \
             UNION ALL \
             SELECT json_extract(i.value, '$.after') FROM checks c, json_each(c.look, '$.items') i WHERE c.run = ?1))",
            swapped("?3")
        ),
        [
            run.into(),
            serde_json::to_string(&looks)?.into(),
            serde_json::to_string(files)?.into(),
        ],
    ))
}
