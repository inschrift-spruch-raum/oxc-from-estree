#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_array_assignment_target<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, options: &Options, positions: Option<&Positions>,
    context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<AssignmentTarget<'a>> {
    let span = read_span(obj, path, positions)?;
    let items: Array<'js> = obj.get_named_property("elements")?;
    if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
        return Err(napi::Error::from_reason(format!(
            "{path}.elements: array exceeds node budget"
        )));
    }
    let mut elements = ArenaVec::new_in(builder);
    let mut element_spans = Vec::new();
    let mut rest = None;
    for index in 0..items.len() {
        let item_path = format!("{path}.elements[{index}]");
        if !items.has_element(index)? {
            return Err(napi::Error::from_reason(format!(
                "{item_path}: sparse array hole"
            )));
        }
        let value: Unknown<'js> = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing element")))?;
        if value.get_type()? == ValueType::Null {
            element_spans.push(None);
            elements.push(ArrayAssignmentTargetElement::new_elision(
                Span::empty(0),
                builder,
            ));
            continue;
        }
        let item = cast_object(value, &item_path)?;
        let kind = read_required_string(&item, "type", &item_path)?;
        if kind == "RestElement" {
            if index + 1 != items.len() {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}: rest element must be last"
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
            element_spans.push(Some(rspan));
            rest = Some(AssignmentTargetRest::boxed(rspan, target, builder));
            continue;
        }
        let target = if kind == "AssignmentPattern" {
            let left = read_assignment_target(
                item.get_named_property("left")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.left"),
            )?;
            let init = read_expression(
                item.get_named_property("right")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{item_path}.right"),
            )?;
            let default_span = read_span(&item, &item_path, positions)?;
            AssignmentTargetMaybeDefault::new_assignment_target_with_default(
                default_span,
                left,
                init,
                builder,
            )
        } else {
            AssignmentTargetMaybeDefault::from(read_assignment_target(
                value,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &item_path,
            )?)
        };
        element_spans.push(Some(target.span()));
        elements.push(ArrayAssignmentTargetElement::from(target));
    }
    if element_spans.iter().any(Option::is_none) {
        if let Some(positions) = positions {
            for (index, elision_span) in
                positions.array_elision_spans(span, &element_spans, path)?
            {
                if let ArrayAssignmentTargetElement::Elision(elision) = &mut elements[index] {
                    elision.span = elision_span;
                }
            }
        }
    }
    Ok(AssignmentTarget::new_array_assignment_target(
        span, elements, rest, builder,
    ))
}
