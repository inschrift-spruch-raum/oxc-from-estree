#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_object_assignment_target<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<AssignmentTarget<'a>> {
    let span = read_span(obj, path, positions)?;
    let items: Array<'js> = obj.get_named_property("properties")?;
    if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.properties: array exceeds node budget"
        )));
    }
    let mut properties = ArenaVec::new_in(builder);
    let mut rest = None;
    for index in 0..items.len() {
        let item_path = format!("{path}.properties[{index}]");
        if !items.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing property")))?;
        let item = cast_object(value, &item_path)?;
        let kind = read_required_string(&item, "type", &item_path)?;
        if kind == "RestElement" {
            if index + 1 != items.len() {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}: rest property must be last"
                )));
            }
            let rspan = read_span(&item, &item_path, positions)?;
            let target = read_assignment_target(
                item.get_named_property("argument")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.argument"),
            )?;
            rest = Some(AssignmentTargetRest::boxed(rspan, target, builder));
            continue;
        }
        if kind != "Property" {
            return Err(napi::Error::from_reason(format!(
                "{item_path}.type: expected Property or RestElement"
            )));
        }
        let property_span = read_span(&item, &item_path, positions)?;
        let computed = item.get::<bool>("computed")?.unwrap_or(false);
        let key_value: Unknown<'js> = item.get_named_property("key")?;
        let key = if computed {
            PropertyKey::from(read_expression(
                key_value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.key"),
            )?)
        } else {
            read_property_key(
                key_value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.key"),
            )?
        };
        let value_value: Unknown<'js> = item.get_named_property("value")?;
        let value_obj = cast_object(value_value, &format!("{item_path}.value"))?;
        let value_kind = read_required_string(&value_obj, "type", &format!("{item_path}.value"))?;
        let binding = if value_kind == "AssignmentPattern" {
            let target = read_assignment_target(
                value_obj.get_named_property("left")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.value.left"),
            )?;
            let init = read_expression(
                value_obj.get_named_property("right")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.value.right"),
            )?;
            AssignmentTargetMaybeDefault::new_assignment_target_with_default(
                read_span(&value_obj, &format!("{item_path}.value"), positions)?,
                target,
                init,
                builder,
            )
        } else {
            AssignmentTargetMaybeDefault::from(read_assignment_target(
                value_value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.value"),
            )?)
        };
        if item.get::<bool>("shorthand")?.unwrap_or(false) {
            let (target, init) = match binding {
                AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(default) => {
                    let default = default.unbox();
                    (default.binding, Some(default.init))
                }
                other => (other.into_assignment_target(), None),
            };
            let (
                PropertyKey::StaticIdentifier(key),
                AssignmentTarget::AssignmentTargetIdentifier(binding),
            ) = (key, target)
            else {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}: shorthand assignment requires an identifier key and target"
                )));
            };
            if computed || key.name != binding.name {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}: shorthand assignment requires matching non-computed identifiers"
                )));
            }
            properties.push(
                AssignmentTargetProperty::new_assignment_target_property_identifier(
                    property_span,
                    binding.unbox(),
                    init,
                    builder,
                ),
            );
            continue;
        }
        properties.push(
            AssignmentTargetProperty::new_assignment_target_property_property(
                property_span,
                key,
                binding,
                computed,
                builder,
            ),
        );
    }
    Ok(AssignmentTarget::new_object_assignment_target(
        span, properties, rest, builder,
    ))
}

pub(in crate::convert) fn read_member<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
    assignment: bool,
) -> napi::Result<MemberExpression<'a>> {
    let object = read_child_expression(
        obj, "object", builder, options, positions, context, depth, path,
    )?;
    let computed = obj.get::<bool>("computed")?.unwrap_or(false);
    let optional = obj.get::<bool>("optional")?.unwrap_or(false);
    if assignment && optional {
        return Err(napi::Error::from_reason(format!(
            "{path}.optional: optional member is not assignable"
        )));
    }
    if computed {
        let property = read_child_expression(
            obj, "property", builder, options, positions, context, depth, path,
        )?;
        return Ok(MemberExpression::new_computed_member_expression(
            span, object, property, optional, builder,
        ));
    }
    let property_path = format!("{path}.property");
    let value: Unknown<'js> = obj.get_named_property("property")?;
    context.enter(value, options.max_nodes, &property_path)?;
    let result = (|| {
        let property = cast_object(value, &property_path)?;
        let kind = read_required_string(&property, "type", &property_path)?;
        if !matches!(kind.as_str(), "Identifier" | "PrivateIdentifier") {
            return Err(napi::Error::from_reason(format!(
                "{property_path}.type: expected Identifier or PrivateIdentifier"
            )));
        }
        let name = read_required_string(&property, "name", &property_path)?;
        let name = builder.allocator().alloc_str(&name);
        let property_span = read_span(&property, &property_path, positions)?;
        if kind == "PrivateIdentifier" {
            let field = oxc_ast::ast::PrivateIdentifier::new(property_span, name, builder);
            Ok(MemberExpression::new_private_field_expression(
                span, object, field, optional, builder,
            ))
        } else {
            let property = IdentifierName::new(property_span, name, builder);
            Ok(MemberExpression::new_static_member_expression(
                span, object, property, optional, builder,
            ))
        }
    })();
    context.leave();
    result
}
