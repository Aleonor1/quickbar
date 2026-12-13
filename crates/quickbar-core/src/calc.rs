//! The calculator: typing an arithmetic expression shows its value first.
//!
//! Grammar, loosest to tightest binding:
//!
//! ```text
//! expr    = term (("+" | "-") term)*
//! term    = unary (("*" | "/" | "%") unary)*
//! unary   = "-" unary | power
//! power   = postfix ("^" unary)?
//! postfix = primary ("%")*        a "%" with no operand after it
//! primary = number | constant | function "(" expr ")" | "(" expr ")"
//! ```
//!
//! `%` is modulo when an operand follows it ("7 % 3") and a percentage
//! otherwise ("50%", "200*15%", "(1+5%)").

use crate::item::{Action, Kind, ResultItem};
use crate::matcher::{Match, Query, Tier};
use crate::provider::{Candidate, Provider};

/// Deepest nesting of parentheses, unary minus, and `^` accepted, so hostile
/// input cannot exhaust the stack.
const MAX_DEPTH: usize = 64;

/// Significant digits kept when a value is shown.
const SIGNIFICANT_DIGITS: usize = 12;

const CONSTANTS: [(&str, f64); 2] = [("pi", std::f64::consts::PI), ("e", std::f64::consts::E)];

type Function = fn(f64) -> f64;

const FUNCTIONS: [(&str, Function); 10] = [
    ("sqrt", f64::sqrt),
    ("abs", f64::abs),
    ("round", f64::round),
    ("floor", f64::floor),
    ("ceil", f64::ceil),
    ("ln", f64::ln),
    ("log", f64::log10),
    ("sin", f64::sin),
    ("cos", f64::cos),
    ("tan", f64::tan),
];

/// Why an expression has no value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalcError {
    Empty,
    Syntax,
    UnknownName(String),
    DivisionByZero,
    /// The result, or a step on the way, overflowed or is not a number.
    NotFinite,
    TooDeep,
}

/// Evaluates an arithmetic expression: numbers (`.` or `,` as the decimal
/// separator), `+ - * / ^ %`, unary minus, parentheses, the functions
/// `sqrt abs round floor ceil ln log sin cos tan` (`log` is base 10, angles
/// are radians), the constants `pi` and `e`, and an optional leading `=`.
pub fn evaluate(text: &str) -> Result<f64, CalcError> {
    let text = text.trim();
    let text = text.strip_prefix('=').unwrap_or(text);
    let mut parser = Parser {
        chars: text.chars().collect(),
        at: 0,
        depth: 0,
    };
    if parser.peek().is_none() {
        return Err(CalcError::Empty);
    }
    let value = parser.expr()?;
    match parser.peek() {
        None => Ok(value),
        Some(_) => Err(CalcError::Syntax),
    }
}

/// Whether `text` is worth evaluating: it has a digit, a constant, or a
/// function call, and an operator or a function call, or it starts with `=`.
/// A bare number is not math.
pub fn looks_like_math(text: &str) -> bool {
    let text = text.trim();
    if text.starts_with('=') {
        return true;
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut operand, mut operator) = (false, false);
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        if c.is_ascii_alphabetic() {
            let end = at
                + chars[at..]
                    .iter()
                    .take_while(|c| c.is_ascii_alphabetic())
                    .count();
            let name: String = chars[at..end]
                .iter()
                .collect::<String>()
                .to_ascii_lowercase();
            let call = chars[end..].iter().find(|c| !c.is_whitespace()) == Some(&'(');
            if call && function(&name).is_some() {
                operand = true;
                operator = true;
            } else if CONSTANTS.iter().any(|(n, _)| *n == name) {
                operand = true;
            }
            at = end;
            continue;
        }
        operand |= c.is_ascii_digit();
        operator |= "+-*/^%".contains(c);
        at += 1;
    }
    operand && operator
}

