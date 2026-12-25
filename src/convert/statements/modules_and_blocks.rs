#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_statement_modules<'js, 'a>(
    kind: &str, obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<Statement<'a>>> {
    match kind {
        "TSImportEqualsDeclaration" => (|| {
            let id = read_binding_identifier(
                obj.get_named_property("id")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.id"),
            )?;
            let module_reference = read_ts_module_reference(
                obj.get_named_property("moduleReference")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.moduleReference"),
            )?;
            let import_kind = read_import_export_kind(obj, "importKind", path)?;
            Ok(Statement::new_ts_import_equals_declaration(
                span,
                id,
                module_reference,
                import_kind,
                builder,
            ))
        })()
        .map(Some),
        "TSExportAssignment" => (|| {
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
            Ok(Statement::new_ts_export_assignment(
                span, expression, builder,
            ))
        })()
        .map(Some),
        "TSNamespaceExportDeclaration" => (|| {
            let id = read_binding_identifier(
                obj.get_named_property("id")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.id"),
            )?;
            Ok(Statement::new_ts_namespace_export_declaration(
                span,
                IdentifierName::new(id.span, id.name, builder),
                builder,
            ))
        })()
        .map(Some),
        "TSModuleDeclaration" => {
            read_ts_module_declaration(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "TSEnumDeclaration" => (|| {
            let id = read_binding_identifier(
                obj.get_named_property("id")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.id"),
            )?;
            let body_path = format!("{path}.body");
            let body = cast_object(obj.get_named_property("body")?, &body_path)?;
            if read_required_string(&body, "type", &body_path)? != "TSEnumBody" {
                return Err(napi::Error::from_reason(format!(
                    "{body_path}.type: expected TSEnumBody"
                )));
            }
            let items: Array<'js> = body.get_named_property("members")?;
            if usize::try_from(items.len()).unwrap_or(usize::MAX) > options.max_nodes {
                return Err(napi::Error::from_reason(format!(
                    "{body_path}.members: array exceeds node budget"
                )));
            }
            let mut members = ArenaVec::new_in(builder);
            for index in 0..items.len() {
                let item_path = format!("{body_path}.members[{index}]");
                if !items.has_element(index)? {
                    return Err(napi::Error::from_reason(format!(
                        "{item_path}: sparse array hole"
                    )));
                }
                let item = items.get(index)?.ok_or_else(|| {
                    napi::Error::from_reason(format!("{item_path}: missing enum member"))
                })?;
                context.enter(item, options.max_nodes, &item_path)?;
                let result = read_ts_enum_member(
                    item,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &item_path,
                );
                context.leave();
                members.push(result?);
            }
            let body = TSEnumBody::new(read_span(&body, &body_path, positions)?, members, builder);
            Ok(Statement::new_ts_enum_declaration(
                span,
                id,
                body,
                obj.get::<bool>("const")?.unwrap_or(false),
                obj.get::<bool>("declare")?.unwrap_or(false),
                builder,
            ))
        })()
        .map(Some),
        "ImportDeclaration" => {
            read_import_declaration(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "ExportAllDeclaration" => read_export_all_declaration(
            obj, span, builder, options, positions, context, depth, path,
        )
        .map(Some),
        "ExportNamedDeclaration" => read_export_named_declaration(
            obj, span, builder, options, positions, context, depth, path,
        )
        .map(Some),
        "ExportDefaultDeclaration" => read_export_default_declaration(
            obj, span, builder, options, positions, context, depth, path,
        )
        .map(Some),
        _ => Ok(None),
    }
}

pub(in crate::convert) fn read_label<'js, 'a>(
    obj: &Object<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
) -> napi::Result<Option<LabelIdentifier<'a>>> {
    let value: Unknown<'js> = obj.get_named_property("label")?;
    if matches!(value.get_type()?, ValueType::Undefined | ValueType::Null) {
        return Ok(None);
    }
    let label_path = format!("{path}.label");
    let label = cast_object(value, &label_path)?;
    let span = read_span(&label, &label_path, positions)?;
    let name = read_required_string(&label, "name", &label_path)?;
    // The builder assigns a unique NodeId; semantic analysis resolves `label_id`.
    Ok(Some(LabelIdentifier::new(
        span,
        builder.allocator().alloc_str(&name),
        builder,
    )))
}

pub(in crate::convert) fn read_block_statement_boxed<'js, 'a>(
    value: Unknown<'js>, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<oxc_allocator::Box<'a, BlockStatement<'a>>> {
    context.enter(value, options.max_nodes, path)?;
    let result = (|| {
        let obj = cast_object(value, path)?;
        if read_required_string(&obj, "type", path)? != "BlockStatement" {
            return Err(napi::Error::from_reason(format!(
                "{path}.type: expected BlockStatement"
            )));
        }
        let span = read_span(&obj, path, positions)?;
        let statements = read_statement_array(
            obj.get_named_property("body")?,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.body"),
        )?;
        Ok(BlockStatement::boxed(span, statements, builder))
    })();
    context.leave();
    result
}
