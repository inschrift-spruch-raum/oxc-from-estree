#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_try_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let block_value: Unknown<'js> = obj.get_named_property("block")?;
    let block = read_block_statement_boxed(
        block_value,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.block"),
    )?;
    let handler_value: Unknown<'js> = obj.get_named_property("handler")?;
    let handler = match handler_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_catch_clause(
            handler_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.handler"),
        )?),
    };
    let finalizer_value: Unknown<'js> = obj.get_named_property("finalizer")?;
    let finalizer = match finalizer_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_block_statement_boxed(
            finalizer_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.finalizer"),
        )?),
    };
    if handler.is_none() && finalizer.is_none() {
        return Err(napi::Error::from_reason(format!(
            "{path}: try requires handler or finalizer"
        )));
    }
    Ok(Statement::new_try_statement(
        span, block, handler, finalizer, builder,
    ))
}

pub(in crate::convert) fn read_catch_clause<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<oxc_allocator::Box<'a, CatchClause<'a>>> {
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        if read_required_string(&obj, "type", path)? != "CatchClause" {
            return Err(napi::Error::from_reason(format!(
                "{path}.type: expected CatchClause"
            )));
        }
        let span = read_span(&obj, path, positions)?;
        let param_value: Unknown<'js> = obj.get_named_property("param")?;
        let param = match param_value.get_type()? {
            ValueType::Null | ValueType::Undefined => None,
            _ => {
                let param_path = format!("{path}.param");
                let param_obj = cast_object(param_value, &param_path)?;
                let param_span = read_span(&param_obj, &param_path, positions)?;
                let pattern = read_binding_pattern(
                    param_value,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &param_path,
                )?;
                let annotation = read_ts_annotation(
                    param_obj.get_named_property("typeAnnotation")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 2,
                    &format!("{param_path}.typeAnnotation"),
                )?;
                Some(CatchParameter::new(
                    param_span, pattern, annotation, builder,
                ))
            }
        };
        let body = read_block_statement_boxed(
            obj.get_named_property("body")?,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.body"),
        )?;
        Ok(CatchClause::boxed(span, param, body, builder))
    })();
    context.leave();
    result
}

pub(in crate::convert) fn read_switch_statement<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let discriminant = read_child_expression(
        obj,
        "discriminant",
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )?;
    let items: Array<'js> = obj.get_named_property("cases")?;
    if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.cases: array exceeds node budget"
        )));
    }
    let mut cases = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}.cases[{index}]");
        if !items.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing case")))?;
        context.enter(value, options.max_nodes, &item_path)?;
        let result = (|| {
            let item = cast_object(value, &item_path)?;
            if read_required_string(&item, "type", &item_path)? != "SwitchCase" {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}.type: expected SwitchCase"
                )));
            }
            let case_span = read_span(&item, &item_path, positions)?;
            let test = read_optional_expression_field(
                &item, "test", builder, options, positions, context, depth, &item_path,
            )?;
            let consequent: Array<'js> = item.get_named_property("consequent")?;
            let consequent = read_statement_array(
                consequent,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.consequent"),
            )?;
            Ok::<_, napi::Error>(SwitchCase::new(case_span, test, consequent, builder))
        })();
        context.leave();
        cases.push(result?);
    }
    Ok(Statement::new_switch_statement(
        span,
        discriminant,
        cases,
        builder,
    ))
}

pub(in crate::convert) fn read_variable_kind<'js>(
    obj: &Object<'js>, path: &str,
) -> napi::Result<VariableDeclarationKind> {
    match read_required_string(obj, "kind", path)?.as_str() {
        "var" => Ok(VariableDeclarationKind::Var),
        "let" => Ok(VariableDeclarationKind::Let),
        "const" => Ok(VariableDeclarationKind::Const),
        "using" => Ok(VariableDeclarationKind::Using),
        "await using" => Ok(VariableDeclarationKind::AwaitUsing),
        other => Err(napi::Error::from_reason(format!(
            "{path}.kind: unsupported variable kind `{other}`"
        ))),
    }
}

pub(in crate::convert) fn read_variable_declaration_object<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<(
    Span,
    VariableDeclarationKind,
    ArenaVec<'a, VariableDeclarator<'a>>,
)> {
    let span = read_span(obj, path, positions)?;
    let kind = read_variable_kind(obj, path)?;
    let items: Array<'js> = obj.get_named_property("declarations")?;
    if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.declarations: array exceeds node budget"
        )));
    }
    let mut declarations = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}.declarations[{index}]");
        if !items.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing declarator")))?;
        declarations.push(read_variable_declarator(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &item_path,
        )?);
    }
    if declarations.is_empty() {
        return Err(napi::Error::from_reason(format!(
            "{path}.declarations: expected at least one declarator"
        )));
    }
    Ok((span, kind, declarations))
}
