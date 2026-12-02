use std::str::FromStr;

use thiserror::Error;

use crate::query::{SolvableKind, StringMatch};

use super::{DepKind, Query};

/// Errors produced while parsing the query language.
#[derive(Debug, Error, PartialEq, Eq)]
/// Errors produced while parsing a query.
pub enum QueryParseError {
    #[error("unexpected end of query")]
    UnexpectedEof,

    #[error("unexpected {found} at position {pos}")]
    UnexpectedToken { found: String, pos: usize },

    #[error("unterminated string at position {pos}")]
    UnterminatedString { pos: usize },

    #[error("unknown character {ch:?} at position {pos}")]
    UnknownCharacter { ch: char, pos: usize },

    #[error("unsupported query syntax at position {pos}: {message}")]
    Unsupported { pos: usize, message: String },
}

impl FromStr for Query {
    type Err = QueryParseError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Parser::new(input)?.parse()
    }
}

#[derive(Clone, Copy, Debug)]
/// Field atoms supported by the query syntax.
enum Field {
    Name,
    Kind,
    Repo,
    Arch,
}

impl Field {
    /// Parses a field keyword such as `name`.
    fn from_keyword(value: &str) -> Option<Self> {
        match value {
            "name" => Some(Self::Name),
            "kind" => Some(Self::Kind),
            "repo" => Some(Self::Repo),
            "arch" => Some(Self::Arch),
            _ => None,
        }
    }
}

/// Recursive-descent query parser state.
struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    /// Tokenizes the input and creates a parser.
    fn new(input: &str) -> Result<Self, QueryParseError> {
        Ok(Self {
            tokens: tokenize(input)?,
            pos: 0,
        })
    }

    /// Parses a complete query and requires end-of-input.
    fn parse(&mut self) -> Result<Query, QueryParseError> {
        let query = self.parse_or()?;
        let token = self.peek();
        if matches!(token.kind, TokenKind::Eof) {
            Ok(query)
        } else {
            Err(unexpected_token(token))
        }
    }

    /// Parses an `or` expression.
    fn parse_or(&mut self) -> Result<Query, QueryParseError> {
        let mut items = vec![self.parse_and()?];
        while matches!(self.peek().kind, TokenKind::Or) {
            self.pos += 1;
            items.push(self.parse_and()?);
        }

        if items.len() == 1 {
            Ok(items.pop().expect("non-empty query list"))
        } else {
            Ok(Query::Or(items))
        }
    }

    /// Parses an `and` expression.
    fn parse_and(&mut self) -> Result<Query, QueryParseError> {
        let mut items = vec![self.parse_not()?];
        while matches!(self.peek().kind, TokenKind::And) {
            self.pos += 1;
            items.push(self.parse_not()?);
        }

        if items.len() == 1 {
            Ok(items.pop().expect("non-empty query list"))
        } else {
            Ok(Query::And(items))
        }
    }

    /// Parses a `not` expression.
    fn parse_not(&mut self) -> Result<Query, QueryParseError> {
        if matches!(self.peek().kind, TokenKind::Not) {
            self.pos += 1;
            return Ok(Query::Not(Box::new(self.parse_not()?)));
        }

        self.parse_primary()
    }

    /// Parses a parenthesized expression or an atom.
    fn parse_primary(&mut self) -> Result<Query, QueryParseError> {
        let token = self.peek().clone();

        match token.kind {
            TokenKind::LParen => {
                self.pos += 1;
                let query = self.parse_or()?;
                self.expect_rparen()?;
                Ok(query)
            }
            TokenKind::Ident(value) => {
                let keyword = value.to_ascii_lowercase();

                if keyword == "all" {
                    self.pos += 1;
                    return Ok(Query::All);
                }

                if keyword == "installed" {
                    self.pos += 1;
                    return Ok(Query::Installed(true));
                }

                if let Some(field) = Field::from_keyword(&keyword) {
                    self.pos += 1;
                    return self.parse_field_atom(field);
                }

                if let Some(kind) = DepKind::from_keyword(&keyword) {
                    self.pos += 1;
                    return self.parse_dep_atom(kind);
                }

                Err(QueryParseError::Unsupported {
                    pos: token.pos,
                    message: format!("field atom `{value}` is not implemented yet"),
                })
            }
            TokenKind::Eof => Err(QueryParseError::UnexpectedEof),
            _ => Err(unexpected_token(&token)),
        }
    }

    /// Parses a `field = value` atom.
    fn parse_field_atom(&mut self, field: Field) -> Result<Query, QueryParseError> {
        self.expect_eq()?;
        let token = self.peek().clone();
        self.pos += 1;

        let value = match token.kind {
            TokenKind::String(value) | TokenKind::Ident(value) => value,
            _ => return Err(unexpected_token(&token)),
        };

        match field {
            Field::Name => Ok(Query::Name(StringMatch::exact(value))),
            Field::Kind => Ok(Query::Kind(SolvableKind::parse(&value))),
            Field::Repo => Ok(Query::Repo(StringMatch::exact(value))),
            Field::Arch => Ok(Query::Arch(StringMatch::exact(value))),
        }
    }

    /// Consumes an `=` token or returns an error.
    fn expect_eq(&mut self) -> Result<(), QueryParseError> {
        let token = self.peek().clone();
        if matches!(token.kind, TokenKind::Eq) {
            self.pos += 1;
            Ok(())
        } else {
            Err(unexpected_token(&token))
        }
    }

    /// Parses a dependency atom such as `requires(...)`.
    fn parse_dep_atom(&mut self, kind: DepKind) -> Result<Query, QueryParseError> {
        self.expect_lparen()?;
        let tok = self.peek().clone();

        let val = match tok.kind {
            TokenKind::String(value) | TokenKind::Ident(value) => value,
            _ => return Err(unexpected_token(&tok)),
        };

        self.pos += 1;
        self.expect_rparen()?;
        Ok(Query::Dep { kind, text: val })
    }

    /// Consumes a `(` token or returns an error.
    fn expect_lparen(&mut self) -> Result<(), QueryParseError> {
        let token = self.peek().clone();
        if matches!(token.kind, TokenKind::LParen) {
            self.pos += 1;
            Ok(())
        } else {
            Err(unexpected_token(&token))
        }
    }

    /// Consumes a `)` token or returns an error.
    fn expect_rparen(&mut self) -> Result<(), QueryParseError> {
        let token = self.peek().clone();
        if matches!(token.kind, TokenKind::RParen) {
            self.pos += 1;
            Ok(())
        } else {
            Err(unexpected_token(&token))
        }
    }

    /// Returns the current token without consuming it.
    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }
}

