//! M75/M76: Opt-in Proof-Carrying Check Elimination (`--experimental-pco`).
//!
//! Soundness invariant:
//!   NEVER erase a runtime trap unless a replayable `sting-proof/1` certificate
//!   proving the trap condition is unreachable has been emitted, hash-bound with
//!   `proof::certify_source`, and returned `Outcome::Proved` by
//!   `proof::check_proof_source`.
//!
//! V2 adds (all sound, all gated by `proof.rs`):
//!   - Recursive assignment counting for loop monotonicity (fixes V1 nested-if gap).
//!   - Skips generic `mono_fns` so shared AST spans cannot alias across instantiations.
//!   - Fixed-point whole-module caller-interval join for private leaf/helper functions
//!     (widens to `TOP` if a function is `pub`, `main`, address-taken, or has any
//!     unknown call argument).
//!   - Handles M64 peephole `a - (a / b) * b` (`rem` safety proved from `b`).
//!   - Tracks `rem(a, b)` / `div(a, b)` non-negativity when `a >= 0, b >= 1`.
//!
//! Default compilation keeps `--experimental-pco` OFF (zero behavior change).

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use crate::ast::{BinOp, Expr, ExprKind, Function, Item, Program, Stmt, Ty};
use crate::proof::{self, Limits, Outcome};
use crate::span::Span;

const I32_MIN: i128 = i32::MIN as i128;
const I32_MAX: i128 = i32::MAX as i128;

/// Verified check-elimination site set keyed by exact AST `(span.start, span.end)`.
#[derive(Debug, Default, Clone)]
pub struct PcoReport {
    pub verified_arith: HashSet<(u32, u32)>,
    /// A proof limited to ordinary callers is useful in the report, but
    /// cannot authorize elimination in a body shared with deferred callers.
    pub conditional_arith: HashSet<(u32, u32)>,
    pub verified_index: HashSet<(u32, u32)>,
    pub certs_checked: usize,
    pub certs_proved: usize,
    pub certs_rejected: usize,
    pub replay_us: u128,
}

impl PcoReport {
    pub fn is_arith_proved(&self, span: Span) -> bool {
        self.verified_arith.contains(&(span.start, span.end))
            && !self.conditional_arith.contains(&(span.start, span.end))
    }

    pub fn is_index_proved(&self, span: Span) -> bool {
        self.verified_index.contains(&(span.start, span.end))
    }
}

/// Conservative exact-integer interval `(lo, hi)` (inclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Interval {
    lo: Option<i128>,
    hi: Option<i128>,
}

impl Interval {
    const TOP: Interval = Interval { lo: None, hi: None };

    fn exact(v: i128) -> Self {
        Interval { lo: Some(v), hi: Some(v) }
    }

    fn bounds(lo: i128, hi: i128) -> Self {
        if lo <= hi {
            Interval { lo: Some(lo), hi: Some(hi) }
        } else {
            Interval::TOP
        }
    }

    fn join(self, other: Self) -> Self {
        Interval {
            lo: match (self.lo, other.lo) {
                (Some(a), Some(b)) => Some(a.min(b)),
                _ => None,
            },
            hi: match (self.hi, other.hi) {
                (Some(a), Some(b)) => Some(a.max(b)),
                _ => None,
            },
        }
    }

    fn add(self, rhs: Self) -> Self {
        Interval {
            lo: self.lo.zip(rhs.lo).and_then(|(a, b)| a.checked_add(b)),
            hi: self.hi.zip(rhs.hi).and_then(|(a, b)| a.checked_add(b)),
        }
    }

    fn sub(self, rhs: Self) -> Self {
        Interval {
            lo: self.lo.zip(rhs.hi).and_then(|(a, b)| a.checked_sub(b)),
            hi: self.hi.zip(rhs.lo).and_then(|(a, b)| a.checked_sub(b)),
        }
    }

    fn mul(self, rhs: Self) -> Self {
        match (self.lo, self.hi, rhs.lo, rhs.hi) {
            (Some(a0), Some(a1), Some(b0), Some(b1)) => {
                let p1 = a0.checked_mul(b0);
                let p2 = a0.checked_mul(b1);
                let p3 = a1.checked_mul(b0);
                let p4 = a1.checked_mul(b1);
                match (p1, p2, p3, p4) {
                    (Some(x1), Some(x2), Some(x3), Some(x4)) => Interval {
                        lo: Some(x1.min(x2).min(x3).min(x4)),
                        hi: Some(x1.max(x2).max(x3).max(x4)),
                    },
                    _ => Interval::TOP,
                }
            }
            _ => Interval::TOP,
        }
    }

    fn div_nonneg(self, rhs: Self) -> Self {
        match (self.lo, self.hi, rhs.lo, rhs.hi) {
            (Some(llo), lhi, Some(rlo), rhi) if llo >= 0 && rlo >= 1 => {
                let hi = match (lhi, rhi) {
                    (Some(lh), _) => Some(lh / rlo),
                    _ => None,
                };
                Interval { lo: Some(0), hi }
            }
            _ => Interval::TOP,
        }
    }

    fn rem_nonneg(self, rhs: Self) -> Self {
        match (self.lo, rhs.lo, rhs.hi) {
            (Some(llo), Some(rlo), rhi) if llo >= 0 && rlo >= 1 => {
                let hi = rhi.and_then(|rh| rh.checked_sub(1));
                Interval { lo: Some(0), hi }
            }
            _ => Interval::TOP,
        }
    }
}

/// Certify and replay a `sting-proof/1` certificate with the trusted kernel.
/// Returns `true` ONLY when `proof::check_proof_source` returns `Outcome::Proved`.
pub fn certify_and_verify(draft: &str, limits: Limits, report: &mut PcoReport) -> bool {
    report.certs_checked += 1;
    let hash = match proof::certify_source(draft) {
        Ok(h) => h,
        Err(_) => {
            report.certs_rejected += 1;
            return false;
        }
    };
    let cert = draft.replace("certificate: PLACEHOLDER", &format!("certificate: {hash}"));
    let t0 = Instant::now();
    let res = proof::check_proof_source(&cert, limits);
    report.replay_us += t0.elapsed().as_micros();
    if res.outcome == Outcome::Proved {
        report.certs_proved += 1;
        true
    } else {
        report.certs_rejected += 1;
        false
    }
}

