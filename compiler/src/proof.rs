//! A small, self-contained checker for replayable exact-integer proof
//! certificates. No new dependencies, no SMT solver, no search inside the
//! trusted rule checker.
//!
//! # What is checked
//!
//! A `.proof` file states one universally quantified proposition about exact
//! mathematical integers, declares the type of every variable (`int` only),
//! optionally declares named assumptions, carries a SHA-256 *binding* over the
//! proposition, types, assumptions and steps, and then lists replayable steps.
//! Every step states a fact (`a = b`, `a != b`, `a <= b` or `a < b`) and names
//! the rule and premises that justify exactly that fact. The final step must
//! state the proposition.
//!
//! Arithmetic is performed on unbounded mathematical integers. This checker
//! represents them with checked `i128` arithmetic: any intermediate value or
//! literal outside the `i128` range is reported as `Unknown` (budget/range),
//! never wrapped, truncated or assumed.
//!
//! # Outcomes (kept distinct)
//!
//! * `Proved` – the certificate binding matches, every step is a valid rule
//!   application, and the final step states the proposition.
//! * `InvalidCertificate` – malformed file, certificate hash mismatch
//!   (tampering), undeclared assumption/variable/premise, unknown rule, type
//!   mismatch, or a step whose stated fact is not justified by its rule. An
//!   invalid certificate is *never* reported as `Proved` or `Disproved`.
//! * `Disproved` – the certificate is well formed and every step is valid, but
//!   the final step does not state the proposition, AND a bounded search found
//!   a concrete integer assignment that satisfies every declared assumption and
//!   falsifies the proposition. Rejecting a certificate alone never disproves
//!   anything.
//! * `Unknown` – timeout, step budget, expression node limit, polynomial term
//!   limit, `i128` range overflow, or a valid certificate that neither derives
//!   the proposition nor yields a checked counterexample within the bounded
//!   search. Timeout and budget exhaustion are never converted into success or
//!   disproof.
//!
//! # File format (`sting-proof/1`)
//!
//! ```text
//! # comment (full line only)
//! proposition: <fact>
//! types: x: int, y: int
//! assumption h1: <fact>
//! assumption h2: <fact>
//! certificate: <64 hex digits: SHA-256 of the canonical binding text>
//! steps:
//!   s1: <fact> by <rule> [premise-id ...]
//!   s2: <fact> by <rule> [premise-id ...]
//! ```
//!
//! Expressions: integer literals, identifiers, unary `-`, binary `+`, `-`,
//! `*`, and parentheses. Comparisons/equalities: `=`, `!=`, `<=`, `<`, `>=`,
//! `>` (`a >= b` and `a > b` are stored as `b <= a` and `b < a`). There is no
//! division, no function symbols and no booleans inside expressions.
//!
//! Rules (all premises are declared assumption ids or earlier step ids):
//!
//! | rule | premises | conclusion |
//! |---|---|---|
//! | `given h` | declared assumption `h` | exactly the fact of `h` |
//! | `refl` | none | `t = t` or `t <= t` |
//! | `eval` | none | a ground (variable-free) fact that evaluates to true |
//! | `normalize` | none | `a = b` when `a`,`b` have the same polynomial normal form; `a != b` when they differ by a nonzero constant polynomial |
//! | `sym p` | `a = b` | `b = a` |
//! | `add_mono p q` | `a R1 b`, `c R2 d` | `(a + c) R (b + d)` |
//! | `sub_mono p q` | `a R1 b`, `c R2 d` | `(a - d) R (b - c)` |
//! | `neg_mono p` | `a R b` | `(-b) R (-a)` |
//! | `mul_mono p q` | `0 <= c` or `0 < c`, then `a R b` | `(a * c) R (b * c)` |
//! | `trans p q` | `a R1 b`, `b R2 c` | `a R c` |
//! | `weaken p` | `a < b` or `a = b` | `a <= b` |
//! | `ne_of_lt p` | `a < b` | `a != b` or `b != a` |
//!
//! For the order rules `R1`/`R2` range over `=`, `<=`, `<` (not `!=`), and `R`
//! is the strongest relation implied by the usual ordered-ring laws:
//! `=`+`=` gives `=`, any `<` gives `<`, otherwise `<=`. Conclusions must match
//! the rule's syntactic form exactly (modulo whitespace, parentheses and
//! `>=`/`>` rewriting); use `normalize`/`trans`/`add_mono` to bridge forms.
//!
//! # Certificate binding
//!
//! The certificate is the SHA-256 of a canonical, versioned serialization of
//! the proposition, the declared types, the assumptions and every step (fact,
//! rule and premises), in file order. It is a binding checksum for tamper
//! evidence, not a signature: soundness comes from replaying the steps, so
//! recomputing the checksum after an edit does not make a bad proof good.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// Version tag mixed into the canonical binding text.
pub const FORMAT_VERSION: &str = "sting-proof/1";

/// Trusted components reported with every result. The checker trusts only the
/// Rust toolchain/runtime, this source file, and the exact `i128` arithmetic
/// it uses; anything outside that range becomes `Unknown`.
pub const TRUSTED_COMPONENTS: &[&str] = &[
    "Rust toolchain and standard library (build, process runtime, i128 checked arithmetic, SHA-256 implementation in compiler/src/proof.rs)",
    "compiler/src/proof.rs: expression lexer/parser, canonical binding, rule checker and bounded counterexample search (replay only; no SMT solver or external prover)",
    "i128 checked arithmetic: any literal, coefficient or evaluation outside the i128 range is reported Unknown and never wrapped or assumed",
    "certificate field is a SHA-256 binding checksum for tamper evidence, not a signature or proof of authorship",
];

/// Machine-readable outcome status strings.
pub const STATUS_PROVED: &str = "proved";
pub const STATUS_DISPROVED: &str = "disproved";
pub const STATUS_UNKNOWN: &str = "unknown";
pub const STATUS_INVALID: &str = "invalid-certificate";

/// Work limits for one check. All are deterministic bounds except `timeout`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Maximum number of steps the certificate may contain and replay.
    pub max_steps: usize,
    /// Maximum expression AST nodes allowed on one side of any fact.
    pub max_expr_nodes: usize,
    /// Maximum number of monomials allowed in any intermediate polynomial.
    pub max_poly_terms: usize,
    /// Maximum number of concrete assignments tried by the counterexample search.
    pub max_counterexample_trials: usize,
    /// Wall-clock limit for the whole check. Exceeding it yields `Unknown`.
    pub timeout: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_steps: 256,
            max_expr_nodes: 4096,
            max_poly_terms: 1024,
            max_counterexample_trials: 4096,
            timeout: Duration::from_millis(2000),
        }
    }
}

/// The four distinct proof-checking outcomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    Proved,
    Disproved,
    Unknown,
    InvalidCertificate,
}

impl Outcome {
    /// Stable machine-readable status string.
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Proved => STATUS_PROVED,
            Outcome::Disproved => STATUS_DISPROVED,
            Outcome::Unknown => STATUS_UNKNOWN,
            Outcome::InvalidCertificate => STATUS_INVALID,
        }
    }

    /// Process exit code used by `sting proof`.
    /// 0 = Proved only; 1 is reserved for usage/IO errors in `run_cli`.
    pub fn exit_code(self) -> i32 {
        match self {
            Outcome::Proved => 0,
            Outcome::InvalidCertificate => 2,
            Outcome::Disproved => 3,
            Outcome::Unknown => 4,
        }
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A checked counterexample: a concrete integer assignment that satisfies every
/// declared assumption and makes the proposition false.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counterexample {
    /// Variable assignments, sorted by variable name.
    pub assignment: Vec<(String, i128)>,
}

impl fmt::Display for Counterexample {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.assignment.is_empty() {
            return f.write_str("(no variables)");
        }
        for (i, (name, value)) in self.assignment.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{name} = {value}")?;
        }
        Ok(())
    }
}

/// Result of checking one certificate. All fields are deterministic for a given
/// source and limits (no timing data), so results compare equal across runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckResult {
    pub outcome: Outcome,
    /// Human-readable explanation of the outcome. Never empty.
    pub reason: String,
    /// The proposition as parsed, when the file parsed far enough.
    pub proposition: Option<String>,
    /// Declared assumptions as `id: fact`, in declaration order.
    pub assumptions: Vec<String>,
    /// Binding hash computed from the file contents, when parsing succeeded.
    pub certificate: Option<String>,
    /// Present only for `Disproved`.
    pub counterexample: Option<Counterexample>,
    /// Number of steps whose rule application was checked successfully.
    pub steps_checked: usize,
    /// Trusted components and assumptions, always reported.
    pub trusted: &'static [&'static str],
}

