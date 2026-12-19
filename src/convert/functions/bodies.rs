#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_arrow_function_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let is_async = obj.get::<bool>("async")?.unwrap_or(false);
    let params = read_formal_parameters(
        obj,
        builder,
        options,
        positions,
        context,
        depth,
        path,
        FormalParameterKind::ArrowFormalParameters,
    )?;
    let body_value: Unknown<'js> = obj.get_named_property("body")?;
    let body_path = format!("{path}.body");
    context.enter(body_value, options.max_nodes, &body_path)?;
    let result = (|| {
        let body_obj = cast_object(body_value, &body_path)?;
        let body_kind = read_required_string(&body_obj, "type", &body_path)?;
        if body_kind == "BlockStatement" {
            read_function_body_object(
                &body_obj,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &body_path,
            )
            .map(ArrowFunctionBody::FunctionBody)
        } else {
            read_expression_object(
                &body_obj,
                &body_kind,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &body_path,
            )
            .map(ArrowFunctionBody::from)
        }
    })();
    context.leave();
    let body = result?;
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
    let mut expression = Expression::new_arrow_function_expression(
        span,
        is_async,
        type_parameters,
        params,
        return_type,
        body,
        builder,
    );
    if let Expression::ArrowFunctionExpression(node) = &mut expression {
        node.pure = context.no_side_effects_starts.remove(&span.start);
    }
    Ok(expression)
}

pub(in crate::convert) fn read_function_body<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<oxc_allocator::Box<'a, FunctionBody<'a>>> {
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        if read_required_string(&obj, "type", path)? != "BlockStatement" {
            return Err(napi::Error::from_reason(format!(
                "{path}.type: expected BlockStatement"
            )));
        }
        read_function_body_object(&obj, builder, options, positions, context, depth, path)
    })();
    context.leave();
    result
}

pub(in crate::convert) fn read_function_body_object<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<oxc_allocator::Box<'a, FunctionBody<'a>>> {
    let span = read_span(obj, path, positions)?;
    let (directives, statements) = read_directives_and_statements(
        obj.get_named_property("body")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.body"),
    )?;
    Ok(FunctionBody::boxed(span, directives, statements, builder))
}
