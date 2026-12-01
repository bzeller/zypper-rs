use std::fmt;

/// A query predicate. This is a syntax tree, not an evaluator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Query {
    All,
    And(Vec<Query>),
    Or(Vec<Query>),
    Not(Box<Query>),

    /// A dependency predicate such as `requires(foo)`.
    ///
    /// `text` is intentionally opaque: libsolv parses capability names,
    /// relations, versions, globs, and namespaces.
    Dep {
        kind: DepKind,
        text: String,
    },

    Name(StringMatch),
    File(StringMatch),
    Summary(StringMatch),
    Description(StringMatch),

    Kind(ResKind),
    Repo(StringMatch),
    Arch(StringMatch),
    Installed(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepKind {
    Requires,
    Provides,
    Conflicts,
    Obsoletes,
    Recommends,
    Suggests,
    Supplements,
    Enhances,
}

impl DepKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Requires => "requires",
            Self::Provides => "provides",
            Self::Conflicts => "conflicts",
            Self::Obsoletes => "obsoletes",
            Self::Recommends => "recommends",
            Self::Suggests => "suggests",
            Self::Supplements => "supplements",
            Self::Enhances => "enhances",
        }
    }

    pub fn from_keyword(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "requires" => Some(Self::Requires),
            "provides" => Some(Self::Provides),
            "conflicts" => Some(Self::Conflicts),
            "obsoletes" => Some(Self::Obsoletes),
            "recommends" => Some(Self::Recommends),
            "suggests" => Some(Self::Suggests),
            "supplements" => Some(Self::Supplements),
            "enhances" => Some(Self::Enhances),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchMode {
    Exact,
    Substring,
    Glob,
    Word,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringMatch {
    pub value: String,
    pub mode: MatchMode,
    pub case_sensitive: bool,
}

impl StringMatch {
    pub fn exact(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            mode: MatchMode::Exact,
            case_sensitive: true,
        }
    }

    pub fn substring(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            mode: MatchMode::Substring,
            case_sensitive: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResKind {
    Package,
    Patch,
    Pattern,
    Product,
    SrcPackage,
    Other(String),
}

impl ResKind {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Package => "package",
            Self::Patch => "patch",
            Self::Pattern => "pattern",
            Self::Product => "product",
            Self::SrcPackage => "srcpackage",
            Self::Other(value) => value,
        }
    }
}

impl fmt::Display for ResKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Display for Query {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_query(f, self, Precedence::Or)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Precedence {
    Or,
    And,
}

fn write_query(f: &mut fmt::Formatter<'_>, query: &Query, parent: Precedence) -> fmt::Result {
    match query {
        Query::All => f.write_str("all"),
        Query::Installed(true) => f.write_str("installed"),
        Query::Installed(false) => f.write_str("not installed"),
        Query::Dep { kind, text } => {
            write!(f, "{}({})", kind.as_str(), quote(text))
        }
        Query::Name(value) => write!(f, "name {}", value),
        Query::File(value) => write!(f, "file {}", value),
        Query::Summary(value) => write!(f, "summary {}", value),
        Query::Description(value) => write!(f, "description {}", value),
        Query::Kind(value) => write!(f, "kind = {}", quote(value.as_str())),
        Query::Repo(value) => write!(f, "repo {}", value),
        Query::Arch(value) => write!(f, "arch {}", value),
        Query::Not(inner) => {
            let needs_parens = matches!(**inner, Query::And(_) | Query::Or(_));
            if needs_parens {
                write!(f, "not ({inner})")
            } else {
                write!(f, "not {inner}")
            }
        }
        Query::And(queries) => write_joined(f, queries, " and ", Precedence::And, parent),
        Query::Or(queries) => write_joined(f, queries, " or ", Precedence::Or, parent),
    }
}

fn write_joined(
    f: &mut fmt::Formatter<'_>,
    queries: &[Query],
    separator: &str,
    precedence: Precedence,
    parent: Precedence,
) -> fmt::Result {
    let needs_parens = precedence < parent;
    if needs_parens {
        f.write_str("(")?;
    }

    for (index, query) in queries.iter().enumerate() {
        if index > 0 {
            f.write_str(separator)?;
        }
        write_query(f, query, precedence)?;
    }

    if needs_parens {
        f.write_str(")")?;
    }

    Ok(())
}

impl fmt::Display for StringMatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let operator = match self.mode {
            MatchMode::Exact => "=",
            MatchMode::Substring => "~",
            MatchMode::Glob => "like",
            MatchMode::Word => "word",
        };
        write!(f, "{operator} {}", quote(&self.value))
    }
}

fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}
