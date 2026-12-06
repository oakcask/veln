use super::*;
use std::fs;
use std::path::{Path, PathBuf};
use veln_source::SourceFile;

fn first_function(output: &ParseOutput) -> &FunctionDecl {
    match &output.tree.items[0] {
        SyntaxItem::Function(function) => function,
        SyntaxItem::ModuleValue(_)
        | SyntaxItem::Effect(_)
        | SyntaxItem::Handler(_)
        | SyntaxItem::Type(_)
        | SyntaxItem::Schema(_)
        | SyntaxItem::PublicAlias(_) => {
            panic!("expected function item")
        }
    }
}

mod calls_and_generics;
mod child_search;
mod conditional_boundaries;
mod conditional_layout;
mod continuation_comments;
mod declarations_and_aliases;
mod deferred_cleanup;
mod direct_conditional_bodies;
mod direct_conditional_perform_recovery;
mod effects_and_handlers;
mod expressions;
mod function_binders;
mod import_aliases;
mod lexer_and_fixtures;
mod literals_and_numbers;
mod match_comment_preservation;
mod match_formatting;
mod modules_and_contracts;
mod patterns_and_comments;
mod patterns_and_control_flow;
mod schemas;
mod variant_refinements;
