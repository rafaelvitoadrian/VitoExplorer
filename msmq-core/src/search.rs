//! Keep one ordered window while scanning a queue of arbitrary length.
use crate::{
    Header,
    grid::{View, cell, number},
};
use std::{cmp::Reverse, collections::BTreeMap};

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Value {
    Number(u64),
    Text(String),
}
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Order {
    Asc(Value),
    Desc(Reverse<Value>),
}
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Position {
    pub group: String,
    order: Order,
    pub index: usize,
}

#[derive(Clone, Debug, Default)]
pub enum Page {
    #[default]
    First,
    After(Position),
    Before(Position),
}

pub struct Window {
    pub rows: BTreeMap<Position, Header>,
    pub earlier: usize,
    pub later: usize,
    page: Page,
}
impl Window {
    pub fn new(page: Page) -> Self {
        Self {
            page,
            rows: BTreeMap::new(),
            earlier: 0,
            later: 0,
        }
    }
    pub fn insert(&mut self, view: &View, index: usize, header: Header, extras: &[String]) {
        let display = |col| cell(&header, index, col, extras);
        let group = view.group.map(display).unwrap_or_default();
        let (column, descending) = view.sort.unwrap_or((0, false));
        let value = number(&header, index, column)
            .map(Value::Number)
            .unwrap_or_else(|| Value::Text(display(column).to_lowercase()));
        let order = if descending {
            Order::Desc(Reverse(value))
        } else {
            Order::Asc(value)
        };
        let key = Position {
            group,
            order,
            index,
        };
        match &self.page {
            Page::After(last) if &key <= last => self.earlier += 1,
            Page::Before(first) if &key >= first => self.later += 1,
            _ => {
                self.rows.insert(key, header);
                if self.rows.len() > view.limit {
                    if matches!(self.page, Page::Before(_)) {
                        self.rows.pop_first();
                        self.earlier += 1;
                    } else {
                        self.rows.pop_last();
                        self.later += 1;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn global_paging_preserves_groups_and_numeric_order_across_ties() {
        let view = View {
            limit: 500,
            group: Some(1),
            sort: Some((2, true)),
            ..Default::default()
        };
        let scan = |page| {
            let mut window = Window::new(page);
            for index in 0..10_017 {
                let row = Header {
                    label: format!("group{}", index % 2),
                    size: (index % 41) as u32,
                    ..Default::default()
                };
                window.insert(&view, index, row, &[]);
            }
            window
        };
        let mut page = Page::First;
        let mut seen = Vec::new();
        let mut previous = vec![];
        loop {
            let window = scan(page);
            assert_eq!(window.earlier, seen.len());
            if !previous.is_empty() {
                let back = scan(Page::Before(
                    window.rows.first_key_value().unwrap().0.clone(),
                ));
                assert_eq!(back.rows.into_keys().collect::<Vec<_>>(), previous);
            }
            previous = window.rows.into_keys().collect();
            seen.extend(previous.iter().map(|key| key.index));
            if window.later == 0 {
                break;
            }
            page = Page::After(previous.last().unwrap().clone());
        }
        let mut expected: Vec<_> = (0..10_017).collect();
        expected.sort_by_key(|i| (i % 2, Reverse(i % 41)));
        assert_eq!(seen, expected);
    }
}
