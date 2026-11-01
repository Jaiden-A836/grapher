//! Expression parsing and evaluation.
//!
//! User input such as `y = 2x + 3` or `|x| - sqrt(x)` is normalized (implicit
//! multiplication, `|x|` bars, unicode symbols) and handed to `fasteval`.

use std::f64::consts::{E, PI, TAU};
use std::fmt;

use fasteval::{Compiler, Evaler, Instruction, Parser, Slab};
use thiserror::Error;

/// Why an expression could not be turned into a plottable function.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ExprError {
    #[error("empty expression")]
    Empty,
    #[error("syntax error: {0}")]
    Syntax(String),
    #[error("unknown name '{0}'")]
    UnknownName(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
}

/// Single-argument functions implemented here on top of `fasteval`'s built-ins.
const EXTRA_FUNCTIONS: [&str; 10] = [
    "sqrt", "cbrt", "ln", "exp", "log2", "sec", "csc", "cot", "sgn", "rad",
];
/// Functions provided by `fasteval` itself.
const BUILTIN_FUNCTIONS: [&str; 19] = [
    "abs", "sin", "cos", "tan", "asin", "acos", "atan", "sinh", "cosh", "tanh", "asinh", "acosh",
    "atanh", "log", "int", "ceil", "floor", "round", "sign",
];
const MULTI_ARG_FUNCTIONS: [&str; 2] = ["min", "max"];
const CONSTANTS: [&str; 4] = ["x", "pi", "e", "tau"];

fn is_function(name: &str) -> bool {
    EXTRA_FUNCTIONS.contains(&name)
        || BUILTIN_FUNCTIONS.contains(&name)
        || MULTI_ARG_FUNCTIONS.contains(&name)
}

/// A parsed function of `x`.
pub struct Compiled {
    slab: Slab,
    instruction: Instruction,
}

impl fmt::Debug for Compiled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Compiled")
    }
}

impl Compiled {
    /// Parses `y = f(x)`, `f(x) = ...` or a bare right-hand side such as `x^2`.
    pub fn parse(input: &str) -> Result<Self, ExprError> {
        let body = right_hand_side(input)?;
        let normalized = normalize(body)?;
        let mut slab = Slab::new();
        let instruction = Parser::new()
            .parse(&normalized, &mut slab.ps)
            .map_err(|err| ExprError::Syntax(describe_parse_error(&err)))?
            .from(&slab.ps)
            .compile(&slab.ps, &mut slab.cs);
        let compiled = Self { slab, instruction };
        compiled.check()?;
        Ok(compiled)
    }

    /// Evaluates at `x`; domain errors and overflow give `NaN` or infinity.
    pub fn eval(&self, x: f64) -> f64 {
        self.instruction
            .eval(&self.slab, &mut namespace(x))
            .unwrap_or(f64::NAN)
    }

    /// Trial evaluation that surfaces unknown names and bad argument counts.
    fn check(&self) -> Result<(), ExprError> {
        match self.instruction.eval(&self.slab, &mut namespace(1.0)) {
            Ok(_) => Ok(()),
            Err(fasteval::Error::Undefined(name)) => {
                let name = name.trim_matches(|c| c == '"' || c == '\'').to_string();
                if is_function(&name) {
                    Err(ExprError::Syntax(format!(
                        "wrong number of arguments for '{name}'"
                    )))
                } else {
                    Err(ExprError::UnknownName(name))
                }
            }
            Err(err) => Err(ExprError::Syntax(describe_parse_error(&err))),
        }
    }
}

fn describe_parse_error(err: &fasteval::Error) -> String {
    match err {
        fasteval::Error::EOF | fasteval::Error::EofWhileParsing(_) => {
            "expression ends unexpectedly".to_string()
        }
        fasteval::Error::UnparsedTokensRemaining(rest) => format!("unexpected '{rest}'"),
        fasteval::Error::Expected(what) => format!("expected {what}"),
        fasteval::Error::InvalidValue => "invalid number".to_string(),
        other => other.to_string().to_lowercase(),
    }
}

fn namespace(x: f64) -> impl FnMut(&str, Vec<f64>) -> Option<f64> {
    move |name, args| {
        if args.is_empty() {
            return match name {
                "x" => Some(x),
                "pi" => Some(PI),
                "e" => Some(E),
                "tau" => Some(TAU),
                _ => None,
            };
        }
        let [v] = args[..] else { return None };
        Some(match name {
            "sqrt" => v.sqrt(),
            "cbrt" => v.cbrt(),
            "ln" => v.ln(),
            "exp" => v.exp(),
            "log2" => v.log2(),
            "sec" => 1.0 / v.cos(),
            "csc" => 1.0 / v.sin(),
            "cot" => 1.0 / v.tan(),
            "sgn" => {
                if v == 0.0 {
                    0.0
                } else {
                    v.signum()
                }
            }
            "rad" => v.to_radians(),
            _ => return None,
        })
    }
}

