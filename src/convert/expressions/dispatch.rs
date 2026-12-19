#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_expression<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    context.enter(value, options.max_nodes, path)?;
    let result = read_expression_inner(value, builder, options, positions, context, depth, path);
    context.leave();
    result
}

pub(in crate::convert) fn read_expression_inner<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Expression<'a>> {
    let obj: Object<'js> = cast_object(value, path)?;
    let kind = read_required_string(&obj, "type", path)?;
    read_expression_object(
        &obj, &kind, builder, options, positions, context, depth, path,
    )
}
