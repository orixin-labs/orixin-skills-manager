#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkillFrontmatter {
    pub name: Option<String>,
    pub description: Option<String>,
    pub version: Option<String>,
}

pub fn parse_frontmatter(markdown: &str) -> Option<SkillFrontmatter> {
    let markdown = markdown.trim_start_matches('\u{feff}');
    let mut lines = markdown.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }

    let mut body = Vec::new();
    let mut closed = false;
    for line in lines {
        if matches!(line.trim(), "---" | "...") {
            closed = true;
            break;
        }
        body.push(line);
    }
    if !closed {
        return None;
    }

    let mut result = SkillFrontmatter::default();
    let mut index = 0;
    while index < body.len() {
        let line = body[index];
        index += 1;
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if line.starts_with(char::is_whitespace) {
            continue;
        }

        let (key, raw_value) = line.split_once(':')?;
        let key = key.trim();
        if key.is_empty()
            || !key.chars().all(|character| {
                character.is_ascii_alphanumeric() || character == '_' || character == '-'
            })
        {
            return None;
        }

        let raw_value = raw_value.trim();
        let is_block_scalar = raw_value
            .chars()
            .next()
            .is_some_and(|marker| marker == '>' || marker == '|');
        let mut continuation = Vec::new();
        while index < body.len() {
            let next = body[index];
            if !next.trim().is_empty() && !next.starts_with(char::is_whitespace) {
                break;
            }
            continuation.push(next.trim());
            index += 1;
        }

        let value = if is_block_scalar {
            let marker = raw_value.chars().next()?;
            if !raw_value
                .chars()
                .skip(1)
                .all(|character| matches!(character, '+' | '-' | '0'..='9'))
            {
                return None;
            }
            let separator = if marker == '>' { " " } else { "\n" };
            Some(
                continuation
                    .into_iter()
                    .filter(|line| !line.is_empty())
                    .collect::<Vec<_>>()
                    .join(separator),
            )
        } else {
            if !continuation.is_empty() && raw_value.is_empty() {
                continue;
            }
            parse_scalar(raw_value)?
        };

        match key {
            "name" => result.name = value,
            "description" => result.description = value,
            "version" => result.version = value,
            _ => {}
        }
    }
    Some(result)
}

fn parse_scalar(value: &str) -> Option<Option<String>> {
    let value = strip_yaml_comment(value).trim();
    if value.is_empty() || matches!(value, "null" | "~") {
        return Some(None);
    }

    if let Some(quoted) = value.strip_prefix('"') {
        let end = quoted.rfind('"')?;
        if !quoted[end + 1..].trim().is_empty() {
            return None;
        }
        let json_string = &value[..value.len() - quoted.len() + end + 1];
        return serde_json::from_str::<String>(json_string).ok().map(Some);
    }

    if let Some(quoted) = value.strip_prefix('\'') {
        let end = quoted.rfind('\'')?;
        if !quoted[end + 1..].trim().is_empty() {
            return None;
        }
        return Some(Some(quoted[..end].replace("''", "'")));
    }

    Some(Some(value.to_string()))
}

fn strip_yaml_comment(value: &str) -> &str {
    let mut quote = None;
    let mut previous = '\0';
    for (index, character) in value.char_indices() {
        match (quote, character) {
            (Some('"'), '"') if previous != '\\' => quote = None,
            (Some('\''), '\'') => quote = None,
            (None, '"') | (None, '\'') => quote = Some(character),
            (None, '#') if previous.is_whitespace() => return &value[..index],
            _ => {}
        }
        previous = character;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lf_quoted_and_block_values() {
        let parsed = parse_frontmatter(
            "---\nname: \"A skill\"\ndescription: >-\n  First line\n  second line\nversion: '1.2.0'\n---\nBody",
        )
        .expect("frontmatter");

        assert_eq!(parsed.name.as_deref(), Some("A skill"));
        assert_eq!(
            parsed.description.as_deref(),
            Some("First line second line")
        );
        assert_eq!(parsed.version.as_deref(), Some("1.2.0"));
    }

    #[test]
    fn parses_crlf_and_utf8_bom() {
        let parsed = parse_frontmatter(
            "\u{feff}---\r\nname: Example\r\ndescription: Plain text\r\n---\r\nBody",
        )
        .expect("frontmatter");

        assert_eq!(parsed.name.as_deref(), Some("Example"));
        assert_eq!(parsed.description.as_deref(), Some("Plain text"));
    }

    #[test]
    fn rejects_missing_or_malformed_frontmatter_without_panicking() {
        assert!(parse_frontmatter("# No frontmatter\n").is_none());
        assert!(parse_frontmatter("---\nname: \"unclosed\n---\n").is_none());
        assert!(parse_frontmatter("---\nnot a mapping\n---\n").is_none());
    }
}
