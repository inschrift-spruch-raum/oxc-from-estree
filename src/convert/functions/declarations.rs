#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_function_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
    allow_anonymous: bool,
) -> napi::Result<Statement<'a>> {
    let (id, generator, is_async, type_parameters, this_param, params, return_type, body) =
        read_function_parts(
            obj, span, builder, options, positions, context, depth, path, false,
        )?;
    if id.is_none() && !allow_anonymous {
        return Err(napi::Error::from_reason(format!(
            "{path}.id: function declaration requires an Identifier"
        )));
    }
    let mut statement = Statement::new_function_declaration(
        span,
        FunctionType::FunctionDeclaration,
        id,
        generator,
        is_async,
        false,
        type_parameters,
        this_param,
        params,
        return_type,
        body,
        builder,
    );
    if let Statement::FunctionDeclaration(node) = &mut statement {
        node.pure = context.no_side_effects_starts.remove(&span.start);
    }
    Ok(statement)
}

pub(in crate::convert) fn read_function_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
    body_may_be_missing: bool,
) -> napi::Result<Expression<'a>> {
    let (id, generator, is_async, type_parameters, this_param, params, return_type, body) =
        read_function_parts(
            obj,
            span,
            builder,
            options,
            positions,
            context,
            depth,
            path,
            body_may_be_missing,
        )?;
    let mut expression = Expression::new_function_expression(
        span,
        if body.is_none() {
            FunctionType::TSEmptyBodyFunctionExpression
        } else {
            FunctionType::FunctionExpression
        },
        id,
        generator,
        is_async,
        false,
        type_parameters,
        this_param,
        params,
        return_type,
        body,
        builder,
    );
    if let Expression::FunctionExpression(node) = &mut expression {
        node.pure = !body_may_be_missing && context.no_side_effects_starts.remove(&span.start);
    }
    Ok(expression)
}

pub(in crate::convert) fn read_function_parts<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
    body_may_be_missing: bool,
) -> napi::Result<(
    Option<BindingIdentifier<'a>>,
    bool,
    bool,
    Option<oxc_allocator::Box<'a, TSTypeParameterDeclaration<'a>>>,
    Option<oxc_allocator::Box<'a, TSThisParameter<'a>>>,
    oxc_allocator::Box<'a, FormalParameters<'a>>,
    Option<oxc_allocator::Box<'a, TSTypeAnnotation<'a>>>,
    Option<oxc_allocator::Box<'a, FunctionBody<'a>>>,
)> {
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
    let generator = obj.get::<bool>("generator")?.unwrap_or(false);
    let is_async = obj.get::<bool>("async")?.unwrap_or(false);
    let type_parameters = read_ts_type_parameters(
        obj.get_named_property("typeParameters")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.typeParameters"),
    )?;
    let return_type = read_ts_annotation(
        obj.get_named_property("returnType")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.returnType"),
    )?;
    let items: Array<'js> = obj.get_named_property("params")?;
    let this_param =
        read_ts_signature_this(&items, builder, options, positions, context, depth, path)?;
    let params = read_formal_parameter_items(
        items,
        u32::from(this_param.is_some()),
        span,
        builder,
        options,
        positions,
        context,
        depth,
        path,
        FormalParameterKind::FormalParameter,
    )?;
    let body_value: Unknown<'js> = obj.get_named_property("body")?;
    let body = if body_may_be_missing
        && matches!(
            body_value.get_type()?,
            ValueType::Null | ValueType::Undefined
        ) {
        None
    } else {
        Some(read_function_body(
            body_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.body"),
        )?)
    };
    Ok((
        id,
        generator,
        is_async,
        type_parameters,
        this_param,
        params,
        return_type,
        body,
    ))
}

pub(in crate::convert) fn read_formal_parameters<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str, kind: FormalParameterKind,
) -> napi::Result<oxc_allocator::Box<'a, FormalParameters<'a>>> {
    read_formal_parameter_items(
        obj.get_named_property("params")?,
        0,
        read_span(obj, path, positions)?,
        builder,
        options,
        positions,
        context,
        depth,
        path,
        kind,
    )
}
