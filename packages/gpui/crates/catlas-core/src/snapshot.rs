use super::*;
use im::ordmap::DiffItem;

// A step transforms its predecessor, so an unchanged entity is stored only once.
#[derive(Serialize, Deserialize)]
enum Step {
    Put(Entity),
    Remove(Id),
}

#[derive(Serialize, Deserialize)]
pub struct EditorSnapshot {
    base: Graph,
    timeline: Vec<Vec<Step>>,
    cursor: usize,
    next: i64,
    selected: Option<Id>,
    mode: Option<Kind>,
    draft: Vec<Vertex>,
    feature: Option<String>,
}

impl Editor {
    pub fn snapshot(&self) -> EditorSnapshot {
        let mut prev = &self.base;
        let timeline = self
            .undo
            .iter()
            .chain([&self.graph])
            .chain(self.redo.iter().rev())
            .map(|graph| {
                let steps = prev
                    .0
                    .diff(&graph.0)
                    .map(|item| match item {
                        DiffItem::Add(_, e) | DiffItem::Update { new: (_, e), .. } => {
                            Step::Put(e.clone())
                        }
                        DiffItem::Remove(id, _) => Step::Remove(*id),
                    })
                    .collect();
                prev = graph;
                steps
            })
            .collect();
        EditorSnapshot {
            base: self.base.clone(),
            timeline,
            cursor: self.undo.len(),
            next: self.next,
            selected: self.selected,
            mode: self.mode,
            draft: self.draft.clone(),
            feature: self
                .preset
                .and_then(|i| FEATURES.get(i))
                .map(|f| f.id.clone()),
        }
    }
}

impl EditorSnapshot {
    pub fn restore(self) -> Option<Editor> {
        if self.cursor >= self.timeline.len() || self.next > 0 || self.next == i64::MIN {
            return None;
        }
        let mut graph = self.base.clone();
        let mut states = Vec::new();
        for changes in self.timeline {
            for step in changes {
                match step {
                    Step::Put(e) => {
                        if e.id < self.next {
                            return None;
                        }
                        graph.put(e)
                    }
                    Step::Remove(id) => {
                        graph.0.remove(&id)?;
                    }
                }
            }
            states.push(graph.clone());
        }
        let mut redo = states.split_off(self.cursor + 1);
        redo.reverse();
        let preset = match self.feature {
            Some(id) => Some(FEATURES.iter().position(|f| f.id == id)?),
            None => None,
        };
        let mut editor = Editor {
            base: self.base,
            graph: states.pop()?,
            undo: states,
            redo,
            selected: self.selected,
            mode: self.mode,
            next: self.next,
            draft: self.draft,
            preset,
        };
        editor.repair();
        Some(editor)
    }
}