impl CheckResult {
    /// Stable machine-readable status string (`proved`, `disproved`, `unknown`,
    /// `invalid-certificate`).
    pub fn status(&self) -> &'static str {
        self.outcome.as_str()
    }

    /// Multi-line report printed by `sting proof`.
    pub fn render_report(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "status: {}", self.outcome.as_str());
        let _ = writeln!(out, "reason: {}", self.reason);
        let _ = writeln!(
            out,
            "proposition: {}",
            self.proposition.as_deref().unwrap_or("(unparsed)")
        );
        let _ = writeln!(
            out,
            "certificate: {}",
            self.certificate.as_deref().unwrap_or("(none)")
        );
        if self.assumptions.is_empty() {
            let _ = writeln!(out, "assumptions: none");
        } else {
            let _ = writeln!(out, "assumptions: {}", self.assumptions.join("; "));
        }
        match &self.counterexample {
            Some(cx) => {
                let _ = writeln!(out, "counterexample: {cx}");
            }
            None => {
                let _ = writeln!(out, "counterexample: none");
            }
        }
        let _ = writeln!(out, "steps-checked: {}", self.steps_checked);
        for t in self.trusted {
            let _ = writeln!(out, "trusted: {t}");
        }
        out
    }
}

impl fmt::Display for CheckResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.outcome.as_str(), self.reason)
    }
}

// ---------------------------------------------------------------------------
// Expressions and facts
// ---------------------------------------------------------------------------

/// Exact-integer expression over unbounded mathematical integers.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Expr {
    /// Literal that fits in `i128`.
    Int(i128),
    /// Literal outside the `i128` range, stored as normalized decimal digits
    /// (no leading zeros). Well formed, but never evaluated: it yields Unknown.
    BigInt(String),
    Var(String),
    Neg(Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
}

/// Precedence used only for readable rendering: +,- (1), * (2), unary - (3),
/// atoms (4). Rendering preserves the AST: re-parsing the printed form yields
/// the same tree. (The certificate binding uses the unambiguous s-expression
/// in `canon_expr`, not this rendering.)
fn expr_prec(e: &Expr) -> u8 {
    match e {
        Expr::Add(..) | Expr::Sub(..) => 1,
        Expr::Mul(..) => 2,
        Expr::Neg(..) => 3,
        Expr::Int(_) | Expr::BigInt(_) | Expr::Var(_) => 4,
    }
}

fn fmt_binop(
    f: &mut fmt::Formatter<'_>,
    a: &Expr,
    b: &Expr,
    op: &str,
    left_min: u8,
    right_max: u8,
) -> fmt::Result {
    if expr_prec(a) < left_min {
        write!(f, "({a})")?;
    } else {
        write!(f, "{a}")?;
    }
    write!(f, " {op} ")?;
    if expr_prec(b) <= right_max {
        write!(f, "({b})")?;
    } else {
        write!(f, "{b}")?;
    }
    Ok(())
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Expr::Int(v) => write!(f, "{v}"),
            Expr::BigInt(d) => f.write_str(d),
            Expr::Var(n) => f.write_str(n),
            Expr::Neg(a) => {
                f.write_str("-")?;
                if expr_prec(a) >= 3 {
                    write!(f, "({a})")
                } else {
                    write!(f, "{a}")
                }
            }
            Expr::Add(a, b) => fmt_binop(f, a, b, "+", 1, 1),
            Expr::Sub(a, b) => fmt_binop(f, a, b, "-", 1, 1),
            Expr::Mul(a, b) => fmt_binop(f, a, b, "*", 2, 2),
        }
    }
}

/// Internal relations. `>=` and `>` are rewritten to `<=` and `<` with swapped
/// sides at parse time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rel {
    Eq,
    Ne,
    Le,
    Lt,
}

impl fmt::Display for Rel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Rel::Eq => "=",
            Rel::Ne => "!=",
            Rel::Le => "<=",
            Rel::Lt => "<",
        })
    }
}

/// A closed fact: `lhs rel rhs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    pub lhs: Expr,
    pub rel: Rel,
    pub rhs: Expr,
}

impl fmt::Display for Fact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} {}", self.lhs, self.rel, self.rhs)
    }
}

fn collect_vars(e: &Expr, out: &mut BTreeSet<String>) {
    match e {
        Expr::Var(n) => {
            out.insert(n.clone());
        }
        Expr::Neg(a) => collect_vars(a, out),
        Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) => {
            collect_vars(a, out);
            collect_vars(b, out);
        }
        Expr::Int(_) | Expr::BigInt(_) => {}
    }
}

fn fact_vars(f: &Fact) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    collect_vars(&f.lhs, &mut out);
    collect_vars(&f.rhs, &mut out);
    out
}

fn has_var(e: &Expr) -> bool {
    match e {
        Expr::Var(_) => true,
        Expr::Int(_) | Expr::BigInt(_) => false,
        Expr::Neg(a) => has_var(a),
        Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) => has_var(a) || has_var(b),
    }
}

fn expr_nodes(e: &Expr) -> usize {
    match e {
        Expr::Int(_) | Expr::BigInt(_) | Expr::Var(_) => 1,
        Expr::Neg(a) => 1usize.saturating_add(expr_nodes(a)),
        Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) => {
            1usize
                .saturating_add(expr_nodes(a))
                .saturating_add(expr_nodes(b))
        }
    }
}

fn fact_nodes(f: &Fact) -> usize {
    expr_nodes(&f.lhs).saturating_add(expr_nodes(&f.rhs))
}

fn fact_has_big(f: &Fact) -> bool {
    fn has(e: &Expr) -> bool {
        match e {
            Expr::BigInt(_) => true,
            Expr::Neg(a) => has(a),
            Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) => has(a) || has(b),
            _ => false,
        }
    }
    has(&f.lhs) || has(&f.rhs)
}

// ---------------------------------------------------------------------------
// Expression / fact parser
// ---------------------------------------------------------------------------

/// Maximum nesting depth of the parsed expression tree. Bounds recursion in
/// every later pass and keeps deeply nested input from overflowing the stack.
const MAX_EXPR_DEPTH: usize = 256;
/// Maximum number of tokens in one fact.
const MAX_TOKENS_PER_FACT: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Ident(String),
    Num(String),
    Plus,
    Minus,
    Star,
    Lparen,
    Rparen,
    Eq,
    Ne,
    Le,
    Lt,
    Ge,
    Gt,
}

fn lex_fact(s: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if out.len() >= MAX_TOKENS_PER_FACT {
            return Err(format!(
                "expression exceeds {MAX_TOKENS_PER_FACT} tokens"
            ));
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            out.push(Tok::Ident(chars[start..i].iter().collect()));
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            out.push(Tok::Num(chars[start..i].iter().collect()));
            continue;
        }
        let next = chars.get(i + 1).copied();
        match c {
            '+' => {
                out.push(Tok::Plus);
                i += 1;
            }
            '-' => {
                out.push(Tok::Minus);
                i += 1;
            }
            '*' => {
                out.push(Tok::Star);
                i += 1;
            }
            '(' => {
                out.push(Tok::Lparen);
                i += 1;
            }
            ')' => {
                out.push(Tok::Rparen);
                i += 1;
            }
            '=' => {
                out.push(Tok::Eq);
                i += 1;
            }
            '!' if next == Some('=') => {
                out.push(Tok::Ne);
                i += 2;
            }
            '<' if next == Some('=') => {
                out.push(Tok::Le);
                i += 2;
            }
            '<' => {
                out.push(Tok::Lt);
                i += 1;
            }
            '>' if next == Some('=') => {
                out.push(Tok::Ge);
                i += 2;
            }
            '>' => {
                out.push(Tok::Gt);
                i += 1;
            }
            other => return Err(format!("unexpected character `{other}`")),
        }
    }
    Ok(out)
}

