//! Lossless-token formatter. The real Natk lexer and parser remain authoritative:
//! only trivia can change, and the formatted source must reparse with the exact
//! same tokens and comments and the same AST after span normalization.
use crate::format_shape::{Angles, normalize_shape};
use natk_core::{Diagnostic, Spanned, Token};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatOptions {
    pub tab_size: u32,
    pub insert_tabs: bool,
}
impl Default for FormatOptions {
    fn default() -> Self {
        Self {
            tab_size: 4,
            insert_tabs: false,
        }
    }
}
#[derive(Debug)]
pub enum FormatError {
    InvalidSource(Vec<Diagnostic>),
    UnsafeOutput,
}
impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSource(ds) => {
                write!(f, "cannot format invalid Natk source")?;
                if let Some(d) = ds.first() {
                    write!(
                        f,
                        ": {:?} at {}..{}: {}",
                        d.phase, d.span.start, d.span.end, d.message
                    )?;
                }
                Ok(())
            }
            Self::UnsafeOutput => {
                f.write_str("formatter could not preserve source tokens, comments and syntax tree")
            }
        }
    }
}
impl std::error::Error for FormatError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind<'a> {
    Token(Token<'a>),
    LineComment,
    BlockComment,
}
#[derive(Debug, Clone, Copy)]
struct Part<'a> {
    kind: Kind<'a>,
    text: &'a str,
    start: usize,
    end: usize,
}
impl Part<'_> {
    fn symbol(self, s: &str) -> bool {
        matches!(self.kind, Kind::Token(Token::Symbol(v)) if v == s)
    }
    fn comment(self) -> bool {
        !matches!(self.kind, Kind::Token(_))
    }
    fn multiline_comment(self) -> bool {
        self.kind == Kind::BlockComment && self.text.contains(['\n', '\r'])
    }
    fn can_end_expr(self) -> bool {
        matches!(
            self.kind,
            Kind::Token(
                Token::Ident(_)
                    | Token::Number(_)
                    | Token::StringLiteral(_)
                    | Token::Keyword("true" | "false")
                    | Token::Symbol(")" | "]" | "}" | "?")
            )
        )
    }
}