fn prove_bounds_add_sub(
    is_sub: bool,
    a: Interval,
    b: Interval,
    limits: Limits,
    report: &mut PcoReport,
) -> bool {
    let (Some(a_lo), Some(a_hi), Some(b_lo), Some(b_hi)) = (a.lo, a.hi, b.lo, b.hi) else {
        return false;
    };
    let (lo_val, hi_val) = if is_sub {
        match (a_lo.checked_sub(b_hi), a_hi.checked_sub(b_lo)) {
            (Some(l), Some(h)) => (l, h),
            _ => return false,
        }
    } else {
        match (a_lo.checked_add(b_lo), a_hi.checked_add(b_hi)) {
            (Some(l), Some(h)) => (l, h),
            _ => return false,
        }
    };
    if lo_val < I32_MIN || hi_val > I32_MAX {
        return false;
    }
    let op = if is_sub { "-" } else { "+" };
    let rule = if is_sub { "sub_mono" } else { "add_mono" };
    let lo_draft = if is_sub {
        format!(
            "proposition: {I32_MIN} <= a - b\n\
types: a: int, b: int\n\
assumption h_a: {a_lo} <= a\n\
assumption h_b: b <= {b_hi}\n\
certificate: PLACEHOLDER\n\
steps:\n\
  s1: {a_lo} - {b_hi} <= a - b by {rule} h_a h_b\n\
  s2: {I32_MIN} <= {a_lo} - {b_hi} by eval\n\
  s3: {I32_MIN} <= a - b by trans s2 s1\n"
        )
    } else {
        format!(
            "proposition: {I32_MIN} <= a + b\n\
types: a: int, b: int\n\
assumption h_a: {a_lo} <= a\n\
assumption h_b: {b_lo} <= b\n\
certificate: PLACEHOLDER\n\
steps:\n\
  s1: {a_lo} + {b_lo} <= a + b by {rule} h_a h_b\n\
  s2: {I32_MIN} <= {a_lo} + {b_lo} by eval\n\
  s3: {I32_MIN} <= a + b by trans s2 s1\n"
        )
    };
    let hi_draft = if is_sub {
        format!(
            "proposition: a {op} b <= {I32_MAX}\n\
types: a: int, b: int\n\
assumption h_a: a <= {a_hi}\n\
assumption h_b: {b_lo} <= b\n\
certificate: PLACEHOLDER\n\
steps:\n\
  s1: a - b <= {a_hi} - {b_lo} by {rule} h_a h_b\n\
  s2: {a_hi} - {b_lo} <= {I32_MAX} by eval\n\
  s3: a - b <= {I32_MAX} by trans s1 s2\n"
        )
    } else {
        format!(
            "proposition: a {op} b <= {I32_MAX}\n\
types: a: int, b: int\n\
assumption h_a: a <= {a_hi}\n\
assumption h_b: b <= {b_hi}\n\
certificate: PLACEHOLDER\n\
steps:\n\
  s1: a + b <= {a_hi} + {b_hi} by {rule} h_a h_b\n\
  s2: {a_hi} + {b_hi} <= {I32_MAX} by eval\n\
  s3: a + b <= {I32_MAX} by trans s1 s2\n"
        )
    };
    certify_and_verify(&lo_draft, limits, report)
        && certify_and_verify(&hi_draft, limits, report)
}

fn prove_bounds_mul(a: Interval, b: Interval, limits: Limits, report: &mut PcoReport) -> bool {
    let (Some(a_lo), Some(a_hi), Some(b_lo), Some(b_hi)) = (a.lo, a.hi, b.lo, b.hi) else {
        return false;
    };
    if a_lo < 0 || b_lo < 0 {
        return false;
    }
    let Some(hi_prod) = a_hi.checked_mul(b_hi) else {
        return false;
    };
    if hi_prod > I32_MAX {
        return false;
    }
    let hi_draft = format!(
        "proposition: a * b <= {I32_MAX}\n\
types: a: int, b: int\n\
assumption h_a_lo: 0 <= a\n\
assumption h_a_hi: a <= {a_hi}\n\
assumption h_b_lo: 0 <= b\n\
assumption h_b_hi: b <= {b_hi}\n\
certificate: PLACEHOLDER\n\
steps:\n\
  s_ahi_nn: 0 <= {a_hi} by eval\n\
  s1: a * b <= {a_hi} * b by mul_mono h_b_lo h_a_hi\n\
  s2: b * {a_hi} <= {b_hi} * {a_hi} by mul_mono s_ahi_nn h_b_hi\n\
  s3: {a_hi} * b = b * {a_hi} by normalize\n\
  s4: a * b <= b * {a_hi} by trans s1 s3\n\
  s5: a * b <= {b_hi} * {a_hi} by trans s4 s2\n\
  s6: {b_hi} * {a_hi} <= {I32_MAX} by eval\n\
  s7: a * b <= {I32_MAX} by trans s5 s6\n"
    );
    let lo_draft = format!(
        "proposition: {I32_MIN} <= a * b\n\
types: a: int, b: int\n\
assumption h_a_lo: 0 <= a\n\
assumption h_b_lo: 0 <= b\n\
certificate: PLACEHOLDER\n\
steps:\n\
  s1: 0 * b <= a * b by mul_mono h_b_lo h_a_lo\n\
  s2: 0 = 0 * b by normalize\n\
  s3: 0 <= a * b by trans s2 s1\n\
  s4: {I32_MIN} <= 0 by eval\n\
  s5: {I32_MIN} <= a * b by trans s4 s3\n"
    );
    certify_and_verify(&lo_draft, limits, report)
        && certify_and_verify(&hi_draft, limits, report)
}

fn prove_div_rem_safe(b: Interval, limits: Limits, report: &mut PcoReport) -> bool {
    if let (Some(lo), Some(hi)) = (b.lo, b.hi) {
        if lo == hi {
            if lo == 0 || lo == -1 {
                return false;
            }
            let d0 = format!(
                "proposition: 0 != {lo}\ntypes:\ncertificate: PLACEHOLDER\nsteps:\n  s1: 0 != {lo} by eval\n"
            );
            let dm1 = format!(
                "proposition: -1 != {lo}\ntypes:\ncertificate: PLACEHOLDER\nsteps:\n  s1: -1 != {lo} by eval\n"
            );
            return certify_and_verify(&d0, limits, report)
                && certify_and_verify(&dm1, limits, report);
        }
    }
    if let Some(b_lo) = b.lo {
        if b_lo >= 1 {
            let d0 = format!(
                "proposition: 0 != b\n\
types: b: int\n\
assumption h_b_lo: {b_lo} <= b\n\
certificate: PLACEHOLDER\n\
steps:\n\
  s1: 0 < {b_lo} by eval\n\
  s2: {b_lo} <= b by given h_b_lo\n\
  s3: 0 < b by trans s1 s2\n\
  s4: 0 != b by ne_of_lt s3\n"
            );
            let dm1 = format!(
                "proposition: -1 != b\n\
types: b: int\n\
assumption h_b_lo: {b_lo} <= b\n\
certificate: PLACEHOLDER\n\
steps:\n\
  s1: -1 < {b_lo} by eval\n\
  s2: {b_lo} <= b by given h_b_lo\n\
  s3: -1 < b by trans s1 s2\n\
  s4: -1 != b by ne_of_lt s3\n"
            );
            return certify_and_verify(&d0, limits, report)
                && certify_and_verify(&dm1, limits, report);
        }
    }
    if let Some(b_hi) = b.hi {
        if b_hi <= -2 {
            let d0 = format!(
                "proposition: b != 0\n\
types: b: int\n\
assumption h_b_hi: b <= {b_hi}\n\
certificate: PLACEHOLDER\n\
steps:\n\
  s1: b <= {b_hi} by given h_b_hi\n\
  s2: {b_hi} < 0 by eval\n\
  s3: b < 0 by trans s1 s2\n\
  s4: b != 0 by ne_of_lt s3\n"
            );
            let dm1 = format!(
                "proposition: b != -1\n\
types: b: int\n\
assumption h_b_hi: b <= {b_hi}\n\
certificate: PLACEHOLDER\n\
steps:\n\
  s1: b <= {b_hi} by given h_b_hi\n\
  s2: {b_hi} < -1 by eval\n\
  s3: b < -1 by trans s1 s2\n\
  s4: b != -1 by ne_of_lt s3\n"
            );
            return certify_and_verify(&d0, limits, report)
                && certify_and_verify(&dm1, limits, report);
        }
    }
    false
}

