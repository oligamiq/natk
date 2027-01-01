use crate::{Diagnostic, Phase, Spanned};
use chumsky::prelude::*;
use core::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token<'src> {
    Ident(&'src str),
    Number(&'src str),
    StringLiteral(&'src str),
    Keyword(&'static str),
    Symbol(&'static str),
}

impl fmt::Display for Token<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let spelling = match self {
            Self::Ident(s) | Self::Number(s) | Self::StringLiteral(s) => s,
            Self::Keyword(s) | Self::Symbol(s) => s,
        };
        f.write_str(spelling)
    }
}

fn lexer<'src>()
-> impl Parser<'src, &'src str, Vec<Spanned<Token<'src>>>, extra::Err<Rich<'src, char>>> {
    let ident = text::unicode::ident().map(|s: &str| match s {
        "extern" => Token::Keyword("extern"),
        "resource" => Token::Keyword("resource"),
        "use" => Token::Keyword("use"),
        "as" => Token::Keyword("as"),
        "pub" => Token::Keyword("pub"),
        "enum" => Token::Keyword("enum"),
        "struct" => Token::Keyword("struct"),
        "impl" => Token::Keyword("impl"),
        "trait" => Token::Keyword("trait"),
        "for" => Token::Keyword("for"),
        "match" => Token::Keyword("match"),
        "async" => Token::Keyword("async"),
        "await" => Token::Keyword("await"),
        "fn" => Token::Keyword("fn"),
        "let" => Token::Keyword("let"),
        "mut" => Token::Keyword("mut"),
        "while" => Token::Keyword("while"),
        "if" => Token::Keyword("if"),
        "else" => Token::Keyword("else"),
        "return" => Token::Keyword("return"),
        "panic" => Token::Keyword("panic"),
        "break" => Token::Keyword("break"),
        "continue" => Token::Keyword("continue"),
        "true" => Token::Keyword("true"),
        "false" => Token::Keyword("false"),
        "frozen" => Token::Keyword("frozen"),
        _ => Token::Ident(s),
    });
    // Raw literals are never parsed into machine numbers by this frontend.
    // Permit a separator only between actual digits of the selected radix.
    macro_rules! digit_group {
        ($chars:expr) => {{
            let digit = one_of($chars);
            digit.then(digit.or(just('_').ignore_then(digit)).repeated())
        }};
    }
    let decimal_digits = digit_group!("0123456789");
    let hexadecimal_digits = digit_group!("0123456789abcdefABCDEF");
    let exponent = one_of("eE")
        .then(one_of("+-").or_not())
        .then(decimal_digits);
    let decimal = decimal_digits
        .then(just('.').then(decimal_digits).or_not())
        .then(exponent.or_not())
        .ignored()
        .and_is(
            choice((
                just("0x"),
                just("0X"),
                just("0b"),
                just("0B"),
                just("0o"),
                just("0O"),
            ))
            .not(),
        );
    let hex_exponent = one_of("pP")
        .then(one_of("+-").or_not())
        .then(decimal_digits);
    let hex = just("0x")
        .or(just("0X"))
        .then(hexadecimal_digits)
        .then(
            just('.')
                .then(hexadecimal_digits)
                .or_not()
                .then(hex_exponent)
                .or_not(),
        )
        .ignored();
    let binary = just("0b").or(just("0B")).then(digit_group!("01")).ignored();
    let octal = just("0o")
        .or(just("0O"))
        .then(digit_group!("01234567"))
        .ignored();
    let number = choice((hex, binary, octal, decimal))
        .to_slice()
        .map(Token::Number);
    let string = just('"')
        .ignore_then(
            choice((
                just('\\').ignore_then(any()).ignored(),
                none_of("\\\"\r\n").ignored(),
            ))
            .repeated(),
        )
        .then_ignore(just('"'))
        .to_slice()
        .map(Token::StringLiteral);
    // Longest spelling first; unlike a free-form operator run, a succession
    // such as `&!` becomes two tokens, and `!=` one token.
    let multi = choice((
        just("..=").to("..="),
        just("::").to("::"),
        just("=>").to("=>"),
        just("->").to("->"),
        just("<<").to("<<"),
        just(">>").to(">>"),
        just("==").to("=="),
        just("!=").to("!="),
        just("<=").to("<="),
        just(">=").to(">="),
        just("&&").to("&&"),
        just("||").to("||"),
    ))
    .map(Token::Symbol);
    let single = one_of("(){}[];,:.#=+-*%<>!~&|^?'@").map(|c| {
        Token::Symbol(match c {
            '(' => "(",
            ')' => ")",
            '{' => "{",
            '}' => "}",
            '[' => "[",
            ']' => "]",
            ';' => ";",
            ',' => ",",
            ':' => ":",
            '.' => ".",
            '#' => "#",
            '=' => "=",
            '+' => "+",
            '-' => "-",
            '*' => "*",
            '%' => "%",
            '<' => "<",
            '>' => ">",
            '!' => "!",
            '~' => "~",
            '&' => "&",
            '|' => "|",
            '^' => "^",
            '?' => "?",
            '@' => "@",
            '\'' => "'",
            _ => unreachable!(),
        })
    });
    let slash = just('/')
        .and_is(just("//").or(just("/*")).not())
        .to(Token::Symbol("/"));
    let line = just("//").ignore_then(none_of('\n').repeated()).ignored();
    let block = just("/*")
        .ignore_then(any().and_is(just("*/").not()).repeated())
        .then_ignore(just("*/"))
        .ignored();
    let trivia = line.or(block).padded().repeated();
    let token = choice((ident, number, string, multi, single, slash));
    token
        .map_with(|value, e| Spanned {
            value,
            span: e.span(),
        })
        .padded()
        .padded_by(trivia)
        .repeated()
        .collect()
        .padded_by(trivia)
        .padded()
        .then_ignore(end())
}

pub fn lex(source: &str) -> Result<Vec<Spanned<Token<'_>>>, Vec<Diagnostic>> {
    lexer().parse(source).into_result().map_err(|errors| {
        errors
            .into_iter()
            .map(|error| Diagnostic {
                phase: Phase::Lex,
                span: *error.span(),
                message: error.to_string(),
            })
            .collect()
    })
}
