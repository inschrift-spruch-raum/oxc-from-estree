#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_export_default_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    use oxc_ast::ast::ExportDefaultDeclarationKind;

    let declaration: Unknown<'js> = obj.get_named_property("declaration")?;
    let declaration_path = format!("{path}.declaration");
    let depth = depth + 1;
    context.enter(declaration, options.max_nodes, &declaration_path)?;
    let converted = (|| {
        let object = cast_object(declaration, &declaration_path)?;
        let kind = read_required_string(&object, "type", &declaration_path)?;
        match kind.as_str() {
            "FunctionDeclaration" | "ClassDeclaration" => {
                if depth > options.max_depth {
                    return Err(napi::Error::from_reason(format!(
                        "{declaration_path}: maximum AST depth exceeded"
                    )));
                }
                let inner_span = read_span(&object, &declaration_path, positions)?;
                if kind == "FunctionDeclaration" {
                    let Statement::FunctionDeclaration(function) = read_function_declaration(
                        &object,
                        inner_span,
                        builder,
                        options,
                        positions,
                        context,
                        depth,
                        &declaration_path,
                        true,
                    )?
                    else {
                        unreachable!("function declaration reader returned another kind");
                    };
                    Ok(ExportDefaultDeclarationKind::FunctionDeclaration(function))
                } else {
                    read_class(
                        &object,
                        inner_span,
                        ClassType::ClassDeclaration,
                        builder,
                        options,
                        positions,
                        context,
                        depth,
                        &declaration_path,
                    )
                    .map(ExportDefaultDeclarationKind::ClassDeclaration)
                }
            }
            "TSInterfaceDeclaration" => {
                if depth > options.max_depth {
                    return Err(napi::Error::from_reason(format!(
                        "{declaration_path}: maximum AST depth exceeded"
                    )));
                }
                let inner_span = read_span(&object, &declaration_path, positions)?;
                read_ts_interface_declaration(
                    &object,
                    inner_span,
                    builder,
                    options,
                    positions,
                    context,
                    depth,
                    &declaration_path,
                )
                .map(ExportDefaultDeclarationKind::TSInterfaceDeclaration)
            }
            _ => read_expression_object(
                &object,
                &kind,
                builder,
                options,
                positions,
                context,
                depth,
                &declaration_path,
            )
            .map(Into::into),
        }
    })();
    context.leave();
    Ok(Statement::from(
        ModuleDeclaration::new_export_default_declaration(span, converted?, builder),
    ))
}

pub(in crate::convert) fn read_export_named_declaration<'js, 'a>(
    obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Statement<'a>> {
    let declaration_value: Unknown<'js> = obj.get_named_property("declaration")?;
    if !matches!(
        declaration_value.get_type()?,
        ValueType::Null | ValueType::Undefined
    ) {
        let declaration_statement = read_statement(
            declaration_value,
            builder,
            options,
            positions,
            context,
            depth + 1,
            &format!("{path}.declaration"),
        )?;
        let declaration = Declaration::try_from(declaration_statement).map_err(|_| {
            napi::Error::from_reason(format!(
                "{path}.declaration: expected a declaration statement"
            ))
        })?;
        return Ok(Statement::from(ModuleDeclaration::new_export_declaration(
            span,
            declaration,
            builder,
        )));
    }
    let specifiers: Array<'js> = obj.get_named_property("specifiers")?;
    let source_value: Unknown<'js> = obj.get_named_property("source")?;
    let local_reference = matches!(
        source_value.get_type()?,
        ValueType::Null | ValueType::Undefined
    );
    let converted = read_export_specifiers(
        specifiers,
        builder,
        positions,
        &format!("{path}.specifiers"),
        local_reference,
    )?;
    if !local_reference {
        let source_path = format!("{path}.source");
        let source_obj = cast_object(source_value, &source_path)?;
        let source = read_string_literal(&source_obj, builder, positions, &source_path)?;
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
        return Ok(Statement::from(
            ModuleDeclaration::new_export_from_declaration(
                span,
                converted,
                source,
                read_import_export_kind(obj, "exportKind", path)?,
                attributes,
                builder,
            ),
        ));
    }
    Ok(Statement::from(
        ModuleDeclaration::new_export_named_declaration(
            span,
            converted,
            read_import_export_kind(obj, "exportKind", path)?,
            builder,
        ),
    ))
}