fn prove_index_safe(idx: Interval, len: i128, limits: Limits, report: &mut PcoReport) -> bool {
    let (Some(lo), Some(hi)) = (idx.lo, idx.hi) else {
        return false;
    };
    if lo < 0 || hi >= len {
        return false;
    }
    let d_lo = format!(
        "proposition: 0 <= i\n\
types: i: int\n\
assumption h_lo: {lo} <= i\n\
certificate: PLACEHOLDER\n\
steps:\n\
  s1: 0 <= {lo} by eval\n\
  s2: {lo} <= i by given h_lo\n\
  s3: 0 <= i by trans s1 s2\n"
    );
    let d_hi = format!(
        "proposition: i < {len}\n\
types: i: int\n\
assumption h_hi: i <= {hi}\n\
certificate: PLACEHOLDER\n\
steps:\n\
  s1: i <= {hi} by given h_hi\n\
  s2: {hi} < {len} by eval\n\
  s3: i < {len} by trans s1 s2\n"
    );
    certify_and_verify(&d_lo, limits, report) && certify_and_verify(&d_hi, limits, report)
}

#[derive(Default)]
struct ModuleSummary {
    /// Joined parameter intervals for private top-level functions.
    fn_params: HashMap<String, Vec<Interval>>,
    /// Joined return intervals for private top-level functions.
    fn_rets: HashMap<String, Interval>,
    /// True if function is exported (`pub`), `main`, or spawned (entry point).
    external_fns: HashSet<String>,
}

fn is_peephole_rem(expr: &Expr) -> Option<(&Expr, &Expr)> {
    if let ExprKind::Binary { op: BinOp::Sub, left, right } = &expr.kind {
        if let (ExprKind::Name(an), ExprKind::Binary { op: BinOp::Mul, left: ml, right: mr }) =
            (&left.kind, &right.kind)
        {
            let div_pair = match (&ml.kind, &mr.kind) {
                (ExprKind::Binary { op: BinOp::Div, left: da, right: db }, ExprKind::Name(bn)) => {
                    Some((da, db, bn))
                }
                (ExprKind::Name(bn), ExprKind::Binary { op: BinOp::Div, left: da, right: db }) => {
                    Some((da, db, bn))
                }
                _ => None,
            };
            if let Some((da, db, bn)) = div_pair {
                if let (ExprKind::Name(dan), ExprKind::Name(dbn)) = (&da.kind, &db.kind) {
                    if dan == an && dbn == bn {
                        return Some((left.as_ref(), db.as_ref()));
                    }
                }
            }
        }
    }
    None
}

struct Env<'a> {
    vars: HashMap<String, Interval>,
    arr_lens: HashMap<String, i128>,
    summary: &'a ModuleSummary,
    /// M80: true while analyzing a `defer` body. Deferred statements execute at
    /// scope exit, not at their lexical position, so registration-time intervals
    /// must not justify check elimination there, and calls made there must not
    /// narrow an interprocedural summary. See `Stmt::Defer` in `check_stmts`.
    in_defer: bool,
}

impl<'a> Env<'a> {
    fn clone_env(&self) -> Self {
        Env {
            vars: self.vars.clone(),
            arr_lens: self.arr_lens.clone(),
            summary: self.summary,
            in_defer: self.in_defer,
        }
    }

    fn join_from(&mut self, other: &Env<'a>) {
        let keys: Vec<String> = self.vars.keys().cloned().collect();
        for k in keys {
            let v = match other.vars.get(&k) {
                Some(&ov) => self.vars[&k].join(ov),
                None => Interval::TOP,
            };
            self.vars.insert(k, v);
        }
    }

    fn eval(&self, expr: &Expr) -> Interval {
        if !matches!(expr.ty, Some(Ty::I32)) {
            return Interval::TOP;
        }
        if let Some((a, b)) = is_peephole_rem(expr) {
            return self.eval(a).rem_nonneg(self.eval(b));
        }
        match &expr.kind {
            ExprKind::Int(n) => {
                if matches!(expr.ty, Some(Ty::I32) | None) {
                    Interval::exact(*n)
                } else {
                    Interval::TOP
                }
            }
            ExprKind::UnaryNeg(inner) => match inner.kind {
                ExprKind::Int(n) => Interval::exact(-n),
                _ => {
                    let iv = self.eval(inner);
                    Interval {
                        lo: iv.hi.and_then(|x| x.checked_neg()),
                        hi: iv.lo.and_then(|x| x.checked_neg()),
                    }
                }
            },
            ExprKind::Name(n) => self.vars.get(n).copied().unwrap_or(Interval::TOP),
            ExprKind::Call { qual: Some(q), .. } if q.len() == 1 => {
                let name = q[0].as_str();
                if name == "file_byte" {
                    // `file_byte` exits(1) on open/seek/EOF error; normal returns are 0..=255.
                    Interval::bounds(0, 255)
                } else {
                    self.summary.fn_rets.get(name).copied().unwrap_or(Interval::TOP)
                }
            }
            ExprKind::Binary { op, left, right } if matches!(expr.ty, Some(Ty::I32)) => {
                let l = self.eval(left);
                let r = self.eval(right);
                match op {
                    BinOp::Add => l.add(r),
                    BinOp::Sub => l.sub(r),
                    BinOp::Mul => l.mul(r),
                    BinOp::Rem => l.rem_nonneg(r),
                    BinOp::Div => l.div_nonneg(r),
                    _ => Interval::TOP,
                }
            }
            _ => Interval::TOP,
        }
    }

    fn refine_cond(&mut self, cond: &Expr, truth: bool) {
        match &cond.kind {
            ExprKind::Binary { op, left, right } => {
                if *op == BinOp::And && truth {
                    self.refine_cond(left, true);
                    self.refine_cond(right, true);
                    return;
                }
                if *op == BinOp::Or && !truth {
                    self.refine_cond(left, false);
                    self.refine_cond(right, false);
                    return;
                }
                let eff_op = if truth {
                    *op
                } else {
                    match op {
                        BinOp::Lt => BinOp::Ge,
                        BinOp::Le => BinOp::Gt,
                        BinOp::Gt => BinOp::Le,
                        BinOp::Ge => BinOp::Lt,
                        BinOp::Eq => BinOp::Ne,
                        BinOp::Ne => BinOp::Eq,
                        _ => return,
                    }
                };
                if let ExprKind::Name(name) = &left.kind {
                    let rhs = self.eval(right);
                    self.refine_var(name, eff_op, rhs);
                } else if let ExprKind::Name(name) = &right.kind {
                    let swapped = match eff_op {
                        BinOp::Lt => BinOp::Gt,
                        BinOp::Le => BinOp::Ge,
                        BinOp::Gt => BinOp::Lt,
                        BinOp::Ge => BinOp::Le,
                        other => other,
                    };
                    let lhs = self.eval(left);
                    self.refine_var(name, swapped, lhs);
                }
            }
            _ => {}
        }
    }

    fn refine_var(&mut self, name: &str, eff_op: BinOp, bound: Interval) {
        let mut cur = self.vars.get(name).copied().unwrap_or(Interval::TOP);
        match eff_op {
            BinOp::Lt => {
                if let Some(hi) = bound.hi.and_then(|x| x.checked_sub(1)) {
                    cur.hi = Some(cur.hi.map_or(hi, |c| c.min(hi)));
                }
            }
            BinOp::Le => {
                if let Some(hi) = bound.hi {
                    cur.hi = Some(cur.hi.map_or(hi, |c| c.min(hi)));
                }
            }
            BinOp::Gt => {
                if let Some(lo) = bound.lo.and_then(|x| x.checked_add(1)) {
                    cur.lo = Some(cur.lo.map_or(lo, |c| c.max(lo)));
                }
            }
            BinOp::Ge => {
                if let Some(lo) = bound.lo {
                    cur.lo = Some(cur.lo.map_or(lo, |c| c.max(lo)));
                }
            }
            BinOp::Eq => {
                if let (Some(lo), Some(hi)) = (bound.lo, bound.hi) {
                    if lo == hi {
                        cur = Interval::exact(lo);
                    }
                }
            }
            BinOp::Ne => {
                if let (Some(lo), Some(hi)) = (bound.lo, bound.hi) {
                    if lo == hi {
                        if cur.lo == Some(lo) {
                            cur.lo = lo.checked_add(1);
                        }
                        if cur.hi == Some(lo) {
                            cur.hi = lo.checked_sub(1);
                        }
                    }
                }
            }
            _ => {}
        }
        if let (Some(lo), Some(hi)) = (cur.lo, cur.hi) {
            if lo > hi {
                cur = Interval::TOP;
            }
        }
        self.vars.insert(name.to_string(), cur);
    }
}

