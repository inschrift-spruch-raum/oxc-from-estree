#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_ts_type_mapped<'js, 'a>(
    kind: &str, obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<TSType<'a>>> {
    match kind {
        "TSMappedType" => (|| { {
            let key_path = format!("{path}.key");
            let key_obj = cast_object(obj.get_named_property("key")?, &key_path)?;
            if read_required_string(&key_obj, "type", &key_path)? != "Identifier" {
                return Err(napi::Error::from_reason(format!(
                    "{key_path}.type: expected Identifier"
                )));
            }
            let key = BindingIdentifier::new(
                read_span(&key_obj, &key_path, positions)?,
                builder
                    .allocator()
                    .alloc_str(&read_required_string(&key_obj, "name", &key_path)?),
                builder,
            );
            let constraint = read_ts_type(
                obj.get_named_property("constraint")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.constraint"),
            )?;
            let name_value: Unknown<'js> = obj.get_named_property("nameType")?;
            let name_type = if matches!(
                name_value.get_type()?,
                ValueType::Null | ValueType::Undefined
            ) {
                None
            } else {
                Some(read_ts_type(
                    name_value,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{path}.nameType"),
                )?)
            };
            let type_value: Unknown<'js> = obj.get_named_property("typeAnnotation")?;
            let type_annotation = if matches!(
                type_value.get_type()?,
                ValueType::Null | ValueType::Undefined
            ) {
                None
            } else {
                Some(read_ts_type(
                    type_value,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{path}.typeAnnotation"),
                )?)
            };
            let read_modifier =
                |field: &str| -> napi::Result<Option<TSMappedTypeModifierOperator>> {
                    let value: Unknown<'js> = obj.get_named_property(field)?;
                    match value.get_type()? {
                        ValueType::Null | ValueType::Undefined => Ok(None),
                        ValueType::Boolean => {
                            let enabled: bool = unsafe { value.cast()? };
                            Ok(enabled.then_some(TSMappedTypeModifierOperator::True))
                        }
                        ValueType::String => {
                            let modifier: String = unsafe { value.cast()? };
                            match modifier.as_str() {
                                "+" => Ok(Some(TSMappedTypeModifierOperator::Plus)),
                                "-" => Ok(Some(TSMappedTypeModifierOperator::Minus)),
                                "true" => Ok(Some(TSMappedTypeModifierOperator::True)),
                                other => Err(napi::Error::from_reason(format!(
                                    "{path}.{field}: invalid modifier `{other}`"
                                ))),
                            }
                        }
                        other => Err(napi::Error::from_reason(format!(
                            "{path}.{field}: expected boolean, string, null, or undefined, got {other:?}"
                        ))),
                    }
                };
            let optional = read_modifier("optional")?;
            let readonly = read_modifier("readonly")?;
            Ok(TSType::new_ts_mapped_type(
                span,
                key,
                constraint,
                name_type,
                type_annotation,
                optional,
                readonly,
                builder,
            ))
        } })().map(Some),
        _ => Ok(None),
    }
}

pub(in crate::convert) fn read_ts_type_reference<'js, 'a>(
    kind: &str, obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<TSType<'a>>> {
    match kind {
        "TSTypeReference" => (|| {
            let type_name = read_ts_type_name(
                obj.get_named_property("typeName")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeName"),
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
            Ok(TSType::new_ts_type_reference(
                span,
                type_name,
                type_arguments,
                builder,
            ))
        })()
        .map(Some),
        _ => Ok(None),
    }
}

pub(in crate::convert) fn read_ts_array_type<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSType<'a>> {
    let element_type = read_ts_type(
        obj.get_named_property("elementType")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.elementType"),
    )?;
    Ok(TSType::new_ts_array_type(span, element_type, builder))
}

pub(in crate::convert) fn read_ts_indexed_access_type<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSType<'a>> {
    let object_type = read_ts_type(
        obj.get_named_property("objectType")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.objectType"),
    )?;
    let index_type = read_ts_type(
        obj.get_named_property("indexType")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.indexType"),
    )?;
    Ok(TSType::new_ts_indexed_access_type(
        span,
        object_type,
        index_type,
        builder,
    ))
}

pub(in crate::convert) fn read_ts_infer_type<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<TSType<'a>> {
    let type_parameter = read_ts_type_parameter(
        obj.get_named_property("typeParameter")?,
        builder,
        options,
        positions,
        context,
        depth + 1,
        &format!("{path}.typeParameter"),
    )?;
    Ok(TSType::new_ts_infer_type(span, type_parameter, builder))
}
