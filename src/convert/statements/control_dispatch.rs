#[allow(unused_imports)]
use super::super::*;
#[allow(unused_imports)]
use crate::convert::prelude::*;

pub(in crate::convert) fn read_statement_control<'js, 'a>(
    kind: &str, obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<Statement<'a>>> {
    match kind {
        "IfStatement" => {
            read_if_statement(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "WhileStatement" => {
            read_while_statement(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "DoWhileStatement" => {
            read_do_while_statement(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "ForStatement" => {
            read_for_statement(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "ForInStatement" => read_for_in_statement(
            obj, span, builder, options, positions, context, depth, path, false,
        )
        .map(Some),
        "ForOfStatement" => read_for_in_statement(
            obj, span, builder, options, positions, context, depth, path, true,
        )
        .map(Some),
        "TryStatement" => {
            read_try_statement(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "SwitchStatement" => {
            read_switch_statement(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "LabeledStatement" => {
            read_labeled_statement(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "WithStatement" => {
            read_with_statement(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        _ => Ok(None),
    }
}

pub(in crate::convert) fn read_statement_declarations<'js, 'a>(
    kind: &str, obj: &Object<'js>, span: Span, builder: &AstBuilder<'a>, options: &Options,
    positions: Option<&Positions>, context: &mut Context<'js>, depth: usize, path: &str,
) -> napi::Result<Option<Statement<'a>>> {
    match kind {
        "VariableDeclaration" => (|| {
            let (span, kind, declarations) = read_variable_declaration_object(
                obj, builder, options, positions, context, depth, path,
            )?;
            Ok(Statement::new_variable_declaration(
                span,
                kind,
                declarations,
                obj.get::<bool>("declare")?.unwrap_or(false),
                builder,
            ))
        })()
        .map(Some),
        "FunctionDeclaration" => read_function_declaration(
            obj, span, builder, options, positions, context, depth, path, false,
        )
        .map(Some),
        "TSDeclareFunction" => (|| {
            let id = read_binding_identifier(
                obj.get_named_property("id")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.id"),
            )?;
            let params = read_formal_parameters(
                obj,
                builder,
                options,
                positions,
                context,
                depth,
                path,
                FormalParameterKind::FormalParameter,
            )?;
            let type_parameters = read_ts_type_parameters(
                obj.get_named_property("typeParameters")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeParameters"),
            )?;
            let return_value: Unknown<'js> = obj.get_named_property("returnType")?;
            let return_type = if matches!(
                return_value.get_type()?,
                ValueType::Null | ValueType::Undefined
            ) {
                None
            } else {
                let annotation_obj = cast_object(return_value, &format!("{path}.returnType"))?;
                let annotation_path = format!("{path}.returnType");
                let annotation_span = read_span(&annotation_obj, &annotation_path, positions)?;
                let annotation = read_ts_type(
                    annotation_obj.get_named_property("typeAnnotation")?,
                    builder,
                    options,
                    positions,
                    context,
                    depth + 1,
                    &format!("{annotation_path}.typeAnnotation"),
                )?;
                Some(TSTypeAnnotation::boxed(
                    annotation_span,
                    annotation,
                    builder,
                ))
            };
            Ok(Statement::new_function_declaration(
                span,
                FunctionType::TSDeclareFunction,
                Some(id),
                obj.get::<bool>("generator")?.unwrap_or(false),
                obj.get::<bool>("async")?.unwrap_or(false),
                obj.get::<bool>("declare")?.unwrap_or(false),
                type_parameters,
                None,
                params,
                return_type,
                None,
                builder,
            ))
        })()
        .map(Some),
        "ClassDeclaration" => {
            read_class_declaration(obj, span, builder, options, positions, context, depth, path)
                .map(Some)
        }
        "TSTypeAliasDeclaration" => (|| {
            let id = read_binding_identifier(
                obj.get_named_property("id")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.id"),
            )?;
            let type_parameters = read_ts_type_parameters(
                obj.get_named_property("typeParameters")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeParameters"),
            )?;
            let type_annotation = read_ts_type(
                obj.get_named_property("typeAnnotation")?,
                builder,
                options,
                positions,
                context,
                depth + 1,
                &format!("{path}.typeAnnotation"),
            )?;
            let declare = obj.get::<bool>("declare")?.unwrap_or(false);
            Ok(Statement::new_ts_type_alias_declaration(
                span,
                id,
                type_parameters,
                type_annotation,
                declare,
                builder,
            ))
        })()
        .map(Some),
        "TSInterfaceDeclaration" => read_ts_interface_declaration(
            obj, span, builder, options, positions, context, depth, path,
        )
        .map(Statement::TSInterfaceDeclaration)
        .map(Some),
        _ => Ok(None),
    }
}
