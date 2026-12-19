#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_string_raw<'js, 'a>(
    obj: &Object<'js>, span: Span, value: &[u16], builder: &AstBuilder<'a>,
    positions: Option<&Positions>, path: &str,
) -> napi::Result<Option<Str<'a>>> {
    let explicit = obj.get::<Utf16String>("raw")?;
    let explicit = explicit
        .as_deref()
        .map(String::from_utf16)
        .transpose()
        .map_err(|error| napi::Error::from_reason(format!("{path}.raw: {error}")))?;
    let source = positions
        .and_then(|positions| positions.source.get(span.start as usize..span.end as usize));
    if let Some(raw) = explicit.as_deref().or(source)
        && string_spelling_matches(raw, value)
    {
        return Ok(Some(Str::from_str_in(raw, builder)));
    }
    if explicit.is_some() {
        return Err(napi::Error::from_reason(format!(
            "{path}.raw: invalid string spelling or conflicts with value"
        )));
    }
    Ok(None)
}

pub(in crate::convert) fn string_spelling_matches(raw: &str, value: &[u16]) -> bool {
    fn decode(raw: &str, value: &[u16]) -> Option<bool> {
        let mut chars = raw.chars().peekable();
        let quote = chars.next().filter(|ch| matches!(ch, '\'' | '"'))?;
        let mut expected = value.iter().copied();
        while let Some(ch) = chars.next() {
            if ch == quote {
                return Some(chars.next().is_none() && expected.next().is_none());
            }
            let point = match ch {
                '\r' | '\n' => return None,
                '\\' => match chars.next()? {
                    '\r' => {
                        chars.next_if_eq(&'\n');
                        continue;
                    }
                    '\n' | '\u{2028}' | '\u{2029}' => continue,
                    'b' => 8,
                    'f' => 12,
                    'n' => 10,
                    'r' => 13,
                    't' => 9,
                    'v' => 11,
                    'x' => (0..2)
                        .try_fold(0, |value, _| Some(value * 16 + chars.next()?.to_digit(16)?))?,
                    'u' if chars.next_if_eq(&'{').is_some() => {
                        let mut point = chars.next()?.to_digit(16)?;
                        while chars.next_if_eq(&'}').is_none() {
                            point = point * 16 + chars.next()?.to_digit(16)?;
                            if point > 0x10ffff {
                                return None;
                            }
                        }
                        point
                    }
                    'u' => (0..4)
                        .try_fold(0, |value, _| Some(value * 16 + chars.next()?.to_digit(16)?))?,
                    first @ '0'..='7' => {
                        let mut point = first.to_digit(8)?;
                        let remaining = if first <= '3' { 2 } else { 1 };
                        for _ in 0..remaining {
                            let Some(ch) = chars.next_if(|ch| ch.is_digit(8)) else {
                                break;
                            };
                            point = point * 8 + ch.to_digit(8)?;
                        }
                        point
                    }
                    escaped => u32::from(escaped),
                },
                other => u32::from(other),
            };
            if let Ok(unit) = u16::try_from(point) {
                if expected.next() != Some(unit) {
                    return Some(false);
                }
            } else if !char::from_u32(point)?
                .encode_utf16(&mut [0; 2])
                .iter()
                .copied()
                .all(|unit| expected.next() == Some(unit))
            {
                return Some(false);
            }
        }
        None
    }
    decode(raw, value) == Some(true)
}

pub(in crate::convert) fn read_jsx_text<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, positions: Option<&Positions>,
    path: &str,
) -> napi::Result<JSXChild<'a>> {
    let text: Utf16String = obj
        .get::<Utf16String>("value")?
        .ok_or_else(|| napi::Error::from_reason(format!("{path}.value: expected string")))?;
    let text = String::from_utf16(&text)
        .map_err(|error| napi::Error::from_reason(format!("{path}.value: {error}")))?;
    if text.contains(['<', '>', '{', '}']) {
        return Err(napi::Error::from_reason(format!(
            "{path}.value: JSX text delimiters must use entity spelling"
        )));
    }
    let raw = read_jsx_raw(obj, span, builder, positions, path, |raw| raw == text)?;
    Ok(JSXChild::new_text(
        span,
        Str::from_str_in(&text, builder),
        raw,
        builder,
    ))
}