fn tok_desc(t: &Tok) -> String {
    match t {
        Tok::Ident(s) => format!("identifier `{s}`"),
        Tok::Num(s) => format!("number `{s}`"),
        Tok::Plus => "`+`".into(),
        Tok::Minus => "`-`".into(),
        Tok::Star => "`*`".into(),
        Tok::Lparen => "`(`".into(),
        Tok::Rparen => "`)`".into(),
        Tok::Eq => "`=`".into(),
        Tok::Ne => "`!=`".into(),
        Tok::Le => "`<=`".into(),
        Tok::Lt => "`<`".into(),
        Tok::Ge => "`>=`".into(),
        Tok::Gt => "`>`".into(),
    }
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn bump(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_EXPR_DEPTH {
            Err(format!(
                "expression nesting exceeds the parser depth limit of {MAX_EXPR_DEPTH}"
            ))
        } else {
            Ok(())
        }
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    fn parse_fact(&mut self) -> Result<Fact, String> {
        let lhs = self.parse_add()?;
        let op = self
            .bump()
            .ok_or_else(|| "expected a comparison operator (=, !=, <=, <, >=, >)".to_string())?;
        let rhs = self.parse_add()?;
        if let Some(t) = self.peek() {
            return Err(format!(
                "unexpected {} after the fact; one fact per line",
                tok_desc(t)
            ));
        }
        let fact = match op {
            Tok::Eq => Fact { lhs, rel: Rel::Eq, rhs },
            Tok::Ne => Fact { lhs, rel: Rel::Ne, rhs },
            Tok::Le => Fact { lhs, rel: Rel::Le, rhs },
            Tok::Lt => Fact { lhs, rel: Rel::Lt, rhs },
            // `a >= b` is `b <= a`; `a > b` is `b < a`.
            Tok::Ge => Fact { lhs: rhs, rel: Rel::Le, rhs: lhs },
            Tok::Gt => Fact { lhs: rhs, rel: Rel::Lt, rhs: lhs },
            other => {
                return Err(format!(
                    "expected a comparison operator (=, !=, <=, <, >=, >), found {}",
                    tok_desc(&other)
                ))
            }
        };
        // Left-associative chains such as `1 + 1 + ... + 1` are parsed
        // iteratively, so check tree depth here as well; every later pass may
        // recurse over the tree.
        if expr_depth(&fact.lhs) > MAX_EXPR_DEPTH || expr_depth(&fact.rhs) > MAX_EXPR_DEPTH {
            return Err(format!(
                "expression tree depth exceeds the limit of {MAX_EXPR_DEPTH}; rebalance long chains with parentheses"
            ));
        }
        Ok(fact)
    }

    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_mul()?;
        loop {
            match self.peek() {
                Some(Tok::Plus) => {
                    self.bump();
                    let right = self.parse_mul()?;
                    left = Expr::Add(Box::new(left), Box::new(right));
                }
                Some(Tok::Minus) => {
                    self.bump();
                    let right = self.parse_mul()?;
                    left = Expr::Sub(Box::new(left), Box::new(right));
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        while let Some(Tok::Star) = self.peek() {
            self.bump();
            let right = self.parse_unary()?;
            left = Expr::Mul(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if let Some(Tok::Minus) = self.peek() {
            self.enter()?;
            self.bump();
            let inner = self.parse_unary()?;
            self.leave();
            Ok(Expr::Neg(Box::new(inner)))
        } else {
            self.parse_atom()
        }
    }

    fn parse_atom(&mut self) -> Result<Expr, String> {
        match self.bump() {
            Some(Tok::Num(raw)) => {
                let digits = raw.trim_start_matches('0');
                let digits = if digits.is_empty() { "0" } else { digits };
                match digits.parse::<i128>() {
                    Ok(v) => Ok(Expr::Int(v)),
                    // All characters are ASCII digits, so failure means the
                    // literal is larger than i128::MAX. Keep it as BigInt.
                    Err(_) => Ok(Expr::BigInt(digits.to_string())),
                }
            }
            Some(Tok::Ident(name)) => Ok(Expr::Var(name)),
            Some(Tok::Lparen) => {
                self.enter()?;
                let e = self.parse_add()?;
                self.leave();
                match self.bump() {
                    Some(Tok::Rparen) => Ok(e),
                    Some(other) => Err(format!("expected `)`, found {}", tok_desc(&other))),
                    None => Err("expected `)`, found end of line".into()),
                }
            }
            Some(other) => Err(format!("expected an expression, found {}", tok_desc(&other))),
            None => Err("expected an expression, found end of line".into()),
        }
    }
}

/// Tree depth computed iteratively (no recursion on untrusted input).
fn expr_depth(e: &Expr) -> usize {
    let mut max = 0usize;
    let mut stack: Vec<(&Expr, usize)> = vec![(e, 1)];
    while let Some((node, d)) = stack.pop() {
        if d > max {
            max = d;
        }
        match node {
            Expr::Neg(a) => stack.push((a, d + 1)),
            Expr::Add(a, b) | Expr::Sub(a, b) | Expr::Mul(a, b) => {
                stack.push((a, d + 1));
                stack.push((b, d + 1));
            }
            _ => {}
        }
    }
    max
}

fn parse_fact(text: &str) -> Result<Fact, String> {
    let toks = lex_fact(text)?;
    if toks.is_empty() {
        return Err("empty fact".into());
    }
    let mut p = Parser { toks, pos: 0, depth: 0 };
    p.parse_fact()
}

// ---------------------------------------------------------------------------
// Certificate file parsing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct RawStep {
    id: String,
    fact: Fact,
    rule: String,
    premises: Vec<String>,
    line: usize,
}

#[derive(Debug, Clone)]
struct ParsedProof {
    proposition: Fact,
    types: Vec<(String, String)>,
    assumptions: Vec<(String, Fact)>,
    certificate: Option<String>,
    steps: Vec<RawStep>,
}

fn valid_ident(s: &str) -> bool {
    if s == "by" {
        return false;
    }
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn check_ident(s: &str, what: &str) -> Result<(), String> {
    if valid_ident(s) {
        Ok(())
    } else if s == "by" {
        Err(format!(
            "{what}: `by` is reserved and cannot be used as an identifier"
        ))
    } else {
        Err(format!(
            "{what}: `{s}` is not a valid identifier (use [A-Za-z_][A-Za-z0-9_]*)"
        ))
    }
}

fn short(line: &str) -> String {
    let mut s: String = line.chars().take(48).collect();
    if line.chars().count() > 48 {
        s.push_str("...");
    }
    s
}

fn parse_proof(source: &str) -> Result<ParsedProof, String> {
    let mut proposition: Option<Fact> = None;
    let mut types: Option<Vec<(String, String)>> = None;
    let mut assumptions: Vec<(String, Fact)> = Vec::new();
    let mut certificate: Option<String> = None;
    let mut steps: Vec<RawStep> = Vec::new();
    let mut in_steps = false;
    let mut saw_steps = false;

    for (idx, raw) in source.lines().enumerate() {
        let lineno = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !in_steps {
            if line == "steps:" {
                in_steps = true;
                saw_steps = true;
                continue;
            }
            if let Some(rest) = line.strip_prefix("proposition:") {
                if proposition.is_some() {
                    return Err(format!("line {lineno}: duplicate `proposition:` line"));
                }
                let rest = rest.trim();
                if rest.is_empty() {
                    return Err(format!("line {lineno}: `proposition:` requires a fact"));
                }
                proposition = Some(
                    parse_fact(rest).map_err(|e| format!("line {lineno}: proposition: {e}"))?,
                );
                continue;
            }
            if let Some(rest) = line.strip_prefix("types:") {
                if types.is_some() {
                    return Err(format!("line {lineno}: duplicate `types:` line"));
                }
                let mut list = Vec::new();
                let rest = rest.trim();
                if !rest.is_empty() {
                    for item in rest.split(',') {
                        let item = item.trim();
                        let Some((name, ty)) = item.split_once(':') else {
                            return Err(format!(
                                "line {lineno}: expected `name: type` in `types:`, found `{}`",
                                short(item)
                            ));
                        };
                        let name = name.trim();
                        let ty = ty.trim();
                        check_ident(name, &format!("line {lineno}: type declaration"))?;
                        if !valid_ident(ty) {
                            return Err(format!(
                                "line {lineno}: malformed type for `{name}`; expected `int`"
                            ));
                        }
                        list.push((name.to_string(), ty.to_string()));
                    }
                }
                types = Some(list);
                continue;
            }
            if let Some(rest) = line.strip_prefix("certificate:") {
                if certificate.is_some() {
                    return Err(format!("line {lineno}: duplicate `certificate:` line"));
                }
                certificate = Some(rest.trim().to_string());
                continue;
            }
            if line == "assumption"
                || line.starts_with("assumption ")
                || line.starts_with("assumption\t")
            {
                let rest = line["assumption".len()..].trim_start();
                let Some((id, fact)) = rest.split_once(':') else {
                    return Err(format!(
                        "line {lineno}: expected `assumption <id>: <fact>`"
                    ));
                };
                let id = id.trim();
                check_ident(id, &format!("line {lineno}: assumption id"))?;
                let f = parse_fact(fact.trim())
                    .map_err(|e| format!("line {lineno}: assumption `{id}`: {e}"))?;
                assumptions.push((id.to_string(), f));
                continue;
            }
            return Err(format!(
                "line {lineno}: unexpected header line `{}`; expected `proposition:`, `types:`, `assumption <id>:`, `certificate:` or `steps:`",
                short(line)
            ));
        }

        // Steps section.
        if line == "steps:" {
            return Err(format!("line {lineno}: duplicate `steps:` section"));
        }
        let Some((id, rest)) = line.split_once(':') else {
            return Err(format!(
                "line {lineno}: expected `<step-id>: <fact> by <rule> [premises]`"
            ));
        };
        let id = id.trim();
        check_ident(id, &format!("line {lineno}: step id"))?;
        let rest = rest.trim();
        let Some((fact_text, tail)) = rest.rsplit_once(" by ") else {
            return Err(format!(
                "line {lineno}: step `{id}`: expected `<fact> by <rule> [premises]`"
            ));
        };
        let fact = parse_fact(fact_text.trim())
            .map_err(|e| format!("line {lineno}: step `{id}` fact: {e}"))?;
        let mut words = tail.split_whitespace();
        let Some(rule) = words.next() else {
            return Err(format!("line {lineno}: step `{id}`: missing rule after `by`"));
        };
        let mut premises = Vec::new();
        for w in words {
            check_ident(w, &format!("line {lineno}: step `{id}` premise"))?;
            premises.push(w.to_string());
        }
        steps.push(RawStep {
            id: id.to_string(),
            fact,
            rule: rule.to_string(),
            premises,
            line: lineno,
        });
    }

    let Some(proposition) = proposition else {
        return Err("missing `proposition:` header".into());
    };
    if !saw_steps {
        return Err("missing `steps:` section".into());
    }
    Ok(ParsedProof {
        proposition,
        types: types.unwrap_or_default(),
        assumptions,
        certificate,
        steps,
    })
}

// ---------------------------------------------------------------------------
// Canonical serialization and SHA-256 binding
// ---------------------------------------------------------------------------

fn canon_expr(e: &Expr, out: &mut String) {
    match e {
        Expr::Int(v) => {
            let _ = write!(out, "(int {v})");
        }
        Expr::BigInt(d) => {
            let _ = write!(out, "(big {d})");
        }
        Expr::Var(n) => {
            let _ = write!(out, "(var {n})");
        }
        Expr::Neg(a) => {
            out.push_str("(neg ");
            canon_expr(a, out);
            out.push(')');
        }
        Expr::Add(a, b) => {
            out.push_str("(add ");
            canon_expr(a, out);
            out.push(' ');
            canon_expr(b, out);
            out.push(')');
        }
        Expr::Sub(a, b) => {
            out.push_str("(sub ");
            canon_expr(a, out);
            out.push(' ');
            canon_expr(b, out);
            out.push(')');
        }
        Expr::Mul(a, b) => {
            out.push_str("(mul ");
            canon_expr(a, out);
            out.push(' ');
            canon_expr(b, out);
            out.push(')');
        }
    }
}

fn canon_fact(f: &Fact) -> String {
    let mut out = String::new();
    out.push('(');
    out.push_str(match f.rel {
        Rel::Eq => "eq",
        Rel::Ne => "ne",
        Rel::Le => "le",
        Rel::Lt => "lt",
    });
    out.push(' ');
    canon_expr(&f.lhs, &mut out);
    out.push(' ');
    canon_expr(&f.rhs, &mut out);
    out.push(')');
    out
}

/// Canonical, length-unambiguous text covered by the certificate hash.
/// Whitespace and comments outside facts are not covered; every semantic token
/// of the proposition, types, assumptions, steps (id, fact, rule, premises) is.
fn canonical_binding(p: &ParsedProof) -> String {
    let mut s = String::new();
    s.push_str(FORMAT_VERSION);
    s.push('\n');
    s.push_str("proposition ");
    s.push_str(&canon_fact(&p.proposition));
    s.push('\n');
    for (name, ty) in &p.types {
        let _ = writeln!(s, "type {name} {ty}");
    }
    for (id, f) in &p.assumptions {
        let _ = writeln!(s, "assumption {id} {}", canon_fact(f));
    }
    for st in &p.steps {
        let _ = write!(s, "step {} {} by {}", st.id, canon_fact(&st.fact), st.rule);
        for pr in &st.premises {
            s.push(' ');
            s.push_str(pr);
        }
        s.push('\n');
    }
    s
}

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 (FIPS 180-4) returning 64 lowercase hex digits. Implemented here so
/// the checker needs no new dependency; verified against standard vectors.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        let _ = write!(out, "{word:08x}");
    }
    out
}

/// Compute the binding hash a `.proof` file must carry in its `certificate:`
/// field, ignoring any `certificate:` line already present. Used by
/// `sting proof --certify <file>` and by tests/fixture authors.
pub fn certify_source(source: &str) -> Result<String, String> {
    let parsed = parse_proof(source)?;
    Ok(sha256_hex(canonical_binding(&parsed).as_bytes()))
}

// ---------------------------------------------------------------------------
// Structural validation
// ---------------------------------------------------------------------------

const RULE_LIST: &str = "given, refl, eval, normalize, sym, add_mono, sub_mono, neg_mono, mul_mono, trans, weaken, ne_of_lt";

fn rule_arity(rule: &str) -> Option<usize> {
    Some(match rule {
        "given" => 1,
        "refl" => 0,
        "eval" => 0,
        "normalize" => 0,
        "sym" => 1,
        "add_mono" => 2,
        "sub_mono" => 2,
        "neg_mono" => 1,
        "mul_mono" => 2,
        "trans" => 2,
        "weaken" => 1,
        "ne_of_lt" => 1,
        _ => return None,
    })
}

/// Syntax-independent well-formedness: types, declared variables, unique ids,
/// known rules, premise arity and premise ordering. These failures are always
/// `InvalidCertificate` and are independent of the proposition's truth.
fn validate_structure(p: &ParsedProof) -> Result<(), String> {
    let mut declared: BTreeMap<&str, &str> = BTreeMap::new();
    for (name, ty) in &p.types {
        if declared.insert(name.as_str(), ty.as_str()).is_some() {
            return Err(format!("duplicate type declaration for `{name}`"));
        }
    }
    for (name, ty) in &p.types {
        if ty != "int" {
            return Err(format!(
                "type mismatch: `{name}` is declared `{ty}`, but the proof checker supports only exact mathematical integers `int`"
            ));
        }
    }
    let check_vars = |f: &Fact, what: &str| -> Result<(), String> {
        for v in fact_vars(f) {
            if !declared.contains_key(v.as_str()) {
                return Err(format!(
                    "undeclared variable `{v}` in {what}; declare it in `types:` as `{v}: int`"
                ));
            }
        }
        Ok(())
    };
    check_vars(&p.proposition, "the proposition")?;

    let mut ids: BTreeMap<&str, &'static str> = BTreeMap::new();
    for (id, f) in &p.assumptions {
        if ids.insert(id.as_str(), "assumption").is_some() {
            return Err(format!("duplicate id `{id}`; assumption and step ids share one namespace"));
        }
        check_vars(f, &format!("assumption `{id}`"))?;
    }
    for st in &p.steps {
        if ids.insert(st.id.as_str(), "step").is_some() {
            return Err(format!(
                "step `{}` (line {}): duplicate id; assumption and step ids share one namespace",
                st.id, st.line
            ));
        }
        check_vars(&st.fact, &format!("step `{}` (line {})", st.id, st.line))?;
    }

    let mut seen_steps: BTreeSet<&str> = BTreeSet::new();
    for st in &p.steps {
        let Some(expected) = rule_arity(&st.rule) else {
            return Err(format!(
                "step `{}` (line {}): unknown rule `{}`; supported rules: {RULE_LIST}",
                st.id, st.line, st.rule
            ));
        };
        if st.premises.len() != expected {
            return Err(format!(
                "step `{}` (line {}): rule `{}` expects {expected} premise(s), found {}",
                st.id,
                st.line,
                st.rule,
                st.premises.len()
            ));
        }
        for pr in &st.premises {
            let is_assumption = p.assumptions.iter().any(|(id, _)| id == pr);
            let is_earlier_step = seen_steps.contains(pr.as_str());
            if st.rule == "given" {
                if !is_assumption {
                    return Err(format!(
                        "step `{}` (line {}): `given` requires the id of a declared assumption, but `{pr}` is not one",
                        st.id, st.line
                    ));
                }
            } else if !is_assumption && !is_earlier_step {
                if p.steps.iter().any(|other| other.id == *pr) {
                    return Err(format!(
                        "step `{}` (line {}): premise `{pr}` is declared later; steps may refer only to declared assumptions and earlier steps",
                        st.id, st.line
                    ));
                }
                return Err(format!(
                    "step `{}` (line {}): undeclared premise or assumption id `{pr}`",
                    st.id, st.line
                ));
            }
        }
        seen_steps.insert(st.id.as_str());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Polynomials over exact integers (checked i128 arithmetic)
// ---------------------------------------------------------------------------

/// Sorted list of (variable, exponent) pairs.
type Monomial = Vec<(String, u32)>;
/// Canonical sparse polynomial: monomial -> nonzero coefficient.
type Poly = BTreeMap<Monomial, i128>;

fn poly_const(c: i128) -> Poly {
    let mut p = Poly::new();
    if c != 0 {
        p.insert(Vec::new(), c);
    }
    p
}

enum Fail {
    /// The certificate is malformed or a step is not justified.
    Invalid(String),
    /// Budget, timeout or exact-range overflow: the answer is Unknown.
    Unknown(String),
}

enum Search {
    Found(Counterexample),
    Exhausted(usize),
}

/// Ordered-ring combination for addition/transitivity:
/// `(a R1 b)` and `(c R2 d)` imply `(a + c) R (b + d)`.
fn order_add(a: Rel, b: Rel) -> Result<Rel, String> {
    use Rel::*;
    match (a, b) {
        (Ne, _) | (_, Ne) => {
            Err("order rules require `=`, `<=` or `<` premises, not `!=`".to_string())
        }
        (Eq, Eq) => Ok(Eq),
        (Lt, Eq) | (Eq, Lt) | (Lt, Lt) | (Lt, Le) | (Le, Lt) => Ok(Lt),
        _ => Ok(Le),
    }
}

/// Ordered-ring combination: `(a R1 b)` and `(c R2 d)` imply `(a - d) R (b - c)`.
fn order_sub(a: Rel, b: Rel) -> Result<Rel, String> {
    use Rel::*;
    match (a, b) {
        (Ne, _) | (_, Ne) => {
            Err("order rules require `=`, `<=` or `<` premises, not `!=`".to_string())
        }
        (Eq, Eq) => Ok(Eq),
        (Lt, _) | (_, Lt) => Ok(Lt),
        _ => Ok(Le),
    }
}

struct Replayer<'a> {
    limits: Limits,
    deadline: Instant,
    assumptions: BTreeMap<&'a str, &'a Fact>,
    derived: BTreeMap<&'a str, &'a Fact>,
}

impl<'a> Replayer<'a> {
    fn overflow() -> Fail {
        Fail::Unknown(
            "arithmetic overflow: an intermediate value exceeds the checker's exact i128 range"
                .to_string(),
        )
    }

    fn tick(&self) -> Result<(), Fail> {
        if Instant::now() >= self.deadline {
            Err(Fail::Unknown(format!(
                "timeout: proof checking exceeded its {} ms limit",
                self.limits.timeout.as_millis()
            )))
        } else {
            Ok(())
        }
    }

    // ----- polynomial normalization -------------------------------------

    fn check_terms(&self, p: &Poly) -> Result<(), Fail> {
        if p.len() > self.limits.max_poly_terms {
            Err(Fail::Unknown(format!(
                "polynomial term limit exceeded: an intermediate polynomial has more than {} terms",
                self.limits.max_poly_terms
            )))
        } else {
            Ok(())
        }
    }

    fn poly_neg(&self, a: &Poly) -> Result<Poly, Fail> {
        self.tick()?;
        let mut out = Poly::new();
        for (m, &c) in a {
            let n = c.checked_neg().ok_or_else(Self::overflow)?;
            if n != 0 {
                out.insert(m.clone(), n);
            }
        }
        self.check_terms(&out)?;
        Ok(out)
    }

    fn poly_add(&self, a: &Poly, b: &Poly) -> Result<Poly, Fail> {
        self.tick()?;
        let mut out = a.clone();
        self.check_terms(&out)?;
        for (m, &c) in b {
            let cur = out.get(m).copied().unwrap_or(0);
            let sum = cur.checked_add(c).ok_or_else(Self::overflow)?;
            if sum == 0 {
                out.remove(m);
            } else {
                out.insert(m.clone(), sum);
            }
            self.check_terms(&out)?;
        }
        Ok(out)
    }

    fn poly_mul(&self, a: &Poly, b: &Poly) -> Result<Poly, Fail> {
        self.tick()?;
        if a.is_empty() || b.is_empty() {
            return Ok(Poly::new());
        }
        let limit = self.limits.max_poly_terms;
        let mut out = Poly::new();
        let mut steps: u32 = 0;
        for (ma, &ca) in a {
            for (mb, &cb) in b {
                steps = steps.wrapping_add(1);
                if steps % 64 == 0 {
                    self.tick()?;
                }
                let coeff = ca.checked_mul(cb).ok_or_else(Self::overflow)?;
                if coeff == 0 {
                    continue;
                }
                let m = monomial_mul(ma, mb)?;
                let cur = out.get(&m).copied().unwrap_or(0);
                let sum = cur.checked_add(coeff).ok_or_else(Self::overflow)?;
                if sum == 0 {
                    out.remove(&m);
                } else {
                    out.insert(m, sum);
                }
                if out.len() > limit {
                    return Err(Fail::Unknown(format!(
                        "polynomial term limit exceeded: an intermediate polynomial has more than {limit} terms"
                    )));
                }
            }
        }
        Ok(out)
    }

    /// Normalize an expression to a canonical multivariate polynomial over Z.
    fn poly(&self, e: &Expr) -> Result<Poly, Fail> {
        self.tick()?;
        match e {
            Expr::Int(c) => Ok(poly_const(*c)),
            Expr::BigInt(d) => Err(Fail::Unknown(format!(
                "integer literal {d} is outside the checker's exact i128 range"
            ))),
            Expr::Var(n) => {
                let mut p = Poly::new();
                p.insert(vec![(n.clone(), 1)], 1);
                Ok(p)
            }
            Expr::Neg(a) => {
                let pa = self.poly(a)?;
                self.poly_neg(&pa)
            }
            Expr::Add(a, b) => {
                let pa = self.poly(a)?;
                let pb = self.poly(b)?;
                self.poly_add(&pa, &pb)
            }
            Expr::Sub(a, b) => {
                let pa = self.poly(a)?;
                let pb = self.poly(b)?;
                let nb = self.poly_neg(&pb)?;
                self.poly_add(&pa, &nb)
            }
            Expr::Mul(a, b) => {
                let pa = self.poly(a)?;
                let pb = self.poly(b)?;
                self.poly_mul(&pa, &pb)
            }
        }
    }

    // ----- concrete evaluation ------------------------------------------

    /// Strict evaluation used by the `eval` rule. Variables must be bound;
    /// overflow or an out-of-range literal yields Unknown.
    fn eval_strict(&self, e: &Expr, env: &[(&str, i128)]) -> Result<i128, Fail> {
        self.tick()?;
        match e {
            Expr::Int(c) => Ok(*c),
            Expr::BigInt(d) => Err(Fail::Unknown(format!(
                "integer literal {d} is outside the checker's exact i128 range"
            ))),
            Expr::Var(n) => env
                .iter()
                .find(|(k, _)| *k == n.as_str())
                .map(|(_, v)| *v)
                .ok_or_else(|| Fail::Invalid(format!("no value bound for variable `{n}`"))),
            Expr::Neg(a) => self
                .eval_strict(a, env)?
                .checked_neg()
                .ok_or_else(Self::overflow),
            Expr::Add(a, b) => {
                let x = self.eval_strict(a, env)?;
                let y = self.eval_strict(b, env)?;
                x.checked_add(y).ok_or_else(Self::overflow)
            }
            Expr::Sub(a, b) => {
                let x = self.eval_strict(a, env)?;
                let y = self.eval_strict(b, env)?;
                x.checked_sub(y).ok_or_else(Self::overflow)
            }
            Expr::Mul(a, b) => {
                let x = self.eval_strict(a, env)?;
                let y = self.eval_strict(b, env)?;
                x.checked_mul(y).ok_or_else(Self::overflow)
            }
        }
    }

    /// Partial evaluation for the counterexample search: `None` means the
    /// trial could not be evaluated exactly (overflow), so it is skipped and
    /// proves nothing.
    fn eval_opt(&self, e: &Expr, env: &[(&str, i128)]) -> Option<i128> {
        match e {
            Expr::Int(c) => Some(*c),
            Expr::BigInt(_) => None,
            Expr::Var(n) => env.iter().find(|(k, _)| *k == n.as_str()).map(|(_, v)| *v),
            Expr::Neg(a) => self.eval_opt(a, env)?.checked_neg(),
            Expr::Add(a, b) => {
                let x = self.eval_opt(a, env)?;
                let y = self.eval_opt(b, env)?;
                x.checked_add(y)
            }
            Expr::Sub(a, b) => {
                let x = self.eval_opt(a, env)?;
                let y = self.eval_opt(b, env)?;
                x.checked_sub(y)
            }
            Expr::Mul(a, b) => {
                let x = self.eval_opt(a, env)?;
                let y = self.eval_opt(b, env)?;
                x.checked_mul(y)
            }
        }
    }

    fn fact_opt(&self, f: &Fact, env: &[(&str, i128)]) -> Option<bool> {
        let l = self.eval_opt(&f.lhs, env)?;
        let r = self.eval_opt(&f.rhs, env)?;
        Some(match f.rel {
            Rel::Eq => l == r,
            Rel::Ne => l != r,
            Rel::Le => l <= r,
            Rel::Lt => l < r,
        })
    }

    fn is_counterexample(
        &self,
        goal: &Fact,
        assumptions: &[(String, Fact)],
        env: &[(&str, i128)],
    ) -> bool {
        for (_, f) in assumptions {
            if self.fact_opt(f, env) != Some(true) {
                return false;
            }
        }
        self.fact_opt(goal, env) == Some(false)
    }

    /// Bounded, deterministic counterexample search. Candidate values are
    /// tried in widening stages; the last variable in sorted order varies
    /// fastest. Trials that overflow i128 are skipped. The search never
    /// reports a witness unless every assumption evaluated to `true` and the
    /// proposition evaluated to `false` with checked arithmetic.
    fn find_counterexample(&self, p: &ParsedProof) -> Result<Search, Fail> {
        const STAGES: [&[i128]; 3] = [
            &[0, 1, -1, 2, -2, 3],
            &[0, 1, -1, 2, -2, 3, -3, 4, -4, 5, -5],
            &[
                0, 1, -1, 2, -2, 3, -3, 4, -4, 5, -5, 8, -8, 10, -10, 16, -16,
            ],
        ];
        let mut vars: BTreeSet<String> = fact_vars(&p.proposition);
        for (_, f) in &p.assumptions {
            vars.extend(fact_vars(f));
        }
        let vars: Vec<String> = vars.into_iter().collect();
        if fact_has_big(&p.proposition) || p.assumptions.iter().any(|(_, f)| fact_has_big(f)) {
            return Err(Fail::Unknown(
                "counterexample search cannot evaluate integer literals outside the checker's exact i128 range"
                    .to_string(),
            ));
        }
        let max_trials = self.limits.max_counterexample_trials;
        let k = vars.len();
        if k == 0 {
            if max_trials == 0 {
                return Ok(Search::Exhausted(0));
            }
            self.tick()?;
            if self.is_counterexample(&p.proposition, &p.assumptions, &[]) {
                return Ok(Search::Found(Counterexample {
                    assignment: Vec::new(),
                }));
            }
            return Ok(Search::Exhausted(1));
        }
        let mut trials = 0usize;
        let mut prev_len = 0usize;
        for stage in STAGES {
            let base_len = stage.len();
            let mut total: u128 = 1;
            for _ in 0..k {
                total = total.saturating_mul(base_len as u128);
            }
            let mut digits = vec![0usize; k];
            for _ in 0..total {
                let already_tried =
                    prev_len > 0 && digits.iter().all(|&d| d < prev_len);
                if !already_tried {
                    if trials >= max_trials {
                        return Ok(Search::Exhausted(trials));
                    }
                    self.tick()?;
                    trials += 1;
                    let env: Vec<(&str, i128)> = vars
                        .iter()
                        .zip(digits.iter())
                        .map(|(v, &d)| (v.as_str(), stage[d]))
                        .collect();
                    if self.is_counterexample(&p.proposition, &p.assumptions, &env) {
                        let assignment = env
                            .iter()
                            .map(|(name, value)| (name.to_string(), *value))
                            .collect();
                        return Ok(Search::Found(Counterexample { assignment }));
                    }
                }
                let mut pos = k;
                while pos > 0 {
                    pos -= 1;
                    digits[pos] += 1;
                    if digits[pos] < base_len {
                        break;
                    }
                    digits[pos] = 0;
                }
            }
            prev_len = base_len;
        }
        Ok(Search::Exhausted(trials))
    }

    // ----- rules ---------------------------------------------------------

    fn check_normalize(&self, conc: &Fact) -> Result<(), Fail> {
        match conc.rel {
            Rel::Eq => {
                let a = self.poly(&conc.lhs)?;
                let b = self.poly(&conc.rhs)?;
                self.tick()?;
                if a == b {
                    Ok(())
                } else {
                    Err(Fail::Invalid(format!(
                        "`normalize` rejected: the two sides have different polynomial normal forms, so `{conc}` is not a polynomial identity"
                    )))
                }
            }
            Rel::Ne => {
                let a = self.poly(&conc.lhs)?;
                let b = self.poly(&conc.rhs)?;
                if a == b {
                    return Err(Fail::Invalid(format!(
                        "`normalize` rejected: the two sides are the same polynomial, so `{conc}` is false"
                    )));
                }
                self.tick()?;
                // A universally true disequality between polynomial
                // expressions requires a nonzero *constant* difference.
                let mut diff = a.clone();
                for (m, &c) in &b {
                    let cur = diff.get(m).copied().unwrap_or(0);
                    let val = cur.checked_sub(c).ok_or_else(Self::overflow)?;
                    if val == 0 {
                        diff.remove(m);
                    } else {
                        diff.insert(m.clone(), val);
                    }
                }
                let constant_nonzero = diff.len() == 1
                    && diff.keys().next().map(|m| m.is_empty()).unwrap_or(false);
                if constant_nonzero {
                    Ok(())
                } else {
                    Err(Fail::Invalid(format!(
                        "`normalize` rejected: `{conc}` is not valid for all integers; a disequality needs the two sides to differ by a nonzero constant polynomial"
                    )))
                }
            }
            Rel::Le | Rel::Lt => Err(Fail::Invalid(format!(
                "`normalize` supports only `=` and `!=` facts, not `{conc}`; use the inequality rules (`refl`, `eval`, `weaken`, `add_mono`, `sub_mono`, `neg_mono`, `mul_mono`, `trans`, `ne_of_lt`) for order facts"
            ))),
        }
    }

    fn check_rule(&self, step: &RawStep, premises: &[&Fact]) -> Result<(), Fail> {
        self.tick()?;
        let conc = &step.fact;
        let expect = |expected: Fact| -> Result<(), Fail> {
            if *conc == expected {
                Ok(())
            } else {
                Err(Fail::Invalid(format!(
                    "`{}` derives `{expected}`, which does not match the stated fact `{conc}`",
                    step.rule
                )))
            }
        };
        match step.rule.as_str() {
            "given" => {
                let id = &step.premises[0];
                let Some(ass) = self.assumptions.get(id.as_str()) else {
                    return Err(Fail::Invalid(format!(
                        "`given` requires a declared assumption id, but `{id}` is not an assumption"
                    )));
                };
                if **ass != *conc {
                    return Err(Fail::Invalid(format!(
                        "`given {id}` concludes `{ass}`, which does not match the stated fact `{conc}`"
                    )));
                }
                Ok(())
            }
            "refl" => {
                if conc.lhs != conc.rhs {
                    return Err(Fail::Invalid(format!(
                        "`refl` requires identical left and right expressions, but the step states `{conc}`"
                    )));
                }
                match conc.rel {
                    Rel::Eq | Rel::Le => Ok(()),
                    other => Err(Fail::Invalid(format!(
                        "`refl` supports only `=` and `<=`, not `{other}`"
                    ))),
                }
            }
            "eval" => {
                if has_var(&conc.lhs) || has_var(&conc.rhs) {
                    return Err(Fail::Invalid(format!(
                        "`eval` requires a ground fact without variables, but the step states `{conc}`"
                    )));
                }
                let l = self.eval_strict(&conc.lhs, &[])?;
                let r = self.eval_strict(&conc.rhs, &[])?;
                let holds = match conc.rel {
                    Rel::Eq => l == r,
                    Rel::Ne => l != r,
                    Rel::Le => l <= r,
                    Rel::Lt => l < r,
                };
                if holds {
                    Ok(())
                } else {
                    Err(Fail::Invalid(format!(
                        "`eval` rejected: {l} {} {r} is false",
                        conc.rel
                    )))
                }
            }
            "normalize" => self.check_normalize(conc),
            "sym" => {
                let p = premises[0];
                if p.rel != Rel::Eq {
                    return Err(Fail::Invalid(format!(
                        "`sym` requires an equality premise, but the premise is `{p}`"
                    )));
                }
                expect(Fact {
                    lhs: p.rhs.clone(),
                    rel: Rel::Eq,
                    rhs: p.lhs.clone(),
                })
            }
            "add_mono" => {
                let (p1, p2) = (premises[0], premises[1]);
                let rel = order_add(p1.rel, p2.rel).map_err(Fail::Invalid)?;
                expect(Fact {
                    lhs: Expr::Add(Box::new(p1.lhs.clone()), Box::new(p2.lhs.clone())),
                    rel,
                    rhs: Expr::Add(Box::new(p1.rhs.clone()), Box::new(p2.rhs.clone())),
                })
            }
            "sub_mono" => {
                let (p1, p2) = (premises[0], premises[1]);
                let rel = order_sub(p1.rel, p2.rel).map_err(Fail::Invalid)?;
                expect(Fact {
                    lhs: Expr::Sub(Box::new(p1.lhs.clone()), Box::new(p2.rhs.clone())),
                    rel,
                    rhs: Expr::Sub(Box::new(p1.rhs.clone()), Box::new(p2.lhs.clone())),
                })
            }
            "neg_mono" => {
                let p = premises[0];
                if p.rel == Rel::Ne {
                    return Err(Fail::Invalid(format!(
                        "`neg_mono` requires a `=`, `<=` or `<` premise, not `{p}`"
                    )));
                }
                expect(Fact {
                    lhs: Expr::Neg(Box::new(p.rhs.clone())),
                    rel: p.rel,
                    rhs: Expr::Neg(Box::new(p.lhs.clone())),
                })
            }
            "mul_mono" => {
                let (scale, ord) = (premises[0], premises[1]);
                let c = match (scale.rel, &scale.lhs) {
                    (Rel::Le, Expr::Int(0)) | (Rel::Lt, Expr::Int(0)) => scale.rhs.clone(),
                    _ => {
                        return Err(Fail::Invalid(format!(
                            "`mul_mono` expects its first premise to be `0 <= c` or `0 < c`, but it is `{scale}`"
                        )))
                    }
                };
                if ord.rel == Rel::Ne {
                    return Err(Fail::Invalid(format!(
                        "`mul_mono` requires a `=`, `<=` or `<` second premise, not `{ord}`"
                    )));
                }
                expect(Fact {
                    lhs: Expr::Mul(Box::new(ord.lhs.clone()), Box::new(c.clone())),
                    rel: ord.rel,
                    rhs: Expr::Mul(Box::new(ord.rhs.clone()), Box::new(c)),
                })
            }
            "trans" => {
                let (p1, p2) = (premises[0], premises[1]);
                if p1.rhs != p2.lhs {
                    return Err(Fail::Invalid(format!(
                        "`trans` requires the middle expressions to be syntactically identical, but `{p1}` and `{p2}` do not chain"
                    )));
                }
                let rel = order_add(p1.rel, p2.rel).map_err(Fail::Invalid)?;
                expect(Fact {
                    lhs: p1.lhs.clone(),
                    rel,
                    rhs: p2.rhs.clone(),
                })
            }
            "weaken" => {
                let p = premises[0];
                if !matches!(p.rel, Rel::Eq | Rel::Lt) {
                    return Err(Fail::Invalid(format!(
                        "`weaken` requires a `<` or `=` premise, but the premise is `{p}`"
                    )));
                }
                expect(Fact {
                    lhs: p.lhs.clone(),
                    rel: Rel::Le,
                    rhs: p.rhs.clone(),
                })
            }
            "ne_of_lt" => {
                let p = premises[0];
                if p.rel != Rel::Lt {
                    return Err(Fail::Invalid(format!(
                        "`ne_of_lt` requires a `<` premise, but the premise is `{p}`"
                    )));
                }
                let forward = conc.lhs == p.lhs && conc.rhs == p.rhs;
                let reversed = conc.lhs == p.rhs && conc.rhs == p.lhs;
                if conc.rel == Rel::Ne && (forward || reversed) {
                    Ok(())
                } else {
                    Err(Fail::Invalid(format!(
                        "`ne_of_lt` derives `{} != {}` (or the reversed order), not `{conc}`",
                        p.lhs, p.rhs
                    )))
                }
            }
            other => Err(Fail::Invalid(format!("unknown rule `{other}`"))),
        }
    }
}

fn monomial_mul(a: &[(String, u32)], b: &[(String, u32)]) -> Result<Monomial, Fail> {
    let mut out: Monomial = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        match a[i].0.cmp(&b[j].0) {
            std::cmp::Ordering::Less => {
                out.push(a[i].clone());
                i += 1;
            }
            std::cmp::Ordering::Greater => {
                out.push(b[j].clone());
                j += 1;
            }
            std::cmp::Ordering::Equal => {
                let e = a[i].1.checked_add(b[j].1).ok_or_else(|| {
                    Fail::Unknown(
                        "arithmetic overflow: monomial degree exceeds the u32 range".to_string(),
                    )
                })?;
                out.push((a[i].0.clone(), e));
                i += 1;
                j += 1;
            }
        }
    }
    out.extend_from_slice(&a[i..]);
    out.extend_from_slice(&b[j..]);
    Ok(out)
}

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

struct Context {
    proposition: Option<String>,
    assumptions: Vec<String>,
    certificate: Option<String>,
}

impl Context {
    fn result(
        &self,
        outcome: Outcome,
        reason: impl Into<String>,
        counterexample: Option<Counterexample>,
        steps_checked: usize,
    ) -> CheckResult {
        CheckResult {
            outcome,
            reason: reason.into(),
            proposition: self.proposition.clone(),
            assumptions: self.assumptions.clone(),
            certificate: self.certificate.clone(),
            counterexample,
            steps_checked,
            trusted: TRUSTED_COMPONENTS,
        }
    }
}

fn first_over_node_limit(p: &ParsedProof, limit: usize) -> Option<(String, usize)> {
    let check = |f: &Fact, what: String| -> Option<(String, usize)> {
        let n = fact_nodes(f);
        if n > limit {
            Some((what, n))
        } else {
            None
        }
    };
    if let Some(x) = check(&p.proposition, "the proposition".to_string()) {
        return Some(x);
    }
    for (id, f) in &p.assumptions {
        if let Some(x) = check(f, format!("assumption `{id}`")) {
            return Some(x);
        }
    }
    for st in &p.steps {
        if let Some(x) = check(&st.fact, format!("step `{}`", st.id)) {
            return Some(x);
        }
    }
    None
}

/// Check a `.proof` certificate against the given limits.
///
/// The outcome is one of `Proved`, `Disproved`, `Unknown` or
/// `InvalidCertificate`; see the module documentation for exact semantics.
pub fn check_proof_source(source: &str, limits: Limits) -> CheckResult {
    let start = Instant::now();
    let parsed = match parse_proof(source) {
        Ok(p) => p,
        Err(msg) => {
            return CheckResult {
                outcome: Outcome::InvalidCertificate,
                reason: format!("malformed certificate: {msg}"),
                proposition: None,
                assumptions: Vec::new(),
                certificate: None,
                counterexample: None,
                steps_checked: 0,
                trusted: TRUSTED_COMPONENTS,
            };
        }
    };

    let computed_hash = sha256_hex(canonical_binding(&parsed).as_bytes());
    let ctx = Context {
        proposition: Some(parsed.proposition.to_string()),
        assumptions: parsed
            .assumptions
            .iter()
            .map(|(id, f)| format!("{id}: {f}"))
            .collect(),
        certificate: Some(computed_hash.clone()),
    };

    // 1. Certificate binding (tamper evidence).
    let cert_text = parsed.certificate.as_deref().unwrap_or("").trim();
    let cert_lower = cert_text.to_ascii_lowercase();
    if cert_text.is_empty() {
        return ctx.result(
            Outcome::InvalidCertificate,
            "missing `certificate:` value; run `sting proof --certify <file>` to compute the binding hash",
            None,
            0,
        );
    }
    if cert_lower.len() != 64 || !cert_lower.bytes().all(|b| b.is_ascii_hexdigit()) {
        return ctx.result(
            Outcome::InvalidCertificate,
            "malformed `certificate:` value; expected 64 hexadecimal digits",
            None,
            0,
        );
    }
    if cert_lower != computed_hash {
        return ctx.result(
            Outcome::InvalidCertificate,
            format!(
                "certificate mismatch: the `certificate:` field does not match the proposition, types, assumptions and steps (binding hash is {computed_hash}); the file was edited or the certificate was not recomputed"
            ),
            None,
            0,
        );
    }

    // 2. Types, scopes, rule names, premise structure.
    if let Err(msg) = validate_structure(&parsed) {
        return ctx.result(Outcome::InvalidCertificate, msg, None, 0);
    }

    // 3. Budget checks that do not depend on replay.
    if parsed.steps.len() > limits.max_steps {
        return ctx.result(
            Outcome::Unknown,
            format!(
                "step budget exceeded: the certificate has {} steps and the budget is {}",
                parsed.steps.len(),
                limits.max_steps
            ),
            None,
            0,
        );
    }
    if let Some((what, n)) = first_over_node_limit(&parsed, limits.max_expr_nodes) {
        return ctx.result(
            Outcome::Unknown,
            format!(
                "expression node limit exceeded: {what} has {n} nodes and the limit is {}",
                limits.max_expr_nodes
            ),
            None,
            0,
        );
    }

    let deadline = start
        .checked_add(limits.timeout)
        .unwrap_or_else(|| start + Duration::from_secs(86_400));
    let mut rep = Replayer {
        limits,
        deadline,
        assumptions: parsed
            .assumptions
            .iter()
            .map(|(id, f)| (id.as_str(), f))
            .collect(),
        derived: BTreeMap::new(),
    };

    // 4. Replay.
    let mut steps_checked = 0usize;
    for st in &parsed.steps {
        if let Err(Fail::Unknown(msg)) = rep.tick() {
            return ctx.result(
                Outcome::Unknown,
                format!("step `{}` (line {}): {msg}", st.id, st.line),
                None,
                steps_checked,
            );
        }
        let mut premises: Vec<&Fact> = Vec::with_capacity(st.premises.len());
        for pr in &st.premises {
            let f = rep
                .derived
                .get(pr.as_str())
                .or_else(|| rep.assumptions.get(pr.as_str()))
                .copied();
            match f {
                Some(f) => premises.push(f),
                None => {
                    return ctx.result(
                        Outcome::InvalidCertificate,
                        format!(
                            "step `{}` (line {}): undeclared premise or assumption id `{pr}`",
                            st.id, st.line
                        ),
                        None,
                        steps_checked,
                    )
                }
            }
        }
        match rep.check_rule(st, &premises) {
            Ok(()) => {
                rep.derived.insert(st.id.as_str(), &st.fact);
                steps_checked += 1;
            }
            Err(Fail::Invalid(msg)) => {
                return ctx.result(
                    Outcome::InvalidCertificate,
                    format!("step `{}` (line {}): {msg}", st.id, st.line),
                    None,
                    steps_checked,
                )
            }
            Err(Fail::Unknown(msg)) => {
                return ctx.result(
                    Outcome::Unknown,
                    format!("step `{}` (line {}): {msg}", st.id, st.line),
                    None,
                    steps_checked,
                )
            }
        }
    }

    // 5. Goal check: the final step must state the proposition.
    let goal_derived = parsed
        .steps
        .last()
        .map(|s| s.fact == parsed.proposition)
        .unwrap_or(false);
    if goal_derived {
        return ctx.result(
            Outcome::Proved,
            format!(
                "certificate replayed: all {steps_checked} step(s) checked and the final step states the proposition"
            ),
            None,
            steps_checked,
        );
    }

    // 6. The certificate is valid but does not establish the proposition.
    //    Only a checked counterexample (assumptions true, proposition false)
    //    can turn this into Disproved; otherwise the obligation is Unknown.
    if let Err(Fail::Unknown(msg)) = rep.tick() {
        return ctx.result(
            Outcome::Unknown,
            format!("goal not derived by the certificate; {msg}"),
            None,
            steps_checked,
        );
    }
    match rep.find_counterexample(&parsed) {
        Ok(Search::Found(cx)) => {
            let reason = format!(
                "goal not derived by the certificate; checked counterexample {cx} satisfies every assumption and falsifies the proposition"
            );
            ctx.result(Outcome::Disproved, reason, Some(cx), steps_checked)
        }
        Ok(Search::Exhausted(trials)) => ctx.result(
            Outcome::Unknown,
            format!(
                "goal not derived by the certificate, and no counterexample was found within the bounded search ({trials} trial(s), limit {}); the obligation is unresolved",
                limits.max_counterexample_trials
            ),
            None,
            steps_checked,
        ),
        Err(Fail::Unknown(msg)) => ctx.result(
            Outcome::Unknown,
            format!("goal not derived by the certificate; counterexample search stopped: {msg}"),
            None,
            steps_checked,
        ),
        Err(Fail::Invalid(msg)) => ctx.result(
            Outcome::Unknown,
            format!("goal not derived by the certificate; counterexample search unavailable: {msg}"),
            None,
            steps_checked,
        ),
    }
}

// ---------------------------------------------------------------------------
// CLI entry point (called by main.rs for `sting proof ...`)
// ---------------------------------------------------------------------------

pub fn proof_usage() -> String {
    "sting proof — check a replayable exact-integer proof certificate\n\n\
     Usage:\n\
       sting proof <file.proof> [--budget N] [--timeout-ms N]\n\
       sting proof --certify <file.proof>\n\
       sting proof --help\n\
     \n\
     Outcomes (stdout line `status: ...`):\n\
       proved               certificate bound, every step valid, final step is the proposition\n\
       disproved            valid certificate that does not derive a false proposition; counterexample shown\n\
       unknown              timeout, budget/limit/range exceeded, or unresolved obligation\n\
       invalid-certificate  malformed, tampered, ill-typed, or invalid step; never proved/disproved\n\
     \n\
     Options:\n\
       --budget N        maximum number of replay steps (default 256)\n\
       --timeout-ms N    wall-clock limit in milliseconds for the whole check (default 2000)\n\
       --certify         print the SHA-256 binding hash for the file's content and exit 0\n\
     \n\
     Exit codes: 0 proved, 1 usage or I/O error, 2 invalid-certificate, 3 disproved, 4 unknown.\n"
        .to_string()
}

/// CLI entry point for `sting proof`. `args` are the arguments *after* the
/// `proof` subcommand. Prints a report to stdout and returns the process exit
/// code (0 only for `Proved`; 1 for usage/IO errors; 2/3/4 for
/// InvalidCertificate/Disproved/Unknown).
pub fn run_cli(args: &[String]) -> i32 {
    let mut file: Option<String> = None;
    let mut certify = false;
    let mut limits = Limits::default();
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "-h" | "--help" => {
                print!("{}", proof_usage());
                return 0;
            }
            "--certify" => certify = true,
            "--budget" | "--timeout-ms" => {
                let is_budget = arg == "--budget";
                i += 1;
                let Some(val) = args.get(i) else {
                    eprintln!(
                        "error: `{arg}` requires a {}",
                        if is_budget { "step count" } else { "millisecond limit" }
                    );
                    return 1;
                };
                if let Err(code) = apply_cli_limit(&mut limits, arg, val) {
                    return code;
                }
            }
            other if other.starts_with("--budget=") => {
                let val = other.trim_start_matches("--budget=");
                if let Err(code) = apply_cli_limit(&mut limits, "--budget", val) {
                    return code;
                }
            }
            other if other.starts_with("--timeout-ms=") => {
                let val = other.trim_start_matches("--timeout-ms=");
                if let Err(code) = apply_cli_limit(&mut limits, "--timeout-ms", val) {
                    return code;
                }
            }
            other if other.starts_with('-') => {
                eprintln!("error: unknown flag `{other}`");
                eprint!("{}", proof_usage());
                return 1;
            }
            other => {
                if file.is_some() {
                    eprintln!("error: unexpected extra argument `{other}`");
                    return 1;
                }
                file = Some(other.to_string());
            }
        }
        i += 1;
    }
    let Some(path) = file else {
        eprint!("{}", proof_usage());
        return 1;
    };
    let source = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read `{path}`: {e}");
            return 1;
        }
    };
    if certify {
        match certify_source(&source) {
            Ok(hash) => {
                println!("{hash}");
                return 0;
            }
            Err(msg) => {
                eprintln!("error: {msg}");
                return 1;
            }
        }
    }
    let result = check_proof_source(&source, limits);
    print!("{}", result.render_report());
    result.outcome.exit_code()
}