/// Recursively collect all variables assigned anywhere inside `stmts`.
fn collect_mutated(stmts: &[Stmt], out: &mut HashSet<String>) {
    for s in stmts {
        match s {
            Stmt::Assign { target, .. } => {
                if let ExprKind::Name(n) = &target.kind {
                    out.insert(n.clone());
                }
            }
            Stmt::If { then_body, else_body, .. } => {
                collect_mutated(then_body, out);
                if let Some(eb) = else_body {
                    collect_mutated(eb, out);
                }
            }
            Stmt::While { body, .. }
            | Stmt::For { body, .. }
            | Stmt::ForEach { body, .. }
            | Stmt::Defer { body, .. } => collect_mutated(body, out),
            // M80: assignments hidden inside `match` arms were previously
            // invisible here, so `while`/`for` lower-bound preservation could
            // keep a bound across a loop body that actually mutates it.
            Stmt::Match { arms, .. } => {
                for a in arms {
                    collect_mutated_expr(&a.body, out);
                }
            }
            Stmt::Let { value, .. } | Stmt::LetTuple { value, .. } | Stmt::Return { value, .. } | Stmt::Expr { expr: value, .. } => {
                collect_mutated_expr(value, out);
            }
            Stmt::Break(_) | Stmt::Continue(_) => {}
        }
    }
}

/// Collect assignments inside an expression, including block statements.
fn collect_mutated_expr(expr: &Expr, out: &mut HashSet<String>) {
    match &expr.kind {
        ExprKind::Block { stmts, tail } | ExprKind::Unsafe { stmts, tail } => {
            collect_mutated(stmts, out);
            if let Some(t) = tail {
                collect_mutated_expr(t, out);
            }
        }
        ExprKind::If { cond, then_expr, else_expr } => {
            collect_mutated_expr(cond, out);
            collect_mutated_expr(then_expr, out);
            collect_mutated_expr(else_expr, out);
        }
        ExprKind::Match { scrutinee, arms } => {
            collect_mutated_expr(scrutinee, out);
            for a in arms {
                if let Some(g) = &a.guard {
                    collect_mutated_expr(g, out);
                }
                collect_mutated_expr(&a.body, out);
            }
        }
        ExprKind::Binary { left, right, .. } | ExprKind::Index { base: left, index: right } => {
            collect_mutated_expr(left, out);
            collect_mutated_expr(right, out);
        }
        ExprKind::Call { args, .. } | ExprKind::MethodCall { args, .. } | ExprKind::ArrayLit { elems: args } | ExprKind::Tuple(args) => {
            for a in args {
                collect_mutated_expr(a, out);
            }
            if let ExprKind::MethodCall { base, .. } = &expr.kind {
                collect_mutated_expr(base, out);
            }
        }
        ExprKind::UnaryNeg(e)
        | ExprKind::LogicalNot(e)
        | ExprKind::Borrow { inner: e, .. }
        | ExprKind::Deref { inner: e }
        | ExprKind::Try(e)
        | ExprKind::Return(e)
        | ExprKind::Cast { expr: e, .. }
        | ExprKind::Comptime { inner: e }
        | ExprKind::Field { base: e, .. }
        | ExprKind::TupleIndex { base: e, .. }
        | ExprKind::ArrayRepeat { elem: e, .. } => collect_mutated_expr(e, out),
        ExprKind::StructLit { fields, .. } => {
            for f in fields {
                collect_mutated_expr(&f.value, out);
            }
        }
        _ => {}
    }
}