/// Builds a parse error for an unexpected token.
fn unexpected_token(token: &Token) -> QueryParseError {
    match token.kind {
        TokenKind::Eof => QueryParseError::UnexpectedEof,
        _ => QueryParseError::UnexpectedToken {
            found: format!("{:?}", token.kind),
            pos: token.pos,
        },
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// A lexer token with its source position.
struct Token {
    kind: TokenKind,
    pos: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// Token categories produced by the lexer.
enum TokenKind {
    Ident(String),
    String(String),
    LParen,
    RParen,
    Eq,
    And,
    Or,
    Not,
    Eof,
}

/// Splits query text into tokens.
fn tokenize(input: &str) -> Result<Vec<Token>, QueryParseError> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;

    while index < chars.len() {
        let ch = chars[index];

        if ch.is_whitespace() {
            index += 1;
            continue;
        }

        match ch {
            '(' => {
                tokens.push(Token {
                    kind: TokenKind::LParen,
                    pos: index,
                });
                index += 1;
            }
            ')' => {
                tokens.push(Token {
                    kind: TokenKind::RParen,
                    pos: index,
                });
                index += 1;
            }
            '=' => {
                tokens.push(Token {
                    kind: TokenKind::Eq,
                    pos: index,
                });
                index += 1;
            }
            '"' => {
                let start = index;
                index += 1;
                let mut value = String::new();
                let mut closed = false;

                while index < chars.len() {
                    match chars[index] {
                        '\\' => {
                            index += 1;
                            let Some(escaped) = chars.get(index).copied() else {
                                return Err(QueryParseError::UnterminatedString { pos: start });
                            };
                            match escaped {
                                '\\' => value.push('\\'),
                                '"' => value.push('"'),
                                'n' => value.push('\n'),
                                't' => value.push('\t'),
                                other => value.push(other),
                            }
                            index += 1;
                        }
                        '"' => {
                            index += 1;
                            closed = true;
                            break;
                        }
                        other => {
                            value.push(other);
                            index += 1;
                        }
                    }
                }

                if !closed {
                    return Err(QueryParseError::UnterminatedString { pos: start });
                }

                tokens.push(Token {
                    kind: TokenKind::String(value),
                    pos: start,
                });
            }
            _ if is_ident_start(ch) => {
                let start = index;
                index += 1;
                while index < chars.len() && is_ident_continue(chars[index]) {
                    index += 1;
                }

                let value: String = chars[start..index].iter().collect();
                let kind = match value.to_ascii_lowercase().as_str() {
                    "and" => TokenKind::And,
                    "or" => TokenKind::Or,
                    "not" => TokenKind::Not,
                    _ => TokenKind::Ident(value),
                };

                tokens.push(Token { kind, pos: start });
            }
            other => {
                return Err(QueryParseError::UnknownCharacter {
                    ch: other,
                    pos: index,
                });
            }
        }
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        pos: chars.len(),
    });

    Ok(tokens)
}

/// Returns true for characters that may start an identifier.
fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | ':' | '+' | '~' | '@' | '/')
}

