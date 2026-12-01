//! Query syntax front-end.
//!
//! This module only parses the query language into an AST. All matching and
//! dependency semantics are delegated to libsolv by the `solv` crate.

mod ast;
mod parser;

pub use ast::{DepKind, MatchMode, Query, ResKind, StringMatch};
pub use parser::QueryParseError;