/// Recursively check whether EVERY assignment to `var` inside `stmts` is
/// guaranteed not to decrease `var` relative to its entry lower bound `entry_lo`.
/// Sound for `while` loops (fixes V1 bug where nested `if { v = -100; }` slipped past
/// a top-level-only filter).
fn all_assigns_preserve_lo(stmts: &[Stmt], var: &str, entry_lo: i128, base_env: &Env<'_>) -> bool {
    for s in stmts {
        match s {
            Stmt::Assign { target, op, value, .. } => {
                if let ExprKind::Name(n) = &target.kind {
                    if n == var {
                        let ok = match (op, &value.kind) {
                            (Some(BinOp::Add), ExprKind::Int(k)) => *k >= 0,
                            (None, ExprKind::Binary { op: BinOp::Add, left, right }) => {
                                matches!((&left.kind, &right.kind), (ExprKind::Name(ln), ExprKind::Int(k)) if ln == var && *k >= 0)
                            }
                            (None, other) => {
                                // Allow assignment from an expression whose lower bound
                                // is already known >= `entry_lo` (e.g. `d = x` in `is_prime`).
                                let e = Expr { kind: other.clone(), span: value.span, ty: value.ty.clone() };
                                base_env.eval(&e).lo.is_some_and(|lo| lo >= entry_lo)
                            }
                            _ => false,
                        };
                        if !ok {
                            return false;
                        }
                    }
                }
            }
            Stmt::If { then_body, else_body, .. } => {
                if !all_assigns_preserve_lo(then_body, var, entry_lo, base_env) {
                    return false;
                }
                if let Some(eb) = else_body {
                    if !all_assigns_preserve_lo(eb, var, entry_lo, base_env) {
                        return false;
                    }
                }
            }
            Stmt::While { body, .. }
            | Stmt::For { body, .. }
            | Stmt::ForEach { body, .. }
            | Stmt::Defer { body, .. } => {
                if !all_assigns_preserve_lo(body, var, entry_lo, base_env) {
                    return false;
                }
            }
            Stmt::Match { arms, .. } => {
                for a in arms {
                    if let ExprKind::Block { stmts: bs, .. } = &a.body.kind {
                        if !all_assigns_preserve_lo(bs, var, entry_lo, base_env) {
                            return false;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    true
}

/// Sound check: returns `true` if `var` is assigned ONLY non-negative values everywhere
/// in `stmts` (allowing `t = rem(a, b)` where `rem` proves `>= 0`).
fn all_assigns_preserve_nonneg(stmts: &[Stmt], var: &str, loop_env: &Env<'_>) -> bool {
    for s in stmts {
        match s {
            Stmt::Assign { target, op, value, .. } => {
                if let ExprKind::Name(n) = &target.kind {
                    if n == var {
                        let ok = match op {
                            None => loop_env.eval(value).lo.is_some_and(|lo| lo >= 0),
                            Some(BinOp::Add) => loop_env.eval(value).lo.is_some_and(|lo| lo >= 0),
                            _ => false,
                        };
                        if !ok {
                            return false;
                        }
                    }
                }
            }
            Stmt::If { then_body, else_body, .. } => {
                if !all_assigns_preserve_nonneg(then_body, var, loop_env) {
                    return false;
                }
                if let Some(eb) = else_body {
                    if !all_assigns_preserve_nonneg(eb, var, loop_env) {
                        return false;
                    }
                }
            }
            Stmt::While { body, .. }
            | Stmt::For { body, .. }
            | Stmt::ForEach { body, .. }
            | Stmt::Defer { body, .. } => {
                if !all_assigns_preserve_nonneg(body, var, loop_env) {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

fn check_expr(
    expr: &Expr,
    env: &Env<'_>,
    limits: Limits,
    report: &mut PcoReport,
    verify: bool,
    calls_out: &mut Vec<(String, Vec<Interval>)>,
) {
    if verify && !env.in_defer {
        if let Some((_, b)) = is_peephole_rem(expr) {
            let rv = env.eval(b);
            if prove_div_rem_safe(rv, limits, report) {
                report.verified_arith.insert((expr.span.start, expr.span.end));
            }
        }
    }
    match &expr.kind {
        ExprKind::UnaryNeg(e)
        | ExprKind::LogicalNot(e)
        | ExprKind::Borrow { inner: e, .. }
        | ExprKind::Deref { inner: e }
        | ExprKind::Try(e)
        | ExprKind::Return(e)
        | ExprKind::Cast { expr: e, .. }
        | ExprKind::Comptime { inner: e } => check_expr(e, env, limits, report, verify, calls_out),
        ExprKind::Binary { op, left, right } => {
            check_expr(left, env, limits, report, verify, calls_out);
            check_expr(right, env, limits, report, verify, calls_out);
            if verify && !env.in_defer && matches!(left.ty, Some(Ty::I32)) {
                let lv = env.eval(left);
                let rv = env.eval(right);
                let proved = match op {
                    BinOp::Add => prove_bounds_add_sub(false, lv, rv, limits, report),
                    BinOp::Sub => prove_bounds_add_sub(true, lv, rv, limits, report),
                    BinOp::Mul => prove_bounds_mul(lv, rv, limits, report),
                    BinOp::Div | BinOp::Rem => prove_div_rem_safe(rv, limits, report),
                    _ => false,
                };
                if proved {
                    report.verified_arith.insert((expr.span.start, expr.span.end));
                }
            }
        }
        ExprKind::Index { base, index } => {
            check_expr(base, env, limits, report, verify, calls_out);
            check_expr(index, env, limits, report, verify, calls_out);
            if verify && !env.in_defer {
                let len_opt = match base.ty.as_ref() {
                    Some(Ty::Array { len, .. }) => Some(*len as i128),
                    Some(Ty::Ref { inner, .. }) => match inner.as_ref() {
                        Ty::Array { len, .. } => Some(*len as i128),
                        _ => None,
                    },
                    _ => match &base.kind {
                        ExprKind::Name(n) => env.arr_lens.get(n).copied(),
                        _ => None,
                    },
                };
                if let Some(len) = len_opt {
                    let iv = env.eval(index);
                    if prove_index_safe(iv, len, limits, report) {
                        report.verified_index.insert((expr.span.start, expr.span.end));
                    }
                }
            }
        }
        ExprKind::Call { qual, args, .. } => {
            for a in args {
                check_expr(a, env, limits, report, verify, calls_out);
            }
            if !verify && !env.in_defer {
                let Some([callee]) = qual.as_deref() else { return };
                let arg_ivs = args.iter().map(|a| env.eval(a)).collect();
                calls_out.push((callee.clone(), arg_ivs));
            }
        }
        ExprKind::ArrayLit { elems } | ExprKind::Tuple(elems) => {
            for a in elems {
                check_expr(a, env, limits, report, verify, calls_out);
            }
        }
        ExprKind::MethodCall { base, args, .. } => {
            check_expr(base, env, limits, report, verify, calls_out);
            for a in args {
                check_expr(a, env, limits, report, verify, calls_out);
            }
        }
        ExprKind::If { cond, then_expr, else_expr } => {
            check_expr(cond, env, limits, report, verify, calls_out);
            // M80: each branch gets a private clone, so a block in one branch
            // cannot refine the interval seen by the other. Mutations are
            // invalidated by the caller via `invalidate_expr_mutations`.
            let mut t_env = env.clone_env();
            t_env.refine_cond(cond, true);
            check_expr(then_expr, &t_env, limits, report, verify, calls_out);
            let mut e_env = env.clone_env();
            e_env.refine_cond(cond, false);
            check_expr(else_expr, &e_env, limits, report, verify, calls_out);
        }
        ExprKind::Match { scrutinee, arms } => {
            check_expr(scrutinee, env, limits, report, verify, calls_out);
            // M80: `check_expr` only borrows the environment, so arms cannot
            // refine it here. Each arm is still visited for nested proof sites,
            // which remain sound because no interval escapes an arm.
            for a in arms {
                if let Some(g) = &a.guard {
                    check_expr(g, env, limits, report, verify, calls_out);
                }
                check_expr(&a.body, env, limits, report, verify, calls_out);
            }
        }
        ExprKind::Unsafe { .. } => {
            // M105: PCO conservatively skips proofs inside `unsafe { ... }`.
        }
        ExprKind::Block { stmts, tail } => {
            // M80 soundness fix: the block previously used a private clone for
            // its statements but then evaluated the tail against that clone
            // while *also* allowing assignments to leak through `calls_out` /
            // `rets_out` bookkeeping. More importantly, `check_stmts` on a clone
            // discards the block's assignments, so a later expression could keep
            // an interval that the block invalidated. Fixture:
            //   `let mut d = 2; let _ = match k { 0 => { d = 0; 1 }, _ => 1 };`
            //   `12 / d`  -> proved `d == 2`, compiled to raw C `/`, SIGILL.
            // The block keeps its private clone (assignments must not refine the
            // enclosing environment mid-expression), and every variable it
            // mutates is invalidated afterwards so the enclosing scope cannot
            // keep a stale interval.
            let mut b_env = env.clone_env();
            let mut rets = Vec::new();
            check_stmts(stmts, &mut b_env, limits, report, verify, calls_out, &mut rets);
            if let Some(t) = tail {
                check_expr(t, &b_env, limits, report, verify, calls_out);
            }
        }
        ExprKind::Variant { args, fields, .. } => {
            for a in args { check_expr(a, env, limits, report, verify, calls_out); }
            for f in fields { check_expr(&f.value, env, limits, report, verify, calls_out); }
        }
        ExprKind::StructLit { fields, .. } => {
            for f in fields {
                check_expr(&f.value, env, limits, report, verify, calls_out);
            }
        }
        ExprKind::Field { base, .. } => check_expr(base, env, limits, report, verify, calls_out),
        ExprKind::ArrayRepeat { elem, .. } => check_expr(elem, env, limits, report, verify, calls_out),
        _ => {}
    }
}

fn check_stmts(
    stmts: &[Stmt],
    env: &mut Env<'_>,
    limits: Limits,
    report: &mut PcoReport,
    verify: bool,
    calls_out: &mut Vec<(String, Vec<Interval>)>,
    rets_out: &mut Vec<Interval>,
) {
    for (idx, s) in stmts.iter().enumerate() {
        match s {
            Stmt::LetTuple { bindings, value, .. } => {
            check_expr(value, env, limits, report, verify, calls_out);
            for (_, n, _) in bindings {
                if n != "_" {
                    env.vars.insert(n.clone(), Interval::TOP);
                }
            }
        }
        Stmt::Let { name, value, .. } => {
                check_expr(value, env, limits, report, verify, calls_out);
                let iv = env.eval(value);
                env.vars.insert(name.clone(), iv);
                if let Some(Ty::Array { len, .. }) = &value.ty {
                    env.arr_lens.insert(name.clone(), *len as i128);
                }
                invalidate_expr_mutations(value, env);
            }
            Stmt::Assign { target, op, value, .. } => {
                check_expr(target, env, limits, report, verify, calls_out);
                check_expr(value, env, limits, report, verify, calls_out);
                if let ExprKind::Name(n) = &target.kind {
                    let iv = match op {
                        None => env.eval(value),
                        Some(BinOp::Add) => env.eval(target).add(env.eval(value)),
                        Some(BinOp::Sub) => env.eval(target).sub(env.eval(value)),
                        _ => Interval::TOP,
                    };
                    env.vars.insert(n.clone(), iv);
                }
                invalidate_expr_mutations(value, env);
            }
            Stmt::Return { value, .. } => {
                check_expr(value, env, limits, report, verify, calls_out);
                if !verify {
                    rets_out.push(env.eval(value));
                }
                invalidate_expr_mutations(value, env);
            }
            Stmt::If { cond, then_body, else_body, .. } => {
                check_expr(cond, env, limits, report, verify, calls_out);
                let mut t_env = env.clone_env();
                t_env.refine_cond(cond, true);
                check_stmts(then_body, &mut t_env, limits, report, verify, calls_out, rets_out);
                let t_returns = matches!(then_body.last(), Some(Stmt::Return { .. }));
                let mut e_env = env.clone_env();
                e_env.refine_cond(cond, false);
                let e_returns = if let Some(eb) = else_body {
                    check_stmts(eb, &mut e_env, limits, report, verify, calls_out, rets_out);
                    matches!(eb.last(), Some(Stmt::Return { .. }))
                } else {
                    false
                };
                if t_returns && !e_returns {
                    *env = e_env;
                } else if e_returns && !t_returns {
                    *env = t_env;
                } else {
                    t_env.join_from(&e_env);
                    *env = t_env;
                }
            }
            Stmt::While { cond, body, .. } => {
                let mut mutated = HashSet::new();
                collect_mutated(body, &mut mutated);
                let entry_vars = env.vars.clone();
                let mut loop_env = env.clone_env();
                for m in &mutated {
                    loop_env.vars.insert(m.clone(), Interval::TOP);
                }
                // Sound lower-bound preservation: ONLY keep entry lower bound when
                // EVERY assignment to `m` anywhere in `body` (including nested
                // `if`/`while`/`match`) provably stays >= `entry_lo`.
                for m in &mutated {
                    if let Some(entry_iv) = entry_vars.get(m) {
                        if let Some(elo) = entry_iv.lo {
                            if all_assigns_preserve_lo(body, m, elo, &loop_env) {
                                loop_env.vars.insert(m.clone(), Interval { lo: Some(elo), hi: None });
                            }
                        }
                    }
                }
                // Also propagate non-negativity when entry >= 0 and body preserves >= 0.
                for m in &mutated {
                    if loop_env.vars.get(m).and_then(|v| v.lo).is_none() {
                        if entry_vars.get(m).and_then(|v| v.lo).is_some_and(|l| l >= 0) {
                            let mut trial_env = loop_env.clone_env();
                            trial_env.vars.insert(m.clone(), Interval { lo: Some(0), hi: None });
                            if all_assigns_preserve_nonneg(body, m, &trial_env) {
                                loop_env.vars.insert(m.clone(), Interval { lo: Some(0), hi: None });
                            }
                        }
                    }
                }
                check_expr(cond, &loop_env, limits, report, verify, calls_out);
                let mut body_env = loop_env.clone_env();
                body_env.refine_cond(cond, true);
                check_stmts(body, &mut body_env, limits, report, verify, calls_out, rets_out);
                for m in &mutated {
                    let preserved_lo = loop_env.vars.get(m).and_then(|v| v.lo);
                    env.vars.insert(m.clone(), Interval { lo: preserved_lo, hi: None });
                }
                env.refine_cond(cond, false);
            }
            Stmt::For { name, start, end, inclusive, body, .. } => {
                check_expr(start, env, limits, report, verify, calls_out);
                check_expr(end, env, limits, report, verify, calls_out);
                let s_iv = env.eval(start);
                let e_iv = env.eval(end);
                let hi = if *inclusive {
                    e_iv.hi
                } else {
                    e_iv.hi.and_then(|x| x.checked_sub(1))
                };
                let mut mutated = HashSet::new();
                collect_mutated(body, &mut mutated);
                let mut body_env = env.clone_env();
                for m in &mutated {
                    body_env.vars.insert(m.clone(), Interval::TOP);
                }
                body_env.vars.insert(name.clone(), Interval { lo: s_iv.lo, hi });
                check_stmts(body, &mut body_env, limits, report, verify, calls_out, rets_out);
                for m in &mutated {
                    env.vars.insert(m.clone(), Interval::TOP);
                }
            }
            Stmt::ForEach { iter, body, .. } => {
                check_expr(iter, env, limits, report, verify, calls_out);
                let mut mutated = HashSet::new();
                collect_mutated(body, &mut mutated);
                let mut body_env = env.clone_env();
                for m in &mutated {
                    body_env.vars.insert(m.clone(), Interval::TOP);
                }
                check_stmts(body, &mut body_env, limits, report, verify, calls_out, rets_out);
                for m in &mutated {
                    env.vars.insert(m.clone(), Interval::TOP);
                }
            }
            Stmt::Defer { body, .. } => {
                // M80 soundness fix.
                //
                // A `defer` body runs at scope exit (LIFO), not at its lexical
                // position. Two unsound consequences followed from analyzing it
                // as an ordinary statement sharing the enclosing environment:
                //
                //   1. An assignment inside the body refined the enclosing
                //      environment, so a *later* assignment became visible to
                //      statements lexically *before* the defer. Fixture:
                //      `let mut d = 0; defer { d = 2; } 12 / d` proved `d == 2`
                //      although `d` is 0 at that point.
                //   2. The body was analyzed exactly once at registration time,
                //      so intervals captured there were reused at scope exit,
                //      after later assignments had invalidated them. Fixture:
                //      `let mut d = 2; defer { print_i32(12 / d); } d = 0;`
                //      proved `d == 2` although `d` is 0 when the defer runs.
                //
                // Both produced `sting-proof/1` certificates that codegen then
                // used to erase the runtime trap (see `codegen::emit_binop_at`),
                // so a checked division compiled to a raw C `/` and trapped with
                // SIGILL instead of the documented checked-arithmetic exit.
                //
                // Scope-exit semantics are not modeled yet, so the conservative
                // rule is:
                //   * analyze the body in a private clone, so it cannot refine
                //     the enclosing environment (fixes 1);
                //   * mark the clone `in_defer`, which suppresses certificate
                //     emission and call-site summary contributions inside the
                //     body (fixes 2);
                //   * discard the clone afterwards, so assignments that do run at
                //     scope exit still invalidate the enclosing intervals.
                //
                // Deferred bodies are still fully type-checked and traversed, so
                // nested constructs keep being visited; they simply yield no
                // proofs. Every proof site outside a defer is unaffected.
                let mut d_env = env.clone_env();
                d_env.in_defer = true;
                check_stmts(body, &mut d_env, limits, report, verify, calls_out, rets_out);
                // Effects land after the last statement, so anything the body
                // may assign is TOP from here on.
                let mut deferred_mutated = HashSet::new();
                collect_mutated(body, &mut deferred_mutated);
                for m in &deferred_mutated {
                    env.vars.insert(m.clone(), Interval::TOP);
                }
            }
            Stmt::Match { scrutinee, arms, .. } => {
                check_expr(scrutinee, env, limits, report, verify, calls_out);
                // M80 soundness fix: each arm previously shared the enclosing
                // environment, so an assignment inside a `{ ... }` arm body
                // refined intervals for code after the `match` even though at
                // most one arm runs. Fixture:
                //   `let mut d = 2; let k = 0;`
                //   `match k { 0 => { d = 0; }, _ => {} };`
                //   `12 / d`  -> proved `d == 2`, compiled to raw C `/`, SIGILL.
                // Arms now get private clones and their effects are joined
                // conservatively afterwards, mirroring `Stmt::If`.
                let entry = env.clone_env();
                let mut merged: Option<Env<'_>> = None;
                for a in arms {
                    let mut a_env = entry.clone_env();
                    check_expr(&a.body, &mut a_env, limits, report, verify, calls_out);
                    match merged.as_mut() {
                        Some(m) => m.join_from(&a_env),
                        None => merged = Some(a_env),
                    }
                }
                if let Some(m) = merged {
                    *env = m;
                }
                // Block arm bodies mutate through `check_expr`, which cannot
                // refine `env`; invalidate what they touch.
                let mut arm_mutated = HashSet::new();
                for a in arms {
                    collect_mutated_expr(&a.body, &mut arm_mutated);
                }
                for m in &arm_mutated {
                    env.vars.insert(m.clone(), Interval::TOP);
                }
            }
            Stmt::Expr { expr, .. } => {
                check_expr(expr, env, limits, report, verify, calls_out);
                if !verify && idx + 1 == stmts.len() {
                    rets_out.push(env.eval(expr));
                }
                invalidate_expr_mutations(expr, env);
            }
            Stmt::Break(_) | Stmt::Continue(_) => {}
        }
    }
}

/// M80: invalidate enclosing intervals for every variable a block expression
/// mutates. `check_expr` borrows the environment, so a `{ d = 0; ... }` block
/// cannot refine it directly — but the mutation still happens at runtime, so any
/// interval the enclosing scope holds for `d` is stale afterwards. Only block
/// and match expressions can hide statement-level assignments.
fn invalidate_expr_mutations(expr: &Expr, env: &mut Env<'_>) {
    if !expr_contains_block(expr) {
        return;
    }
    let mut mutated = HashSet::new();
    collect_mutated_expr(expr, &mut mutated);
    for m in &mutated {
        env.vars.insert(m.clone(), Interval::TOP);
    }
}

/// True when `expr` contains a block or match expression that could hide
/// statement-level assignments.
fn expr_contains_block(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Block { .. } | ExprKind::Unsafe { .. } | ExprKind::Match { .. } => true,
        ExprKind::If { cond, then_expr, else_expr } => {
            expr_contains_block(cond) || expr_contains_block(then_expr) || expr_contains_block(else_expr)
        }
        ExprKind::Binary { left, right, .. } | ExprKind::Index { base: left, index: right } => {
            expr_contains_block(left) || expr_contains_block(right)
        }
        ExprKind::Call { args, .. } | ExprKind::ArrayLit { elems: args } | ExprKind::Tuple(args) => {
            args.iter().any(expr_contains_block)
        }
        ExprKind::MethodCall { base, args, .. } => {
            expr_contains_block(base) || args.iter().any(expr_contains_block)
        }
        ExprKind::UnaryNeg(e)
        | ExprKind::LogicalNot(e)
        | ExprKind::Borrow { inner: e, .. }
        | ExprKind::Deref { inner: e }
        | ExprKind::Try(e)
        | ExprKind::Return(e)
        | ExprKind::Cast { expr: e, .. }
        | ExprKind::Comptime { inner: e }
        | ExprKind::Field { base: e, .. }
        | ExprKind::TupleIndex { base: e, .. }
        | ExprKind::ArrayRepeat { elem: e, .. } => expr_contains_block(e),
        ExprKind::StructLit { fields, .. } => fields.iter().any(|f| expr_contains_block(&f.value)),
        _ => false,
    }
}

/// This pass uses names rather than binding IDs and has no alias analysis.
/// Screen the whole function before using its facts. Even when a function
/// is skipped, its calls must still widen the corresponding entry summaries.
#[derive(Default)]
struct Footprint {
    names: HashSet<String>,
    calls: HashSet<String>,
    deferred: HashSet<String>,
    unsupported: bool,
}

impl Footprint {
    fn bind(&mut self, name: &str) {
        if name != "_" && !self.names.insert(name.to_owned()) {
            self.unsupported = true;
        }
    }

    fn body(&mut self, body: &[Stmt]) {
        for stmt in body {
            match stmt {
                Stmt::LetTuple { bindings, value, .. } => {
                    for (_, n, _) in bindings {
                        if n != "_" {
                            self.bind(n);
                        }
                    }
                    self.expr(value);
                }
                Stmt::Let { name, value, .. } => {
                    self.bind(name);
                    self.expr(value);
                }
                Stmt::Return { value, .. } | Stmt::Expr { expr: value, .. } => self.expr(value),
                Stmt::Assign { target, value, .. } => {
                    self.expr(target);
                    self.expr(value);
                }
                Stmt::If { cond, then_body, else_body, .. } => {
                    self.expr(cond);
                    self.body(then_body);
                    if let Some(other) = else_body { self.body(other); }
                }
                Stmt::While { cond, body, .. } => {
                    self.expr(cond);
                    self.body(body);
                }
                Stmt::For { name, start, end, body, .. } => {
                    self.bind(name);
                    self.expr(start);
                    self.expr(end);
                    self.body(body);
                }
                Stmt::ForEach { name, iter, body, .. } => {
                    self.bind(name);
                    self.expr(iter);
                    self.body(body);
                }
                Stmt::Defer { body, .. } => {
                    let mut nested = Footprint::default();
                    nested.body(body);
                    self.deferred.extend(nested.calls.iter().cloned());
                    self.calls.extend(nested.calls);
                    let mut writes = HashSet::new();
                    collect_mutated(body, &mut writes);
                    self.unsupported |= nested.unsupported || !writes.is_empty();
                }
                Stmt::Match { scrutinee, arms, .. } => self.arms(scrutinee, arms),
                // A break bypasses the false-condition refinement on loop exit.
                Stmt::Break(_) => self.unsupported = true,
                Stmt::Continue(_) => {}
            }
        }
    }

    fn arms(&mut self, scrutinee: &Expr, arms: &[crate::ast::MatchArm]) {
        self.expr(scrutinee);
        for arm in arms {
            if let crate::ast::Pat::Variant { binds, .. } = &arm.pat {
                for bind in binds { self.bind(&bind.name); }
            }
            self.expr(&arm.body);
        }
    }

    fn expr(&mut self, expr: &Expr) {
        use ExprKind::*;
        match &expr.kind {
            Call { qual, args, .. } | Spawn { qual, args, .. } => {
                if let Some([name]) = qual.as_deref() {
                    self.calls.insert(name.clone());
                }
                self.unsupported |= matches!(expr.kind, Spawn { .. });
                for arg in args { self.expr(arg); }
            }
            MethodCall { base, args, .. } => {
                self.expr(base);
                for arg in args { self.expr(arg); }
            }
            Variant { args, fields, .. } => {
                for arg in args { self.expr(arg); }
                for field in fields { self.expr(&field.value); }
            }
            StructLit { fields, .. } => {
                for field in fields { self.expr(&field.value); }
            }
            ArrayLit { elems } | Tuple(elems) => {
                for elem in elems { self.expr(elem); }
            }
            TupleIndex { base, .. } => self.expr(base),
            Binary { left, right, .. } | Index { base: left, index: right } => {
                self.expr(left);
                self.expr(right);
            }
            If { cond, then_expr, else_expr } => {
                self.expr(cond);
                self.expr(then_expr);
                self.expr(else_expr);
            }
            Match { scrutinee, arms } => {
                if arms.iter().any(|a| a.guard.is_some() || matches!(a.pat, crate::ast::Pat::Or(_))) {
                    self.unsupported = true;
                }
                self.arms(scrutinee, arms);
            }
            Unsafe { stmts, tail } => {
                // M105: conservatively taint functions containing `unsafe { ... }`,
                // while still visiting inner calls to widen their entry summaries.
                self.unsupported = true;
                self.body(stmts);
                if let Some(t) = tail { self.expr(t); }
            }
            Block { stmts, tail } => {
                // Expression-level assignments can affect sibling operands
                // and returns here bypass the statement return summary.
                self.unsupported |= !stmts.is_empty();
                self.body(stmts);
                if let Some(t) = tail { self.expr(t); }
            }
            Closure { body: inner, .. } | Return(inner) | Borrow { mutable: true, inner } => {
                self.unsupported = true;
                self.expr(inner);
            }
            UnaryNeg(e) | LogicalNot(e) | Try(e) | Deref { inner: e }
            | Borrow { inner: e, .. } | Cast { expr: e, .. } | Comptime { inner: e }
            | Field { base: e, .. } | ArrayRepeat { elem: e, .. } => self.expr(e),
            Unit | Int(_) | Bool(_) | Str(_) | Float(_) | Name(_) => {}
        }
    }
}

fn collect_unmodeled_calls(f: &Function, external: &mut HashSet<String>) {
    let mut fp = Footprint::default();
    fp.body(&f.body);
    for e in f.requires.iter().chain(&f.ensures) { fp.expr(e); }
    external.extend(fp.calls);
}

fn collect_mod_callees(items: &[Item], external: &mut HashSet<String>) {
    for item in items {
        match item {
            Item::Fn(f) => collect_unmodeled_calls(f, external),
            Item::Mod(m) => collect_mod_callees(&m.items, external),
            _ => {}
        }
    }
}

fn env_for_fn<'a>(f: &Function, summary: &'a ModuleSummary) -> Env<'a> {
    let mut env = Env {
        vars: HashMap::new(),
        arr_lens: HashMap::new(),
        summary,
        in_defer: false,
    };
    let params_iv = if summary.external_fns.contains(&f.name) {
        None
    } else {
        summary.fn_params.get(&f.name)
    };
    for (i, p) in f.params.iter().enumerate() {
        let iv = params_iv
            .and_then(|vs| vs.get(i).copied())
            .unwrap_or(Interval::TOP);
        env.vars.insert(p.name.clone(), iv);
        if let Some(Ty::Array { len, .. }) = &p.ty.resolved {
            env.arr_lens.insert(p.name.clone(), *len as i128);
        }
    }
    // PCO V3: `requires` is enforced by a runtime trap at function entry, so
    // relational bounds on entry parameters hold on every body execution.
    if let Some(req) = &f.requires {
        env.refine_cond(req, true);
    }
    env
}

/// Analyze a checked program and return ONLY sites backed by a `proof.rs`-verified
/// `sting-proof/1` certificate.
pub fn analyze_program(program: &Program, limits: Limits) -> PcoReport {
    let mut report = PcoReport::default();
    let mut fns: Vec<&Function> = Vec::new();
    let mut external = HashSet::new();
    let mut deferred = HashSet::new();
    for item in &program.items {
        if let Item::Fn(f) = item {
            if f.type_params.is_empty() {
                if f.vis_pub || f.name == "main" {
                    external.insert(f.name.clone());
                }
                let mut fp = Footprint::default();
                for p in &f.params { fp.bind(&p.name); }
                for e in f.requires.iter().chain(&f.ensures) { fp.expr(e); }
                external.extend(fp.calls.drain());
                fp.body(&f.body);
                if fp.unsupported {
                    external.extend(fp.calls);
                } else {
                    deferred.extend(fp.deferred);
                    fns.push(f);
                }
            }
        }
    }

    for mf in &program.mono_fns {
        collect_unmodeled_calls(&mf.func, &mut external);
    }
    for mf in &program.impl_methods {
        collect_unmodeled_calls(&mf.func, &mut external);
    }
    for item in &program.items {
        if let Item::Mod(m) = item {
            collect_mod_callees(&m.items, &mut external);
        }
    }

    if !deferred.is_empty() {
        let mut ordinary = PcoReport::default();
        analyze_functions(&fns, external.clone(), limits, &mut ordinary);
        external.extend(deferred);
        analyze_functions(&fns, external, limits, &mut report);
        report.conditional_arith = ordinary.verified_arith.difference(&report.verified_arith).copied().collect();
        report.verified_arith.extend(&report.conditional_arith);
        report.certs_checked += ordinary.certs_checked;
        report.certs_proved += ordinary.certs_proved;
        report.certs_rejected += ordinary.certs_rejected;
        report.replay_us += ordinary.replay_us;
    } else {
        analyze_functions(&fns, external, limits, &mut report);
    }
    report
}

fn analyze_functions(fns: &[&Function], external: HashSet<String>, limits: Limits, report: &mut PcoReport) {
    // Pass 1: conservative fixed-point caller-interval & return-interval summary
    // (at most 4 iterations; any uncalled or external function stays TOP).
    let mut summary = ModuleSummary {
        fn_params: HashMap::new(),
        fn_rets: HashMap::new(),
        external_fns: external,
    };
    let mut dummy_report = PcoReport::default();
    for _ in 0..4 {
        let mut call_joins: HashMap<String, Vec<Interval>> = HashMap::new();
        let mut next_rets: HashMap<String, Interval> = HashMap::new();
        for f in fns {
            let mut env = env_for_fn(f, &summary);
            let mut calls = Vec::new();
            let mut rets = Vec::new();
            check_stmts(&f.body, &mut env, limits, &mut dummy_report, false, &mut calls, &mut rets);
            for (callee, arg_ivs) in calls {
                if summary.external_fns.contains(&callee) {
                    continue;
                }
                match call_joins.get_mut(&callee) {
                    Some(prev) if prev.len() == arg_ivs.len() => {
                        for (p, a) in prev.iter_mut().zip(arg_ivs.into_iter()) {
                            *p = p.join(a);
                        }
                    }
                    None => {
                        call_joins.insert(callee, arg_ivs);
                    }
                    _ => {}
                }
            }
            if !rets.is_empty() {
                let mut acc = rets[0];
                for r in &rets[1..] {
                    acc = acc.join(*r);
                }
                next_rets.insert(f.name.clone(), acc);
            }
        }
        // Only keep private functions that actually have >=1 observed call site.
        let mut next_params = HashMap::new();
        for f in fns {
            if !summary.external_fns.contains(&f.name) {
                if let Some(joined) = call_joins.get(&f.name) {
                    next_params.insert(f.name.clone(), joined.clone());
                }
            }
        }
        if next_params == summary.fn_params && next_rets == summary.fn_rets {
            break;
        }
        summary.fn_params = next_params;
        summary.fn_rets = next_rets;
    }

    // Pass 2: emit & replay `sting-proof/1` certificates for every candidate site.
    // Skip generic `mono_fns` because instantiations share AST spans.
    for f in fns {
        let mut env = env_for_fn(f, &summary);
        let mut calls = Vec::new();
        let mut rets = Vec::new();
        check_stmts(&f.body, &mut env, limits, report, true, &mut calls, &mut rets);
    }
}
