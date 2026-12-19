#[allow(unused_imports)]
use super::prelude::*;
#[allow(unused_imports)]
use super::*;

pub(super) fn read_source_type(
    obj: &Object<'_>, source_type: SourceType,
) -> napi::Result<SourceType> {
    let value = read_required_string(obj, "sourceType", "$")?;
    let parsed_type = match value.as_str() {
        "script" => source_type.with_script(true),
        "module" => source_type.with_module(true),
        "commonjs" => source_type.with_commonjs(true),
        other => {
            return Err(napi::Error::from_reason(format!(
                "$.sourceType: invalid module kind `{other}`"
            )));
        }
    };
    if !source_type.is_unambiguous() && parsed_type.module_kind() != source_type.module_kind() {
        return Err(napi::Error::from_reason(
            "$.sourceType: conflicts with Options::source_type",
        ));
    }
    Ok(parsed_type)
}

pub(super) fn read_directives_and_statements<'js, 'a>(
    array: Array<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<(ArenaVec<'a, Directive<'a>>, ArenaVec<'a, Statement<'a>>)> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    if usize::try_from(array.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}: array exceeds node budget"
        )));
    }
    let mut directives = ArenaVec::new_in(builder);
    let mut statements = ArenaVec::new_in(builder);
    let mut directive_prologue = true;
    for index in 0..array.len() {
        let item_path = format!("{path}[{index}]");
        if !array.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = array
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing statement")))?;
        let statement = read_statement(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &item_path,
        )?;
        let directive = if directive_prologue {
            directive_from_statement(value, &statement, builder, &item_path)?
        } else {
            None
        };
        if let Some(directive) = directive {
            directives.push(directive);
        } else {
            directive_prologue = false;
            statements.push(statement);
        }
    }
    Ok((directives, statements))
}

pub(super) fn directive_from_statement<'js, 'a>(
    input: Unknown<'js>, statement: &Statement<'a>, builder: &AstBuilder<'a>, path: &str,
) -> napi::Result<Option<Directive<'a>>> {
    let Statement::ExpressionStatement(statement) = statement else {
        return Ok(None);
    };
    let object = cast_object(input, path)?;
    let marker: Unknown = object.get_named_property("directive")?;
    let marker: Utf16String = match marker.get_type()? {
        ValueType::Null | ValueType::Undefined => return Ok(None),
        ValueType::String => {
            // SAFETY: the directive marker has just been checked as a JavaScript string.
            unsafe { marker.cast()? }
        }
        actual => {
            return Err(napi::Error::from_reason(format!(
                "{path}.directive: expected string, got {actual}"
            )));
        }
    };
    let marker = String::from_utf16(&marker)
        .map_err(|error| napi::Error::from_reason(format!("{path}.directive: {error}")))?;
    let Expression::StringLiteral(literal) = &statement.expression else {
        return Err(napi::Error::from_reason(format!(
            "{path}.directive: expected a string literal"
        )));
    };
    let raw_content = literal.raw.and_then(|raw| {
        let raw = raw.as_str();
        raw.get(1..raw.len().saturating_sub(1))
    });
    if raw_content != Some(marker.as_str()) {
        return Err(napi::Error::from_reason(format!(
            "{path}.directive: conflicts with expression.raw"
        )));
    }
    Ok(Some(Directive::new(
        statement.span,
        literal.as_ref().clone(),
        Str::from_str_in(&marker, builder),
        builder,
    )))
}
