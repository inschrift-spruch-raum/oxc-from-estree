#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_arguments<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<ArenaVec<'a, Argument<'a>>> {
    let items: Array<'js> = obj.get_named_property("arguments")?;
    if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.arguments: array exceeds node budget"
        )));
    }
    let mut arguments = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}.arguments[{index}]");
        if !items.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing argument")))?;
        context.enter(value, options.max_nodes, &item_path)?;
        let result: napi::Result<Argument<'a>> = (|| {
            let arg_obj = cast_object(value, &item_path)?;
            let kind = read_required_string(&arg_obj, "type", &item_path)?;
            if kind == "SpreadElement" {
                let arg_span = read_span(&arg_obj, &item_path, positions)?;
                let expression = read_child_expression(
                    &arg_obj,
                    "argument",
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &item_path,
                )?;
                Ok(Argument::new_spread_element(arg_span, expression, builder))
            } else {
                let expression = read_expression_object(
                    &arg_obj,
                    &kind,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &item_path,
                )?;
                Ok(Argument::from(expression))
            }
        })();
        context.leave();
        arguments.push(result?);
    }
    Ok(arguments)
}

pub(in crate::convert) fn read_call_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let callee = read_child_expression(
        obj, "callee", builder, options, positions, context, depth, path,
    )?;
    let arguments = read_arguments(obj, builder, options, positions, context, depth, path)?;
    let optional = obj.get::<bool>("optional")?.unwrap_or(false);
    let type_arguments = read_type_arguments(
        obj,
        "typeArguments",
        builder,
        options,
        positions,
        context,
        depth + 1,
        path,
    )?;
    let mut expression =
        Expression::new_call_expression(span, callee, type_arguments, arguments, optional, builder);
    if let Expression::CallExpression(node) = &mut expression {
        node.pure = !optional && context.pure_starts.remove(&span.start);
    }
    Ok(expression)
}

pub(in crate::convert) fn read_assignment_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let operator = match read_required_string(obj, "operator", path)?.as_str() {
        "=" => AssignmentOperator::Assign,
        "+=" => AssignmentOperator::Addition,
        "-=" => AssignmentOperator::Subtraction,
        "*=" => AssignmentOperator::Multiplication,
        "/=" => AssignmentOperator::Division,
        "%=" => AssignmentOperator::Remainder,
        "**=" => AssignmentOperator::Exponential,
        "<<=" => AssignmentOperator::ShiftLeft,
        ">>=" => AssignmentOperator::ShiftRight,
        ">>>=" => AssignmentOperator::ShiftRightZeroFill,
        "|=" => AssignmentOperator::BitwiseOR,
        "^=" => AssignmentOperator::BitwiseXOR,
        "&=" => AssignmentOperator::BitwiseAnd,
        "||=" => AssignmentOperator::LogicalOr,
        "&&=" => AssignmentOperator::LogicalAnd,
        "??=" => AssignmentOperator::LogicalNullish,
        other => {
            return Err(napi::Error::from_reason(format!(
                "{path}.operator: unsupported assignment operator `{other}`"
            )));
        }
    };
    let left_value: Unknown<'js> = obj.get_named_property("left")?;
    let left = read_assignment_target(
        left_value,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.left"),
    )?;
    let right = read_child_expression(
        obj, "right", builder, options, positions, context, depth, path,
    )?;
    context.record_infix_boundary(left.span(), right.span(), operator.as_str());
    Ok(Expression::new_assignment_expression(
        span, operator, left, right, builder,
    ))
}

pub(in crate::convert) fn read_assignment_target<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<AssignmentTarget<'a>> {
    context.enter(value, options.max_nodes, path)?;
    let result =
        read_assignment_target_inner(value, builder, options, positions, context, depth, path);
    context.leave();
    result
}

pub(in crate::convert) fn read_assignment_target_inner<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<AssignmentTarget<'a>> {
    let obj = cast_object(value, path)?;
    let kind = read_required_string(&obj, "type", path)?;
    read_assignment_target_object(
        &obj, &kind, builder, options, positions, context, depth, path,
    )
}

pub(in crate::convert) fn read_assignment_target_object<'js, 'a>(
    obj: &Object<'js>, kind: &str, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<AssignmentTarget<'a>> {
    match kind {
        "TSAsExpression" | "TSSatisfiesExpression" | "TSNonNullExpression" | "TSTypeAssertion" => {
            let expression = read_expression_object(
                obj, kind, builder, options, positions, context, depth, path,
            )?;
            if !matches!(
                expression.get_inner_expression(),
                Expression::Identifier(_)
                    | Expression::StaticMemberExpression(_)
                    | Expression::ComputedMemberExpression(_)
                    | Expression::PrivateFieldExpression(_)
            ) {
                return Err(napi::Error::from_reason(format!(
                    "{path}.expression: expected a simple assignment target"
                )));
            }
            Ok(match expression {
                Expression::TSAsExpression(node) => AssignmentTarget::TSAsExpression(node),
                Expression::TSSatisfiesExpression(node) => {
                    AssignmentTarget::TSSatisfiesExpression(node)
                }
                Expression::TSNonNullExpression(node) => {
                    AssignmentTarget::TSNonNullExpression(node)
                }
                Expression::TSTypeAssertion(node) => AssignmentTarget::TSTypeAssertion(node),
                _ => unreachable!("guarded by TypeScript assignment target discriminator"),
            })
        }
        "Identifier" => {
            let span = read_span(obj, path, positions)?;
            let name = read_required_string(obj, "name", path)?;
            Ok(AssignmentTarget::new_assignment_target_identifier(
                span,
                builder.allocator().alloc_str(&name),
                builder,
            ))
        }
        "MemberExpression" => {
            let span = read_span(obj, path, positions)?;
            read_member(
                obj, span, builder, options, positions, context, depth, path, true,
            )
            .map(SimpleAssignmentTarget::from)
            .map(AssignmentTarget::from)
        }
        "ArrayPattern" => {
            read_array_assignment_target(obj, builder, options, positions, context, depth, path)
        }
        "ObjectPattern" => {
            read_object_assignment_target(obj, builder, options, positions, context, depth, path)
        }
        other => Err(napi::Error::from_reason(format!(
            "{path}.type: unsupported assignment target `{other}`"
        ))),
    }
}
