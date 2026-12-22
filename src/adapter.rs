//! The memory-transfer text adapter — slice 2, part 3.
//!
//! Parses the pasted transfer text assistants exchange today (the
//! standard memory-export prompt's reply shape) into `episode`
//! records, per the transfer fixture's README, spec §10's adapter
//! mapping, and RFC-0003 §4. The rules below are derived from those
//! texts and proven byte-for-byte against the published fixture
//! (`Conformance/fixtures/transfer/`):
//!
//! - Only fenced code blocks are read; surrounding prose is
//!   ignored. `transfer_line` counts lines inside the fence from 1,
//!   blank lines and headers included.
//! - Entry shapes: `[<date>] <sep> <text>`, a bare ISO date
//!   `<date> <sep> <text>` (separator one of `-`, `–`, `—`), a
//!   `- ` bullet, a `1. ` numbered line, or a bare text line. A
//!   markdown header (`## …`) or an ALL-CAPS line opens a section:
//!   following entries carry it as their single `categories` entry
//!   and as `transfer_section`.
//! - An indented line continues the open entry; the continuation
//!   is stripped and joined with `\n`. `summary` is the content's
//!   first line; `details` is the whole content.
//! - Dates: `YYYY-MM-DD`, or `Month YYYY` (first of the month).
//!   Anything else in the bracket (e.g. `date unknown`) is kept
//!   verbatim in `transfer_date_raw` but leaves the entry undated.
//!   A dated entry's `eventTime` / `mentionTime` are the date at
//!   00:00:00Z; an undated entry's are `now`. `ingestionTime` is
//!   always `now`.
//! - The id is deterministic: `tx_<sha256[:24]>` of
//!   `"<parsed date or empty>\n<full content>"`. A repeated entry
//!   therefore derives the same id and collapses — first
//!   occurrence wins.
//! - Every transfer episode carries the RFC-0003 provenance pair
//!   `claimClass: imported`, `assertedBy: agent:<source>`, plus the
//!   fixture's fixed field set (confidence 0.7, importance 0.5,
//!   `sourceType: note`, and the schema's required defaults) and
//!   `transfer_source` / `transfer_line` metadata, with
//!   `transfer_date_raw` / `transfer_section` present only when the
//!   source line carried them.

use crate::sha256_hex;
use serde_json::{Map, Value};
use std::collections::HashSet;

