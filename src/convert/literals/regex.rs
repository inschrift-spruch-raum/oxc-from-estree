#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn regex_pattern_end(text: &str) -> Option<usize> {
    let mut in_class = false;
    let mut chars = text.char_indices();
    while let Some((index, ch)) = chars.next() {
        match ch {
            '\\' => {
                chars.next();
            }
            '[' => in_class = true,
            ']' => in_class = false,
            '/' if !in_class => return Some(index),
            _ => {}
        }
    }
    None
}

pub(in crate::convert) fn read_regex_raw<'js, 'a>(
    obj: &Object<'js>, span: Span, pattern: &str, flags: RegExpFlags, builder: &AstBuilder<'a>,
    positions: Option<&Positions>, path: &str,
) -> napi::Result<Option<Str<'a>>> {
    let explicit = obj.get::<String>("raw")?;
    let source = positions
        .and_then(|positions| positions.source.get(span.start as usize..span.end as usize));
    let matches = |raw: &str| {
        let Some(text) = raw.strip_prefix('/') else {
            return false;
        };
        let Some(end) = regex_pattern_end(text) else {
            return false;
        };
        if &text[..end] != pattern || pattern.is_empty() {
            return false;
        }
        let mut found = RegExpFlags::empty();
        for flag in text[end + 1..].chars() {
            let Some(bit) = regex_flag(flag) else {
                return false;
            };
            if found.contains(bit) {
                return false;
            }
            found.insert(bit);
        }
        found == flags
    };
    if let Some(raw) = explicit.as_deref().or(source)
        && matches(raw)
    {
        return Ok(Some(Str::from_str_in(raw, builder)));
    }
    if explicit.is_some() {
        return Err(napi::Error::from_reason(format!(
            "{path}.raw: invalid RegExp spelling or conflicts with regex metadata"
        )));
    }
    Ok(None)
}

pub(in crate::convert) fn is_source_space(ch: char) -> bool {
    is_line_terminator(ch)
        || matches!(
            ch,
            '\t' | '\u{000b}' | '\u{000c}' | ' ' | '\u{00a0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
        )
}
