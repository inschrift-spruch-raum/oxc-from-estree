#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_jsx_identifier<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
) -> napi::Result<JSXIdentifier<'a>> {
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    if read_required_string(&obj, "type", path)? != "JSXIdentifier" {
        return Err(napi::Error::from_reason(format!(
            "{path}.type: expected JSXIdentifier"
        )));
    }
    let name = read_required_string(&obj, "name", path)?;
    Ok(JSXIdentifier::new(
        span,
        Str::from_str_in(&name, builder),
        builder,
    ))
}

pub(in crate::convert) fn read_jsx_member_object<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<JSXMemberExpressionObject<'a>> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum depth exceeded"
        )));
    }
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        let span = read_span(&obj, path, positions)?;
        match read_required_string(&obj, "type", path)?.as_str() {
            "JSXIdentifier" => {
                let name = read_required_string(&obj, "name", path)?;
                if name == "this" {
                    return Ok(JSXMemberExpressionObject::new_this_expression(
                        span, builder,
                    ));
                }
                Ok(JSXMemberExpressionObject::new_identifier_reference(
                    span,
                    Ident::from_str_in(&name, builder),
                    builder,
                ))
            }
            "JSXMemberExpression" => {
                let object = read_jsx_member_object(
                    obj.get_named_property("object")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{path}.object"),
                )?;
                let property = read_jsx_identifier(
                    obj.get_named_property("property")?,
                    builder,
                    positions,
                    &format!("{path}.property"),
                )?;
                Ok(JSXMemberExpressionObject::new_member_expression(
                    span, object, property, builder,
                ))
            }
            other => Err(napi::Error::from_reason(format!(
                "{path}.type: unsupported JSX member object `{other}`"
            ))),
        }
    })();
    context.leave();
    result
}

pub(in crate::convert) fn read_jsx_name<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<JSXElementName<'a>> {
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    match read_required_string(&obj, "type", path)?.as_str() {
        "JSXIdentifier" => {
            let name = read_required_string(&obj, "name", path)?;
            // Oxc serializes intrinsic tags, references and `this` as JSXIdentifier.
            if name == "this" {
                return Ok(JSXElementName::new_this_expression(span, builder));
            }
            if !name.contains('-')
                && name
                    .as_bytes()
                    .first()
                    .is_some_and(|byte| !byte.is_ascii() || *byte < b'a')
            {
                return Ok(JSXElementName::new_identifier_reference(
                    span,
                    Ident::from_str_in(&name, builder),
                    builder,
                ));
            }
            Ok(JSXElementName::new_identifier(
                span,
                Str::from_str_in(&name, builder),
                builder,
            ))
        }
        "JSXNamespacedName" => {
            let namespace = read_jsx_identifier(
                obj.get_named_property("namespace")?,
                builder,
                positions,
                &format!("{path}.namespace"),
            )?;
            let name = read_jsx_identifier(
                obj.get_named_property("name")?,
                builder,
                positions,
                &format!("{path}.name"),
            )?;
            Ok(JSXElementName::new_namespaced_name(
                span, namespace, name, builder,
            ))
        }
        "JSXMemberExpression" => {
            let object = read_jsx_member_object(
                obj.get_named_property("object")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.object"),
            )?;
            let property = read_jsx_identifier(
                obj.get_named_property("property")?,
                builder,
                positions,
                &format!("{path}.property"),
            )?;
            Ok(JSXElementName::new_member_expression(
                span, object, property, builder,
            ))
        }
        other => Err(napi::Error::from_reason(format!(
            "{path}.type: unsupported JSX element name `{other}`"
        ))),
    }
}
