use super::*;
use quick_xml::{Reader, events::Event};
use serde_json_path::JsonPath;
#[derive(Copy, Clone, Eq, PartialEq)]
pub enum Source {
    Body,
    Label,
    Extension,
}
pub struct Column {
    pub source: Source,
    expression: Expression,
}
enum Expression {
    Json(JsonPath),
    Pattern(regex::Regex),
    Xml(sxd_xpath::XPath),
}
impl Column {
    pub fn parse(query: &str) -> Result<Self> {
        let error = Error::Refused("Gunakan XPath atau JSONPath yang valid, maksimal 512 karakter");
        if query.is_empty() || query.len() > 512 {
            return Err(error);
        }
        let (source, query) = if let Some(q) = query.strip_prefix("label:") {
            (Source::Label, q)
        } else if let Some(q) = query.strip_prefix("extension:") {
            (Source::Extension, q)
        } else {
            (Source::Body, query.strip_prefix("body:").unwrap_or(query))
        };
        if query.is_empty() {
            return Err(error);
        }
        let expression = if let Some(expression) = query.strip_prefix("re:") {
            regex::RegexBuilder::new(expression)
                .size_limit(1024 * 1024)
                .build()
                .map(Expression::Pattern)
                .map_err(|_| error)
        } else if query.starts_with('$') {
            JsonPath::parse(query)
                .map(Expression::Json)
                .map_err(|_| error)
        } else {
            sxd_xpath::Factory::new()
                .build(query)
                .ok()
                .flatten()
                .map(Expression::Xml)
                .ok_or(error)
        }?;
        Ok(Self { source, expression })
    }
    pub fn extract(&self, body: &[u8]) -> Option<String> {
        if body.len() > 65536 {
            return None;
        }
        let input = std::str::from_utf8(body)
            .ok()?
            .trim_start_matches('\u{feff}');
        let text = match &self.expression {
            Expression::Pattern(q) => {
                let captures = q.captures(input)?;
                captures
                    .get(1)
                    .or_else(|| captures.get(0))?
                    .as_str()
                    .to_owned()
            }
            Expression::Json(q) => {
                let value = serde_json::from_str(input).ok()?;
                let v = q.query(&value).first()?;
                v.as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| v.to_string())
            }
            Expression::Xml(q) => {
                let mut reader = Reader::from_str(input);
                let mut depth = 0u32;
                loop {
                    match reader.read_event().ok()? {
                        Event::Eof => break,
                        Event::DocType(_) => return None,
                        Event::Start(_) => {
                            depth += 1;
                            if depth > 64 {
                                return None;
                            }
                        }
                        Event::End(_) => depth = depth.checked_sub(1)?,
                        _ => {}
                    }
                }
                let package = sxd_document::parser::parse(input).ok()?;
                let root = package.as_document().root();
                let mut context = sxd_xpath::Context::new();
                if let Some(ns) = root
                    .children()
                    .iter()
                    .find_map(|n| n.element())
                    .and_then(|e| e.name().namespace_uri())
                {
                    context.set_namespace("_default", ns);
                }
                q.evaluate(&context, root).ok()?.string()
            }
        };
        Some(text.chars().take(512).collect())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_prefixes_preserve_existing_expressions() {
        assert!(matches!(
            Column::parse("label:re:ID=(.*)").unwrap().source,
            Source::Label
        ));
        assert!(matches!(
            Column::parse("extension:$.id").unwrap().source,
            Source::Extension
        ));
        for query in ["/Order", "body:/Order"] {
            assert!(matches!(Column::parse(query).unwrap().source, Source::Body));
        }
        assert!(Column::parse("label:").is_err());
    }
    #[test]
    fn paths_and_namespace() {
        assert_eq!(
            Column::parse("$.a[0]")
                .unwrap()
                .extract(br#"{"a":[42]}"#)
                .as_deref(),
            Some("42")
        );
        assert_eq!(
            Column::parse("/_default:x")
                .unwrap()
                .extract(br#"<x xmlns="urn:a">VE</x>"#)
                .as_deref(),
            Some("VE")
        );
    }
    #[test]
    fn invalid_and_untrusted() {
        assert_eq!(
            Column::parse("re:id=([0-9]+)")
                .unwrap()
                .extract(b"id=314")
                .as_deref(),
            Some("314")
        );
        assert!(Column::parse("$[").is_err());
        assert!(
            Column::parse("/x")
                .unwrap()
                .extract(b"<!DOCTYPE x><x/>")
                .is_none()
        );
        assert!(Column::parse("$.a").unwrap().extract(b"{}").is_none());
    }
}
