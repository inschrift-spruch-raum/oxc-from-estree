#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_class<'js, 'a>(
    obj: &Object<'js>, span: Span, kind: ClassType, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<oxc_allocator::Box<'a, Class<'a>>> {
    let id_value: Unknown<'js> = obj.get_named_property("id")?;
    let id = match id_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_binding_identifier(
            id_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.id"),
        )?),
    };
    let super_value: Unknown<'js> = obj.get_named_property("superClass")?;
    let heritage = match super_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(ClassHeritage::new(
            read_expression(
                super_value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.superClass"),
            )?,
            read_type_arguments(
                obj,
                "superTypeArguments",
                builder,
                options,
                positions,
                context,
                depth + 1,
                path,
            )?,
            builder,
        )),
    };
    let type_parameters = read_ts_type_parameters(
        obj.get_named_property("typeParameters")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.typeParameters"),
    )?;
    let mut implements = ArenaVec::new_in(builder);
    let clauses: Unknown<'js> = obj.get_named_property("implements")?;
    if !matches!(clauses.get_type()?, ValueType::Null | ValueType::Undefined) {
        let clauses: Array<'js> = unsafe { clauses.cast()? };
        if clauses.len() as usize > options.max_nodes {
            return Err(napi::Error::from_reason(format!(
                "{path}.implements: array exceeds node budget"
            )));
        }
        for index in 0..clauses.len() {
            let item_path = format!("{path}.implements[{index}]");
            let value = clauses.get(index)?.ok_or_else(|| {
                napi::Error::from_reason(format!("{item_path}: missing implemented type"))
            })?;
            context.enter(value, options.max_nodes, &item_path)?;
            let result = (|| {
                let item = cast_object(value, &item_path)?;
                if read_required_string(&item, "type", &item_path)? != "TSClassImplements" {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}.type: expected TSClassImplements"
                    )));
                }
                let name = read_ts_type_name(
                    item.get_named_property("expression")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 2,
                    &format!("{item_path}.expression"),
                )?;
                let arguments = read_type_arguments(
                    &item,
                    "typeArguments",
                    builder,
                    options,
                    positions,
                    context,
                    depth + 2,
                    &item_path,
                )?;
                Ok(TSClassImplements::new(
                    read_span(&item, &item_path, positions)?,
                    name,
                    arguments,
                    builder,
                ))
            })();
            context.leave();
            implements.push(result?);
        }
    }
    let body_value: Unknown<'js> = obj.get_named_property("body")?;
    let body_obj = cast_object(body_value, &format!("{path}.body"))?;
    if read_required_string(&body_obj, "type", &format!("{path}.body"))? != "ClassBody" {
        return Err(napi::Error::from_reason(format!(
            "{path}.body.type: expected ClassBody"
        )));
    }
    let body_span = read_span(&body_obj, &format!("{path}.body"), positions)?;
    let elements: Array<'js> = body_obj.get_named_property("body")?;
    if usize::try_from(elements.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.body.body: array exceeds node budget"
        )));
    }
    let class_elements =
        read_class_elements(elements, builder, options, positions, context, depth, path)?;
    Ok(Class::boxed(
        span,
        kind,
        read_decorators(obj, builder, options, positions, context, depth, path)?,
        id,
        type_parameters,
        heritage,
        implements,
        ClassBody::boxed(body_span, class_elements, builder),
        obj.get::<bool>("abstract")?.unwrap_or(false),
        obj.get::<bool>("declare")?.unwrap_or(false),
        builder,
    ))
}

pub(in crate::convert) fn read_class_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    Ok(Statement::ClassDeclaration(read_class(
        obj,
        span,
        ClassType::ClassDeclaration,
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?))
}

pub(in crate::convert) fn read_class_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    Ok(Expression::ClassExpression(read_class(
        obj,
        span,
        ClassType::ClassExpression,
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?))
}
