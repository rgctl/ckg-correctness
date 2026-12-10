//! Minimal strict TOML parser for spec/contracts.toml, spec/matrix.toml, and construct catalogs.
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TomlValue {
    Str(String),
    Array(Vec<String>),
}

impl TomlValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            TomlValue::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[String]> {
        match self {
            TomlValue::Array(items) => Some(items),
            _ => None,
        }
    }
}

pub type TomlDoc = BTreeMap<String, BTreeMap<String, TomlValue>>;

fn strip_comment(line: &str) -> &str {
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn parse_quoted_string(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('"') || !trimmed.ends_with('"') || trimmed.len() < 2 {
        return Err(format!("expected quoted string, got {trimmed:?}"));
    }
    let mut out = String::new();
    let mut chars = trimmed[1..trimmed.len() - 1].chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => return Err(format!("unsupported escape \\{other}")),
                None => return Err("unterminated escape sequence".into()),
            }
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

fn parse_string_array(raw: &str) -> Result<Vec<String>, String> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('[') || !trimmed.ends_with(']') {
        return Err(format!("expected array [...], got {trimmed:?}"));
    }
    let inner = trimmed[1..trimmed.len() - 1].trim();
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => {
                current.push(ch);
                escaped = true;
            }
            '"' => {
                in_quotes = !in_quotes;
                current.push(ch);
            }
            ',' if !in_quotes => {
                let token = current.trim();
                if !token.is_empty() {
                    items.push(parse_quoted_string(token)?);
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    if in_quotes {
        return Err("unterminated string in array".into());
    }
    let tail = current.trim();
    if !tail.is_empty() {
        items.push(parse_quoted_string(tail)?);
    }
    Ok(items)
}

pub fn parse(input: &str) -> Result<TomlDoc, String> {
    let mut doc: TomlDoc = BTreeMap::new();
    let mut current_section = String::new();
    let mut lines = input.lines().enumerate().peekable();

    while let Some((line_no, raw_line)) = lines.next() {
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            current_section = line[1..line.len() - 1].trim().to_string();
            if current_section.is_empty() {
                return Err(format!("line {}: empty section header", line_no + 1));
            }
            doc.entry(current_section.clone()).or_default();
            continue;
        }
        let Some((k, v_start)) = line.split_once('=') else {
            return Err(format!("line {}: expected key = value, got {line:?}", line_no + 1));
        };
        let key = k.trim().to_string();
        let mut val_buf = v_start.trim().to_string();
        if val_buf.starts_with('[') && !val_buf.ends_with(']') {
            let mut closed = false;
            for (_, cont_line) in lines.by_ref() {
                let cleaned = strip_comment(cont_line).trim();
                if cleaned.is_empty() {
                    continue;
                }
                val_buf.push(' ');
                val_buf.push_str(cleaned);
                if cleaned.ends_with(']') {
                    closed = true;
                    break;
                }
            }
            if !closed {
                return Err(format!("line {}: unterminated array for key {key:?}", line_no + 1));
            }
        }
        let value = if val_buf.starts_with('[') {
            TomlValue::Array(
                parse_string_array(&val_buf)
                    .map_err(|e| format!("line {} ({key}): {e}", line_no + 1))?,
            )
        } else {
            TomlValue::Str(
                parse_quoted_string(&val_buf)
                    .map_err(|e| format!("line {} ({key}): {e}", line_no + 1))?,
            )
        };
        let section = doc.entry(current_section.clone()).or_default();
        if section.insert(key.clone(), value).is_some() {
            return Err(format!(
                "line {}: duplicate key {key:?} in [{current_section}]",
                line_no + 1
            ));
        }
    }
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sections_strings_and_multiline_arrays() {
        let src = r#"
# root comment
language = "go"

[contracts.CFG-01]
tier = "L1" # trailing comment
archetypes = [
  "imperative_systems",
  "managed_oop",
]
"#;
        let doc = parse(src).unwrap();
        assert_eq!(doc[""]["language"].as_str(), Some("go"));
        assert_eq!(doc["contracts.CFG-01"]["tier"].as_str(), Some("L1"));
        assert_eq!(
            doc["contracts.CFG-01"]["archetypes"].as_array(),
            Some(
                &[
                    "imperative_systems".to_string(),
                    "managed_oop".to_string()
                ][..]
            )
        );
    }
}
