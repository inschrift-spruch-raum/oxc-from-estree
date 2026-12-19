#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_jsx_element<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let opening_value: Unknown<'js> = obj.get_named_property("openingElement")?;
    let opening_obj = cast_object(opening_value, &format!("{path}.openingElement"))?;
    let opening_path = format!("{path}.openingElement");
    let opening_span = read_span(&opening_obj, &opening_path, positions)?;
    let attrs: Array<'js> = opening_obj.get_named_property("attributes")?;
    let attributes = read_jsx_attributes(
        attrs,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{opening_path}.attributes"),
    )?;
    let name = read_jsx_name(
        opening_obj.get_named_property("name")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{opening_path}.name"),
    )?;
    let type_arguments = read_type_arguments(
        &opening_obj,
        "typeArguments",
        builder,
        options,
        positions,
        context,
        depth + 1,
        &opening_path,
    )?;
    let opening = JSXOpeningElement::boxed(opening_span, name, type_arguments, attributes, builder);
    let children_array: Array<'js> = obj.get_named_property("children")?;
    let mut children = ArenaVec::new_in(builder);
    for index in 0..children_array.len() {
        let child_path = format!("{path}.children[{index}]");
        let child: Unknown<'js> = children_array
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{child_path}: missing child")))?;
        let child_obj = cast_object(child, &child_path)?;
        let child_kind = read_required_string(&child_obj, "type", &child_path)?;
        let child_span = read_span(&child_obj, &child_path, positions)?;
        match child_kind.as_str() {
            "JSXText" => {
                children.push(read_jsx_text(
                    &child_obj,
                    child_span,
                    builder,
                    positions,
                    &child_path,
                )?);
            }
            "JSXExpressionContainer" => {
                let expression_value: Unknown<'js> = child_obj.get_named_property("expression")?;
                let expression = if expression_value.get_type()? == ValueType::Object {
                    let expression_obj =
                        cast_object(expression_value, &format!("{child_path}.expression"))?;
                    if read_required_string(
                        &expression_obj,
                        "type",
                        &format!("{child_path}.expression"),
                    )? == "JSXEmptyExpression"
                    {
                        JSXExpression::new_empty_expression(
                            read_span(
                                &expression_obj,
                                &format!("{child_path}.expression"),
                                positions,
                            )?,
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
                            &format!("{child_path}.expression"),
                        )?
                        .into()
                    }
                } else {
                    return Err(napi::Error::from_reason(format!(
                        "{child_path}.expression: expected object"
                    )));
                };
                children.push(JSXChild::new_expression_container(
                    child_span, expression, builder,
                ));
            }
            "JSXSpreadChild" => {
                let expression = read_expression(
                    child_obj.get_named_property("expression")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{child_path}.expression"),
                )?;
                children.push(JSXChild::new_spread(child_span, expression, builder));
            }
            "JSXElement" | "JSXFragment" => {
                let nested = read_expression(
                    child,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &child_path,
                )?;
                match nested {
                    Expression::JSXElement(node) => children.push(JSXChild::Element(node)),
                    Expression::JSXFragment(node) => children.push(JSXChild::Fragment(node)),
                    _ => {
                        return Err(napi::Error::from_reason(format!(
                            "{child_path}: expected JSX child expression"
                        )));
                    }
                }
            }
            other => {
                return Err(napi::Error::from_reason(format!(
                    "{child_path}.type: unsupported JSX child `{other}`"
                )));
            }
        }
    }
    let closing_value: Unknown<'js> = obj.get_named_property("closingElement")?;
    let closing = match closing_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => {
            let closing_obj = cast_object(closing_value, &format!("{path}.closingElement"))?;
            let closing_path = format!("{path}.closingElement");
            let closing_span = read_span(&closing_obj, &closing_path, positions)?;
            let close_name = read_jsx_name(
                closing_obj.get_named_property("name")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{closing_path}.name"),
            )?;
            Some(JSXClosingElement::boxed(closing_span, close_name, builder))
        }
    };
    Ok(Expression::new_jsx_element(
        span, opening, children, closing, builder,
    ))
}
