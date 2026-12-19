#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_import_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let items: Array<'js> = obj.get_named_property("specifiers")?;
    let mut specifiers = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}.specifiers[{index}]");
        let value: Unknown<'js> = items
            .get(index)?
            .ok_or_else(|| napi::Error::from_reason(format!("{item_path}: missing specifier")))?;
        let item = cast_object(value, &item_path)?;
        let kind = read_required_string(&item, "type", &item_path)?;
        let item_span = read_span(&item, &item_path, positions)?;
        let specifier = match kind.as_str() {
            "ImportDefaultSpecifier" => {
                let local = read_binding_identifier(
                    item.get_named_property("local")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{item_path}.local"),
                )?;
                ImportDeclarationSpecifier::new_import_default_specifier(item_span, local, builder)
            }
            "ImportNamespaceSpecifier" => {
                let local = read_binding_identifier(
                    item.get_named_property("local")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{item_path}.local"),
                )?;
                ImportDeclarationSpecifier::new_import_namespace_specifier(
                    item_span, local, builder,
                )
            }
            "ImportSpecifier" => {
                let imported = read_module_export_name(
                    item.get_named_property("imported")?,
                    builder,
                    positions,
                    &format!("{item_path}.imported"),
                    false,
                )?;
                let local = read_binding_identifier(
                    item.get_named_property("local")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{item_path}.local"),
                )?;
                ImportDeclarationSpecifier::new_import_specifier(
                    item_span,
                    imported,
                    local,
                    read_import_export_kind(&item, "importKind", &item_path)?,
                    builder,
                )
            }
            other => {
                return Err(napi::Error::from_reason(format!(
                    "{item_path}.type: unsupported import specifier `{other}`"
                )));
            }
        };
        specifiers.push(specifier);
    }
    let source = read_module_source(obj, builder, positions, path)?;
    let attributes = read_module_attributes(
        obj,
        span,
        source.span,
        builder,
        options,
        positions,
        context,
        path,
    )?;
    // Oxc serializes both side-effect imports and empty named imports as `specifiers: []`.
    let has_empty_named_import = positions
        .and_then(|positions| {
            positions
                .source
                .get(span.start as usize..source.span.start as usize)
        })
        .and_then(|prefix| prefix.strip_prefix("import"))
        .is_some_and(|prefix| module_attribute_trivia(prefix).starts_with('{'));
    let specifiers = (!specifiers.is_empty() || has_empty_named_import).then_some(specifiers);
    Ok(Statement::from(ModuleDeclaration::new_import_declaration(
        span,
        specifiers,
        source,
        read_import_phase(obj, path)?,
        attributes,
        read_import_export_kind(obj, "importKind", path)?,
        builder,
    )))
}

pub(in crate::convert) fn read_export_specifiers<'js, 'a>(
    items: Array<'js>, builder: &AstBuilder<'a>, positions: Option<&Positions>, path: &str,
    local_reference: bool,
) -> napi::Result<ArenaVec<'a, ExportSpecifier<'a>>> {
    let mut out = ArenaVec::new_in(builder);
    for index in 0..items.len() {
        let item_path = format!("{path}[{index}]");
        let value: Unknown<'js> = items.get(index)?.ok_or_else(|| {
            napi::Error::from_reason(format!("{item_path}: missing export specifier"))
        })?;
        let item = cast_object(value, &item_path)?;
        if read_required_string(&item, "type", &item_path)? != "ExportSpecifier" {
            return Err(napi::Error::from_reason(format!(
                "{item_path}.type: expected ExportSpecifier"
            )));
        }
        let span = read_span(&item, &item_path, positions)?;
        let local = read_module_export_name(
            item.get_named_property("local")?,
            builder,
            positions,
            &format!("{item_path}.local"),
            local_reference,
        )?;
        let exported = read_module_export_name(
            item.get_named_property("exported")?,
            builder,
            positions,
            &format!("{item_path}.exported"),
            false,
        )?;
        out.push(ExportSpecifier::new(
            span,
            local,
            exported,
            read_import_export_kind(&item, "exportKind", &item_path)?,
            builder,
        ));
    }
    Ok(out)
}

pub(in crate::convert) fn read_export_all_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, _depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let source = read_module_source(obj, builder, positions, path)?;
    let attributes = read_module_attributes(
        obj,
        span,
        source.span,
        builder,
        options,
        positions,
        context,
        path,
    )?;
    let exported_value: Unknown<'js> = obj.get_named_property("exported")?;
    let exported = match exported_value.get_type()? {
        ValueType::Null | ValueType::Undefined => None,
        _ => Some(read_module_export_name(
            exported_value,
            builder,
            positions,
            &format!("{path}.exported"),
            false,
        )?),
    };
    Ok(Statement::from(
        ModuleDeclaration::new_export_all_declaration(
            span,
            exported,
            source,
            attributes,
            read_import_export_kind(obj, "exportKind", path)?,
            builder,
        ),
    ))
}