/// Shows `value` with up to 12 significant digits, no trailing zeros, and an
/// exponent only outside 1e-6 to 1e15; `-0` is "0". `value` must be finite.
pub fn format(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    if !value.is_finite() {
        return value.to_string();
    }
    let sign = if value < 0.0 { "-" } else { "" };
    let scientific = format!("{:.*e}", SIGNIFICANT_DIGITS - 1, value.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    if !(-6..=15).contains(&exponent) {
        let fraction = digits.get(1..).filter(|rest| !rest.is_empty());
        let point = fraction.map_or(String::new(), |rest| format!(".{rest}"));
        return format!("{sign}{}{point}e{exponent}", &digits[..1]);
    }
    let body = if exponent < 0 {
        format!("0.{}{digits}", "0".repeat((-exponent - 1) as usize))
    } else {
        let whole = exponent as usize + 1;
        if digits.len() <= whole {
            format!("{digits}{}", "0".repeat(whole - digits.len()))
        } else {
            format!("{}.{}", &digits[..whole], &digits[whole..])
        }
    };
    format!("{sign}{body}")
}

fn function(name: &str) -> Option<Function> {
    FUNCTIONS.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)
}

/// Rejects a step that overflowed or is not a number.
fn finite(value: f64) -> Result<f64, CalcError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(CalcError::NotFinite)
    }
}

struct Parser {
    chars: Vec<char>,
    at: usize,
    depth: usize,
}

impl Parser {
    /// The next character that is not a space, without consuming it.
    fn peek(&mut self) -> Option<char> {
        while self.chars.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
        self.chars.get(self.at).copied()
    }

    /// Consumes `c` when it is next.
    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        self.at += usize::from(found);
        found
    }

    fn expr(&mut self) -> Result<f64, CalcError> {
        let mut value = self.term()?;
        loop {
            if self.eat('+') {
                value = finite(value + self.term()?)?;
            } else if self.eat('-') {
                value = finite(value - self.term()?)?;
            } else {
                return Ok(value);
            }
        }
    }

    fn term(&mut self) -> Result<f64, CalcError> {
        let mut value = self.unary()?;
        loop {
            if self.eat('*') {
                value = finite(value * self.unary()?)?;
            } else if self.eat('/') {
                let divisor = self.unary()?;
                if divisor == 0.0 {
                    return Err(CalcError::DivisionByZero);
                }
                value = finite(value / divisor)?;
            } else if self.eat('%') {
                let divisor = self.unary()?;
                if divisor == 0.0 {
                    return Err(CalcError::DivisionByZero);
                }
                value = finite(value % divisor)?;
            } else {
                return Ok(value);
            }
        }
    }

    /// Every recursive cycle (parentheses, `-`, `^`) passes through here, so
    /// this is where the depth is counted.
    fn unary(&mut self) -> Result<f64, CalcError> {
        if self.depth == MAX_DEPTH {
            return Err(CalcError::TooDeep);
        }
        self.depth += 1;
        let value = if self.eat('-') {
            self.unary().map(|v| -v)
        } else {
            self.power()
        };
        self.depth -= 1;
        value
    }

    fn power(&mut self) -> Result<f64, CalcError> {
        let base = self.postfix()?;
        if self.eat('^') {
            return finite(base.powf(self.unary()?));
        }
        Ok(base)
    }

    fn postfix(&mut self) -> Result<f64, CalcError> {
        let mut value = self.primary()?;
        while self.peek() == Some('%') && !self.operand_follows_percent() {
            self.at += 1;
            value /= 100.0;
        }
        Ok(value)
    }

    /// Whether the `%` under the cursor is followed by something that starts
    /// an operand, which makes it modulo.
    fn operand_follows_percent(&self) -> bool {
        let next = self.chars[self.at + 1..]
            .iter()
            .find(|c| !c.is_whitespace());
        next.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '(' | '.' | ','))
    }

    fn primary(&mut self) -> Result<f64, CalcError> {
        match self.peek() {
            Some('(') => {
                self.at += 1;
                let value = self.expr()?;
                if self.eat(')') {
                    Ok(value)
                } else {
                    Err(CalcError::Syntax)
                }
            }
            Some(c) if c.is_ascii_digit() || c == '.' || c == ',' => self.number(),
            Some(c) if c.is_ascii_alphabetic() => self.name(),
            _ => Err(CalcError::Syntax),
        }
    }

    fn number(&mut self) -> Result<f64, CalcError> {
        let mut text = String::new();
        let mut point = false;
        while let Some(&c) = self.chars.get(self.at) {
            if c.is_ascii_digit() {
                text.push(c);
            } else if (c == '.' || c == ',') && !point {
                point = true;
                text.push('.');
            } else {
                break;
            }
            self.at += 1;
        }
        if !text.chars().any(|c| c.is_ascii_digit()) {
            return Err(CalcError::Syntax);
        }
        finite(text.parse().map_err(|_| CalcError::Syntax)?)
    }

    /// A constant, or a function with its parenthesised argument.
    fn name(&mut self) -> Result<f64, CalcError> {
        let start = self.at;
        while self
            .chars
            .get(self.at)
            .is_some_and(char::is_ascii_alphabetic)
        {
            self.at += 1;
        }
        let name: String = self.chars[start..self.at]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase();
        if let Some((_, value)) = CONSTANTS.iter().find(|(n, _)| *n == name) {
            return Ok(*value);
        }
        let Some(apply) = function(&name) else {
            return Err(CalcError::UnknownName(name));
        };
        if !self.eat('(') {
            return Err(CalcError::Syntax);
        }
        let argument = self.expr()?;
        if !self.eat(')') {
            return Err(CalcError::Syntax);
        }
        finite(apply(argument))
    }
}

