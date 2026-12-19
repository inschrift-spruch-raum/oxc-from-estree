#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_module_source<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
) -> napi::Result<StringLiteral<'a>> {
    let value: Unknown<'js> = obj.get_named_property("source")?;
    let path = format!("{path}.source");
    let source = cast_object(value, &path)?;
    read_string_literal(&source, builder, positions, &path)
}

pub(in crate::convert) fn read_string_literal<'js, 'a>(
    source: &Object<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
) -> napi::Result<StringLiteral<'a>> {
    if read_required_string(source, "type", path)? != "Literal" {
        return Err(napi::Error::from_reason(format!(
            "{path}.type: expected Literal"
        )));
    }
    read_string_literal_object(source, builder, positions, path)
}

pub(in crate::convert) fn read_string_literal_object<'js, 'a>(
    source: &Object<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
) -> napi::Result<StringLiteral<'a>> {
    let span = read_span(source, path, positions)?;
    let value: Unknown<'js> = source.get_named_property("value")?;
    if value.get_type()? != ValueType::String {
        return Err(napi::Error::from_reason(format!(
            "{path}.value: expected string"
        )));
    }
    let text: Utf16String = unsafe { value.cast()? };
    let mut js = JSStrBuilder::new_in(builder);
    js.push_utf16(&text);
    Ok(StringLiteral::new(
        span,
        js.into_js_str(),
        read_string_raw(source, span, &text, builder, positions, path)?,
        builder,
    ))
}

pub(in crate::convert) fn read_module_export_name<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
    as_reference: bool,
) -> napi::Result<ModuleExportName<'a>> {
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    match read_required_string(&obj, "type", path)?.as_str() {
        "Identifier" => {
            let name = read_required_string(&obj, "name", path)?;
            let ident = builder.allocator().alloc_str(&name);
            if as_reference {
                Ok(ModuleExportName::IdentifierReference(
                    IdentifierReference::new(span, ident, builder),
                ))
            } else {
                Ok(ModuleExportName::IdentifierName(IdentifierName::new(
                    span, ident, builder,
                )))
            }
        }
        "Literal" if !as_reference => {
            let text: Utf16String = obj.get_named_property("value")?;
            let mut js = JSStrBuilder::new_in(builder);
            js.push_utf16(&text);
            Ok(ModuleExportName::StringLiteral(StringLiteral::new(
                span,
                js.into_js_str(),
                read_string_raw(&obj, span, &text, builder, positions, path)?,
                builder,
            )))
        }
        other => Err(napi::Error::from_reason(format!(
            "{path}.type: unsupported module export name `{other}`"
        ))),
    }
}

pub(in crate::convert) fn read_import_export_kind(
    obj: &Object<'_>, field: &str, path: &str,
) -> napi::Result<ImportOrExportKind> {
    match obj.get::<String>(field)?.as_deref() {
        None | Some("value") => Ok(ImportOrExportKind::Value),
        Some("type") => Ok(ImportOrExportKind::Type),
        Some(kind) => Err(napi::Error::from_reason(format!(
            "{path}.{field}: unsupported module kind `{kind}`"
        ))),
    }
}

pub(in crate::convert) fn module_attribute_trivia(mut text: &str) -> &str {
    loop {
        text = text.trim_start_matches(is_source_space);
        if let Some(comment) = text.strip_prefix("/*") {
            let Some((_, after)) = comment.split_once("*/") else {
                return "";
            };
            text = after;
        } else if let Some(comment) = text.strip_prefix("//") {
            let Some(end) = comment.find(['\n', '\r', '\u{2028}', '\u{2029}']) else {
                return "";
            };
            text = &comment[end..];
        } else {
            return text;
        }
    }
}