pub(in crate::convert) fn read_jsx_raw<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, positions: Option<&Positions>,
    path: &str, matches: impl Fn(&str) -> bool,
) -> napi::Result<Option<Str<'a>>> {
    let explicit = obj.get::<Utf16String>("raw")?;
    let explicit = explicit
        .as_deref()
        .map(String::from_utf16)
        .transpose()
        .map_err(|error| napi::Error::from_reason(format!("{path}.raw: {error}")))?;
    let source = positions
        .and_then(|positions| positions.source.get(span.start as usize..span.end as usize));
    if let Some(raw) = explicit.as_deref().or(source)
        && matches(raw)
    {
        return Ok(Some(Str::from_str_in(raw, builder)));
    }
    if explicit.is_some() {
        return Err(napi::Error::from_reason(format!(
            "{path}.raw: invalid JSX spelling or conflicts with value"
        )));
    }
    Ok(None)
}

pub(in crate::convert) fn read_bigint_raw<'js, 'a>(
    obj: &Object<'js>, span: Span, decimal: &str, builder: &AstBuilder<'a>,
    positions: Option<&Positions>, path: &str,
) -> napi::Result<(Option<Str<'a>>, BigintBase)> {
    let explicit = obj.get::<String>("raw")?;
    let source = positions
        .and_then(|positions| positions.source.get(span.start as usize..span.end as usize));
    if let Some(raw) = explicit.as_deref().or(source)
        && let Some(base) = bigint_spelling_base(raw, decimal)
    {
        return Ok((Some(Str::from_str_in(raw, builder)), base));
    }
    if explicit.is_some() {
        return Err(napi::Error::from_reason(format!(
            "{path}.raw: invalid BigInt spelling or conflicts with bigint"
        )));
    }
    Ok((None, BigintBase::Decimal))
}

pub(in crate::convert) fn bigint_spelling_base(raw: &str, decimal: &str) -> Option<BigintBase> {
    let raw = raw.strip_suffix('n')?;
    let (digits, radix, base) = match raw.as_bytes() {
        [b'0', b'b' | b'B', ..] => (&raw[2..], 2, BigintBase::Binary),
        [b'0', b'o' | b'O', ..] => (&raw[2..], 8, BigintBase::Octal),
        [b'0', b'x' | b'X', ..] => (&raw[2..], 16, BigintBase::Hex),
        _ => (raw, 10, BigintBase::Decimal),
    };
    let digits = strip_digit_separators(digits, radix)?;
    if digits.is_empty() || !digits.chars().all(|ch| ch.is_digit(radix)) {
        return None;
    }
    let expected = canonical_bigint_decimal(decimal);
    if radix == 10 {
        if digits.len() > 1 && digits.starts_with('0') {
            return None;
        }
        return (digits == expected).then_some(base);
    }
    let digits = digits.trim_start_matches('0');
    // Every four base-2 or higher digits require at least one decimal digit.
    if digits.len().saturating_sub(1) / 4 > expected.len() {
        return None;
    }
    const LIMB_BASE: u64 = 1_000_000_000;
    let mut limbs = vec![0_u64];
    for digit in digits.chars() {
        let mut carry = u64::from(digit.to_digit(radix)?);
        for limb in &mut limbs {
            let expanded = *limb * u64::from(radix) + carry;
            *limb = expanded % LIMB_BASE;
            carry = expanded / LIMB_BASE;
        }
        if carry != 0 {
            limbs.push(carry);
        }
    }
    let mut expected_limbs = expected.as_bytes().rchunks(9);
    for limb in limbs {
        let chunk = expected_limbs.next().unwrap_or_default();
        let value = chunk
            .iter()
            .fold(0_u64, |value, digit| value * 10 + u64::from(digit - b'0'));
        if value != limb {
            return None;
        }
    }
    expected_limbs.next().is_none().then_some(base)
}

pub(in crate::convert) fn canonical_bigint_decimal(decimal: &str) -> &str {
    let trimmed = decimal.trim_start_matches('0');
    if trimmed.is_empty() { "0" } else { trimmed }
}
