//! Names that an AMOS listing defines, and where a program can use them.
use crate::adapters::bytes;
use lang198x_amos::{
    kinds,
    syntax::{SyntaxElement, SyntaxKind, SyntaxNode},
};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NameKind {
    Variable,
    Procedure,
    Function,
    Label,
}

pub(crate) struct Name {
    pub text: String,
    pub bytes: Range<usize>,
    pub kind: NameKind,
    /// The procedure that it belongs to, as an index into `Names::procedures`.
    scope: Option<usize>,
    /// Listed by `Global`, so procedures see it too.
    global: bool,
}

/// A variable that the program only reads is left out. AMOS gives it a value of
/// zero, so it is more likely to be a slip than a name to offer again.
#[derive(Default)]
pub(crate) struct Names {
    all: Vec<Name>,
    /// Each procedure's bytes, and whether its `End Proc` is there.
    procedures: Vec<(Range<usize>, bool)>,
}

impl Names {
    pub fn add(&mut self, node: &SyntaxNode) {
        let first = |kind| {
            tokens(node)
                .find(|(found, ..)| *found == kind)
                .map(|(_, text, bytes)| (text, bytes))
        };
        match node.kind() {
            kinds::PROCEDURE => {
                let closed = node.descendants().any(
                    |e| matches!(e, SyntaxElement::Node(ref n) if n.kind() == kinds::END_PROC),
                );
                if let Some((text, at)) = first(kinds::IDENT) {
                    // A procedure is visible everywhere, so this comes before its scope.
                    self.push(text, at, NameKind::Procedure, false);
                }
                self.procedures.push((bytes(node.text_range()), closed));
                let parameters = children(node).find(|n| n.kind() == kinds::PARAMETERS);
                self.variables(parameters.iter().flat_map(children), false);
            }
            kinds::DEF_FN => {
                if let Some((text, at)) = first(kinds::IDENT) {
                    self.push(text, at, NameKind::Function, false);
                }
            }
            kinds::LABEL_DEF => {
                if let Some((text, at)) = first(kinds::LABEL) {
                    let name = text.trim_end_matches(':');
                    let end = at.start + name.len();
                    self.push(name.into(), at.start..end, NameKind::Label, false);
                }
            }
            kinds::ASSIGNMENT | kinds::FOR_LOOP => self.variables(children(node).take(1), false),
            kinds::DIM | kinds::SHARED => self.variables(children(node), false),
            kinds::GLOBAL => self.variables(children(node), true),
            _ => {
                let fills = first(kinds::COMMAND).is_some_and(|(command, _)| {
                    ["Input", "Input #", "Line Input", "Line Input #", "Read"]
                        .iter()
                        .any(|name| command.eq_ignore_ascii_case(name))
                });
                if fills {
                    self.variables(children(node), false);
                }
            }
        }
    }

    fn variables(&mut self, nodes: impl Iterator<Item = SyntaxNode>, global: bool) {
        for node in nodes {
            if matches!(node.kind(), kinds::NAME | kinds::ARRAY_ITEM)
                && let Some((_, text, at)) = tokens(&node).find(|(kind, ..)| *kind == kinds::IDENT)
            {
                self.push(text, at, NameKind::Variable, global);
            }
        }
    }

    fn push(&mut self, text: String, bytes: Range<usize>, kind: NameKind, global: bool) {
        self.all.push(Name {
            scope: self.scope(bytes.start),
            text,
            bytes,
            kind,
            global,
        });
    }

    fn scope(&self, at: usize) -> Option<usize> {
        self.procedures.iter().rposition(|(bytes, closed)| {
            bytes.start < at && (at < bytes.end || at == bytes.end && !closed)
        })
    }

    /// The names of one kind that can be used at `at`.
    pub fn visible(&self, kind: NameKind, at: usize) -> impl Iterator<Item = &Name> {
        let scope = self.scope(at);
        self.all.iter().filter(move |name| {
            let everywhere = matches!(kind, NameKind::Procedure | NameKind::Function);
            name.kind == kind && (everywhere || name.global || name.scope == scope)
        })
    }

    /// The variables of the main program, which `Shared` chooses from.
    pub fn main_variables(&self) -> impl Iterator<Item = &Name> {
        self.all
            .iter()
            .filter(|name| name.kind == NameKind::Variable && name.scope.is_none())
    }
}

fn children(node: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> + use<> {
    node.children().filter_map(SyntaxElement::into_node)
}

fn tokens(node: &SyntaxNode) -> impl Iterator<Item = (SyntaxKind, String, Range<usize>)> + use<> {
    node.descendants().filter_map(|element| match element {
        SyntaxElement::Token(t) => Some((t.kind(), t.text().into(), bytes(t.text_range()))),
        _ => None,
    })
}
