#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) struct Positions<'source> {
    pub(in crate::convert) utf16_to_utf8: Vec<Option<u32>>,
    pub(in crate::convert) source: &'source str,
}

impl<'source> Positions<'source> {
    pub(in crate::convert) fn new(source: &'source str) -> napi::Result<Self> {
        if u32::try_from(source.len()).is_err() {
            return Err(napi::Error::from_reason("$.sourceText: source too long"));
        }
        let mut offsets = vec![Some(0)];
        for (byte, ch) in source.char_indices() {
            if ch.len_utf16() == 2 {
                offsets.push(None);
            }
            offsets.push(u32::try_from(byte + ch.len_utf8()).ok());
        }
        Ok(Self {
            utf16_to_utf8: offsets,
            source,
        })
    }

    pub(in crate::convert) fn byte(&self, offset: u32, path: &str) -> napi::Result<u32> {
        self.utf16_to_utf8
            .get(offset as usize)
            .copied()
            .flatten()
            .ok_or_else(|| {
                napi::Error::from_reason(format!(
                    "{path}: UTF-16 offset {offset} is out of bounds or splits a surrogate pair"
                ))
            })
    }

    pub(in crate::convert) fn array_elision_spans(
        &self, array_span: Span, element_spans: &[Option<Span>], path: &str,
    ) -> napi::Result<Vec<(usize, Span)>> {
        let error = || {
            napi::Error::from_reason(format!(
                "{path}: could not locate array elision comma in sourceText"
            ))
        };
        let source = self.source.as_bytes();
        let array_start = array_span.start as usize;
        let array_end = array_span.end as usize;
        if array_start >= array_end || array_end > source.len() || source[array_start] != b'[' {
            return Err(error());
        }

        let mut comma_offsets = Vec::new();
        let mut cursor = array_start + 1;
        for element_span in element_spans.iter().flatten() {
            let element_start = element_span.start as usize;
            let element_end = element_span.end as usize;
            if element_start < cursor
                || element_start > array_end
                || element_end < element_start
                || element_end > array_end
                || scan_array_gap(
                    &self.source,
                    cursor,
                    element_start,
                    false,
                    &mut comma_offsets,
                )
                .is_none()
            {
                return Err(error());
            }
            cursor = element_end;
        }
        let closing_bracket =
            scan_array_gap(&self.source, cursor, array_end, true, &mut comma_offsets)
                .ok_or_else(error)?;
        if closing_bracket >= array_end || source[closing_bracket] != b']' {
            return Err(error());
        }

        let mut spans = Vec::new();
        for (index, element_span) in element_spans.iter().enumerate() {
            if element_span.is_none() {
                let comma_start = *comma_offsets.get(index).ok_or_else(error)?;
                let comma_end = comma_start.checked_add(1).ok_or_else(error)?;
                spans.push((index, Span::new(comma_start, comma_end)));
            }
        }
        Ok(spans)
    }
}

fn scan_array_gap(
    source: &str, mut offset: usize, end: usize, allow_closing_bracket: bool,
    comma_offsets: &mut Vec<u32>,
) -> Option<usize> {
    while offset < end {
        let rest = source.get(offset..end)?;
        if rest.starts_with("//") {
            offset = skip_js_line_comment(source, offset + 2, end)?;
            continue;
        }
        if rest.starts_with("<!--") {
            offset = skip_js_line_comment(source, offset + 4, end)?;
            continue;
        }
        if rest.starts_with("-->") {
            offset = skip_js_line_comment(source, offset + 3, end)?;
            continue;
        }
        if rest.starts_with("/*") {
            let comment_start = offset + 2;
            let comment_end = source.get(comment_start..end)?.find("*/")?;
            offset = comment_start + comment_end + 2;
            continue;
        }

        let ch = rest.chars().next()?;
        if ch.is_whitespace() || ch == '\u{feff}' {
            offset += ch.len_utf8();
            continue;
        }
        match ch {
            ',' => {
                comma_offsets.push(u32::try_from(offset).ok()?);
                offset += 1;
            }
            ']' if allow_closing_bracket => return Some(offset),
            _ => return None,
        }
    }
    Some(end)
}

fn skip_js_line_comment(source: &str, mut offset: usize, end: usize) -> Option<usize> {
    while offset < end {
        let ch = source.get(offset..end)?.chars().next()?;
        offset += ch.len_utf8();
        if matches!(ch, '\r' | '\n' | '\u{2028}' | '\u{2029}') {
            break;
        }
    }
    Some(offset)
}

pub(in crate::convert) fn read_span(
    obj: &Object<'_>, path: &str, positions: Option<&Positions>,
) -> napi::Result<Span> {
    let offsets = read_utf16_offsets(obj, path)?;
    byte_span(offsets, path, positions)
}

pub(in crate::convert) fn read_utf16_offsets(
    obj: &Object<'_>, path: &str,
) -> napi::Result<(u32, u32)> {
    let start = checked_offset(obj.get_named_property("start")?, &format!("{path}.start"))?;
    let end = checked_offset(obj.get_named_property("end")?, &format!("{path}.end"))?;
    if start > end {
        return Err(napi::Error::from_reason(format!(
            "{path}: start is after end"
        )));
    }
    let range: Unknown = obj.get_named_property("range")?;
    if range.get_type()? != ValueType::Undefined {
        let range_path = format!("{path}.range");
        // SAFETY: `Array::from_napi_value` checks the value with Node-API before using its length.
        let range: Array = unsafe { range.cast() }
            .map_err(|_| napi::Error::from_reason(format!("{range_path}: expected array")))?;
        if range.len() != 2 {
            return Err(napi::Error::from_reason(format!(
                "{range_path}: expected two offsets"
            )));
        }
        for (index, expected) in [(0, start), (1, end)] {
            let offset_path = format!("{range_path}[{index}]");
            let value = range.get(index)?.ok_or_else(|| {
                napi::Error::from_reason(format!("{offset_path}: missing offset"))
            })?;
            if checked_offset(value, &offset_path)? != expected {
                return Err(napi::Error::from_reason(format!(
                    "{range_path}: conflicts with start/end"
                )));
            }
        }
    }
    Ok((start, end))
}

pub(in crate::convert) fn byte_span(
    (start, end): (u32, u32), path: &str, positions: Option<&Positions>,
) -> napi::Result<Span> {
    match positions {
        Some(map) => Ok(Span::new(
            map.byte(start, &format!("{path}.start"))?,
            map.byte(end, &format!("{path}.end"))?,
        )),
        None => Ok(Span::empty(0)),
    }
}

pub(in crate::convert) fn checked_offset(value: Unknown<'_>, path: &str) -> napi::Result<u32> {
    match value.get_type()? {
        ValueType::Undefined => Err(napi::Error::from_reason(format!(
            "{path}: missing required offset"
        ))),
        ValueType::Number => {
            // SAFETY: the value has been checked to be a JavaScript number.
            let number: f64 = unsafe { value.cast()? };
            if number >= 0.0 && number <= f64::from(u32::MAX) && number.fract() == 0.0 {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                return Ok(number as u32);
            }
            Err(napi::Error::from_reason(format!(
                "{path}: expected a nonnegative u32 integer"
            )))
        }
        actual => Err(napi::Error::from_reason(format!(
            "{path}: expected a number, got {actual}"
        ))),
    }
}
