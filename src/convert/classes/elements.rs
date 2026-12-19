#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_class_elements<'js, 'a>(
    elements: Array<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<ArenaVec<'a, ClassElement<'a>>> {
    let mut class_elements = ArenaVec::new_in(builder);
    for index in 0..elements.len() {
        let item_path = format!("{path}.body.body[{index}]");
        let value: Unknown<'js> = elements.get(index)?.ok_or_else(|| {
            napi::Error::from_reason(format!("{item_path}: missing class element"))
        })?;
        let item = cast_object(value, &item_path)?;
        let item_kind = read_required_string(&item, "type", &item_path)?;
        if item_kind == "TSIndexSignature" {
            context.enter(value, options.max_nodes, &item_path)?;
            let signature = read_ts_member(
                value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &item_path,
            );
            context.leave();
            let TSSignature::TSIndexSignature(signature) = signature? else {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}.type: expected TSIndexSignature"
                )));
            };
            class_elements.push(ClassElement::TSIndexSignature(signature));
            continue;
        }
        if item_kind == "StaticBlock" {
            let block_span = read_span(&item, &item_path, positions)?;
            let statements = read_statement_array(
                item.get_named_property("body")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.body"),
            )?;
            class_elements.push(ClassElement::new_static_block(
                block_span, statements, builder,
            ));
            continue;
        }
        if matches!(
            item_kind.as_str(),
            "MethodDefinition" | "TSAbstractMethodDefinition"
        ) {
            let element_span = read_span(&item, &item_path, positions)?;
            let computed = item.get::<bool>("computed")?.unwrap_or(false);
            let key = if computed {
                PropertyKey::from(read_expression(
                    item.get_named_property("key")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{item_path}.key"),
                )?)
            } else {
                read_class_property_key(
                    item.get_named_property("key")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{item_path}.key"),
                )?
            };
            let method_kind = match item.get::<String>("kind")?.as_deref().unwrap_or("method") {
                "constructor" => MethodDefinitionKind::Constructor,
                "get" => MethodDefinitionKind::Get,
                "set" => MethodDefinitionKind::Set,
                _ => MethodDefinitionKind::Method,
            };
            let function_value: Unknown<'js> = item.get_named_property("value")?;
            let function_path = format!("{item_path}.value");
            let function_obj = cast_object(function_value, &function_path)?;
            let function_span = read_span(&function_obj, &function_path, positions)?;
            let body_may_be_missing = read_required_string(&function_obj, "type", &function_path)?
                == "TSEmptyBodyFunctionExpression";
            let function = read_function_expression(
                &function_obj,
                function_span,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &function_path,
                body_may_be_missing,
            )?;
            let Expression::FunctionExpression(function) = function else {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}.value: expected FunctionExpression"
                )));
            };
            class_elements.push(ClassElement::new_method_definition(
                element_span,
                if item_kind == "TSAbstractMethodDefinition" {
                    MethodDefinitionType::TSAbstractMethodDefinition
                } else {
                    MethodDefinitionType::MethodDefinition
                },
                read_decorators(
                    &item,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &item_path,
                )?,
                key,
                function,
                method_kind,
                computed,
                item.get::<bool>("static")?.unwrap_or(false),
                item.get::<bool>("override")?.unwrap_or(false),
                item.get::<bool>("optional")?.unwrap_or(false),
                read_accessibility(&item, &item_path)?,
                builder,
            ));
            continue;
        }
        if !matches!(
            item_kind.as_str(),
            "PropertyDefinition"
                | "FieldDefinition"
                | "TSAbstractPropertyDefinition"
                | "AccessorProperty"
                | "TSAbstractAccessorProperty"
        ) {
            return Err(napi::Error::from_reason(format!(
                "{item_path}.type: unsupported class element `{item_kind}`"
            )));
        }
        let element_span = read_span(&item, &item_path, positions)?;
        let computed = item.get::<bool>("computed")?.unwrap_or(false);
        let key = if computed {
            PropertyKey::from(read_expression(
                item.get_named_property("key")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.key"),
            )?)
        } else {
            read_class_property_key(
                item.get_named_property("key")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.key"),
            )?
        };
        let value_field: Unknown<'js> = item.get_named_property("value")?;
        let initializer = match value_field.get_type()? {
            ValueType::Null | ValueType::Undefined => None,
            _ => Some(read_expression(
                value_field,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.value"),
            )?),
        };
        let is_static = item.get::<bool>("static")?.unwrap_or(false);
        let decorators = read_decorators(
            &item,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &item_path,
        )?;
        let annotation = read_ts_annotation(
            item.get_named_property("typeAnnotation")?,
            builder,
            options,
            positions,
            context,
            depth + 2,
            &format!("{item_path}.typeAnnotation"),
        )?;
        let is_override = item.get::<bool>("override")?.unwrap_or(false);
        let definite = item.get::<bool>("definite")?.unwrap_or(false);
        let accessibility = read_accessibility(&item, &item_path)?;
        let element = match item_kind.as_str() {
            "AccessorProperty" | "TSAbstractAccessorProperty" => {
                ClassElement::new_accessor_property(
                    element_span,
                    if item_kind == "TSAbstractAccessorProperty" {
                        AccessorPropertyType::TSAbstractAccessorProperty
                    } else {
                        AccessorPropertyType::AccessorProperty
                    },
                    decorators,
                    key,
                    annotation,
                    initializer,
                    computed,
                    is_static,
                    is_override,
                    definite,
                    accessibility,
                    builder,
                )
            }
            _ => ClassElement::new_property_definition(
                element_span,
                if item_kind == "TSAbstractPropertyDefinition" {
                    PropertyDefinitionType::TSAbstractPropertyDefinition
                } else {
                    PropertyDefinitionType::PropertyDefinition
                },
                decorators,
                key,
                annotation,
                initializer,
                computed,
                is_static,
                item.get::<bool>("declare")?.unwrap_or(false),
                is_override,
                item.get::<bool>("optional")?.unwrap_or(false),
                definite,
                item.get::<bool>("readonly")?.unwrap_or(false),
                accessibility,
                builder,
            ),
        };
        class_elements.push(element);
    }
    Ok(class_elements)
}
