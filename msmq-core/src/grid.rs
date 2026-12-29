//! Queue view state contains presentation settings only, never message payloads.
use crate::{Error, Header, Result, column::Column};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

pub const HEADINGS: [&str; 13] = [
    "Msg #",
    "Label",
    "Body size",
    "Sent Time",
    "Priority",
    "Id",
    "Lookup Id",
    "Arrived",
    "Correlation Id",
    "Delivery",
    "Class",
    "AppSpecific",
    "Extension",
];
pub const CUSTOM: usize = HEADINGS.len();
pub const LIMITS: [usize; 5] = [10, 100, 500, 1000, 10000];
pub const INTERVALS: [u64; 6] = [1, 5, 10, 15, 30, 60];
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct View {
    pub columns: Vec<usize>,
    pub filters: BTreeMap<usize, String>,
    pub any: bool,
    #[serde(default)]
    pub alternatives: Vec<BTreeMap<usize, String>>,
    #[serde(default)]
    pub viewer: Option<(bool, usize, usize)>,
    pub sort: Option<(usize, bool)>,
    pub custom: Vec<(String, String)>,
    pub limit: usize,
    pub auto: bool,
    pub seconds: u64,
    pub pretty: bool,
    #[serde(default)]
    pub compression: crate::compression::Compression,
    #[serde(default)]
    pub group: Option<usize>,
}
impl Default for View {
    fn default() -> Self {
        Self {
            columns: (0..6).collect(),
            filters: BTreeMap::new(),
            any: false,
            alternatives: vec![],
            viewer: None,
            sort: None,
            custom: vec![],
            limit: 500,
            auto: false,
            seconds: 10,
            pretty: true,
            compression: Default::default(),
            group: None,
        }
    }
}
pub fn timestamp(seconds: u64) -> String {
    let Ok(dt) = time::OffsetDateTime::from_unix_timestamp(seconds.try_into().unwrap_or(i64::MAX))
    else {
        return String::new();
    };
    format!(
        "{:02}.{:02}.{:04} {:02}:{:02}:{:02}",
        dt.day(),
        dt.month() as u8,
        dt.year(),
        dt.hour(),
        dt.minute(),
        dt.second()
    )
}
pub fn clock() -> String {
    timestamp(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    )
    .split_whitespace()
    .last()
    .unwrap_or_default()
    .into()
}
pub fn human(n: u32) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.)
    } else {
        format!("{:.2} MB", n as f64 / 1048576.)
    }
}
pub fn hex(id: &[u8]) -> String {
    id.iter().map(|b| format!("{b:02X}")).collect()
}
pub fn cell(h: &Header, index: usize, col: usize, extras: &[String]) -> String {
    match col {
        0 => (index + 1).to_string(),
        1 => h.label.clone(),
        2 => human(h.size),
        3 => timestamp(h.sent.into()),
        4 => [
            "Lowest",
            "Very low",
            "Low",
            "Normal",
            "Above normal",
            "High",
            "Very high",
            "Highest",
        ]
        .get(h.priority as usize)
        .unwrap_or(&"?")
        .to_string(),
        5 => hex(&h.key.id),
        6 => h.key.lookup.to_string(),
        7 => timestamp(h.arrived.into()),
        8 => hex(&h.correlation),
        9 => if h.delivery == 1 {
            "Recoverable"
        } else {
            "Express"
        }
        .into(),
        10 => format!("0x{:04X}", h.class),
        11 => h.app_specific.to_string(),
        12 => human(h.extension_size),
        _ => extras.get(col - CUSTOM).cloned().unwrap_or_default(),
    }
}
pub(crate) fn number(h: &Header, i: usize, c: usize) -> Option<u64> {
    Some(match c {
        0 => i as u64 + 1,
        2 => h.size.into(),
        3 => h.sent.into(),
        4 => h.priority.into(),
        6 => h.key.lookup,
        7 => h.arrived.into(),
        9 => h.delivery.into(),
        10 => h.class.into(),
        11 => h.app_specific.into(),
        12 => h.extension_size.into(),
        _ => return None,
    })
}
pub fn matches(value: &str, pattern: &str, n: Option<u64>) -> bool {
    let pattern = pattern.trim();
    if let Some(n) = n {
        for op in [">=", "<=", ">", "<", "=", "!="] {
            if let Some(rest) = pattern.strip_prefix(op)
                && let Ok(b) = rest.trim().parse::<u64>()
            {
                return match op {
                    ">=" => n >= b,
                    "<=" => n <= b,
                    ">" => n > b,
                    "<" => n < b,
                    "=" => n == b,
                    _ => n != b,
                };
            }
        }
    }
    let value = value.to_lowercase();
    let pattern = pattern.to_lowercase();
    if let Some(exact) = pattern.strip_prefix('=') {
        return value == exact;
    }
    if let Some(exact) = pattern.strip_prefix("!=") {
        return value != exact;
    }
    let mut tail = value.as_str();
    for part in pattern.split('%') {
        let Some((_, rest)) = tail.split_once(part) else {
            return false;
        };
        tail = rest;
    }
    true
}
impl View {
    pub fn validate(&self) -> Result<()> {
        let end = CUSTOM + self.custom.len();
        if self.alternatives.len() > 8
            || self
                .alternatives
                .iter()
                .any(|g| g.iter().any(|(k, v)| *k >= end || v.len() > 256))
            || self.viewer.is_some_and(|(_, b, x)| b > 10 || x > 8)
            || self.custom.len() > 6
            || self.group.is_some_and(|c| c >= end)
            || self.columns.is_empty()
            || self.columns.len() > end
            || self
                .columns
                .iter()
                .enumerate()
                .any(|(i, c)| *c >= end || self.columns[..i].contains(c))
            || self
                .filters
                .iter()
                .any(|(c, p)| *c >= end || p.len() > 1024)
            || self.sort.is_some_and(|(c, _)| c >= end)
            || !LIMITS.contains(&self.limit)
            || !INTERVALS.contains(&self.seconds)
            || self
                .custom
                .iter()
                .any(|(s, _)| s.trim().is_empty() || s.len() > 64)
        {
            return Err(Error::Refused("Invalid view or column definition"));
        }
        for (_, q) in &self.custom {
            Column::parse(q)?;
        }
        Ok(())
    }
    pub fn join_columns(&self, other: &View) -> Result<View> {
        let mut merged = self.clone();
        for &c in &other.columns {
            let k = if c < CUSTOM {
                c
            } else {
                let value = &other.custom[c - CUSTOM];
                CUSTOM
                    + merged
                        .custom
                        .iter()
                        .position(|v| v == value)
                        .unwrap_or_else(|| {
                            merged.custom.push(value.clone());
                            merged.custom.len() - 1
                        })
            };
            if !merged.columns.contains(&k) {
                merged.columns.push(k);
            }
        }
        merged.validate()?;
        Ok(merged)
    }
    pub fn name(&self, c: usize) -> &str {
        if c < CUSTOM {
            HEADINGS[c]
        } else {
            self.custom.get(c - CUSTOM).map_or("?", |v| v.0.as_str())
        }
    }
    pub fn includes(&self, h: &Header, index: usize, extras: &[String], query: &str) -> bool {
        if !query.is_empty()
            && ![1, 5, 6]
                .into_iter()
                .any(|c| matches(&cell(h, index, c, extras), query, None))
            && !extras.iter().any(|v| matches(v, query, None))
        {
            return false;
        }
        if self
            .alternatives
            .iter()
            .any(|g| g.values().any(|s| !s.is_empty()))
            && !self.alternatives.iter().any(|g| {
                g.values().any(|s| !s.is_empty())
                    && g.iter().all(|(&c, p)| {
                        p.is_empty() || matches(&cell(h, index, c, extras), p, number(h, index, c))
                    })
            })
        {
            return false;
        }
        let mut rules = self
            .filters
            .iter()
            .filter(|(_, p)| !p.is_empty())
            .map(|(&c, p)| matches(&cell(h, index, c, extras), p, number(h, index, c)))
            .peekable();
        rules.peek().is_none()
            || if self.any {
                rules.any(|r| r)
            } else {
                rules.all(|r| r)
            }
    }
    pub fn indices(
        &self,
        rows: &[Header],
        values: &[Vec<String>],
        page: usize,
        query: &str,
    ) -> Vec<usize> {
        let extra = |i: usize| values.get(i).map_or(&[][..], Vec::as_slice);
        let base = self.limit * page;
        let mut indices: Vec<usize> = rows
            .iter()
            .enumerate()
            .filter_map(|(i, h)| self.includes(h, base + i, extra(i), query).then_some(i))
            .collect();
        if let Some((c, desc)) = self.sort {
            if rows.first().and_then(|h| number(h, 0, c)).is_some() {
                indices.sort_by_key(|&i| number(&rows[i], base + i, c))
            } else {
                if let Some(c) = self.group {
                    indices.sort_by_cached_key(|&i| cell(&rows[i], base + i, c, extra(i)));
                }
                indices
                    .sort_by_cached_key(|&i| cell(&rows[i], base + i, c, extra(i)).to_lowercase())
            }
            if desc {
                indices.reverse()
            }
        }
        if let Some(c) = self.group {
            indices.sort_by_cached_key(|&i| cell(&rows[i], base + i, c, extra(i)));
        }
        indices
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn column_filters_and_selection_preserve_identity() {
        let mut v = View::default();
        let rows: Vec<_> = ["A–17", "B", "a–017"]
            .into_iter()
            .enumerate()
            .map(|(i, s)| Header {
                label: s.into(),
                size: 1000 - i as u32,
                ..Default::default()
            })
            .collect();
        v.filters.insert(1, "a%17".into());
        v.sort = Some((2, false));
        assert_eq!(v.indices(&rows, &[], 0, ""), [2, 0]);
        v.filters.insert(2, ">=999".into());
        assert_eq!(v.indices(&rows, &[], 0, ""), [0]);
        v.any = true;
        assert_eq!(v.indices(&rows, &[], 0, ""), [2, 1, 0]);
        assert_eq!(rows[0].label, "A–17");
    }
    #[test]
    fn saved_view_is_checked_before_use() {
        let mut v = View::default();
        v.custom.push(("id".into(), "$.id".into()));
        v.columns.push(CUSTOM);
        v.validate().unwrap();
        assert_eq!(v.name(CUSTOM), "id");
        v.columns.push(CUSTOM);
        assert!(v.validate().is_err());
        assert_eq!(timestamp(0), "01.01.1970 00:00:00")
    }
}

pub fn folder(path: &str, kind: &str, pattern: &str) -> bool {
    let mut include = false;
    let mut has_includes = false;
    let mut excluded = false;
    for rule in pattern.split('|').map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(name) = rule.strip_prefix('+') {
            if path.eq_ignore_ascii_case(name) {
                return true;
            }
            has_includes = true;
            continue;
        }
        let (exclude, s) = rule.strip_prefix('!').map_or((false, rule), |s| (true, s));
        let hit = if let Some(group) = s.strip_prefix('@') {
            group.eq_ignore_ascii_case(kind)
        } else {
            matches(path, s, None)
        };
        if exclude {
            excluded |= hit
        } else {
            has_includes = true;
            include |= hit
        }
    }
    !excluded && (include || !has_includes)
}

#[test]
fn group_and_view_rules() {
    assert!(folder("a", "Private", "@Private|!b"));
    assert!(!folder("b", "Private", "@Private|!b"));
    assert!(folder("b", "Journal", "@Private|!b|+b"));
    let mut v = View {
        alternatives: vec![
            BTreeMap::from([(1, "a".to_owned()), (2, ">5".into())]),
            BTreeMap::from([(1, "=z".into())]),
        ],
        ..Default::default()
    };
    let mut h = Header {
        label: "a".into(),
        ..Default::default()
    };
    assert!(!v.includes(&h, 0, &[], ""));
    h.size = 7;
    assert!(v.includes(&h, 0, &[], ""));
    h.label = "z".into();
    h.size = 0;
    assert!(v.includes(&h, 0, &[], ""));
    v.columns.push(9);
    assert!(
        View::default()
            .join_columns(&v)
            .unwrap()
            .columns
            .contains(&9)
    );
}
