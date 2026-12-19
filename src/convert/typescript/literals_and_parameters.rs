#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_ts_literal_type<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
) -> napi::Result<TSType<'a>> {
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    let kind = read_required_string(&obj, "type", path)?;
    if kind == "UnaryExpression" {
        let operator = match read_required_string(&obj, "operator", path)?.as_str() {
            "-" => UnaryOperator::UnaryNegation,
            "+" => UnaryOperator::UnaryPlus,
            other => {
                return Err(napi::Error::from_reason(format!(
                    "{path}.operator: unsupported TypeScript literal operator `{other}`"
                )));
            }
        };
        let argument_path = format!("{path}.argument");
        let argument_obj = cast_object(obj.get_named_property("argument")?, &argument_path)?;
        if read_required_string(&argument_obj, "type", &argument_path)? != "Literal" {
            return Err(napi::Error::from_reason(format!(
                "{argument_path}.type: expected Literal"
            )));
        }
        let argument_span = read_span(&argument_obj, &argument_path, positions)?;
        let bigint = argument_obj.get::<String>("bigint")?;
        let argument = if let Some(decimal) = bigint {
            if decimal.is_empty() || !decimal.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(napi::Error::from_reason(format!(
                    "{argument_path}.bigint: expected decimal digits"
                )));
            }
            let (raw, base) = read_bigint_raw(
                &argument_obj,
                argument_span,
                &decimal,
                builder,
                positions,
                &argument_path,
            )?;
            Expression::new_big_int_literal(
                argument_span,
                Str::from_str_in(canonical_bigint_decimal(&decimal), builder),
                raw,
                base,
                builder,
            )
        } else {
            let raw_value: Unknown<'js> = argument_obj.get_named_property("value")?;
            if raw_value.get_type()? != ValueType::Number {
                return Err(napi::Error::from_reason(format!(
                    "{argument_path}.value: unary TS literal must be numeric or bigint"
                )));
            }
            let value = unsafe { raw_value.cast()? };
            let (raw, base) = read_numeric_raw(
                &argument_obj,
                argument_span,
                value,
                builder,
                positions,
                &argument_path,
            )?;
            Expression::new_numeric_literal(argument_span, value, raw, base, builder)
        };
        return Ok(TSType::new_ts_literal_type(
            span,
            TSLiteral::new_unary_expression(span, operator, argument, builder),
            builder,
        ));
    }
    if kind != "Literal" {
        return Err(napi::Error::from_reason(format!(
            "{path}.type: expected Literal or UnaryExpression"
        )));
    }
    if let Some(decimal) = obj.get::<String>("bigint")? {
        if decimal.is_empty() || !decimal.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(napi::Error::from_reason(format!(
                "{path}.bigint: expected decimal digits"
            )));
        }
        let (raw, base) = read_bigint_raw(&obj, span, &decimal, builder, positions, path)?;
        let literal = TSLiteral::new_big_int_literal(
            span,
            Str::from_str_in(canonical_bigint_decimal(&decimal), builder),
            raw,
            base,
            builder,
        );
        return Ok(TSType::new_ts_literal_type(span, literal, builder));
    }
    let raw_value: Unknown<'js> = obj.get_named_property("value")?;
    match raw_value.get_type()? {
        ValueType::Null => Ok(TSType::new_ts_null_keyword(span, builder)),
        ValueType::Boolean => Ok(TSType::new_ts_literal_type(
            span,
            TSLiteral::new_boolean_literal(span, unsafe { raw_value.cast()? }, builder),
            builder,
        )),
        ValueType::Number => {
            let value = unsafe { raw_value.cast()? };
            let (raw, base) = read_numeric_raw(&obj, span, value, builder, positions, path)?;
            Ok(TSType::new_ts_literal_type(
                span,
                TSLiteral::new_numeric_literal(span, value, raw, base, builder),
                builder,
            ))
        }
        ValueType::String => {
            let text: Utf16String = unsafe { raw_value.cast()? };
            let mut js = JSStrBuilder::new_in(builder);
            js.push_utf16(&text);
            let literal = TSLiteral::new_string_literal(
                span,
                js.into_js_str(),
                read_string_raw(&obj, span, &text, builder, positions, path)?,
                builder,
            );
            Ok(TSType::new_ts_literal_type(span, literal, builder))
        }
        other => Err(napi::Error::from_reason(format!(
            "{path}.value: unsupported TypeScript literal value {other:?}"
        ))),
    }
}

pub(in crate::convert) fn read_ts_type_parameters<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<oxc_allocator::Box<'a, TSTypeParameterDeclaration<'a>>>> {
    if matches!(value.get_type()?, ValueType::Null | ValueType::Undefined) {
        return Ok(None);
    }
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    if read_required_string(&obj, "type", path)? != "TSTypeParameterDeclaration" {
        return Err(napi::Error::from_reason(format!(
            "{path}.type: expected TSTypeParameterDeclaration"
        )));
    }
    let items: Array<'js> = obj.get_named_property("params")?;
    let mut params = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}.params[{index}]");
        let item = cast_object(
            items.get(index)?.ok_or_else(|| {
                napi::Error::from_reason(format!("{item_path}: missing parameter"))
            })?,
            &item_path,
        )?;
        let item_span = read_span(&item, &item_path, positions)?;
        let name = read_binding_identifier(
            item.get_named_property("name")?,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{item_path}.name"),
        )?;
        let constraint_value: Unknown<'js> = item.get_named_property("constraint")?;
        let constraint = if matches!(
            constraint_value.get_type()?,
            ValueType::Null | ValueType::Undefined
        ) {
            None
        } else {
            Some(read_ts_type(
                constraint_value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.constraint"),
            )?)
        };
        let default_value: Unknown<'js> = item.get_named_property("default")?;
        let default = if matches!(
            default_value.get_type()?,
            ValueType::Null | ValueType::Undefined
        ) {
            None
        } else {
            Some(read_ts_type(
                default_value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.default"),
            )?)
        };
        params.push(TSTypeParameter::new(
            item_span,
            name,
            constraint,
            default,
            item.get::<bool>("in")?.unwrap_or(false),
            item.get::<bool>("out")?.unwrap_or(false),
            item.get::<bool>("const")?.unwrap_or(false),
            builder,
        ));
    }
    Ok(Some(TSTypeParameterDeclaration::boxed(
        span, params, builder,
    )))
}
