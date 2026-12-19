#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_numeric_raw<'js, 'a>(
    obj: &Object<'js>, span: Span, value: f64, builder: &AstBuilder<'a>,
    positions: Option<&Positions>, path: &str,
) -> napi::Result<(Option<Str<'a>>, NumberBase)> {
    let explicit = obj.get::<String>("raw")?;
    let source = positions.and_then(|positions| {
        positions
            .source
            .get(span.start as usize..span.end as usize)
            .filter(|text| !text.is_empty())
    });
    let Some(raw) = explicit.as_deref().or(source) else {
        return Ok((None, NumberBase::Decimal));
    };
    if let Some((parsed, base)) = parse_numeric_spelling(raw) {
        if parsed.to_bits() == value.to_bits() {
            return Ok((Some(Str::from_str_in(raw, builder)), base));
        }
    }
    if explicit.is_some() {
        return Err(napi::Error::from_reason(format!(
            "{path}.raw: invalid numeric spelling or conflicts with value"
        )));
    }
    Ok((None, NumberBase::Decimal))
}

pub(in crate::convert) fn parse_numeric_spelling(raw: &str) -> Option<(f64, NumberBase)> {
    let (digits, radix, base) = match raw.as_bytes() {
        [b'0', b'b' | b'B', ..] => (&raw[2..], 2, NumberBase::Binary),
        [b'0', b'o' | b'O', ..] => (&raw[2..], 8, NumberBase::Octal),
        [b'0', b'x' | b'X', ..] => (&raw[2..], 16, NumberBase::Hex),
        [b'0', rest @ ..] if !rest.is_empty() && rest.iter().all(|b| matches!(b, b'0'..=b'7')) => {
            (&raw[1..], 8, NumberBase::Octal)
        }
        _ => (raw, 10, NumberBase::Decimal),
    };
    let clean = strip_digit_separators(digits, radix)?;
    if radix != 10 {
        return Some((parse_radix_integer(&clean, radix)?, base));
    }
    if !matches!(clean.as_bytes().first(), Some(b'0'..=b'9' | b'.')) {
        return None;
    }
    let value: f64 = clean.parse().ok()?;
    let base = if clean.contains(['e', 'E']) {
        if value.fract() == 0.0 {
            NumberBase::Decimal
        } else {
            NumberBase::Float
        }
    } else if clean.contains('.') {
        NumberBase::Float
    } else {
        NumberBase::Decimal
    };
    Some((value, base))
}

pub(in crate::convert) fn strip_digit_separators(
    digits: &str, radix: u32,
) -> Option<std::borrow::Cow<'_, str>> {
    let bytes = digits.as_bytes();
    let digit = |byte: u8| char::from(byte).to_digit(radix);
    for (index, &byte) in bytes.iter().enumerate() {
        if byte == b'_'
            && (index == 0
                || digit(bytes[index - 1]).is_none()
                || bytes.get(index + 1).and_then(|&b| digit(b)).is_none())
        {
            return None;
        }
    }
    Some(if digits.contains('_') {
        std::borrow::Cow::Owned(digits.replace('_', ""))
    } else {
        std::borrow::Cow::Borrowed(digits)
    })
}

pub(in crate::convert) fn parse_radix_integer(digits: &str, radix: u32) -> Option<f64> {
    if digits.is_empty() {
        return None;
    }
    // Keep the 53 significand bits plus one round bit. Later bits determine ties.
    let mut head = 0_u64;
    let mut bits = 0_usize;
    let mut sticky = false;
    for digit in digits.chars() {
        let digit = digit.to_digit(radix)?;
        for shift in (0..radix.trailing_zeros()).rev() {
            let bit = u64::from((digit >> shift) & 1);
            if bits == 0 && bit == 0 {
                continue;
            }
            if bits < 54 {
                head = (head << 1) | bit;
            } else {
                sticky |= bit != 0;
            }
            bits += 1;
        }
    }
    #[expect(clippy::cast_precision_loss)]
    let value = if bits <= 53 {
        head as f64
    } else if bits > 1024 {
        f64::INFINITY
    } else {
        let round = head & 1 != 0 && (sticky || head & 2 != 0);
        let significand = (head >> 1) + u64::from(round);
        significand as f64 * 2_f64.powi(i32::try_from(bits - 53).ok()?)
    };
    Some(value)
}