/// Splits off the `y =` / `f(x) =` prefix and rejects equations we cannot plot.
fn right_hand_side(input: &str) -> Result<&str, ExprError> {
    let input = input.trim();
    if input.is_empty() {
        return Err(ExprError::Empty);
    }
    if input.contains(['<', '>', '≤', '≥']) {
        return Err(ExprError::Unsupported("inequalities".into()));
    }
    let mut parts = input.split('=');
    let first = parts.next().unwrap_or_default();
    let Some(rhs) = parts.next() else {
        return Ok(first);
    };
    if parts.next().is_some() {
        return Err(ExprError::Unsupported("more than one '='".into()));
    }
    let lhs: String = first.chars().filter(|c| !c.is_whitespace()).collect();
    let is_function_header = lhs
        .strip_suffix("(x)")
        .is_some_and(|name| !name.is_empty() && name.chars().all(char::is_alphanumeric));
    if lhs == "y" || is_function_header {
        if rhs.trim().is_empty() {
            return Err(ExprError::Empty);
        }
        Ok(rhs)
    } else {
        Err(ExprError::Unsupported(
            "only 'y = f(x)' equations can be graphed".into(),
        ))
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(String),
    Name(String),
    Op(char),
    Open,
    Close,
    Comma,
    Bar,
}

fn tokenize(input: &str) -> Result<Vec<Token>, ExprError> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            c if c.is_whitespace() => i += 1,
            '0'..='9' | '.' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                if i < chars.len() && matches!(chars[i], 'e' | 'E') {
                    let mut j = i + 1;
                    if j < chars.len() && matches!(chars[j], '+' | '-') {
                        j += 1;
                    }
                    if j < chars.len() && chars[j].is_ascii_digit() {
                        while j < chars.len() && chars[j].is_ascii_digit() {
                            j += 1;
                        }
                        i = j;
                    }
                }
                let text: String = chars[start..i].iter().collect();
                if text.parse::<f64>().is_err() {
                    return Err(ExprError::Syntax(format!("invalid number '{text}'")));
                }
                tokens.push(Token::Number(text));
            }
            'π' => {
                tokens.push(Token::Name("pi".into()));
                i += 1;
            }
            c if c.is_alphabetic() || c == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let name: String = chars[start..i].iter().collect();
                tokens.push(Token::Name(name.to_lowercase()));
            }
            '+' | '-' | '*' | '/' | '^' | '%' => {
                tokens.push(Token::Op(c));
                i += 1;
            }
            '−' => {
                tokens.push(Token::Op('-'));
                i += 1;
            }
            '×' | '·' => {
                tokens.push(Token::Op('*'));
                i += 1;
            }
            '÷' => {
                tokens.push(Token::Op('/'));
                i += 1;
            }
            '(' => {
                tokens.push(Token::Open);
                i += 1;
            }
            ')' => {
                tokens.push(Token::Close);
                i += 1;
            }
            ',' => {
                tokens.push(Token::Comma);
                i += 1;
            }
            '|' => {
                tokens.push(Token::Bar);
                i += 1;
            }
            other => {
                return Err(ExprError::Syntax(format!("unexpected character '{other}'")));
            }
        }
    }
    Ok(tokens)
}