/// Format epoch seconds as an RFC 3339 UTC timestamp with whole
/// seconds (the §1.1 timestamp shape).
pub fn rfc3339_from_epoch(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Days-from-civil inverse (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

const MONTHS: &[&str] = &[
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// Parse a raw transfer date: `YYYY-MM-DD`, or `Month YYYY` in
/// full or abbreviated English. Returns `YYYY-MM-DD`.
fn parse_date(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let b = raw.as_bytes();
    if b.len() == 10 && b[4] == b'-' && b[7] == b'-' {
        let (y, m, d) = (&raw[0..4], &raw[5..7], &raw[8..10]);
        let (mi, di): (u32, u32) = (m.parse().ok()?, d.parse().ok()?);
        if y.parse::<u32>().is_ok() && (1..=12).contains(&mi) && (1..=31).contains(&di) {
            return Some(raw.to_string());
        }
        return None;
    }
    let mut parts = raw.split_whitespace();
    let month = parts.next()?;
    let year = parts.next()?;
    if parts.next().is_some() || year.len() != 4 || year.parse::<u32>().is_err() {
        return None;
    }
    let mkey = month.to_lowercase();
    let mkey = mkey.get(0..3)?;
    let idx = MONTHS.iter().position(|m| *m == mkey)?;
    Some(format!("{year}-{:02}-01", idx + 1))
}

fn is_separator(c: char) -> bool {
    matches!(c, '-' | '\u{2013}' | '\u{2014}')
}

/// One parsed entry before it becomes an episode.
struct Entry {
    line_no: usize,
    date_raw: Option<String>,
    section: Option<String>,
    content_lines: Vec<String>,
}

/// Parse transfer text into episode records, sorted by id (the
/// order a store returns them in), duplicates collapsed by id.
pub fn parse_transfer_episodes(text: &str, source: &str, now_epoch: i64) -> Vec<Value> {
    let now = rfc3339_from_epoch(now_epoch);
    let mut entries: Vec<Entry> = Vec::new();
    let mut section: Option<String> = None;
    let mut current: Option<Entry> = None;
    let mut in_fence = false;
    let mut line_no = 0usize;

    let flush = |current: &mut Option<Entry>, entries: &mut Vec<Entry>| {
        if let Some(e) = current.take() {
            entries.push(e);
        }
    };

    for raw_line in text.lines() {
        let line = raw_line;
        if line.trim_start().starts_with("```") {
            flush(&mut current, &mut entries);
            in_fence = !in_fence;
            line_no = 0;
            continue;
        }
        if !in_fence {
            continue;
        }
        line_no += 1;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            flush(&mut current, &mut entries);
            continue;
        }
        // Markdown header: a section opens.
        if let Some(rest) = markdown_header(trimmed) {
            flush(&mut current, &mut entries);
            section = Some(rest);
            continue;
        }
        // Indented continuation of the open entry.
        if (line.starts_with(' ') || line.starts_with('\t')) && current.is_some() {
            current
                .as_mut()
                .expect("entry open")
                .content_lines
                .push(trimmed.to_string());
            continue;
        }
        // Bracketed date: [<raw>] <sep> <content>
        if let Some((date_raw, content)) = bracket_entry(trimmed) {
            flush(&mut current, &mut entries);
            current = Some(Entry {
                line_no,
                date_raw: Some(date_raw),
                section: section.clone(),
                content_lines: vec![content],
            });
            continue;
        }
        // Bare ISO date: <date> <sep> <content>
        if let Some((date_raw, content)) = bare_date_entry(trimmed) {
            flush(&mut current, &mut entries);
            current = Some(Entry {
                line_no,
                date_raw: Some(date_raw),
                section: section.clone(),
                content_lines: vec![content],
            });
            continue;
        }
        // Bullet: - <content>
        if let Some(content) = bullet_entry(trimmed) {
            flush(&mut current, &mut entries);
            current = Some(Entry {
                line_no,
                date_raw: None,
                section: section.clone(),
                content_lines: vec![content],
            });
            continue;
        }
        // Numbered: 1. <content>
        if let Some(content) = numbered_entry(trimmed) {
            flush(&mut current, &mut entries);
            current = Some(Entry {
                line_no,
                date_raw: None,
                section: section.clone(),
                content_lines: vec![content],
            });
            continue;
        }
        // ALL-CAPS line: a section opens.
        if is_all_caps(trimmed) {
            flush(&mut current, &mut entries);
            section = Some(trimmed.to_string());
            continue;
        }
        // A bare text line opens an undated entry.
        flush(&mut current, &mut entries);
        current = Some(Entry {
            line_no,
            date_raw: None,
            section: section.clone(),
            content_lines: vec![trimmed.to_string()],
        });
    }
    flush(&mut current, &mut entries);

    let mut seen: HashSet<String> = HashSet::new();
    let mut episodes: Vec<Value> = Vec::new();
    for e in entries {
        let ep = build_episode(&e, source, &now);
        let id = ep
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if seen.insert(id) {
            episodes.push(ep);
        }
    }
    episodes.sort_by(|a, b| {
        a.get("id")
            .and_then(Value::as_str)
            .cmp(&b.get("id").and_then(Value::as_str))
    });
    episodes
}

fn markdown_header(trimmed: &str) -> Option<String> {
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
        let rest = trimmed[hashes..].trim();
        if !rest.is_empty() {
            return Some(rest.to_string());
        }
    }
    None
}

fn is_all_caps(trimmed: &str) -> bool {
    let mut has_alpha = false;
    for c in trimmed.chars() {
        if c.is_alphabetic() {
            has_alpha = true;
            if !c.is_uppercase() {
                return false;
            }
        }
    }
    has_alpha
}

/// `[<raw>] <sep> <content>` — the separator is one of `-`, `–`, `—`.
fn bracket_entry(trimmed: &str) -> Option<(String, String)> {
    let inner_end = trimmed.find(']')?;
    if !trimmed.starts_with('[') {
        return None;
    }
    let raw = &trimmed[1..inner_end];
    let rest = trimmed[inner_end + 1..].trim_start();
    let mut chars = rest.chars();
    let sep = chars.next()?;
    if !is_separator(sep) {
        return None;
    }
    let content = chars.as_str().trim();
    if content.is_empty() {
        return None;
    }
    Some((raw.to_string(), content.to_string()))
}

/// `<YYYY-MM-DD> <sep> <content>`.
fn bare_date_entry(trimmed: &str) -> Option<(String, String)> {
    if trimmed.len() < 11 || !trimmed.is_char_boundary(10) {
        return None;
    }
    let (date, rest) = trimmed.split_at(10);
    parse_date(date)?;
    let rest = rest.trim_start();
    let mut chars = rest.chars();
    let sep = chars.next()?;
    if !is_separator(sep) {
        return None;
    }
    let content = chars.as_str().trim();
    if content.is_empty() {
        return None;
    }
    Some((date.to_string(), content.to_string()))
}

fn bullet_entry(trimmed: &str) -> Option<String> {
    let mut chars = trimmed.chars();
    let first = chars.next()?;
    if first != '-' {
        return None;
    }
    let rest = chars.as_str();
    if !rest.starts_with(' ') {
        return None;
    }
    let content = rest.trim();
    if content.is_empty() {
        None
    } else {
        Some(content.to_string())
    }
}

fn numbered_entry(trimmed: &str) -> Option<String> {
    let dot = trimmed.find('.')?;
    let (num, rest) = trimmed.split_at(dot);
    if num.is_empty() || !num.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let content = rest[1..].trim();
    if content.is_empty() {
        None
    } else {
        Some(content.to_string())
    }
}

fn build_episode(e: &Entry, source: &str, now: &str) -> Value {
    let content = e.content_lines.join("\n");
    let summary = content.split('\n').next().unwrap_or("").to_string();
    let parsed = e.date_raw.as_deref().and_then(parse_date);
    let event = match &parsed {
        Some(d) => format!("{d}T00:00:00Z"),
        None => now.to_string(),
    };
    let id = format!(
        "tx_{}",
        &sha256_hex(format!("{}\n{}", parsed.as_deref().unwrap_or(""), content).as_bytes())
            [..24]
    );
    let mut metadata = Map::new();
    if let Some(raw) = &e.date_raw {
        metadata.insert("transfer_date_raw".into(), Value::String(raw.clone()));
    }
    metadata.insert(
        "transfer_line".into(),
        Value::String(e.line_no.to_string()),
    );
    if let Some(section) = &e.section {
        metadata.insert(
            "transfer_section".into(),
            Value::String(section.clone()),
        );
    }
    metadata.insert(
        "transfer_source".into(),
        Value::String(source.to_string()),
    );
    let categories: Vec<Value> = match &e.section {
        Some(s) => vec![Value::String(s.clone())],
        None => Vec::new(),
    };
    serde_json::json!({
        "accessCount": 0,
        "actors": [],
        "assertedBy": format!("agent:{source}"),
        "categories": categories,
        "claimClass": "imported",
        "confidence": 0.7,
        "details": content,
        "eventTime": event.clone(),
        "extractionState": "done",
        "id": id,
        "importance": 0.5,
        "ingestionTime": now,
        "lifecycleState": "HOT",
        "mentionTime": event,
        "metadata": metadata,
        "pinned": false,
        "sensitivity": "low",
        "sourceType": "note",
        "summary": summary,
        "vaultRefs": [],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_formats() {
        assert_eq!(rfc3339_from_epoch(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(rfc3339_from_epoch(0), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn date_parsing() {
        assert_eq!(parse_date("2025-11-03"), Some("2025-11-03".into()));
        assert_eq!(parse_date("Jan 2026"), Some("2026-01-01".into()));
        assert_eq!(parse_date("January 2026"), Some("2026-01-01".into()));
        assert_eq!(parse_date("date unknown"), None);
    }

    #[test]
    fn id_derivation_matches_fixture() {
        // From the published transfer fixture: the dog entry (line 7,
        // undated) and the concise-answers entry (2025-11-03).
        let dog = "tx_b90facebe577cefe83f1728f";
        let h = sha256_hex("\nHas a dog named Bit.".as_bytes());
        assert_eq!(&h[..24], &dog[3..]);
        let h2 = sha256_hex(
            "2025-11-03\nPrefers concise answers: code first, explanation second.".as_bytes(),
        );
        assert_eq!(&h2[..24], "84967bfa7df993d22a8f5392");
    }
}
