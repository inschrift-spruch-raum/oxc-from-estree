#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_import_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let source = read_child_expression(
        obj, "source", builder, options, positions, context, depth, path,
    )?;
    let options_value: Unknown<'js> = obj.get_named_property("options")?;
    let options = match options_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_expression(
            options_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.options"),
        )?),
    };
    Ok(Expression::new_import_expression(
        span,
        source,
        options,
        read_import_phase(obj, path)?,
        builder,
    ))
}

pub(in crate::convert) fn read_meta_property<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, path: &str,
) -> napi::Result<Expression<'a>> {
    let meta: Object<'js> = cast_object(obj.get_named_property("meta")?, &format!("{path}.meta"))?;
    let property: Object<'js> = cast_object(
        obj.get_named_property("property")?,
        &format!("{path}.property"),
    )?;
    let meta_name = read_required_string(&meta, "name", &format!("{path}.meta"))?;
    let property_name = read_required_string(&property, "name", &format!("{path}.property"))?;
    match (meta_name.as_str(), property_name.as_str()) {
        ("import", "meta") => Ok(Expression::new_import_meta(span, builder)),
        ("new", "target") => Ok(Expression::new_new_target(span, builder)),
        _ => Err(napi::Error::from_reason(format!(
            "{path}: unsupported meta property `{meta_name}.{property_name}`"
        ))),
    }
}

pub(in crate::convert) fn read_template_element<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, item_path: &str,
) -> napi::Result<TemplateElement<'a>> {
    let item = cast_object(value, item_path)?;
    let item_span = read_span(&item, item_path, positions)?;
    let value_obj: Object<'js> = item.get_named_property("value")?;
    let raw: Utf16String = value_obj.get_named_property("raw")?;
    let raw = String::from_utf16(&raw)
        .map_err(|e| napi::Error::from_reason(format!("{item_path}.value.raw: {e}")))?;
    let cooked_value: Unknown<'js> = value_obj.get_named_property("cooked")?;
    let cooked = match cooked_value.get_type()? {
        ValueType::Null => None,
        ValueType::String => {
            let cooked: Utf16String = unsafe { cooked_value.cast()? };
            let mut js = JSStrBuilder::new_in(builder);
            js.push_utf16(&cooked);
            Some(js.into_js_str())
        }
        other => {
            return Err(napi::Error::from_reason(format!(
                "{item_path}.value.cooked: expected String or null, got {other:?}"
            )));
        }
    };
    let tail = item.get::<bool>("tail")?.unwrap_or(false);
    Ok(TemplateElement::new(
        item_span,
        TemplateElementValue {
            raw: Str::from_str_in(&raw, builder),
            cooked,
        },
        tail,
        builder,
    ))
}

pub(in crate::convert) fn read_template_literal<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TemplateLiteral<'a>> {
    let quasi_values: Array<'js> = obj.get_named_property("quasis")?;
    let expression_values: Array<'js> = obj.get_named_property("expressions")?;
    let qlen = usize::try_from(quasi_values.len()).unwrap_or(usize::MAX);
    let elen = usize::try_from(expression_values.len()).unwrap_or(usize::MAX);
    if qlen > options.max_nodes || elen > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}: template arrays exceed node budget"
        )));
    }
    if qlen != elen.saturating_add(1) {
        return Err(napi::Error::from_reason(format!(
            "{path}: expected one more quasi than interpolation"
        )));
    }
    let mut quasis = ArenaVec::new_in(builder);
    for index in 0..quasi_values.len() {
        let item_path = format!("{path}.quasis[{index}]");
        if !quasi_values.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = quasi_values
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing quasi")))?;
        context.enter(value, options.max_nodes, &item_path)?;
        let result = read_template_element(value, builder, positions, &item_path);
        context.leave();
        quasis.push(result?);
    }
    let mut expressions = ArenaVec::new_in(builder);
    for index in 0..expression_values.len() {
        let item_path = format!("{path}.expressions[{index}]");
        if !expression_values.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = expression_values
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing expression")))?;
        if value.get_type()? == ValueType::Null {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: null interpolation"
            )));
        }
        expressions.push(read_expression(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &item_path,
        )?);
    }
    Ok(TemplateLiteral::new(span, quasis, expressions, builder))
}

pub(in crate::convert) fn read_tagged_template_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let tag = read_child_expression(
        obj, "tag", builder, options, positions, context, depth, path,
    )?;
    let quasi_value: Unknown<'js> = obj.get_named_property("quasi")?;
    context.enter(quasi_value, options.max_nodes, &format!("{path}.quasi"))?;
    let quasi_result = (|| {
        let quasi_obj = cast_object(quasi_value, &format!("{path}.quasi"))?;
        if read_required_string(&quasi_obj, "type", &format!("{path}.quasi"))? != "TemplateLiteral"
        {
            return Err(napi::Error::from_reason(format!(
                "{path}.quasi.type: expected TemplateLiteral"
            )));
        }
        let quasi_span = read_span(&quasi_obj, &format!("{path}.quasi"), positions)?;
        read_template_literal(
            &quasi_obj,
            quasi_span,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.quasi"),
        )
    })();
    context.leave();
    let quasi = quasi_result?;
    let type_arguments = read_type_arguments(
        obj,
        "typeArguments",
        builder,
        options,
        positions,
        context,
        depth + 1,
        path,
    )?;
    Ok(Expression::new_tagged_template_expression(
        span,
        tag,
        type_arguments,
        quasi,
        builder,
    ))
}

pub(in crate::convert) fn read_child_expression<'js, 'a>(
    obj: &Object<'js>, field: &str, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let value: Unknown<'js> = obj.get_named_property(field)?;
    read_expression(
        value,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.{field}"),
    )
}
