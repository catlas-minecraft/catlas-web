use catlas_api_client::{HistoryEntity, Point};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, PartialEq)]
pub struct Snapshot {
    pub entity: HistoryEntity,
    pub paths: Vec<Vec<Point>>,
    pub incomplete: bool,
}

pub struct Change {
    pub before: Option<Snapshot>,
    pub after: Option<Snapshot>,
}

impl Change {
    pub fn entity(&self) -> &HistoryEntity {
        &self.after.as_ref().or(self.before.as_ref()).unwrap().entity
    }

    pub fn action(&self) -> &'static str {
        match (&self.before, &self.after) {
            (None, _) => "+ Added",
            (_, None) => "- Deleted",
            _ if !self.entity().direct => "~ Reshaped",
            _ => "~ Modified",
        }
    }
}

type Key<'a> = (&'a str, i64, bool);

// Resolve only the supplied side. Never bridge missing way vertices or
// substitute a live editor entity. Relations may share members or cycle.
fn snapshot(root: &HistoryEntity, graph: &HashMap<Key<'_>, &HistoryEntity>) -> Snapshot {
    let mut paths = vec![];
    let mut incomplete = false;
    let mut stack = vec![root];
    let mut seen = HashSet::new();
    while let Some(e) = stack.pop() {
        if !seen.insert((e.kind.as_str(), e.id)) {
            continue;
        }
        let children = e.members.iter().map(|m| {
            graph
                .get(&(m.member_type.as_str(), m.member_id, e.after))
                .copied()
        });
        match e.kind.as_str() {
            "node" => {
                if let Some(p) = e.geom {
                    paths.push(vec![p]);
                } else {
                    incomplete = true;
                }
            }
            "way" => match children.map(|n| n?.geom).collect::<Option<Vec<_>>>() {
                Some(line) if line.len() >= 2 => paths.push(line),
                _ => incomplete = true,
            },
            _ => {
                for member in children.rev() {
                    if let Some(child) = member {
                        stack.push(child)
                    } else {
                        incomplete = true;
                    }
                }
            }
        }
    }
    Snapshot {
        entity: root.clone(),
        paths,
        incomplete,
    }
}

pub fn changes(rows: &[HistoryEntity]) -> Vec<Change> {
    let graph = rows
        .iter()
        .map(|r| ((r.kind.as_str(), r.id, r.after), r))
        .collect();
    let mut result = BTreeMap::new();
    for row in rows.iter().filter(|r| r.affected) {
        let change = result.entry((row.kind.as_str(), row.id)).or_insert(Change {
            before: None,
            after: None,
        });
        let side = if row.after {
            &mut change.after
        } else {
            &mut change.before
        };
        *side = Some(snapshot(row, &graph));
    }
    result
        .into_values()
        .filter(|c| {
            c.entity().direct
                || c.before.as_ref().map(|s| &s.paths) != c.after.as_ref().map(|s| &s.paths)
        })
        .collect()
}
