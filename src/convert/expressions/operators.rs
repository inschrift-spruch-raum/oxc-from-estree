#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_update_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let operator = match read_required_string(obj, "operator", path)?.as_str() {
        "++" => UpdateOperator::Increment,
        "--" => UpdateOperator::Decrement,
        other => {
            return Err(napi::Error::from_reason(format!(
                "{path}.operator: unsupported update operator `{other}`"
            )));
        }
    };
    let value: Unknown<'js> = obj.get_named_property("argument")?;
    let target = read_assignment_target(
        value,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.argument"),
    )?;
    let target = SimpleAssignmentTarget::try_from(target).map_err(|_| {
        napi::Error::from_reason(format!(
            "{path}.argument: expected a simple assignment target"
        ))
    })?;
    let prefix = obj.get::<bool>("prefix")?.unwrap_or(false);
    Ok(Expression::new_update_expression(
        span, operator, prefix, target, builder,
    ))
}

pub(in crate::convert) fn read_new_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let callee = read_child_expression(
        obj, "callee", builder, options, positions, context, depth, path,
    )?;
    let arguments = read_arguments(obj, builder, options, positions, context, depth, path)?;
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
        Expression::new_new_expression(span, callee, type_arguments, arguments, builder);
    if let Expression::NewExpression(node) = &mut expression {
        node.pure = context.pure_starts.remove(&span.start);
    }
    Ok(expression)
}

pub(in crate::convert) fn read_sequence_expression<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let items: Array<'js> = obj.get_named_property("expressions")?;
    if items.len() == 0 {
        return Err(napi::Error::from_reason(format!(
            "{path}.expressions: expected at least one expression"
        )));
    }
    if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.expressions: array exceeds node budget"
        )));
    }
    let mut expressions = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}.expressions[{index}]");
        if !items.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing expression")))?;
        expressions.push(read_expression(
            value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &item_path,
        )?);
    }
    Ok(Expression::new_sequence_expression(
        span,
        expressions,
        builder,
    ))
}

pub(in crate::convert) enum BinaryLeft<'a> {
    Expression(Expression<'a>),
    Private(oxc_ast::ast::PrivateIdentifier<'a>),
}

pub(in crate::convert) fn read_binary_left<'js, 'a>(
    obj: &Object<'js>, field: &str, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<BinaryLeft<'a>> {
    let value: Unknown<'js> = obj.get_named_property(field)?;
    let path = format!("{path}.{field}");
    context.enter(value, options.max_nodes, &path)?;
    let result = (|| {
        let obj = cast_object(value, &path)?;
        let kind = read_required_string(&obj, "type", &path)?;
        if kind == "PrivateIdentifier" {
            let span = read_span(&obj, &path, positions)?;
            let name = read_required_string(&obj, "name", &path)?;
            Ok(BinaryLeft::Private(oxc_ast::ast::PrivateIdentifier::new(
                span,
                builder.allocator().alloc_str(&name),
                builder,
            )))
        } else {
            read_expression_object(
                &obj,
                &kind,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &path,
            )
            .map(BinaryLeft::Expression)
        }
    })();
    context.leave();
    result
}

pub(in crate::convert) fn read_binary_operator(
    obj: &Object<'_>, path: &str,
) -> napi::Result<BinaryOperator> {
    let operator: String = obj.get_named_property("operator")?;
    let operator = match operator.as_str() {
        "==" => BinaryOperator::Equality,
        "!=" => BinaryOperator::Inequality,
        "===" => BinaryOperator::StrictEquality,
        "!==" => BinaryOperator::StrictInequality,
        "<" => BinaryOperator::LessThan,
        "<=" => BinaryOperator::LessEqualThan,
        ">" => BinaryOperator::GreaterThan,
        ">=" => BinaryOperator::GreaterEqualThan,
        "+" => BinaryOperator::Addition,
        "-" => BinaryOperator::Subtraction,
        "*" => BinaryOperator::Multiplication,
        "/" => BinaryOperator::Division,
        "%" => BinaryOperator::Remainder,
        "**" => BinaryOperator::Exponential,
        "<<" => BinaryOperator::ShiftLeft,
        ">>" => BinaryOperator::ShiftRight,
        ">>>" => BinaryOperator::ShiftRightZeroFill,
        "|" => BinaryOperator::BitwiseOR,
        "^" => BinaryOperator::BitwiseXOR,
        "&" => BinaryOperator::BitwiseAnd,
        "in" => BinaryOperator::In,
        "instanceof" => BinaryOperator::Instanceof,
        other => {
            return Err(napi::Error::from_reason(format!(
                "{path}.operator: unsupported binary operator `{other}`"
            )));
        }
    };
    Ok(operator)
}

pub(in crate::convert) fn read_logical_operator(
    obj: &Object<'_>, path: &str,
) -> napi::Result<LogicalOperator> {
    let operator = read_required_string(obj, "operator", path)?;
    Ok(match operator.as_str() {
        "||" => LogicalOperator::Or,
        "&&" => LogicalOperator::And,
        "??" => LogicalOperator::Coalesce,
        other => {
            return Err(napi::Error::from_reason(format!(
                "{path}.operator: unsupported logical operator `{other}`"
            )));
        }
    })
}

pub(in crate::convert) fn read_unary_operator(
    obj: &Object<'_>, path: &str,
) -> napi::Result<UnaryOperator> {
    Ok(
        match read_required_string(obj, "operator", path)?.as_str() {
            "+" => UnaryOperator::UnaryPlus,
            "-" => UnaryOperator::UnaryNegation,
            "!" => UnaryOperator::LogicalNot,
            "~" => UnaryOperator::BitwiseNot,
            "typeof" => UnaryOperator::Typeof,
            "void" => UnaryOperator::Void,
            "delete" => UnaryOperator::Delete,
            other => {
                return Err(napi::Error::from_reason(format!(
                    "{path}.operator: unsupported unary operator `{other}`"
                )));
            }
        },
    )
}
