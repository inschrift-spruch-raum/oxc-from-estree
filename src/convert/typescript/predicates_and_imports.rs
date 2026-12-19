#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_ts_type_literal_import<'js, 'a>(
    kind: &str, obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<TSType<'a>>> {
    match kind {
        "TSLiteralType" => (|| {
            read_ts_literal_type(
                obj.get_named_property("literal")?,
                builder,
                positions,
                &format!("{path}.literal"),
            )
        })()
        .map(Some),
        "TSTypeLiteral" => (|| {
            let signatures = read_ts_members(
                obj.get_named_property("members")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.members"),
            )?;
            Ok(TSType::new_ts_type_literal(span, signatures, builder))
        })()
        .map(Some),
        "TSImportType" => (|| {
            let source: Unknown<'js> = obj.get_named_property("source")?;
            let source_path = format!("{path}.source");
            let source_obj = cast_object(source, &source_path)?;
            let source = read_string_literal(&source_obj, builder, positions, &source_path)?;
            let qualifier_value: Unknown<'js> = obj.get_named_property("qualifier")?;
            let qualifier = if matches!(
                qualifier_value.get_type()?,
                ValueType::Null | ValueType::Undefined
            ) {
                None
            } else {
                Some(read_ts_import_qualifier(
                    qualifier_value,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{path}.qualifier"),
                )?)
            };
            let options_value: Unknown<'js> = obj.get_named_property("options")?;
            let import_options = if matches!(
                options_value.get_type()?,
                ValueType::Null | ValueType::Undefined
            ) {
                None
            } else {
                let options_path = format!("{path}.options");
                let options_obj = cast_object(options_value, &options_path)?;
                if read_required_string(&options_obj, "type", &options_path)? != "ObjectExpression"
                {
                    return Err(napi::Error::from_reason(format!(
                        "{options_path}.type: expected ObjectExpression"
                    )));
                }
                let expression = read_expression(
                    options_value,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &options_path,
                )?;
                match expression {
                    Expression::ObjectExpression(node) => Some(node),
                    _ => {
                        return Err(napi::Error::from_reason(format!(
                            "{options_path}: expected ObjectExpression"
                        )));
                    }
                }
            };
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
            Ok(TSType::new_ts_import_type(
                span,
                source,
                import_options,
                qualifier,
                type_arguments,
                builder,
            ))
        })()
        .map(Some),
        _ => Ok(None),
    }
}

pub(in crate::convert) fn read_ts_type_predicate_template<'js, 'a>(
    kind: &str, obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<TSType<'a>>> {
    match kind {
        "TSTypePredicate" => (|| {
            let name_path = format!("{path}.parameterName");
            let name_obj = cast_object(obj.get_named_property("parameterName")?, &name_path)?;
            let name_span = read_span(&name_obj, &name_path, positions)?;
            let name_kind = read_required_string(&name_obj, "type", &name_path)?;
            let parameter_name = match name_kind.as_str() {
                "Identifier" => TSTypePredicateName::new_identifier(
                    name_span,
                    Ident::from_str_in(
                        &read_required_string(&name_obj, "name", &name_path)?,
                        builder,
                    ),
                    builder,
                ),
                "TSThisType" => TSTypePredicateName::new_this(name_span, builder),
                other => {
                    return Err(napi::Error::from_reason(format!(
                        "{name_path}.type: unsupported predicate name `{other}`"
                    )));
                }
            };
            let annotation_value: Unknown<'js> = obj.get_named_property("typeAnnotation")?;
            let annotation = if matches!(
                annotation_value.get_type()?,
                ValueType::Null | ValueType::Undefined
            ) {
                None
            } else {
                let annotation_path = format!("{path}.typeAnnotation");
                let annotation_obj = cast_object(annotation_value, &annotation_path)?;
                Some(TSTypeAnnotation::boxed(
                    read_span(&annotation_obj, &annotation_path, positions)?,
                    read_ts_type(
                        annotation_obj.get_named_property("typeAnnotation")?,
                        builder,
                        options,
                        positions,
                        context,
                        depth + 1,
                        &format!("{annotation_path}.typeAnnotation"),
                    )?,
                    builder,
                ))
            };
            Ok(TSType::new_ts_type_predicate(
                span,
                parameter_name,
                obj.get::<bool>("asserts")?.unwrap_or(false),
                annotation,
                builder,
            ))
        })()
        .map(Some),
        "TSTemplateLiteralType" => (|| {
            let quasis: Array<'js> = obj.get_named_property("quasis")?;
            let types: Array<'js> = obj.get_named_property("types")?;
            if quasis.len().checked_sub(1) != Some(types.len()) {
                return Err(napi::Error::from_reason(format!(
                    "{path}.quasis: expected one more quasi than interpolated types"
                )));
            }
            let mut converted_quasis = ArenaVec::new_in(builder);
            for index in 0..quasis.len() {
                let item_path = format!("{path}.quasis[{index}]");
                let value = quasis.get(index)?.ok_or_else(|| {
                    napi::Error::from_reason(format!("{item_path}: missing template element"))
                })?;
                let item = cast_object(value, &item_path)?;
                if read_required_string(&item, "type", &item_path)? != "TemplateElement" {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}.type: expected TemplateElement"
                    )));
                }
                let quasi = read_template_element(value, builder, positions, &item_path)?;
                if quasi.tail != (index == quasis.len() - 1) {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}.tail: expected only the last quasi to be the tail"
                    )));
                }
                converted_quasis.push(quasi);
            }
            let mut converted_types = ArenaVec::new_in(builder);
            for index in 0..types.len() {
                let item_path = format!("{path}.types[{index}]");
                let value = types.get(index)?.ok_or_else(|| {
                    napi::Error::from_reason(format!("{item_path}: missing type"))
                })?;
                converted_types.push(read_ts_type(
                    value,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &item_path,
                )?);
            }
            Ok(TSType::new_ts_template_literal_type(
                span,
                converted_quasis,
                converted_types,
                builder,
            ))
        })()
        .map(Some),
        _ => Ok(None),
    }
}