fn apply_cli_limit(limits: &mut Limits, flag: &str, val: &str) -> Result<(), i32> {
    match flag {
        "--budget" => match val.parse::<usize>() {
            Ok(n) => {
                limits.max_steps = n;
                Ok(())
            }
            Err(_) => {
                eprintln!("error: invalid `--budget` value `{val}`; expected a non-negative integer");
                Err(1)
            }
        },
        "--timeout-ms" => match val.parse::<u64>() {
            Ok(n) => {
                limits.timeout = Duration::from_millis(n);
                Ok(())
            }
            Err(_) => {
                eprintln!(
                    "error: invalid `--timeout-ms` value `{val}`; expected a non-negative integer"
                );
                Err(1)
            }
        },
        _ => Err(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_standard_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn parser_precedence_and_unary_minus() {
        let f = parse_fact("x + 2 * -y <= -(3 - z)").unwrap();
        assert_eq!(f.rel, Rel::Le);
        assert_eq!(
            f.lhs,
            Expr::Add(
                Box::new(Expr::Var("x".into())),
                Box::new(Expr::Mul(
                    Box::new(Expr::Int(2)),
                    Box::new(Expr::Neg(Box::new(Expr::Var("y".into()))))
                ))
            )
        );
        // `a >= b` is stored as `b <= a`.
        let g = parse_fact("x + 1 >= y").unwrap();
        assert_eq!(g.rel, Rel::Le);
        assert_eq!(g.lhs, Expr::Var("y".into()));
        assert_eq!(
            g.rhs,
            Expr::Add(Box::new(Expr::Var("x".into())), Box::new(Expr::Int(1)))
        );
        assert!(parse_fact("x / 2 = 1").is_err());
        assert!(parse_fact("x + = 1").is_err());
    }

    #[test]
    fn parser_rejects_deep_nesting_without_overflow() {
        let deep = format!("{}x{} = x", "(".repeat(100_000), ")".repeat(100_000));
        assert!(parse_fact(&deep).is_err());
        let deep_neg = format!("{}x = x", "-".repeat(100_000));
        assert!(parse_fact(&deep_neg).is_err());
        // Long left-associative chains are caught by the iterative depth check.
        let long_chain = format!("{}x = x", "x + ".repeat(10_000));
        let err = parse_fact(&long_chain).unwrap_err();
        assert!(err.contains("depth"), "{err}");
        // A balanced chain of the same length is accepted.
        let mut balanced = "x".to_string();
        for _ in 0..12 {
            balanced = format!("({balanced} + {balanced})");
        }
        assert!(parse_fact(&format!("{balanced} = x")).is_ok());
    }

    #[test]
    fn huge_literal_is_kept_as_bigint() {
        let f = parse_fact("170141183460469231731687303715884105728 + x = x").unwrap();
        assert_eq!(
            f.lhs,
            Expr::Add(
                Box::new(Expr::BigInt(
                    "170141183460469231731687303715884105728".into()
                )),
                Box::new(Expr::Var("x".into()))
            )
        );
        let g = parse_fact("000170141183460469231731687303715884105728 = 0").unwrap();
        assert!(matches!(g.lhs, Expr::BigInt(_)));
    }

    #[test]
    fn sha256_binding_changes_with_any_semantic_token() {
        let base = "proposition: x + 0 = x\ntypes: x: int\ncertificate: -\nsteps:\n  s1: x + 0 = x by normalize\n";
        let h = certify_source(base).unwrap();
        assert_eq!(h.len(), 64);
        for (from, to) in [
            ("proposition: x + 0 = x", "proposition: x + 1 = x"),
            ("proposition: x + 0 = x", "proposition: x + 0 = y"),
            ("types: x: int", "types: x: i32"),
            ("types: x: int", "types: x: int, y: int"),
            ("by normalize", "by refl"),
            ("s1: x + 0 = x by", "s1: x = x by"),
        ] {
            let tampered = base.replace(from, to);
            assert_ne!(h, certify_source(&tampered).unwrap(), "edit {from:?}");
        }
        // Whitespace around tokens does not change the binding.
        let spaced = "proposition:   x+0   =   x\ntypes: x:int\nsteps:\n  s1: x+0=x by normalize\n";
        assert_eq!(h, certify_source(spaced).unwrap());
    }
}
