#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_ts_enum_member<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSEnumMember<'a>> {
    let member = cast_object(value, path)?;
    if read_required_string(&member, "type", path)? != "TSEnumMember" {
        return Err(napi::Error::from_reason(format!(
            "{path}.type: expected TSEnumMember"
        )));
    }
    let id_path = format!("{path}.id");
    let id_value: Unknown<'js> = member.get_named_property("id")?;
    let computed = member.get::<bool>("computed")?.unwrap_or(false);
    context.enter(id_value, options.max_nodes, &id_path)?;
    let result = (|| {
        let id_obj = cast_object(id_value, &id_path)?;
        let kind = read_required_string(&id_obj, "type", &id_path)?;
        if !computed && kind == "Identifier" {
            let name = read_required_string(&id_obj, "name", &id_path)?;
            return Ok(TSEnumMemberName::new_identifier(
                read_span(&id_obj, &id_path, positions)?,
                Ident::from_str_in(&name, builder),
                builder,
            ));
        }
        match read_expression_object(
            &id_obj,
            &kind,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &id_path,
        )? {
            Expression::StringLiteral(node) if computed => {
                Ok(TSEnumMemberName::ComputedString(node))
            }
            Expression::StringLiteral(node) => Ok(TSEnumMemberName::String(node)),
            Expression::TemplateLiteral(node) if computed && node.expressions.is_empty() => {
                Ok(TSEnumMemberName::ComputedTemplateString(node))
            }
            _ => Err(napi::Error::from_reason(format!(
                "{id_path}: expected an identifier, string, or computed string without substitutions"
            ))),
        }
    })();
    context.leave();
    let id = result?;
    let value: Unknown<'js> = member.get_named_property("initializer")?;
    let initializer = if matches!(value.get_type()?, ValueType::Null | ValueType::Undefined) {
        None
    } else {
        Some(read_expression(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.initializer"),
        )?)
    };
    Ok(TSEnumMember::new(
        read_span(&member, path, positions)?,
        id,
        initializer,
        builder,
    ))
}

pub(in crate::convert) fn read_ts_type_name<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSTypeName<'a>> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    context.enter(value, options.max_nodes, path)?;
    let result = read_ts_type_name_inner(value, builder, options, positions, context, depth, path);
    context.leave();
    result
}

pub(in crate::convert) fn read_ts_type_name_inner<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSTypeName<'a>> {
    let obj = cast_object(value, path)?;
    let span = read_span(&obj, path, positions)?;
    let kind = read_required_string(&obj, "type", path)?;
    read_ts_type_name_object(
        &obj, &kind, span, builder, options, positions, context, depth, path,
    )
}

pub(in crate::convert) fn read_ts_type_name_object<'js, 'a>(
    obj: &Object<'js>, kind: &str, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSTypeName<'a>> {
    match kind {
        "Identifier" => {
            let name = read_required_string(obj, "name", path)?;
            Ok(TSTypeName::new_identifier_reference(
                span,
                Ident::from_str_in(&name, builder),
                builder,
            ))
        }
        "TSQualifiedName" => {
            let left = read_ts_type_name(
                obj.get_named_property("left")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.left"),
            )?;
            let right_obj =
                cast_object(obj.get_named_property("right")?, &format!("{path}.right"))?;
            let right_path = format!("{path}.right");
            if read_required_string(&right_obj, "type", &right_path)? != "Identifier" {
                return Err(napi::Error::from_reason(format!(
                    "{right_path}.type: expected Identifier"
                )));
            }
            let right = IdentifierName::new(
                read_span(&right_obj, &right_path, positions)?,
                Ident::from_str_in(
                    &read_required_string(&right_obj, "name", &right_path)?,
                    builder,
                ),
                builder,
            );
            Ok(TSTypeName::new_qualified_name(span, left, right, builder))
        }
        "ThisExpression" | "TSThisType" => Ok(TSTypeName::new_this_expression(span, builder)),
        other => Err(napi::Error::from_reason(format!(
            "{path}.type: unsupported TypeScript type name `{other}`"
        ))),
    }
}

pub(in crate::convert) fn read_ts_query_name<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSTypeQueryExprName<'a>> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        let span = read_span(&obj, path, positions)?;
        let kind = read_required_string(&obj, "type", path)?;
        if kind == "TSImportType" {
            let ty = read_ts_type_object(
                &obj, &kind, span, builder, options, positions, context, depth, path,
            )?;
            let TSType::TSImportType(import) = ty else {
                unreachable!("checked TSImportType discriminator")
            };
            Ok(TSTypeQueryExprName::TSImportType(import))
        } else {
            read_ts_type_name_object(
                &obj, &kind, span, builder, options, positions, context, depth, path,
            )
            .map(TSTypeQueryExprName::from)
        }
    })();
    context.leave();
    result
}
