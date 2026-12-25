#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_array_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let elements: Array<'js> = obj.get_named_property("elements")?;
    if usize::try_from(elements.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.elements: array exceeds node budget"
        )));
    }
    let mut out = ArenaVec::new_in(builder);
    let mut element_spans = Vec::new();
    for index in 0..elements.len() {
        let element_path = format!("{path}.elements[{index}]");
        if !elements.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{element_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = elements
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{element_path}: missing element")))?;
        if value.get_type()? == ValueType::Null {
            element_spans.push(None);
            out.push(ArrayExpressionElement::new_elision(Span::empty(0), builder));
            continue;
        }
        context.enter(value, options.max_nodes, &element_path)?;
        let result: napi::Result<ArrayExpressionElement<'a>> = (|| {
            let element_obj = cast_object(value, &element_path)?;
            let kind = read_required_string(&element_obj, "type", &element_path)?;
            if kind == "SpreadElement" {
                let element_span = read_span(&element_obj, &element_path, positions)?;
                let argument = read_child_expression(
                    &element_obj,
                    "argument",
                    builder,
                    options,
                    positions,
                    context,
                    depth,
                    &element_path,
                )?;
                Ok(ArrayExpressionElement::new_spread_element(
                    element_span,
                    argument,
                    builder,
                ))
            } else {
                let expression = read_expression_object(
                    &element_obj,
                    &kind,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &element_path,
                )?;
                Ok(ArrayExpressionElement::from(expression))
            }
        })();
        context.leave();
        let element = result?;
        element_spans.push(Some(element.span()));
        out.push(element);
    }
    if element_spans.iter().any(Option::is_none) {
        if let Some(positions) = positions {
            for (index, elision_span) in
                positions.array_elision_spans(span, &element_spans, path)?
            {
                if let ArrayExpressionElement::Elision(elision) = &mut out[index] {
                    elision.span = elision_span;
                }
            }
        }
    }
    Ok(Expression::new_array_expression(span, out, builder))
}

pub(in crate::convert) fn read_property_key<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, _depth: usize, path: &str,
) -> napi::Result<PropertyKey<'a>> {
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        let kind = read_required_string(&obj, "type", path)?;
        let span = read_span(&obj, path, positions)?;
        match kind.as_str() {
            "Identifier" => Ok(PropertyKey::new_static_identifier(
                span,
                builder
                    .allocator()
                    .alloc_str(&read_required_string(&obj, "name", path)?),
                builder,
            )),
            "Literal" => {
                let value: Unknown<'js> = obj.get_named_property("value")?;
                match value.get_type()? {
                    ValueType::String => {
                        let text: Utf16String = unsafe { value.cast()? };
                        let mut js = JSStrBuilder::new_in(builder);
                        js.push_utf16(&text);
                        Ok(PropertyKey::new_string_literal(
                            span,
                            js.into_js_str(),
                            read_string_raw(&obj, span, &text, builder, positions, path)?,
                            builder,
                        ))
                    }
                    ValueType::Number => {
                        let value = unsafe { value.cast()? };
                        let raw = read_numeric_raw(&obj, span, value, builder, positions, path)?;
                        Ok(PropertyKey::new_numeric_literal(span, value, raw, builder))
                    }
                    ValueType::Boolean => Ok(PropertyKey::new_boolean_literal(
                        span,
                        unsafe { value.cast()? },
                        builder,
                    )),
                    ValueType::Null => Ok(PropertyKey::new_null_literal(span, builder)),
                    actual => Err(napi::Error::from_reason(format!(
                        "{path}.value: unsupported property key value {actual:?}"
                    ))),
                }
            }
            other => Err(napi::Error::from_reason(format!(
                "{path}.type: unsupported property key `{other}`"
            ))),
        }
    })();
    context.leave();
    result
}

pub(in crate::convert) fn read_object_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let properties: Array<'js> = obj.get_named_property("properties")?;
    if usize::try_from(properties.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.properties: array exceeds node budget"
        )));
    }
    let mut out = ArenaVec::new_in(builder);
    for index in 0..properties.len() {
        let item_path = format!("{path}.properties[{index}]");
        if !properties.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value = properties
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing property")))?;
        let property_obj = cast_object(value, &item_path)?;
        let property_type = read_required_string(&property_obj, "type", &item_path)?;
        context.enter(value, options.max_nodes, &item_path)?;
        let result: napi::Result<ObjectPropertyKind<'a>> = (|| {
            let property_span = read_span(&property_obj, &item_path, positions)?;
            if property_type == "SpreadElement" {
                let argument = read_child_expression(
                    &property_obj,
                    "argument",
                    builder,
                    options,
                    positions,
                    context,
                    depth,
                    &item_path,
                )?;
                return Ok(ObjectPropertyKind::new_spread_property(
                    property_span,
                    argument,
                    builder,
                ));
            }
            if property_type != "Property" {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}.type: expected Property or SpreadElement"
                )));
            }
            let computed = property_obj.get::<bool>("computed")?.unwrap_or(false);
            let method = property_obj.get::<bool>("method")?.unwrap_or(false);
            let shorthand = property_obj.get::<bool>("shorthand")?.unwrap_or(false);
            let property_kind = read_required_string(&property_obj, "kind", &item_path)?;
            let method_kind = match property_kind.as_str() {
                "init" if method => Some(ObjectMethodKind::Method),
                "init" => None,
                "get" => Some(ObjectMethodKind::Get),
                "set" => Some(ObjectMethodKind::Set),
                other => {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}.kind: unsupported property kind `{other}`"
                    )));
                }
            };
            let key_value: Unknown<'js> = property_obj.get_named_property("key")?;
            let key_path = format!("{item_path}.key");
            let key = if computed {
                PropertyKey::from(read_expression(
                    key_value,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &key_path,
                )?)
            } else {
                read_property_key(
                    key_value,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &key_path,
                )?
            };
            let value_expr = read_child_expression(
                &property_obj,
                "value",
                builder,
                options,
                positions,
                context,
                depth,
                &item_path,
            )?;
            if let Some(method_kind) = method_kind {
                let Expression::FunctionExpression(function) = value_expr else {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}.value: expected FunctionExpression"
                    )));
                };
                Ok(ObjectPropertyKind::new_method_property(
                    property_span,
                    method_kind,
                    key,
                    function,
                    builder,
                ))
            } else {
                Ok(ObjectPropertyKind::new_object_property(
                    property_span,
                    key,
                    value_expr,
                    shorthand,
                    builder,
                ))
            }
        })();
        context.leave();
        out.push(result?);
    }
    Ok(Expression::new_object_expression(span, out, builder))
}
