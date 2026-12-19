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