/// Returns true for characters that may continue an identifier.
fn is_ident_continue(ch: char) -> bool {
    is_ident_start(ch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::{SolvableKind, StringMatch};

    fn parse(input: &str) -> Query {
        input.parse().expect("query should parse")
    }

    #[test]
    fn parses_all() {
        assert_eq!(parse("all"), Query::All);
    }

    #[test]
    fn parses_installed() {
        assert_eq!(parse("installed"), Query::Installed(true));
    }

    #[test]
    fn parses_not_installed() {
        assert_eq!(
            parse("not installed"),
            Query::Not(Box::new(Query::Installed(true)))
        );
    }

    #[test]
    fn parses_and() {
        assert_eq!(
            parse("installed and not installed"),
            Query::And(vec![
                Query::Installed(true),
                Query::Not(Box::new(Query::Installed(true))),
            ])
        );
    }

    #[test]
    fn and_binds_tighter_than_or() {
        assert_eq!(
            parse("installed or installed and not installed"),
            Query::Or(vec![
                Query::Installed(true),
                Query::And(vec![
                    Query::Installed(true),
                    Query::Not(Box::new(Query::Installed(true))),
                ]),
            ])
        );
    }

    #[test]
    fn parentheses_override_precedence() {
        assert_eq!(
            parse("(installed or not installed) and installed"),
            Query::And(vec![
                Query::Or(vec![
                    Query::Installed(true),
                    Query::Not(Box::new(Query::Installed(true))),
                ]),
                Query::Installed(true),
            ])
        );
    }

    #[test]
    fn parses_simple_dependency_atom() {
        assert_eq!(
            parse("requires(foo)"),
            Query::Dep {
                kind: DepKind::Requires,
                text: "foo".to_owned(),
            }
        );
    }

    #[test]
    fn parses_quoted_dependency_atom() {
        assert_eq!(
            parse(r#"requires("foo >= 1.2")"#),
            Query::Dep {
                kind: DepKind::Requires,
                text: "foo >= 1.2".to_owned(),
            }
        );
    }

    #[test]
    fn parses_name_field() {
        assert_eq!(
            parse(r#"name = "vim""#),
            Query::Name(StringMatch::exact("vim"))
        );
    }

    #[test]
    fn parses_repo_field() {
        assert_eq!(
            parse(r#"repo = "oss""#),
            Query::Repo(StringMatch::exact("oss"))
        );
    }

    #[test]
    fn parses_arch_field() {
        assert_eq!(
            parse("arch = x86_64"),
            Query::Arch(StringMatch::exact("x86_64"))
        );
    }

    #[test]
    fn parses_kind_field() {
        assert_eq!(parse("kind = package"), Query::Kind(SolvableKind::Package));
        assert_eq!(
            parse("kind = application"),
            Query::Kind(SolvableKind::Application)
        );
    }

    #[test]
    fn field_atom_combines_with_boolean_query() {
        assert_eq!(
            parse(r#"name = "vim" and installed"#),
            Query::And(vec![
                Query::Name(StringMatch::exact("vim")),
                Query::Installed(true),
            ])
        );
    }

    #[test]
    fn rejects_empty_query() {
        assert_eq!("".parse::<Query>(), Err(QueryParseError::UnexpectedEof));
    }

    #[test]
    fn rejects_unknown_atom() {
        assert!(matches!(
            "frobnicate".parse::<Query>(),
            Err(QueryParseError::Unsupported { .. })
        ));
    }

    #[test]
    fn display_round_trips_boolean_query() {
        let input = "installed and not installed";
        let query = parse(input);
        assert_eq!(query.to_string(), input);
        assert_eq!(parse(&query.to_string()), query);
    }

    #[test]
    fn display_adds_parentheses_when_needed() {
        let query = parse("(installed or not installed) and installed");
        assert_eq!(
            query.to_string(),
            "(installed or not installed) and installed"
        );
    }

    #[test]
    fn rejects_empty_dependency_argument() {
        assert!(matches!(
            "requires()".parse::<Query>(),
            Err(QueryParseError::UnexpectedToken { .. })
        ));
    }

    #[test]
    fn rejects_unterminated_dependency_argument() {
        assert_eq!(
            "requires(foo".parse::<Query>(),
            Err(QueryParseError::UnexpectedEof)
        );
    }

    #[test]
    fn rejects_extra_token_after_dependency_argument() {
        assert!(matches!(
            "requires(foo bar)".parse::<Query>(),
            Err(QueryParseError::UnexpectedToken { .. })
        ));
    }
}
