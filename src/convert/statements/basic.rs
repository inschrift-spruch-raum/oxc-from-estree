#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_expression_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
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
    Ok(Statement::new_expression_statement(
        span, expression, builder,
    ))
}

pub(in crate::convert) fn read_return_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let argument = read_optional_expression_field(
        obj, "argument", builder, options, positions, context, depth, path,
    )?;
    Ok(Statement::new_return_statement(span, argument, builder))
}

pub(in crate::convert) fn read_throw_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let argument = read_child_expression(
        obj, "argument", builder, options, positions, context, depth, path,
    )?;
    Ok(Statement::new_throw_statement(span, argument, builder))
}

pub(in crate::convert) fn read_while_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let test = read_child_expression(
        obj, "test", builder, options, positions, context, depth, path,
    )?;
    let body = read_required_statement_field(
        obj, "body", builder, options, positions, context, depth, path,
    )?;
    Ok(Statement::new_while_statement(span, test, body, builder))
}

pub(in crate::convert) fn read_do_while_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let body = read_required_statement_field(
        obj, "body", builder, options, positions, context, depth, path,
    )?;
    let test = read_child_expression(
        obj, "test", builder, options, positions, context, depth, path,
    )?;
    Ok(Statement::new_do_while_statement(span, body, test, builder))
}

pub(in crate::convert) fn read_with_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let object = read_child_expression(
        obj, "object", builder, options, positions, context, depth, path,
    )?;
    let body = read_required_statement_field(
        obj, "body", builder, options, positions, context, depth, path,
    )?;
    Ok(Statement::new_with_statement(span, object, body, builder))
}

pub(in crate::convert) fn read_block_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let body = read_statement_array(
        obj.get_named_property("body")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.body"),
    )?;
    Ok(Statement::new_block_statement(span, body, builder))
}

pub(in crate::convert) fn read_if_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let test = read_child_expression(
        obj, "test", builder, options, positions, context, depth, path,
    )?;
    let consequent = read_required_statement_field(
        obj,
        "consequent",
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?;
    let value: Unknown<'js> = obj.get_named_property("alternate")?;
    let alternate = match value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_statement(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.alternate"),
        )?),
    };
    Ok(Statement::new_if_statement(
        span, test, consequent, alternate, builder,
    ))
}

pub(in crate::convert) fn read_labeled_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let label = read_label(obj, builder, positions, path)?
        .ok_or_else(|| napi::Error::from_reason(format!("{path}.label: required label")))?;
    let body = read_required_statement_field(
        obj, "body", builder, options, positions, context, depth, path,
    )?;
    Ok(Statement::new_labeled_statement(span, label, body, builder))
}

pub(in crate::convert) fn read_break_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, positions: Option<&Positions>,
    path: &str,
) -> napi::Result<Statement<'a>> {
    let label = read_label(obj, builder, positions, path)?;
    Ok(Statement::new_break_statement(span, label, builder))
}

pub(in crate::convert) fn read_continue_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, positions: Option<&Positions>,
    path: &str,
) -> napi::Result<Statement<'a>> {
    let label = read_label(obj, builder, positions, path)?;
    Ok(Statement::new_continue_statement(span, label, builder))
}