// The compiler lexer skips trivia. Recover comments only in those exact gaps,
// never by scanning token text (which includes string contents).
fn scan_gap<'a>(
    source: &'a str,
    mut at: usize,
    end: usize,
    parts: &mut Vec<Part<'a>>,
) -> Result<(), FormatError> {
    while at < end {
        let rest = source.get(at..end).ok_or(FormatError::UnsafeOutput)?;
        let ch = rest.chars().next().ok_or(FormatError::UnsafeOutput)?;
        if ch.is_whitespace() {
            at += ch.len_utf8();
            continue;
        }
        let (kind, n) = if rest.starts_with("//") {
            let mut n = rest.find('\n').unwrap_or(rest.len());
            // CRLF's CR is part of the line ending, not comment contents.
            if n < rest.len() && rest.as_bytes().get(n.wrapping_sub(1)) == Some(&b'\r') {
                n -= 1;
            }
            (Kind::LineComment, n)
        } else if let Some(body) = rest.strip_prefix("/*") {
            (
                Kind::BlockComment,
                body.find("*/").ok_or(FormatError::UnsafeOutput)? + 4,
            )
        } else {
            return Err(FormatError::UnsafeOutput);
        };
        parts.push(Part {
            kind,
            text: &source[at..at + n],
            start: at,
            end: at + n,
        });
        at += n;
    }
    Ok(())
}
fn parts<'a>(source: &'a str, tokens: &[Spanned<Token<'a>>]) -> Result<Vec<Part<'a>>, FormatError> {
    let mut out = Vec::with_capacity(tokens.len());
    let mut at = 0;
    for token in tokens {
        scan_gap(source, at, token.span.start, &mut out)?;
        out.push(Part {
            kind: Kind::Token(token.value),
            text: source
                .get(token.span.start..token.span.end)
                .ok_or(FormatError::UnsafeOutput)?,
            start: token.span.start,
            end: token.span.end,
        });
        at = token.span.end;
    }
    scan_gap(source, at, source.len(), &mut out)?;
    Ok(out)
}
fn newline_style(source: &str, parts: &[Part<'_>]) -> &'static str {
    let gaps = std::iter::once(0).chain(parts.iter().map(|p| p.end)).zip(
        parts
            .iter()
            .map(|p| p.start)
            .chain(std::iter::once(source.len())),
    );
    for (start, end) in gaps {
        if let Some(n) = source[start..end].find('\n') {
            return if n > 0 && source.as_bytes()[start + n - 1] == b'\r' {
                "\r\n"
            } else {
                "\n"
            };
        }
    }
    "\n"
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Delim {
    Brace,
    Paren,
    Bracket,
    Attribute,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gap {
    Tight,
    Space,
    Line,
    Blank,
}
fn binary(text: &str) -> bool {
    matches!(
        text,
        "=" | "->"
            | "=>"
            | "+"
            | "-"
            | "*"
            | "/"
            | "%"
            | "<<"
            | ">>"
            | "&"
            | "^"
            | "|"
            | "<"
            | "<="
            | ">"
            | ">="
            | "=="
            | "!="
            | "&&"
            | "||"
    )
}
fn prefix(part: Part<'_>, prev: Option<Part<'_>>) -> bool {
    part.symbol("!")
        || part.symbol("~")
        || ((part.symbol("-") || part.symbol("&")) && prev.is_none_or(|p| !p.can_end_expr()))
}
fn symbol_collision(a: Part<'_>, b: Part<'_>) -> bool {
    matches!(
        (a.text, b.text),
        (":", ":")
            | ("=", ">")
            | ("-", ">")
            | ("<", "<")
            | (">", ">")
            | (">", ">>")
            | (">", ">=")
            | ("=", "=")
            | ("!", "=")
            | ("<", "=")
            | (">", "=")
            | ("&", "&")
            | ("|", "|")
            | ("/", "/")
            | ("/", "*")
            | (".", ".")
    )
}
fn layout(
    prev: Part<'_>,
    cur: Part<'_>,
    prev_prefix: bool,
    prev_attribute: bool,
    stack: &[Delim],
    angles: &Angles,
    in_angles: bool,
    gap: &str,
) -> Gap {
    let newline = gap.contains(['\n', '\r']);
    let line = if gap.bytes().filter(|&c| c == b'\n').count() >= 2 {
        Gap::Blank
    } else {
        Gap::Line
    };
    // Preserve the attachment of trailing comments. Multiline comments have
    // their own line; their interior indentation is never changed.
    if prev.kind == Kind::LineComment || prev.multiline_comment() {
        return line;
    }
    if cur.comment() {
        return if newline || cur.multiline_comment() {
            line
        } else {
            Gap::Space
        };
    }
    if prev.comment() {
        return if newline || cur.symbol("}") {
            line
        } else {
            Gap::Space
        };
    }
    // Existential result binders are not generic callees; their closing
    // angle separates the binder from its result type, including tuples.
    if angles.existential_closes.contains(&prev.start) {
        return Gap::Space;
    }
    // Generic roles are determined by the actual AST, not by guessing from
    // the angle spellings. In particular, do not turn a comparison into a
    // callee merely by removing the space before its <.
    if angles.opens.contains(&cur.start)
        || angles.opens.contains(&prev.start)
        || angles.closes.contains_key(&cur.start)
        || (angles.closes.contains_key(&prev.start) && cur.symbol("("))
    {
        return Gap::Tight;
    }
    if prev.symbol("{") && cur.symbol("}") {
        return Gap::Tight;
    }
    if prev.symbol("{") || cur.symbol("}") || prev.symbol(";") || prev_attribute {
        return line;
    }
    if cur.symbol(";") || cur.symbol(",") || cur.symbol(")") || cur.symbol("]") {
        return Gap::Tight;
    }
    if prev.symbol(",") && !in_angles && stack.last() == Some(&Delim::Brace) {
        return line;
    }
    if cur.symbol("::")
        || prev.symbol("::")
        || cur.symbol(".")
        || prev.symbol(".")
        || cur.symbol("?")
        || cur.symbol(":")
        || prev.symbol("'")
        || cur.symbol("..=")
        || prev.symbol("..=")
    {
        return Gap::Tight;
    }
    if prev.symbol("(") || prev.symbol("[") || prev_prefix {
        return Gap::Tight;
    }
    if cur.symbol("(") || cur.symbol("[") {
        return if prev.symbol("#") || prev.can_end_expr() {
            Gap::Tight
        } else {
            Gap::Space
        };
    }
    if prev.symbol("}") {
        if cur.text == "else" || cur.symbol("{") || binary(cur.text) {
            return Gap::Space;
        }
        return if stack.is_empty() { Gap::Blank } else { line };
    }
    Gap::Space
}

/// No resolution, codegen, execution or I/O; refuse invalid input or any
/// transformation that cannot be proved to preserve all tokens/comments and syntax.
pub fn format_source(source: &str, options: FormatOptions) -> Result<String, FormatError> {
    let tokens = natk_core::lex(source).map_err(FormatError::InvalidSource)?;
    let mut original_ast = natk_core::parse(source).map_err(FormatError::InvalidSource)?;
    let angles = normalize_shape(&mut original_ast, &tokens)?;
    let original = parts(source, &tokens)?;
    if original.is_empty() {
        return Ok(String::new());
    }
    let eol = newline_style(source, &original);
    let indent = if options.insert_tabs {
        "\t".to_owned()
    } else {
        " ".repeat(options.tab_size.clamp(1, 16) as usize)
    };
    let mut result = String::with_capacity(source.len());
    let mut stack = Vec::<Delim>::new();
    let mut braces = 0usize;
    let mut angle_depth = 0usize;
    let mut prev = None::<Part<'_>>;
    let mut prev_token = None::<Part<'_>>;
    let mut prev_prefix = false;
    let mut prev_attribute = false;
    for cur in original.iter().copied() {
        let is_prefix = prefix(cur, prev_token);
        let closed = if cur.symbol("}") || cur.symbol(")") || cur.symbol("]") {
            let close = stack.pop().ok_or(FormatError::UnsafeOutput)?;
            if cur.symbol("}") != (close == Delim::Brace)
                || cur.symbol(")") != (close == Delim::Paren)
                || cur.symbol("]") != matches!(close, Delim::Bracket | Delim::Attribute)
            {
                return Err(FormatError::UnsafeOutput);
            }
            if close == Delim::Brace {
                braces -= 1;
            }
            Some(close)
        } else {
            None
        };

        if let Some(p) = prev {
            let mut sep = layout(
                p,
                cur,
                prev_prefix,
                prev_attribute,
                &stack,
                &angles,
                angle_depth > 0,
                &source[p.end..cur.start],
            );
            if sep == Gap::Tight && symbol_collision(p, cur) {
                sep = Gap::Space;
            }
            match sep {
                Gap::Tight => {}
                Gap::Space => result.push(' '),
                Gap::Line | Gap::Blank => {
                    result.push_str(eol);
                    if sep == Gap::Blank {
                        result.push_str(eol);
                    }
                    for _ in 0..braces {
                        result.push_str(&indent);
                    }
                }
            }
        }
        result.push_str(cur.text);
        if angles.opens.contains(&cur.start) {
            angle_depth += 1;
        }
        if let Some(count) = angles.closes.get(&cur.start) {
            angle_depth = angle_depth
                .checked_sub(*count)
                .ok_or(FormatError::UnsafeOutput)?;
        }
        if cur.symbol("{") {
            stack.push(Delim::Brace);
            braces += 1;
        } else if cur.symbol("(") {
            stack.push(Delim::Paren);
        } else if cur.symbol("[") {
            stack.push(if prev_token.is_some_and(|p| p.symbol("#")) {
                Delim::Attribute
            } else {
                Delim::Bracket
            });
        }
        prev_attribute = closed == Some(Delim::Attribute);
        prev_prefix = is_prefix;
        if !cur.comment() {
            prev_token = Some(cur);
        }
        prev = Some(cur);
    }
    if !stack.is_empty() || angle_depth != 0 {
        return Err(FormatError::UnsafeOutput);
    }
    result.push_str(eol);

    let output_tokens = natk_core::lex(&result).map_err(|_| FormatError::UnsafeOutput)?;
    let output = parts(&result, &output_tokens)?;
    if !original
        .iter()
        .map(|p| (p.kind, p.text))
        .eq(output.iter().map(|p| (p.kind, p.text)))
    {
        return Err(FormatError::UnsafeOutput);
    }
    let mut output_ast = natk_core::parse(&result).map_err(|_| FormatError::UnsafeOutput)?;
    normalize_shape(&mut output_ast, &output_tokens)?;
    if output_ast != original_ast {
        return Err(FormatError::UnsafeOutput);
    }
    Ok(result)
}
