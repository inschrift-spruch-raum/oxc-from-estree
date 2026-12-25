pub(super) use std::collections::HashSet;

pub(super) use napi::{Env, bindgen_prelude::*};
pub(super) use oxc_allocator::{Allocator, ArenaVec, GetAllocator};
pub(super) use oxc_ast::{
    ast::{
        AccessorPropertyType, Argument, ArrayAssignmentTargetElement, ArrayExpressionElement,
        ArrayPatternElement, ArrowFunctionBody, AssignmentTarget, AssignmentTargetMaybeDefault,
        AssignmentTargetProperty, AssignmentTargetRest, BindingIdentifier, BindingPattern,
        BindingProperty, BindingRestElement, BlockStatement, CatchClause, CatchParameter,
        ChainElement, Class, ClassBody, ClassElement, ClassHeritage, ClassType, Comment,
        CommentContent, CommentKind, CommentNewlines, CommentPosition, Declaration, Decorator,
        Directive, ExportSpecifier, Expression, ForStatementInit, ForStatementLeft,
        FormalParameter, FormalParameterKind, FormalParameterRest, FormalParameters, FunctionBody,
        FunctionType, Hashbang, IdentifierName, IdentifierReference, ImportAttribute,
        ImportAttributeKey, ImportDeclarationSpecifier, ImportOrExportKind, ImportPhase,
        JSXAttributeItem, JSXAttributeName, JSXAttributeValue, JSXChild, JSXClosingElement,
        JSXClosingFragment, JSXElementName, JSXExpression, JSXIdentifier,
        JSXMemberExpressionObject, JSXOpeningElement, JSXOpeningFragment, LabelIdentifier,
        MemberExpression, MethodDefinitionKind, MethodDefinitionType, ModuleDeclaration,
        ModuleExportName, ObjectMethodKind, ObjectPropertyKind, Program, PropertyDefinitionType,
        PropertyKey, RegExp, RegExpFlags, RegExpPattern, SimpleAssignmentTarget, Statement,
        StringLiteral, SwitchCase, TSAccessibility, TSClassImplements, TSEnumBody, TSEnumMember,
        TSEnumMemberName, TSImportTypeQualifier, TSIndexSignatureName, TSInterfaceBody,
        TSInterfaceDeclaration, TSInterfaceHeritage, TSLiteral, TSMappedTypeModifierOperator,
        TSMethodSignatureKind, TSModuleBlock, TSModuleReference, TSNamespaceDeclaration,
        TSNamespaceDeclarationBody, TSNamespaceDeclarationKind, TSSignature, TSThisParameter,
        TSTupleElement, TSType, TSTypeAnnotation, TSTypeName, TSTypeOperatorOperator,
        TSTypeParameter, TSTypeParameterDeclaration, TSTypeParameterInstantiation,
        TSTypePredicateName, TSTypeQueryExprName, TemplateElement, TemplateElementValue,
        TemplateLiteral, VariableDeclarationKind, VariableDeclarator, WithClause,
        WithClauseKeyword,
    },
    builder::AstBuilder,
};
pub(super) use oxc_span::{GetSpan, SourceType, Span};
pub(super) use oxc_str::{Ident, JSStrBuilder, Str};
pub(super) use oxc_syntax::operator::{
    AssignmentOperator, BinaryOperator, LogicalOperator, UnaryOperator, UpdateOperator,
};

pub(super) use crate::Options;
