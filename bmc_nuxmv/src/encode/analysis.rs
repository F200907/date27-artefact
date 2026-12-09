//! Read/write footprints of statements and expressions, plus the small
//! SMV text builders shared by the emitters.

use super::*;

/// Names written by an assignment target, read off the syntax. Same set as
/// [`Model::targets`], but needs no `Model`, so the size ceiling can consult it
/// before deciding to build one.
pub(crate) fn target_names(lhs: &Expression, out: &mut BTreeSet<String>) {
    match lhs {
        Expression::Var(n) => {
            out.insert(n.clone());
        }
        Expression::Select { value, .. } => target_names(value, out),
        Expression::Concat(items) => items.iter().for_each(|i| target_names(i, out)),
        // Not a shape `targets` accepts; it refuses the design when the
        // chain is emitted. Until then over-approximate with every name in the
        // target, so this set can only come out too large, never too small.
        other => expr_reads(other, out),
    }
}

// EXT(atomic)
/// Names the atomic `positions` of one body can write, split immediate /
/// queued. This is [`StagedWrites`]: the size ceiling scales by it, and the
/// merged result of `Model::emit_atomic_chain` is indexed by it.
pub(crate) fn atomic_writes_of(body: &[Instr], positions: &BTreeSet<usize>) -> StagedWrites {
    let mut w = StagedWrites::default();
    for &k in positions {
        let (lhs, half) = match body.get(k - 1) {
            Some(Instr::Blocking { lhs, .. }) => (lhs, &mut w.imm),
            Some(Instr::NonBlocking { lhs, .. }) => (lhs, &mut w.queued),
            _ => continue,
        };
        let mut names = BTreeSet::new();
        target_names(lhs, &mut names);
        half.extend(names.iter().map(|n| mangle(n)));
    }
    w
}

/// Collect every variable *read* by an expression.
pub(crate) fn expr_reads(e: &Expression, out: &mut BTreeSet<String>) {
    match e {
        Expression::Var(n) => {
            out.insert(n.clone());
        }
        Expression::Value(_) | Expression::MinTypMax { .. } => {}
        Expression::Call { args, .. }
        | Expression::Concat(args)
        | Expression::Resolve { drivers: args, .. } => {
            args.iter().for_each(|a| expr_reads(a, out))
        }
        Expression::Unary { expr, .. } => expr_reads(expr, out),
        Expression::Binary { left, right, .. } => {
            expr_reads(left, out);
            expr_reads(right, out);
        }
        Expression::Conditional { cond, left, right } => {
            expr_reads(cond, out);
            expr_reads(left, out);
            expr_reads(right, out);
        }
        Expression::Select { min, max, value } => {
            expr_reads(min, out);
            expr_reads(max, out);
            expr_reads(value, out);
        }
    }
}

/// Collect every variable an assignment target drives. Mirrors the shapes
/// [`Model::targets`] accepts: a bare name, a part-select of one, or a
/// concatenation of those. Anything else is left for `assignment_writes` to
/// reject later with a better message.
pub(crate) fn lhs_targets(e: &Expression, out: &mut BTreeSet<String>) {
    match e {
        Expression::Var(n) => {
            out.insert(n.clone());
        }
        Expression::Select { value, .. } => lhs_targets(value, out),
        Expression::Concat(items) => items.iter().for_each(|i| lhs_targets(i, out)),
        _ => {}
    }
}

/// Collect every variable an assignment target reads rather than drives: the
/// bounds of any part-select on the way down to the driven name. The driven
/// name itself is [`lhs_targets`]'s business and stays out.
pub(crate) fn lhs_bound_reads(e: &Expression, out: &mut BTreeSet<String>) {
    match e {
        Expression::Select { min, max, value } => {
            expr_reads(min, out);
            expr_reads(max, out);
            lhs_bound_reads(value, out);
        }
        Expression::Concat(items) => items.iter().for_each(|i| lhs_bound_reads(i, out)),
        _ => {}
    }
}

