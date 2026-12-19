#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_jsx_attributes<'js, 'a>(
    array: Array<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<ArenaVec<'a, JSXAttributeItem<'a>>> {
    if usize::try_from(array.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}: array exceeds node budget"
        )));
    }
    let mut result = ArenaVec::new_in(builder);
    for index in 0..array.len() {
        let item_path = format!("{path}[{index}]");
        context.consume(options.max_nodes, &item_path)?;
        let value: Unknown<'js> = array
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing attribute")))?;
        let item = cast_object(value, &item_path)?;
        let kind = read_required_string(&item, "type", &item_path)?;
        let span = read_span(&item, &item_path, positions)?;
        if kind == "JSXSpreadAttribute" {
            let argument = read_expression(
                item.get_named_property("argument")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.argument"),
            )?;
            result.push(JSXAttributeItem::new_spread_attribute(
                span, argument, builder,
            ));
            continue;
        }
        if kind != "JSXAttribute" {
            return Err(napi::Error::from_reason(format!(
                "{item_path}.type: unsupported JSX attribute `{kind}`"
            )));
        }
        let name_path = format!("{item_path}.name");
        let name_obj = cast_object(item.get_named_property("name")?, &name_path)?;
        let name_span = read_span(&name_obj, &name_path, positions)?;
        let attr_name = match read_required_string(&name_obj, "type", &name_path)?.as_str() {
            "JSXIdentifier" => {
                let name = read_required_string(&name_obj, "name", &name_path)?;
                JSXAttributeName::new_identifier(
                    name_span,
                    Str::from_str_in(&name, builder),
                    builder,
                )
            }
            "JSXNamespacedName" => {
                let namespace = read_jsx_identifier(
                    name_obj.get_named_property("namespace")?,
                    builder,
                    positions,
                    &format!("{name_path}.namespace"),
                )?;
                let name = read_jsx_identifier(
                    name_obj.get_named_property("name")?,
                    builder,
                    positions,
                    &format!("{name_path}.name"),
                )?;
                JSXAttributeName::new_namespaced_name(name_span, namespace, name, builder)
            }
            other => {
                return Err(napi::Error::from_reason(format!(
                    "{name_path}.type: unsupported JSX attribute name `{other}`"
                )));
            }
        };
        let raw: Unknown<'js> = item.get_named_property("value")?;
        let attr_value = match raw.get_type()? {
            ValueType::Null | ValueType::Undefined => None,
            _ => {
                let value_path = format!("{item_path}.value");
                let value_obj = cast_object(raw, &value_path)?;
                let value_span = read_span(&value_obj, &value_path, positions)?;
                match read_required_string(&value_obj, "type", &value_path)?.as_str() {
                    "Literal" => {
                        let text = value_obj.get::<Utf16String>("value")?.ok_or_else(|| {
                            napi::Error::from_reason(format!("{value_path}.value: expected string"))
                        })?;
                        let raw = read_jsx_raw(
                            &value_obj,
                            value_span,
                            builder,
                            positions,
                            &value_path,
                            |raw| {
                                let Some(quote @ ('"' | '\'')) = raw.chars().next() else {
                                    return false;
                                };
                                raw[1..].strip_suffix(quote).is_some_and(|body| {
                                    !body.contains(quote)
                                        && body.encode_utf16().eq(text.iter().copied())
                                })
                            },
                        )?;
                        let mut js = JSStrBuilder::new_in(builder);
                        js.push_utf16(&text);
                        Some(JSXAttributeValue::new_string_literal(
                            value_span,
                            js.into_js_str(),
                            raw,
                            builder,
                        ))
                    }
                    "JSXExpressionContainer" => {
                        let expression_path = format!("{value_path}.expression");
                        let expression_value: Unknown<'js> =
                            value_obj.get_named_property("expression")?;
                        let expression_obj = cast_object(expression_value, &expression_path)?;
                        let expression =
                            if read_required_string(&expression_obj, "type", &expression_path)?
                                == "JSXEmptyExpression"
                            {
                                JSXExpression::new_empty_expression(
                                    read_span(&expression_obj, &expression_path, positions)?,
                                    builder,
                                )
                            } else {
                                read_expression(
                                    expression_value,
                                    builder,
                                    options,
                                    positions,
                                    context,
                                    depth + 1,
                                    &expression_path,
                                )?
                                .into()
                            };
                        Some(JSXAttributeValue::new_expression_container(
                            value_span, expression, builder,
                        ))
                    }
                    "JSXElement" | "JSXFragment" => {
                        let nested = read_expression(
                            raw,
                            builder,
                            options,
                            positions,
                            context,
                            depth + 1,
                            &value_path,
                        )?;
                        match nested {
                            Expression::JSXElement(node) => Some(JSXAttributeValue::Element(node)),
                            Expression::JSXFragment(node) => {
                                Some(JSXAttributeValue::Fragment(node))
                            }
                            _ => {
                                return Err(napi::Error::from_reason(format!(
                                    "{value_path}: expected JSX attribute child"
                                )));
                            }
                        }
                    }
                    other => {
                        return Err(napi::Error::from_reason(format!(
                            "{value_path}.type: unsupported JSX attribute value `{other}`"
                        )));
                    }
                }
            }
        };
        result.push(JSXAttributeItem::new_attribute(
            span, attr_name, attr_value, builder,
        ));
    }
    Ok(result)
}