/// Answers an arithmetic query with its value, pinned above every other
/// result; Enter copies the value.
pub struct CalcProvider;

impl Provider for CalcProvider {
    fn id(&self) -> &'static str {
        "calc"
    }

    fn search(&self, query: &Query, out: &mut Vec<Candidate>) {
        let text = query.folded();
        if !looks_like_math(text) {
            return;
        }
        let Ok(value) = evaluate(text) else {
            return;
        };
        let value = format(value);
        let item = ResultItem {
            id: "calc".into(),
            title: format!("= {value}"),
            subtitle: "Calculator \u{b7} Enter to copy".into(),
            kind: Kind::Calculator,
            icon: None,
        };
        let matched = Match {
            tier: Tier::Exact,
            score: u32::MAX,
        };
        out.push(Candidate {
            pinned: true,
            remember: false,
            ..Candidate::new(item, Action::CopyText { text: value }, matched)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Engine, Outcome};
    use crate::item::Kind;
    use crate::matcher::Tier;
    use crate::settings::Settings;

    fn eval(text: &str) -> f64 {
        evaluate(text).unwrap_or_else(|e| panic!("{text:?} failed: {e:?}"))
    }

    fn assert_close(text: &str, want: f64) {
        let got = eval(text);
        assert!((got - want).abs() < 1e-12, "{text:?} = {got}, want {want}");
    }

    #[test]
    fn evaluates_the_documented_examples() {
        for (text, want) in [
            ("12*7+3", 87.0),
            ("2^10", 1024.0),
            ("(1+2)*3", 9.0),
            ("-3+5", 2.0),
            ("10/4", 2.5),
            ("10,5*2", 21.0),
            ("sqrt(16)+1", 5.0),
            ("200*15%", 30.0),
            ("7 % 3", 1.0),
            ("=1+1", 2.0),
        ] {
            assert_close(text, want);
        }
        assert_close("2*pi", std::f64::consts::TAU);
    }

    #[test]
    fn follows_precedence_and_associativity() {
        for (text, want) in [
            ("2+3*4", 14.0),
            ("10-4-3", 3.0),
            ("100/10/5", 2.0),
            ("2^3^2", 512.0),
            ("-2^2", -4.0),
            ("2^-1", 0.5),
            ("--3", 3.0),
            ("2*-3", -6.0),
            ("2 * ( 3 + 4 )", 14.0),
            (".5+.5", 1.0),
            ("1.5+2,5", 4.0),
            ("= 1+1", 2.0),
        ] {
            assert_close(text, want);
        }
    }

    #[test]
    fn percent_is_a_fraction_at_the_end_of_a_term_and_modulo_otherwise() {
        for (text, want) in [
            ("50%", 0.5),
            ("200/50%", 400.0),
            ("100*(1+5%)", 105.0),
            ("5%+1", 1.05),
            ("5%-1", -0.95),
            ("7%3", 1.0),
            ("50%%", 0.005),
            ("10 % 4 * 2", 4.0),
            ("-7 % 3", -1.0),
        ] {
            assert_close(text, want);
        }
    }

    #[test]
    fn evaluates_functions_and_constants() {
        for (text, want) in [
            ("sqrt(2)^2", 2.0),
            ("abs(-2.5)", 2.5),
            ("round(2.5)", 3.0),
            ("round(-2.5)", -3.0),
            ("floor(-1.5)", -2.0),
            ("ceil(1.2)", 2.0),
            ("ln(e)", 1.0),
            ("log(1000)", 3.0),
            ("sin(0)", 0.0),
            ("cos(0)", 1.0),
            ("tan(0)", 0.0),
            ("sin(pi/2)", 1.0),
            ("SQRT(4)+PI-pi", 2.0),
            ("sqrt(abs(-16))", 4.0),
        ] {
            assert_close(text, want);
        }
    }

    #[test]
    fn rejects_what_is_not_a_finite_number() {
        assert_eq!(evaluate("1/0"), Err(CalcError::DivisionByZero));
        assert_eq!(evaluate("5%0"), Err(CalcError::DivisionByZero));
        assert_eq!(evaluate("5 % 0"), Err(CalcError::DivisionByZero));
        assert_eq!(evaluate("sqrt(-1)"), Err(CalcError::NotFinite));
        assert_eq!(evaluate("ln(0)"), Err(CalcError::NotFinite));
        assert_eq!(evaluate("9^999"), Err(CalcError::NotFinite));
        assert_eq!(evaluate("1/(9^999)"), Err(CalcError::NotFinite));
        assert_eq!(evaluate("2*9^999"), Err(CalcError::NotFinite));
        assert_eq!(
            evaluate(&format!("{}1", "9".repeat(400))),
            Err(CalcError::NotFinite)
        );
    }

    #[test]
    fn rejects_malformed_input() {
        assert_eq!(evaluate(""), Err(CalcError::Empty));
        assert_eq!(evaluate("   "), Err(CalcError::Empty));
        assert_eq!(evaluate("="), Err(CalcError::Empty));
        assert_eq!(evaluate("abc"), Err(CalcError::UnknownName("abc".into())));
        assert_eq!(
            evaluate("foo(1)"),
            Err(CalcError::UnknownName("foo".into()))
        );
        assert_eq!(evaluate("sqrt 4"), Err(CalcError::Syntax));
        assert_eq!(evaluate("pi(2)"), Err(CalcError::Syntax));
    }

    /// Every one of these is an error, and none panics.
    #[test]
    fn malformed_strings_are_errors_and_never_panic() {
        let deep_parens = "(".repeat(100_000);
        let deep_minus = format!("{}1", "-".repeat(100_000));
        let deep_pow = vec!["2"; 100_000].join("^");
        let malformed = [
            "2+",
            "+",
            "*2",
            "(1",
            "1)",
            ")",
            "(",
            "()",
            "(()",
            "1+*2",
            "1 2",
            "1..2",
            "1.2.3",
            "1,,2",
            ",",
            ".",
            "%",
            "1e5",
            "2pi",
            "pi pi",
            "sqrt",
            "sqrt(",
            "sqrt()",
            "sqrt(1",
            "sqrt 4",
            "abs -1",
            "1 000 + 1",
            "==1",
            "1=1",
            "1+1=",
            "é",
            "5 €",
            "1+\u{1F4A5}",
            "\0",
            "\u{FEFF}1",
            "a",
            "e e",
            "1/",
            "/1",
            "^2",
            "2^",
            "1;2",
            "1 + + 1",
            "x%",
            &deep_parens,
            &deep_minus,
            &deep_pow,
        ];
        for text in malformed {
            assert!(
                evaluate(text).is_err(),
                "{:?} should be an error",
                &text[..text.len().min(20)]
            );
        }
    }

    /// Arbitrary text from the calculator alphabet only ever yields a value
    /// or an error.
    #[test]
    fn arbitrary_text_never_panics() {
        let alphabet: Vec<char> = "0123456789.,+-*/^%()= sqrtpie\u{e9}".chars().collect();
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..5000 {
            let mut text = String::new();
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            for i in 0..(seed >> 60) + 1 {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407 + i);
                text.push(alphabet[(seed >> 33) as usize % alphabet.len()]);
            }
            let _ = evaluate(&text);
            let _ = looks_like_math(&text);
        }
        for text in ["12*7+3", "sqrt(16)+1", "200*15%", "-(2^3)/4"] {
            for end in 0..=text.len() {
                let _ = evaluate(&text[..end]);
            }
        }
    }

    #[test]
    fn nesting_within_the_limit_still_evaluates() {
        let nested = format!("{}1{}", "(".repeat(30), ")".repeat(30));
        assert_eq!(eval(&nested), 1.0);
        let nested = format!("{}1", "-".repeat(30));
        assert_eq!(eval(&nested), 1.0);
    }

    #[test]
    fn looks_like_math_needs_an_operand_and_an_operator_or_a_call() {
        for text in [
            "1+1", "sqrt(2)", "=5", "2*pi", "e^2", "  3 - 1", "-5", "50%", "1,5*2", "pi/2",
        ] {
            assert!(looks_like_math(text), "{text:?}");
        }
        for text in [
            "42", "chrome", "v2", "c++", "", " ", "pi", "e", "sqrt", "(5)", "10,5", "3.5",
            "chr+ome",
        ] {
            assert!(!looks_like_math(text), "{text:?}");
        }
    }

    #[test]
    fn formats_up_to_twelve_significant_digits() {
        for (value, want) in [
            (87.0, "87"),
            (2.5, "2.5"),
            (1.0 / 3.0, "0.333333333333"),
            (2.0 / 3.0, "0.666666666667"),
            (1e20, "1e20"),
            (-0.0, "0"),
            (0.0, "0"),
            (-2.5, "-2.5"),
            (0.1 + 0.2, "0.3"),
            (123456.789, "123456.789"),
            (99999.99999999999, "100000"),
            (1e15, "1000000000000000"),
            (1e16, "1e16"),
            (1e-6, "0.000001"),
            (1.5e-6, "0.0000015"),
            (1e-7, "1e-7"),
            (-1.5e20, "-1.5e20"),
            (1.25e-9, "1.25e-9"),
            (std::f64::consts::TAU, "6.28318530718"),
            (f64::NAN, "NaN"),
        ] {
            assert_eq!(format(value), want, "{value:?}");
        }
    }

    fn search(text: &str) -> Vec<Candidate> {
        let mut out = Vec::new();
        CalcProvider.search(&Query::new(text), &mut out);
        out
    }

    #[test]
    fn offers_one_pinned_candidate_that_copies_the_value() {
        assert_eq!(CalcProvider.id(), "calc");
        let found = search("12*7+3");
        assert_eq!(found.len(), 1);
        let calc = &found[0];
        assert_eq!(calc.item.id, "calc");
        assert_eq!(calc.item.title, "= 87");
        assert_eq!(calc.item.subtitle, "Calculator \u{b7} Enter to copy");
        assert_eq!(calc.item.kind, Kind::Calculator);
        assert_eq!(calc.item.icon, None);
        assert_eq!(calc.action, Action::CopyText { text: "87".into() });
        assert_eq!(calc.alt_action, None);
        assert_eq!(calc.matched.tier, Tier::Exact);
        assert!(calc.pinned);
        assert!(!calc.remember);
        assert!(!calc.fallback);
        assert_eq!(calc.confirm, None);
    }

    #[test]
    fn answers_decimal_commas_leading_equals_and_upper_case() {
        assert_eq!(search("10,5*2")[0].item.title, "= 21");
        assert_eq!(search("=1+1")[0].item.title, "= 2");
        assert_eq!(search("SQRT(16)+1")[0].item.title, "= 5");
        assert_eq!(search("1/3")[0].item.title, "= 0.333333333333");
    }

    #[test]
    fn offers_nothing_for_text_that_is_not_a_calculation() {
        for text in [
            "", "42", "chrome", "v2", "c++", "1/0", "2+", "(1", "sqrt(-1)", "7-zip",
        ] {
            assert!(search(text).is_empty(), "{text:?}");
        }
    }

    /// An app provider that matches every query exactly.
    struct Apps;

    impl Provider for Apps {
        fn id(&self) -> &'static str {
            "apps"
        }

        fn search(&self, _query: &Query, out: &mut Vec<Candidate>) {
            let item = ResultItem {
                id: "app:calc".into(),
                title: "Calculator".into(),
                subtitle: String::new(),
                kind: Kind::App,
                icon: None,
            };
            let action = Action::Launch {
                program: "calc.exe".into(),
                args: vec![],
            };
            let matched = Match {
                tier: Tier::Exact,
                score: u32::MAX,
            };
            out.push(Candidate::new(item, action, matched));
        }
    }

    #[test]
    fn through_the_engine_the_answer_comes_first_and_is_not_remembered() {
        let mut engine = Engine::new(Settings::default());
        engine.add_provider(Box::new(Apps));
        engine.add_provider(Box::new(CalcProvider));
        let results = engine.search("12*7+3");
        let ids: Vec<&str> = results.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["calc", "app:calc"]);
        assert_eq!(results[0].title, "= 87");
        assert_eq!(
            engine.execute("calc", false, 1),
            Outcome::Run {
                action: Action::CopyText { text: "87".into() },
                hide: true
            }
        );
        // Nothing was learned: the empty query lists no recent item.
        assert!(engine.search("").is_empty());
    }
}
