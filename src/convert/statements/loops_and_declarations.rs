#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_for_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let init_value: Unknown<'js> = obj.get_named_property("init")?;
    let init = match init_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        ValueType::Object => {
            let init_path = format!("{path}.init");
            context.enter(init_value, options.max_nodes, &init_path)?;
            let result = (|| {
                let init_obj = cast_object(init_value, &init_path)?;
                let init_kind = read_required_string(&init_obj, "type", &init_path)?;
                if init_kind == "VariableDeclaration" {
                    let (span, kind, declarations) = read_variable_declaration_object(
                        &init_obj,
                        builder,
                        options,
                        positions,
                        context,
                        depth + 1,
                        &init_path,
                    )?;
                    Ok(ForStatementInit::new_variable_declaration(
                        span,
                        kind,
                        declarations,
                        false,
                        builder,
                    ))
                } else {
                    read_expression_object(
                        &init_obj,
                        &init_kind,
                        builder,
                        options,
                        positions,
                        context,
                        depth + 1,
                        &init_path,
                    )
                    .map(ForStatementInit::from)
                }
            })();
            context.leave();
            Some(result?)
        }
        other => {
            return Err(napi::Error::from_reason(format!(
                "{path}.init: expected null, undefined, or object, got {other:?}"
            )));
        }
    };
    let test = read_optional_expression_field(
        obj, "test", builder, options, positions, context, depth, path,
    )?;
    let update = read_optional_expression_field(
        obj, "update", builder, options, positions, context, depth, path,
    )?;
    let body = read_required_statement_field(
        obj, "body", builder, options, positions, context, depth, path,
    )?;
    Ok(Statement::new_for_statement(
        span, init, test, update, body, builder,
    ))
}

pub(in crate::convert) fn read_for_in_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
    is_for_of: bool,
) -> napi::Result<Statement<'a>> {
    let left_value: Unknown<'js> = obj.get_named_property("left")?;
    let left_path = format!("{path}.left");
    context.enter(left_value, options.max_nodes, &left_path)?;
    let result = (|| {
        let left_obj = cast_object(left_value, &left_path)?;
        let left_kind = read_required_string(&left_obj, "type", &left_path)?;
        if left_kind == "VariableDeclaration" {
            let (span, kind, declarations) = read_variable_declaration_object(
                &left_obj,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &left_path,
            )?;
            Ok(ForStatementLeft::new_variable_declaration(
                span,
                kind,
                declarations,
                false,
                builder,
            ))
        } else {
            read_assignment_target_object(
                &left_obj,
                &left_kind,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &left_path,
            )
            .map(ForStatementLeft::from)
        }
    })();
    context.leave();
    let left = result?;
    let right = read_child_expression(
        obj, "right", builder, options, positions, context, depth, path,
    )?;
    let body = read_required_statement_field(
        obj, "body", builder, options, positions, context, depth, path,
    )?;
    if is_for_of {
        Ok(Statement::new_for_of_statement(
            span,
            obj.get::<bool>("await")?.unwrap_or(false),
            left,
            right,
            body,
            builder,
        ))
    } else {
        Ok(Statement::new_for_in_statement(
            span, left, right, body, builder,
        ))
    }
}

pub(in crate::convert) fn read_optional_expression_field<'js, 'a>(
    obj: &Object<'js>, field: &str, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<Expression<'a>>> {
    let value: Unknown<'js> = obj.get_named_property(field)?;
    match value.get_type()? {
        ValueType::Null | ValueType::Undefined => Ok(None),
        _ => read_expression(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.{field}"),
        )
        .map(Some),
    }
}

pub(in crate::convert) fn read_required_statement_field<'js, 'a>(
    obj: &Object<'js>, field: &str, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let value: Unknown<'js> = obj.get_named_property(field)?;
    if matches!(value.get_type()?, ValueType::Null | ValueType::Undefined) {
        return Err(napi::Error::from_reason(format!(
            "{path}.{field}: required statement is null or undefined"
        )));
    }
    read_statement(
        value,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.{field}"),
    )
}

pub(in crate::convert) fn read_variable_declarator<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<VariableDeclarator<'a>> {
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        if read_required_string(&obj, "type", path)? != "VariableDeclarator" {
            return Err(napi::Error::from_reason(format!(
                "{path}.type: expected VariableDeclarator"
            )));
        }
        let span = read_span(&obj, path, positions)?;
        let id_path = format!("{path}.id");
        let id_value: Unknown<'js> = obj.get_named_property("id")?;
        let id = read_binding_pattern(
            id_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &id_path,
        )?;
        let id_obj = cast_object(id_value, &id_path)?;
        let annotation = read_ts_annotation(
            id_obj.get_named_property("typeAnnotation")?,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{id_path}.typeAnnotation"),
        )?;
        let init: Unknown<'js> = obj.get_named_property("init")?;
        let init = match init.get_type()? {
            ValueType::Null | ValueType::Undefined => None,
            _ => Some(read_expression(
                init,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.init"),
            )?),
        };
        Ok(VariableDeclarator::new(
            span,
            id,
            annotation,
            init,
            obj.get::<bool>("definite")?.unwrap_or(false),
            builder,
        ))
    })();
    context.leave();
    result
}

pub(in crate::convert) fn read_empty_statement<'a>(
    span: Span, builder: &AstBuilder<'a>,
) -> Statement<'a> {
    Statement::new_empty_statement(span, builder)
}

pub(in crate::convert) fn read_debugger_statement<'a>(
    span: Span, builder: &AstBuilder<'a>,
) -> Statement<'a> {
    Statement::new_debugger_statement(span, builder)
}