pub(in crate::convert) fn read_module_attributes<'js, 'a>(
    obj: &Object<'js>, span: Span, source_span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, path: &str,
) -> napi::Result<Option<oxc_allocator::Box<'a, WithClause<'a>>>> {
    let items: Array = obj.get_named_property("attributes")?;
    let mut entries = ArenaVec::new_in(builder);
    if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.attributes: array exceeds node budget"
        )));
    }
    for index in 0..items.len() {
        let item_path = format!("{path}.attributes[{index}]");
        if !items.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value = items.get(index)?.ok_or_else(|| {
            napi::Error::from_reason(format!("{item_path}: missing import attribute"))
        })?;
        context.enter(value, options.max_nodes, &item_path)?;
        let result = (|| {
            let item = cast_object(value, &item_path)?;
            if read_required_string(&item, "type", &item_path)? != "ImportAttribute" {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}.type: expected ImportAttribute"
                )));
            }
            let key_path = format!("{item_path}.key");
            let key = cast_object(item.get_named_property("key")?, &key_path)?;
            let key = match read_required_string(&key, "type", &key_path)?.as_str() {
                "Identifier" => ImportAttributeKey::new_identifier(
                    read_span(&key, &key_path, positions)?,
                    Ident::from_str_in(&read_required_string(&key, "name", &key_path)?, builder),
                    builder,
                ),
                "Literal" => ImportAttributeKey::StringLiteral(read_string_literal(
                    &key, builder, positions, &key_path,
                )?),
                _ => {
                    return Err(napi::Error::from_reason(format!(
                        "{key_path}: expected identifier or string literal"
                    )));
                }
            };
            let value_path = format!("{item_path}.value");
            let value = cast_object(item.get_named_property("value")?, &value_path)?;
            let value = read_string_literal(&value, builder, positions, &value_path)?;
            Ok(ImportAttribute::new(
                read_span(&item, &item_path, positions)?,
                key,
                value,
                builder,
            ))
        })();
        context.leave();
        entries.push(result?);
    }
    let clause = positions.and_then(|positions| {
        let start = source_span.end as usize;
        let end = span.end as usize;
        let suffix = positions.source.get(start..end)?;
        let keyword_text = module_attribute_trivia(suffix);
        let (keyword, after) = if let Some(after) = keyword_text.strip_prefix("with") {
            (WithClauseKeyword::With, after)
        } else {
            (
                WithClauseKeyword::Assert,
                keyword_text.strip_prefix("assert")?,
            )
        };
        let opening = module_attribute_trivia(after);
        let after_open = opening.strip_prefix('{')?;
        let tail = if let Some(last) = entries.last() {
            let entry_end = last.span.end as usize;
            if entry_end < end - after_open.len() {
                return None;
            }
            positions.source.get(entry_end..end)?
        } else {
            after_open
        };
        let tail = module_attribute_trivia(tail);
        let close = module_attribute_trivia(tail.strip_prefix(',').unwrap_or(tail));
        if !close.starts_with('}') {
            return None;
        }
        Some((
            Span::new((end - opening.len()) as u32, (end - close.len() + 1) as u32),
            keyword,
        ))
    });
    let clause = clause.or_else(|| {
        Some((
            Span::new(entries.first()?.span.start, entries.last()?.span.end),
            WithClauseKeyword::With,
        ))
    });
    Ok(clause.map(|(span, keyword)| WithClause::boxed(span, keyword, entries, builder)))
}

pub(in crate::convert) fn read_import_phase(
    obj: &Object<'_>, path: &str,
) -> napi::Result<Option<ImportPhase>> {
    let value: Unknown = obj.get_named_property("phase")?;
    match value.get_type()? {
        ValueType::Null => Ok(None),
        ValueType::String => {
            // SAFETY: the Node-API value has been checked as a string.
            let phase: String = unsafe { value.cast()? };
            match phase.as_str() {
                "source" => Ok(Some(ImportPhase::Source)),
                "defer" => Ok(Some(ImportPhase::Defer)),
                _ => Err(napi::Error::from_reason(format!(
                    "{path}.phase: unsupported import phase `{phase}`"
                ))),
            }
        }
        _ => Err(napi::Error::from_reason(format!(
            "{path}.phase: expected string or null"
        ))),
    }
}
