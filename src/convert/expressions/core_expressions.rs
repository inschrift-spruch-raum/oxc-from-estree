#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_ts_instantiation_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let expression = read_child_expression(
        obj,
        "expression",
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?;
    let type_arguments = read_type_arguments(
        obj,
        "typeArguments",
        builder,
        options,
        positions,
        context,
        depth + 1,
        path,
    )?
    .ok_or_else(|| {
        napi::Error::from_reason(format!(
            "{path}.typeArguments: expected TSTypeParameterInstantiation"
        ))
    })?;
    Ok(Expression::new_ts_instantiation_expression(
        span,
        expression,
        type_arguments,
        builder,
    ))
}

pub(in crate::convert) fn read_this_expression<'a>(
    span: Span, builder: &AstBuilder<'a>,
) -> Expression<'a> {
    Expression::new_this_expression(span, builder)
}

pub(in crate::convert) fn read_super<'a>(span: Span, builder: &AstBuilder<'a>) -> Expression<'a> {
    Expression::new_super(span, builder)
}

pub(in crate::convert) fn read_binary_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let operator = read_binary_operator(obj, path)?;
    let left = read_binary_left(
        obj, "left", builder, options, positions, context, depth, path,
    )?;
    let right = read_child_expression(
        obj, "right", builder, options, positions, context, depth, path,
    )?;
    Ok(match left {
        BinaryLeft::Expression(left) => {
            Expression::new_binary_expression(span, left, operator, right, builder)
        }
        BinaryLeft::Private(left) if operator == BinaryOperator::In => {
            Expression::new_private_in_expression(span, left, right, builder)
        }
        BinaryLeft::Private(_) => {
            return Err(napi::Error::from_reason(format!(
                "{path}.operator: private name requires the in operator"
            )));
        }
    })
}

pub(in crate::convert) fn read_conditional_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let test = read_child_expression(
        obj, "test", builder, options, positions, context, depth, path,
    )?;
    let consequent = read_child_expression(
        obj,
        "consequent",
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?;
    let alternate = read_child_expression(
        obj,
        "alternate",
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?;
    Ok(Expression::new_conditional_expression(
        span, test, consequent, alternate, builder,
    ))
}

pub(in crate::convert) fn read_await_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let argument = read_child_expression(
        obj, "argument", builder, options, positions, context, depth, path,
    )?;
    Ok(Expression::new_await_expression(span, argument, builder))
}

pub(in crate::convert) fn read_parenthesized_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let expression = read_child_expression(
        obj,
        "expression",
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?;
    Ok(Expression::new_parenthesized_expression(
        span, expression, builder,
    ))
}

pub(in crate::convert) fn read_logical_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let operator = read_logical_operator(obj, path)?;
    let left = read_child_expression(
        obj, "left", builder, options, positions, context, depth, path,
    )?;
    let right = read_child_expression(
        obj, "right", builder, options, positions, context, depth, path,
    )?;
    Ok(Expression::new_logical_expression(
        span, left, operator, right, builder,
    ))
}

pub(in crate::convert) fn read_unary_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let operator = read_unary_operator(obj, path)?;
    let argument = read_child_expression(
        obj, "argument", builder, options, positions, context, depth, path,
    )?;
    Ok(Expression::new_unary_expression(
        span, operator, argument, builder,
    ))
}

pub(in crate::convert) fn read_yield_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let value: Unknown<'js> = obj.get_named_property("argument")?;
    let argument = match value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_expression(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.argument"),
        )?),
    };
    let delegate = obj.get::<bool>("delegate")?.unwrap_or(false);
    Ok(Expression::new_yield_expression(
        span, delegate, argument, builder,
    ))
}