/// Rewrites user syntax into plain `fasteval` syntax.
fn normalize(input: &str) -> Result<String, ExprError> {
    let tokens = tokenize(input)?;
    let mut out = String::new();
    // For every emitted token: does it end a value (so a following value needs `*`)?
    let mut prev_is_value = false;
    let mut open_bars = 0usize;

    for (index, token) in tokens.iter().enumerate() {
        match token {
            Token::Number(text) => {
                if prev_is_value {
                    out.push('*');
                }
                out.push_str(text);
                prev_is_value = true;
            }
            Token::Name(name) => {
                let next_is_open = tokens.get(index + 1) == Some(&Token::Open);
                if is_function(name) {
                    if !next_is_open {
                        return Err(ExprError::Syntax(format!(
                            "function '{name}' needs parentheses, e.g. {name}(x)"
                        )));
                    }
                    if prev_is_value {
                        out.push('*');
                    }
                    out.push_str(name);
                    prev_is_value = false;
                } else if name == "y" {
                    return Err(ExprError::Unsupported(
                        "'y' on the right-hand side (implicit equations)".into(),
                    ));
                } else if CONSTANTS.contains(&name.as_str()) {
                    if prev_is_value {
                        out.push('*');
                    }
                    out.push_str(name);
                    prev_is_value = true;
                } else {
                    return Err(ExprError::UnknownName(name.clone()));
                }
            }
            Token::Op(c) => {
                let after_power = matches!(
                    index.checked_sub(1).and_then(|i| tokens.get(i)),
                    Some(Token::Op('^'))
                );
                if !prev_is_value && !after_power && matches!(c, '-' | '+') {
                    // `fasteval` binds unary minus tighter than `^`; math does not.
                    if *c == '-' {
                        out.push_str("-1*");
                    }
                } else {
                    out.push(*c);
                }
                prev_is_value = false;
            }
            Token::Open => {
                let after_function = matches!(
                    index.checked_sub(1).and_then(|i| tokens.get(i)),
                    Some(Token::Name(name)) if is_function(name)
                );
                if prev_is_value && !after_function {
                    out.push('*');
                }
                out.push('(');
                prev_is_value = false;
            }
            Token::Close => {
                out.push(')');
                prev_is_value = true;
            }
            Token::Comma => {
                out.push(',');
                prev_is_value = false;
            }
            Token::Bar => {
                if open_bars > 0 && prev_is_value {
                    out.push(')');
                    open_bars -= 1;
                    prev_is_value = true;
                } else {
                    if prev_is_value {
                        out.push('*');
                    }
                    out.push_str("abs(");
                    open_bars += 1;
                    prev_is_value = false;
                }
            }
        }
    }
    if open_bars > 0 {
        return Err(ExprError::Syntax("unclosed '|'".into()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(input: &str, x: f64) -> f64 {
        Compiled::parse(input).unwrap().eval(x)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn basic_functions() {
        assert!(close(eval("y = x^2", 3.0), 9.0));
        assert!(close(eval("y = 2x + 3", 4.0), 11.0));
        assert!(close(eval("y = sin(x)", 0.0), 0.0));
        assert!(close(eval("x^2", -2.0), 4.0));
        assert!(close(eval("f(x) = x + 1", 1.0), 2.0));
    }

    #[test]
    fn precedence_and_unary_minus() {
        assert!(close(eval("-x^2", 3.0), -9.0));
        assert!(close(eval("2^-1", 0.0), 0.5));
        assert!(close(eval("2^3^2", 0.0), 512.0));
        assert!(close(eval("-x + 1", 3.0), -2.0));
    }

    #[test]
    fn implicit_multiplication() {
        assert!(close(eval("2x", 3.0), 6.0));
        assert!(close(eval("2(x+1)", 3.0), 8.0));
        assert!(close(eval("(x+1)(x-1)", 3.0), 8.0));
        assert!(close(eval("x(x+1)", 2.0), 6.0));
        assert!(close(eval("3sin(x)", PI / 2.0), 3.0));
        assert!(close(eval("2pi", 0.0), TAU));
        assert!(close(eval("2e", 0.0), 2.0 * E));
        assert!(close(eval("2e3", 0.0), 2000.0));
    }

    #[test]
    fn roots_logs_abs() {
        assert!(close(eval("sqrt(x)", 16.0), 4.0));
        assert!(close(eval("cbrt(x)", -8.0), -2.0));
        assert!(close(eval("ln(e)", 0.0), 1.0));
        assert!(close(eval("log(x)", 1000.0), 3.0));
        assert!(close(eval("log2(x)", 8.0), 3.0));
        assert!(close(eval("abs(x)", -4.0), 4.0));
        assert!(close(eval("|x|", -4.0), 4.0));
        assert!(close(eval("|x - 1| + |x + 1|", 0.0), 2.0));
        assert!(close(eval("|x||x|", -3.0), 9.0));
        assert!(close(eval("exp(0)", 0.0), 1.0));
        assert!(close(eval("max(x, 2)", 1.0), 2.0));
    }

    #[test]
    fn constants() {
        assert!(close(eval("pi", 0.0), PI));
        assert!(close(eval("π x", 2.0), 2.0 * PI));
        assert!(close(eval("tau", 0.0), TAU));
    }

    #[test]
    fn domain_errors_are_not_finite() {
        assert!(eval("sqrt(x)", -1.0).is_nan());
        assert!(!eval("1/x", 0.0).is_finite());
        assert!(!eval("ln(x)", 0.0).is_finite());
    }

    #[test]
    fn invalid_input_reports_errors() {
        assert_eq!(Compiled::parse("  ").unwrap_err(), ExprError::Empty);
        assert_eq!(Compiled::parse("y =").unwrap_err(), ExprError::Empty);
        assert!(matches!(
            Compiled::parse("foo(x)"),
            Err(ExprError::UnknownName(_)) | Err(ExprError::Syntax(_))
        ));
        assert_eq!(
            Compiled::parse("2z").unwrap_err(),
            ExprError::UnknownName("z".into())
        );
        assert!(matches!(
            Compiled::parse("x^2 + y^2 = 1"),
            Err(ExprError::Unsupported(_))
        ));
        assert!(matches!(
            Compiled::parse("y = x + y"),
            Err(ExprError::Unsupported(_))
        ));
        assert!(matches!(
            Compiled::parse("y > x"),
            Err(ExprError::Unsupported(_))
        ));
        assert!(matches!(
            Compiled::parse("sin x"),
            Err(ExprError::Syntax(_))
        ));
        assert!(matches!(Compiled::parse("(x"), Err(ExprError::Syntax(_))));
        assert!(matches!(Compiled::parse("|x"), Err(ExprError::Syntax(_))));
        assert!(matches!(
            Compiled::parse("2 $ x"),
            Err(ExprError::Syntax(_))
        ));
        assert!(matches!(
            Compiled::parse("sqrt(1, 2)"),
            Err(ExprError::Syntax(_))
        ));
        assert!(matches!(Compiled::parse("x +"), Err(ExprError::Syntax(_))));
    }
}
