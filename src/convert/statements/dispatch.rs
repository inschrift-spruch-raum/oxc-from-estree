#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_statement_array<'js, 'a>(
    array: Array<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<ArenaVec<'a, Statement<'a>>> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    if usize::try_from(array.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}: array exceeds node budget"
        )));
    }
    let mut out = ArenaVec::new_in(builder);
    for index in 0..array.len() {
        if !array.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{path}[{index}]: sparse array hole"
            )));
        }
        let value: Unknown<'js> = array
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{path}[{index}]: missing element")))?;
        out.push(read_statement(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}[{index}]"),
        )?);
    }
    Ok(out)
}

pub(in crate::convert) fn read_statement<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    context.enter(value, options.max_nodes, path)?;
    let result = read_statement_inner(value, builder, options, positions, context, depth, path);
    context.leave();
    let mut statement = result?;
    let span = statement.span();
    if !span.is_empty() && context.trivia_candidates.contains(&span.end) {
        context.statement_ends.insert(span.end);
    }
    let start = span.start;
    if context.no_side_effects_starts.contains(&start) && mark_function_statement(&mut statement) {
        context.no_side_effects_starts.remove(&start);
    }
    Ok(statement)
}

pub(in crate::convert) fn mark_function_expression(expr: &mut Expression<'_>) -> bool {
    match expr {
        Expression::FunctionExpression(f) => f.pure = true,
        Expression::ArrowFunctionExpression(f) => f.pure = true,
        _ => return false,
    }
    true
}

pub(in crate::convert) fn mark_function_statement(statement: &mut Statement<'_>) -> bool {
    use oxc_ast::ast::ExportDefaultDeclarationKind as DefaultKind;
    let variable = match statement {
        Statement::FunctionDeclaration(f) => {
            f.pure = true;
            return true;
        }
        Statement::ExportDefaultDeclaration(export) => {
            match &mut export.declaration {
                DefaultKind::FunctionDeclaration(f) | DefaultKind::FunctionExpression(f) => {
                    f.pure = true
                }
                DefaultKind::ArrowFunctionExpression(f) => f.pure = true,
                _ => return false,
            }
            return true;
        }
        Statement::ExportDeclaration(export) => match &mut export.declaration {
            Declaration::FunctionDeclaration(f) => {
                f.pure = true;
                return true;
            }
            Declaration::VariableDeclaration(var) => var,
            _ => return false,
        },
        Statement::VariableDeclaration(var) => var,
        _ => return false,
    };
    variable.kind.is_const()
        && variable
            .declarations
            .first_mut()
            .and_then(|decl| decl.init.as_mut())
            .is_some_and(mark_function_expression)
}

pub(in crate::convert) fn read_statement_inner<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let obj: Object<'js> = cast_object(value, path)?;
    let kind = read_required_string(&obj, "type", path)?;
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    let span = read_span(&obj, path, positions)?;
    if let Some(result) = read_statement_basic(
        kind.as_str(),
        &obj,
        span,
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )? {
        return Ok(result);
    }
    if let Some(result) = read_statement_control(
        kind.as_str(),
        &obj,
        span,
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )? {
        return Ok(result);
    }
    if let Some(result) = read_statement_declarations(
        kind.as_str(),
        &obj,
        span,
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )? {
        return Ok(result);
    }
    if let Some(result) = read_statement_modules(
        kind.as_str(),
        &obj,
        span,
        builder,
        options,
        positions,
        context,
        depth,
        path,
    )? {
        return Ok(result);
    }
    Err(napi::Error::from_reason(format!(
        "{path}.type: unsupported statement `{}`",
        kind
    )))
}

pub(in crate::convert) fn read_statement_basic<'js, 'a>(
    kind: &str, obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<Statement<'a>>> {
    match kind {
        "EmptyStatement" => Ok(Some(read_empty_statement(span, builder))),
        "ExpressionStatement" => {
            read_expression_statement(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "BlockStatement" => {
            read_block_statement(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "ReturnStatement" => {
            read_return_statement(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "ThrowStatement" => {
            read_throw_statement(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "DebuggerStatement" => Ok(Some(read_debugger_statement(span, builder))),
        "BreakStatement" => read_break_statement(obj, span, builder, positions, path).map(Some),
        "ContinueStatement" => {
            read_continue_statement(obj, span, builder, positions, path).map(Some)
        }
        _ => Ok(None),
    }
}
