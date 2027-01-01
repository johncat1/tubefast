use super::{Cell, Hero, Line, LineKind};
use crate::app::App;
use slint::{Model, ModelRc, VecModel};
use std::rc::Rc;

const BEYOND: f32 = 160.0;
const SLOTS_AT_ONCE: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Gap,
    Heading {
        kicker: &'static str,
        section: usize,
        title: String,
        action: &'static str,
        busy: bool,
        large: bool,
    },
    Items {
        section: usize,
        from: usize,
        count: usize,
        numbered: bool,
    },
    Tiles {
        from: usize,
        count: usize,
    },
    Hero(Box<Hero>),
    Message {
        symbol: &'static str,
        title: String,
        detail: String,
        action: &'static str,
    },
    Ghost,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub kind: LineKind,
    pub y: f32,
    pub height: f32,
    pub columns: usize,
    pub gap: f32,
    pub what: What,
}

#[derive(Default)]
pub struct Plan {
    pub lines: Vec<Spec>,
    pub total: f32,
}

impl Plan {
    pub fn space(&mut self, height: f32) {
        self.total += height;
    }

    pub fn add(&mut self, kind: LineKind, height: f32, (columns, gap): (usize, f32), what: What) {
        self.lines.push(Spec {
            kind,
            y: self.total,
            height,
            columns,
            gap,
            what,
        });
        self.total += height;
    }

    fn seen(&self, top: f32, height: f32) -> std::ops::Range<usize> {
        let first = self.lines.partition_point(|line| line.y + line.height < top - BEYOND);
        let last = self.lines.partition_point(|line| line.y <= top + height + BEYOND);
        first..last.max(first)
    }
}

struct Slot {
    line: Line,
    cells: Rc<VecModel<Cell>>,
}

pub struct Strip {
    pub plan: Plan,
    slots: Vec<Slot>,
    pub model: Rc<VecModel<Line>>,
    pub top: f32,
    pub height: f32,
    pub width: f32,
}

impl Strip {
    pub fn new() -> Self {
        Self {
            plan: Plan::default(),
            slots: Vec::new(),
            model: Rc::new(VecModel::default()),
            top: 0.0,
            height: 0.0,
            width: 0.0,
        }
    }

    pub fn clear(&mut self) {
        self.plan = Plan::default();
        self.slots.clear();
        self.model.set_vec(Vec::new());
    }

    pub fn show(&mut self, app: &App, cells_of: &dyn Fn(&App, &Spec) -> Vec<Cell>) {
        let seen = self.plan.seen(self.top, self.height);
        if seen.len() > self.slots.len() {
            for _ in self.slots.len()..seen.len().next_multiple_of(SLOTS_AT_ONCE) {
                let cells = Rc::new(VecModel::default());
                let line = Line {
                    at: -1,
                    cells: ModelRc::from(cells.clone()),
                    ..Line::default()
                };
                self.model.push(line.clone());
                self.slots.push(Slot { line, cells });
            }
        }
        let count = self.slots.len();
        for at in 0..count {
            let wanted = seen.clone().find(|line| line % count == at);
            let slot = &mut self.slots[at];
            let (line, cells) = match wanted {
                Some(index) => {
                    let spec = &self.plan.lines[index];
                    (line_of(spec, index, &slot.line.cells), cells_of(app, spec))
                }
                None => (
                    Line {
                        at: -1,
                        cells: slot.line.cells.clone(),
                        ..Line::default()
                    },
                    Vec::new(),
                ),
            };
            settle(&slot.cells, cells);
            if line != slot.line {
                slot.line = line.clone();
                self.model.set_row_data(at, line);
            }
        }
    }
}

pub fn settle<T: Clone + PartialEq + 'static>(model: &VecModel<T>, wanted: Vec<T>) {
    if model.row_count() != wanted.len() {
        return model.set_vec(wanted);
    }
    for (at, row) in wanted.into_iter().enumerate() {
        if model.row_data(at).as_ref() != Some(&row) {
            model.set_row_data(at, row);
        }
    }
}

fn line_of(spec: &Spec, index: usize, cells: &ModelRc<Cell>) -> Line {
    let mut line = Line {
        kind: spec.kind,
        at: index as i32,
        y: spec.y,
        height: spec.height,
        columns: spec.columns as i32,
        gap: spec.gap,
        cells: cells.clone(),
        ..Line::default()
    };
    match &spec.what {
        What::Gap | What::Ghost | What::Items { .. } | What::Tiles { .. } => {}
        What::Heading {
            title,
            kicker,
            action,
            busy,
            large,
            ..
        } => {
            (line.title, line.detail, line.action) = (title.into(), (*kicker).into(), (*action).into());
            (line.busy, line.large) = (*busy, *large);
        }
        What::Hero(hero) => line.hero = (**hero).clone(),
        What::Message {
            symbol,
            title,
            detail,
            action,
        } => {
            (line.symbol, line.title) = ((*symbol).into(), title.into());
            (line.detail, line.action) = (detail.into(), (*action).into());
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(count: usize) -> Plan {
        let mut plan = Plan::default();
        for at in 0..count {
            let what = What::Items {
                section: 0,
                from: at,
                count: 1,
                numbered: false,
            };
            plan.add(LineKind::Row, 56.0, (1, 0.0), what);
        }
        plan
    }

    #[test]
    fn only_lines_near_the_view_are_held_however_long_the_list() {
        let plan = rows(5000);
        assert_eq!(plan.total, 5000.0 * 56.0);
        for top in [0.0, 1000.0, 200_000.0, plan.total - 800.0] {
            let seen = plan.seen(top, 800.0);
            assert!(seen.len() <= 22, "{}", seen.len());
            assert!(plan.lines[seen.start].y <= top);
            let last = &plan.lines[seen.end - 1];
            assert!(last.y + last.height >= top + 800.0);
        }
    }

    #[test]
    fn a_line_keeps_its_place_in_the_window_while_the_list_scrolls() {
        let count = 24;
        let plan = rows(200);
        let mut before = vec![None; count];
        for step in 0..40 {
            let mut now = vec![None; count];
            for line in plan.seen(step as f32 * 56.0, 800.0) {
                assert!(now[line % count].replace(line).is_none());
            }
            let changed = now.iter().zip(&before).filter(|(now, before)| now != before).count();
            assert!(step == 0 || changed <= 2);
            before = now;
        }
    }
}
