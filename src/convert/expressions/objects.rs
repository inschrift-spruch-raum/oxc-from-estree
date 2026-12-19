#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_expression_object<'js, 'a>(
    obj: &Object<'js>, kind: &str, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    if depth > options.max_depth {
        return Err(napi::Error::from_reason(format!(
            "{path}: maximum AST depth exceeded"
        )));
    }
    let span = read_span(obj, path, positions)?;
    let result = match kind {
        "Identifier" => {
            let name = read_required_string(obj, "name", path)?;
            Ok(Expression::new_identifier(
                span,
                builder.allocator().alloc_str(&name),
                builder,
            ))
        }
        "ThisExpression" => Ok(read_this_expression(span, builder)),
        "Super" => Ok(read_super(span, builder)),
        "BinaryExpression" | "LogicalExpression" => {
            let expr = if kind == "BinaryExpression" {
                read_binary_expression(
                    obj, span, builder, options, positions, context, depth, path,
                )?
            } else {
                read_logical_expression(
                    obj, span, builder, options, positions, context, depth, path,
                )?
            };
            if !context.trivia_candidates.is_empty() {
                let boundary = match &expr {
                    Expression::BinaryExpression(node) => {
                        Some((node.left.span(), node.right.span(), node.operator.as_str()))
                    }
                    Expression::LogicalExpression(node) => {
                        Some((node.left.span(), node.right.span(), node.operator.as_str()))
                    }
                    _ => None,
                };
                if let Some((left, right, operator)) = boundary {
                    context.record_infix_boundary(left, right, operator);
                }
            }
            Ok(expr)
        }
        "UnaryExpression" => {
            read_unary_expression(obj, span, builder, options, positions, context, depth, path)
        }
        "ConditionalExpression" => read_conditional_expression(
            obj, span, builder, options, positions, context, depth, path,
        ),
        "CallExpression" => {
            read_call_expression(obj, span, builder, options, positions, context, depth, path)
        }
        "AssignmentExpression" => {
            read_assignment_expression(obj, span, builder, options, positions, context, depth, path)
        }
        "UpdateExpression" => {
            read_update_expression(obj, span, builder, options, positions, context, depth, path)
        }
        "NewExpression" => {
            read_new_expression(obj, span, builder, options, positions, context, depth, path)
        }
        "SequenceExpression" => {
            read_sequence_expression(obj, span, builder, options, positions, context, depth, path)
        }
        "ParenthesizedExpression" => {
            let mut result = read_parenthesized_expression(
                obj, span, builder, options, positions, context, depth, path,
            )?;
            if let Expression::ParenthesizedExpression(parens) = &mut result {
                match &mut parens.expression {
                    Expression::FunctionExpression(f) => f.pife = true,
                    Expression::ArrowFunctionExpression(f) => f.pife = true,
                    _ => {}
                }
                if context.no_side_effects_starts.contains(&span.start)
                    && mark_function_expression(&mut parens.expression)
                {
                    context.no_side_effects_starts.remove(&span.start);
                }
            }
            Ok(result)
        }
        "TSNonNullExpression" => read_child_expression(
            obj,
            "expression",
            builder,
            options,
            positions,
            context,
            depth,
            path,
        )
        .map(|expression| Expression::new_ts_non_null_expression(span, expression, builder)),
        "TSAsExpression" => {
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
            let annotation = read_ts_type(
                obj.get_named_property("typeAnnotation")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeAnnotation"),
            )?;
            Ok(Expression::new_ts_as_expression(
                span, expression, annotation, builder,
            ))
        }
        "TSSatisfiesExpression" => {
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
            let annotation = read_ts_type(
                obj.get_named_property("typeAnnotation")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeAnnotation"),
            )?;
            Ok(Expression::new_ts_satisfies_expression(
                span, expression, annotation, builder,
            ))
        }
        "TSTypeAssertion" => {
            let annotation = read_ts_type(
                obj.get_named_property("typeAnnotation")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeAnnotation"),
            )?;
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
            Ok(Expression::new_ts_type_assertion(
                span, annotation, expression, builder,
            ))
        }
        "TSInstantiationExpression" => read_ts_instantiation_expression(
            obj, span, builder, options, positions, context, depth, path,
        ),
        "AwaitExpression" => {
            read_await_expression(obj, span, builder, options, positions, context, depth, path)
        }
        "FunctionExpression" => read_function_expression(
            obj, span, builder, options, positions, context, depth, path, false,
        ),
        "ClassExpression" => {
            read_class_expression(obj, span, builder, options, positions, context, depth, path)
        }
        "JSXElement" => {
            read_jsx_element(obj, span, builder, options, positions, context, depth, path)
        }
        "JSXFragment" => {
            read_jsx_fragment(obj, span, builder, options, positions, context, depth, path)
        }
        "ArrowFunctionExpression" => read_arrow_function_expression(
            obj, span, builder, options, positions, context, depth, path,
        ),
        "ImportExpression" => {
            read_import_expression(obj, span, builder, options, positions, context, depth, path)
        }
        "YieldExpression" => {
            read_yield_expression(obj, span, builder, options, positions, context, depth, path)
        }
        "MetaProperty" => read_meta_property(obj, span, builder, path),
        "ChainExpression" => {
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
            let chain_element = match expression {
                Expression::CallExpression(call) => ChainElement::CallExpression(call),
                Expression::TSNonNullExpression(assertion) => {
                    ChainElement::TSNonNullExpression(assertion)
                }
                other => ChainElement::from(MemberExpression::try_from(other).map_err(|_| {
                    napi::Error::from_reason(format!(
                        "{path}.expression: expected member, call, or non-null expression"
                    ))
                })?),
            };
            Ok(Expression::new_chain_expression(
                span,
                chain_element,
                builder,
            ))
        }
        "TemplateLiteral" => read_template_literal(
            obj, span, builder, options, positions, context, depth, path,
        )
        .map(|template| {
            Expression::new_template_literal(span, template.quasis, template.expressions, builder)
        }),
        "TaggedTemplateExpression" => read_tagged_template_expression(
            obj, span, builder, options, positions, context, depth, path,
        ),
        "ObjectExpression" => {
            read_object_expression(obj, span, builder, options, positions, context, depth, path)
        }
        "MemberExpression" => read_member(
            obj, span, builder, options, positions, context, depth, path, false,
        )
        .map(Expression::from),
        "ArrayExpression" => {
            read_array_expression(obj, span, builder, options, positions, context, depth, path)
        }
        "Literal" => read_literal(obj, span, builder, path, positions),
        other => Err(napi::Error::from_reason(format!(
            "{path}: unsupported expression type `{other}`"
        ))),
    }?;
    context.record_operand_end(result.span());
    Ok(result)
}
