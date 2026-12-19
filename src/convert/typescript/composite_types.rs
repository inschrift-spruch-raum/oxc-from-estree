#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_ts_type_composite<'js, 'a>(
    kind: &str, obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<TSType<'a>>> {
    match kind {
        "TSArrayType" => {
            read_ts_array_type(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "TSIndexedAccessType" => read_ts_indexed_access_type(
            obj, span, builder, options, positions, context, depth, path,
        )
        .map(Some),
        "TSInferType" => {
            read_ts_infer_type(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "TSConditionalType" => {
            read_ts_conditional_type(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "TSParenthesizedType" => {
            read_ts_parenthesized_type(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "TSUnionType" => {
            read_ts_union_type(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "TSIntersectionType" => {
            read_ts_intersection_type(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "TSJSDocUnknownType" => Ok(Some(TSType::new_js_doc_unknown_type(span, builder))),
        "TSJSDocNullableType" | "TSJSDocNonNullableType" => (|| {
            let annotation = read_ts_type(
                obj.get_named_property("typeAnnotation")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeAnnotation"),
            )?;
            let postfix = obj.get::<bool>("postfix")?.unwrap_or(false);
            Ok(if kind == "TSJSDocNullableType" {
                TSType::new_js_doc_nullable_type(span, annotation, postfix, builder)
            } else {
                TSType::new_js_doc_non_nullable_type(span, annotation, postfix, builder)
            })
        })()
        .map(Some),
        _ => Ok(None),
    }
}

pub(in crate::convert) fn read_ts_type_tuple_operator<'js, 'a>(
    kind: &str, obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<TSType<'a>>> {
    match kind {
        "TSTupleType" => (|| { {
            let items: Array<'js> = obj.get_named_property("elementTypes")?;
            if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
                return Err(napi::Error::from_reason(format!(
                    "{path}.elementTypes: array exceeds node budget"
                )));
            }
            let mut elements = ArenaVec::new_in(builder);
            for index in 0..items.len() {
                let item_path = format!("{path}.elementTypes[{index}]");
                let item = items.get(index)?.ok_or_else(|| {
                    napi::Error::from_reason(format!("{item_path}: missing type"))
                })?;
                elements.push(read_ts_tuple_element(
                    item,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &item_path,
                )?);
            }
            Ok(TSType::new_ts_tuple_type(span, elements, builder))
        } })().map(Some),
        "TSNamedTupleMember" => (|| { {
            let label_path = format!("{path}.label");
            let label_obj = cast_object(obj.get_named_property("label")?, &label_path)?;
            if read_required_string(&label_obj, "type", &label_path)? != "Identifier" {
                return Err(napi::Error::from_reason(format!(
                    "{label_path}.type: expected Identifier"
                )));
            }
            let label = IdentifierName::new(
                read_span(&label_obj, &label_path, positions)?,
                Ident::from_str_in(
                    &read_required_string(&label_obj, "name", &label_path)?,
                    builder,
                ),
                builder,
            );
            let element = read_ts_tuple_element(
                obj.get_named_property("elementType")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.elementType"),
            )?;
            if matches!(
                element,
                TSTupleElement::TSOptionalType(_) | TSTupleElement::TSRestType(_)
            ) {
                return Err(napi::Error::from_reason(format!(
                    "{path}.elementType: rest wraps the named member and optional belongs on the member"
                )));
            }
            Ok(TSType::new_ts_named_tuple_member(
                span,
                label,
                element,
                obj.get::<bool>("optional")?.unwrap_or(false),
                builder,
            ))
        } })().map(Some),
        "TSTypeOperator" => (|| { {
            let operator = match read_required_string(obj, "operator", path)?.as_str() {
                "keyof" => TSTypeOperatorOperator::Keyof,
                "unique" => TSTypeOperatorOperator::Unique,
                "readonly" => TSTypeOperatorOperator::Readonly,
                other => {
                    return Err(napi::Error::from_reason(format!(
                        "{path}.operator: unsupported TypeScript operator `{other}`"
                    )));
                }
            };
            Ok(TSType::new_ts_type_operator_type(
                span,
                operator,
                read_ts_type(
                    obj.get_named_property("typeAnnotation")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{path}.typeAnnotation"),
                )?,
                builder,
            ))
        } })().map(Some),
        "TSTypeQuery" => (|| { {
            let expr_path = format!("{path}.exprName");
            let value: Unknown<'js> = obj.get_named_property("exprName")?;
            let expr_name = read_ts_query_name(
                value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &expr_path,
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
            )?;
            Ok(TSType::new_ts_type_query(
                span,
                expr_name,
                type_arguments,
                builder,
            ))
        } })().map(Some),
        _ => Ok(None),
    }
}
