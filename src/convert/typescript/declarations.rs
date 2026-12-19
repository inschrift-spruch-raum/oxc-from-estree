#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_ts_interface_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<oxc_allocator::Box<'a, TSInterfaceDeclaration<'a>>> {
    let id = read_binding_identifier(
        obj.get_named_property("id")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.id"),
    )?;
    let type_parameters = read_ts_type_parameters(
        obj.get_named_property("typeParameters")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.typeParameters"),
    )?;
    let extends: Array<'js> = obj.get_named_property("extends")?;
    let mut heritage = ArenaVec::new_in(builder);
    for index in 0..extends.len() {
        let heritage_path = format!("{path}.extends[{index}]");
        let heritage_value = extends.get(index)?.ok_or_else(|| {
            napi::Error::from_reason(format!("{heritage_path}: missing heritage"))
        })?;
        let heritage_obj = cast_object(heritage_value, &heritage_path)?;
        let heritage_span = read_span(&heritage_obj, &heritage_path, positions)?;
        if read_required_string(&heritage_obj, "type", &heritage_path)? != "TSInterfaceHeritage" {
            return Err(napi::Error::from_reason(format!(
                "{heritage_path}.type: expected TSInterfaceHeritage"
            )));
        }
        let type_name = read_ts_type_name(
            heritage_obj.get_named_property("expression")?,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{heritage_path}.expression"),
        )?;
        let type_arguments = read_type_arguments(
            &heritage_obj,
            "typeArguments",
            builder,
            options,
            positions,
            context,
            depth + 1,
            &heritage_path,
        )?;
        heritage.push(TSInterfaceHeritage::new(
            heritage_span,
            type_name,
            type_arguments,
            builder,
        ));
    }
    let body_value: Unknown<'js> = obj.get_named_property("body")?;
    let body_obj = cast_object(body_value, &format!("{path}.body"))?;
    let body_path = format!("{path}.body");
    let body_span = read_span(&body_obj, &body_path, positions)?;
    if read_required_string(&body_obj, "type", &body_path)? != "TSInterfaceBody" {
        return Err(napi::Error::from_reason(format!(
            "{body_path}.type: expected TSInterfaceBody"
        )));
    }
    let signatures = read_ts_members(
        body_obj.get_named_property("body")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{body_path}.body"),
    )?;
    let body = TSInterfaceBody::boxed(body_span, signatures, builder);
    let declare = obj.get::<bool>("declare")?.unwrap_or(false);
    Ok(TSInterfaceDeclaration::boxed(
        span,
        id,
        type_parameters,
        heritage,
        body,
        declare,
        builder,
    ))
}

pub(in crate::convert) fn read_ts_module_reference<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSModuleReference<'a>> {
    let obj = cast_object(value, path)?;
    if read_required_string(&obj, "type", path)? == "TSExternalModuleReference" {
        context.enter(value, options.max_nodes, path)?;
        let result = (|| {
            let expression_path = format!("{path}.expression");
            let Expression::StringLiteral(expression) = read_expression(
                obj.get_named_property("expression")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &expression_path,
            )?
            else {
                return Err(napi::Error::from_reason(format!(
                    "{expression_path}: expected string literal"
                )));
            };
            Ok(TSModuleReference::new_external_module_reference(
                read_span(&obj, path, positions)?,
                expression.unbox(),
                builder,
            ))
        })();
        context.leave();
        return result;
    }
    match read_ts_type_name(value, builder, options, positions, context, depth, path)? {
        TSTypeName::IdentifierReference(id) => Ok(TSModuleReference::IdentifierReference(id)),
        TSTypeName::QualifiedName(name) => Ok(TSModuleReference::QualifiedName(name)),
        _ => Err(napi::Error::from_reason(format!(
            "{path}: expected module reference"
        ))),
    }
}