/// Collect every variable a statement reads, excluding assignment targets.
/// This is `always_comb`'s implicit sensitivity list, which Verilog derives
/// from right-hand sides only.
pub(crate) fn stmt_reads(s: &Statement, out: &mut BTreeSet<String>) {
    match s {
        Statement::Skip => {}
        Statement::Assertion(e) => expr_reads(e, out),
        Statement::BlockingAssign { left, right }
        | Statement::NonBlockingAssign { left, right } => {
            expr_reads(right, out);
            // The bounds of a target part-select are read, not written
            // (9.2.2.2), and a run-time one makes that observable: `y[i] = b`
            // in an `always_comb` has to re-run when `i` changes.
            lhs_bound_reads(left, out);
        }
        Statement::Call { args, .. } => args.iter().for_each(|a| expr_reads(a, out)),
        Statement::IfThenElse {
            cond,
            then_branch,
            else_branch,
        } => {
            expr_reads(cond, out);
            stmt_reads(then_branch, out);
            stmt_reads(else_branch, out);
        }
        Statement::Delay { stmt, .. } => stmt_reads(stmt, out),
        Statement::Event { items, stmt } => {
            items.iter().for_each(|i| expr_reads(&i.expr, out));
            stmt_reads(stmt, out);
        }
        Statement::List(ss) => ss.iter().for_each(|s| stmt_reads(s, out)),
        // A loop's guard is read every time round, so it belongs in the
        // implicit sensitivity list exactly as an `if`'s condition does.
        Statement::While { cond, body } | Statement::DoWhile { cond, body } => {
            expr_reads(cond, out);
            stmt_reads(body, out);
        }
        Statement::Forever { body } => stmt_reads(body, out),
        Statement::Finish => {}
    }
}

/// An SMV `case` built from `(guard, value)` arms plus a fallback: one arm per
/// line, arms at `indent + 2`, `esac)` back at `indent`.
///
/// `indent` is the column of the *line* the `case` opens on, not of the `(case`
/// token, which sits wherever the caller's `{}` lands. So a nested `case` used
/// as an arm value or as the fallback takes `indent + 2` — that is the column
/// its own line starts at.
///
/// An empty arm list is the bare default: an unbroken single token needs no
/// lines.
pub(crate) fn case_of(arms: &[(String, String)], default: &str, indent: usize) -> String {
    let noted: Vec<(String, String, &str)> = arms
        .iter()
        .map(|(g, v)| (g.clone(), v.clone(), ""))
        .collect();
    case_of_noted(&noted, default, indent)
}

/// Widest `case` text kept on one line. Measured on the `(case … esac)` alone,
/// not on the finished statement, which is a few characters wider.
const INLINE_CASE_WIDTH: usize = 100;

/// [`case_of`] with a per-arm provenance comment. An empty `origin` emits no
/// comment; the fallback never carries one, since it is the frame rather than
/// any rule's contribution.
///
/// Three things force the arms onto their own lines, and only these: a
/// comment, which inside a one-line `case` would swallow the rest of it; a
/// nested `case` already broken, whose arms would otherwise land mid-line; and
/// [`INLINE_CASE_WIDTH`]. Everything else stays inline, since a two-arm `case`
/// that fits reads better whole than spread over four lines.
pub(crate) fn case_of_noted(
    arms: &[(String, String, &str)],
    default: &str,
    indent: usize,
) -> String {
    if arms.is_empty() {
        return default.to_string();
    }
    let mut inline = String::from("(case ");
    for (g, v, _) in arms {
        let _ = write!(inline, "{g} : {v}; ");
    }
    let _ = write!(inline, "TRUE : {default}; esac)");
    let noted = arms.iter().any(|(_, _, origin)| !origin.is_empty());
    if !noted && !inline.contains('\n') && inline.len() <= INLINE_CASE_WIDTH {
        return inline;
    }

    let pad = " ".repeat(indent + 2);
    let mut s = String::from("(case\n");
    for (g, v, origin) in arms {
        let note = match origin.is_empty() {
            true => String::new(),
            false => format!(" -- {origin}"),
        };
        emit!(s, "{pad}{g} : {v};{note}");
    }
    emit!(s, "{pad}TRUE : {default};");
    let _ = write!(s, "{}esac)", " ".repeat(indent));
    s
}

/// `a | b | …`, or `FALSE` when empty.
pub(crate) fn any_of(parts: &[String]) -> String {
    if parts.is_empty() {
        "FALSE".to_string()
    } else {
        format!("({})", parts.join(" | "))
    }
}

/// Replace bits `[hi:lo]` of the `w`-bit word `base` with `piece`: the masked
/// read-modify-write, written as a splice so no mask constant is needed.
pub(crate) fn splice(base: &str, w: usize, hi: usize, lo: usize, piece: &str) -> String {
    let mut parts = Vec::new();
    if hi + 1 < w {
        parts.push(format!("{}[{}:{}]", paren(base), w - 1, hi + 1));
    }
    parts.push(paren(piece));
    if lo > 0 {
        parts.push(format!("{}[{}:0]", paren(base), lo - 1));
    }
    if parts.len() == 1 {
        parts.pop().expect("non-empty")
    } else {
        format!("({})", parts.join(" :: "))
    }
}