pub(in crate::convert) fn read_literal<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, path: &str,
    positions: Option<&Positions>,
) -> napi::Result<Expression<'a>> {
    if let Some(decimal) = obj.get::<String>("bigint")? {
        if decimal.is_empty() || !decimal.bytes().all(|b| b.is_ascii_digit()) {
            return Err(napi::Error::from_reason(format!(
                "{path}.bigint: expected decimal digits"
            )));
        }
        let (raw, base) = read_bigint_raw(obj, span, &decimal, builder, positions, path)?;
        return Ok(Expression::new_big_int_literal(
            span,
            Str::from_str_in(canonical_bigint_decimal(&decimal), builder),
            raw,
            base,
            builder,
        ));
    }
    let regex_value: Unknown<'js> = obj.get_named_property("regex")?;
    if regex_value.get_type()? == ValueType::Object {
        let regex: Object<'js> = unsafe { regex_value.cast()? };
        let regex_path = format!("{path}.regex");
        let pattern_text = read_required_string(&regex, "pattern", &regex_path)?;
        let pattern = pattern_text.as_str();
        let flags = read_required_string(&regex, "flags", &regex_path)?;
        let mut regexp_flags = RegExpFlags::empty();
        for flag in flags.chars() {
            let bit = regex_flag(flag).ok_or_else(|| {
                napi::Error::from_reason(format!("{regex_path}.flags: unsupported flag `{flag}`"))
            })?;
            if regexp_flags.contains(bit) {
                return Err(napi::Error::from_reason(format!(
                    "{regex_path}.flags: duplicate flag `{flag}`"
                )));
            }
            regexp_flags.insert(bit);
        }
        if regexp_flags.contains(RegExpFlags::U | RegExpFlags::V) {
            return Err(napi::Error::from_reason(format!(
                "{regex_path}.flags: `u` and `v` are mutually exclusive"
            )));
        }
        if pattern.is_empty()
            || regex_pattern_end(pattern).is_some()
            || pattern.contains(is_line_terminator)
        {
            return Err(napi::Error::from_reason(format!(
                "{regex_path}.pattern: expected a nonempty literal pattern without unescaped delimiters or line terminators"
            )));
        }
        let raw = read_regex_raw(obj, span, pattern, regexp_flags, builder, positions, path)?;
        let regex = RegExp {
            pattern: RegExpPattern {
                text: Str::from_str_in(pattern, builder),
                // Oxc's public JavaScript parser serializes the pattern text without a parsed regex AST.
                pattern: None,
            },
            flags: regexp_flags,
        };
        return Ok(Expression::new_reg_exp_literal(span, regex, raw, builder));
    }
    if !matches!(
        regex_value.get_type()?,
        ValueType::Undefined | ValueType::Null
    ) {
        return Err(napi::Error::from_reason(format!(
            "{path}.regex: expected object, null, or undefined"
        )));
    }
    let value: Unknown<'js> = obj.get_named_property("value")?;
    match value.get_type()? {
        ValueType::Null => Ok(Expression::new_null_literal(span, builder)),
        ValueType::Boolean => Ok(Expression::new_boolean_literal(
            span,
            unsafe { value.cast()? },
            builder,
        )),
        ValueType::Number => {
            let value = unsafe { value.cast()? };
            let (raw, base) = read_numeric_raw(obj, span, value, builder, positions, path)?;
            Ok(Expression::new_numeric_literal(
                span, value, raw, base, builder,
            ))
        }
        ValueType::String => {
            let text: Utf16String = unsafe { value.cast()? };
            let mut js = JSStrBuilder::new_in(builder);
            js.push_utf16(&text);
            Ok(Expression::new_string_literal(
                span,
                js.into_js_str(),
                read_string_raw(obj, span, &text, builder, positions, path)?,
                builder,
            ))
        }
        actual => Err(napi::Error::from_reason(format!(
            "{path}.value: unsupported value type {actual:?}; BigInt literals require {path}.bigint as a decimal string"
        ))),
    }
}

pub(in crate::convert) fn is_line_terminator(ch: char) -> bool {
    matches!(ch, '\r' | '\n' | '\u{2028}' | '\u{2029}')
}

pub(in crate::convert) fn regex_flag(flag: char) -> Option<RegExpFlags> {
    Some(match flag {
        'g' => RegExpFlags::G,
        'i' => RegExpFlags::I,
        'm' => RegExpFlags::M,
        's' => RegExpFlags::S,
        'u' => RegExpFlags::U,
        'y' => RegExpFlags::Y,
        'd' => RegExpFlags::D,
        'v' => RegExpFlags::V,
        _ => return None,
    })
}
