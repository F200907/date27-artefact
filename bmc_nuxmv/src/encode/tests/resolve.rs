//! `lower_resolve` — LRM 1800-2023 6.6, the value of a multiply-driven net.
//! Spec for the `Expression::Resolve` head.
//!
//! The three tables are transcribed once, from Table 6-2 (`wire`/`tri`),
//! Table 6-3 (`wand`/`triand`) and Table 6-4 (`wor`/`trior`), and both modes
//! are checked against the same transcription: the split against all four
//! values, the merge against the same table with `z` read as `x`, which is
//! what a mode with no `z` code point can say about it.

use super::*;

/// Table 6-2, 6-3, 6-4, rows and columns in the standard's own order
/// (`0 1 x z`). `.` marks nothing: every cell is filled.
const ORDER: [char; 4] = ['0', '1', 'x', 'z'];

fn table(kind: NetKind) -> [[char; 4]; 4] {
    match kind {
        // Table 6-2. Note the `z` row/column: yield to anything driven.
        NetKind::Wire => [
            ['0', 'x', 'x', '0'],
            ['x', '1', 'x', '1'],
            ['x', 'x', 'x', 'x'],
            ['0', '1', 'x', 'z'],
        ],
        // Table 6-3: a known 0 from any driver wins.
        NetKind::WAnd => [
            ['0', '0', '0', '0'],
            ['0', '1', 'x', '1'],
            ['0', 'x', 'x', 'x'],
            ['0', '1', 'x', 'z'],
        ],
        // Table 6-4: a known 1 from any driver wins.
        NetKind::WOr => [
            ['0', '1', 'x', '0'],
            ['1', '1', '1', '1'],
            ['x', '1', 'x', 'x'],
            ['0', '1', 'x', 'z'],
        ],
    }
}

/// The rails one 4-valued bit must come out as, `(val, kwn)`.
fn rails(c: char) -> (&'static str, &'static str) {
    match c {
        '0' => ("0", "1"),
        '1' => ("1", "1"),
        'x' => ("0", "0"),
        'z' => ("1", "0"),
        other => panic!("bad cell `{other}`"),
    }
}

fn resolve(kind: NetKind, drivers: Vec<Expression>) -> Expression {
    Expression::Resolve { kind, drivers }
}

/// Every cell of every table, run through nuXmv. The operands are constants,
/// so nuXmv evaluates the emitted rails outright and the property is the
/// table.
#[test]
fn every_resolution_table_cell_is_the_lrm_answer_under_the_xz_split() {
    let mut model = String::from("MODULE main\nVAR dummy : boolean;\n");
    let c = split_ctx(&[]);
    let mut props = Vec::new();
    for kind in [NetKind::Wire, NetKind::WAnd, NetKind::WOr] {
        let t = table(kind);
        for (i, a) in ORDER.iter().enumerate() {
            for (j, b) in ORDER.iter().enumerate() {
                let e = resolve(kind, vec![bv(&a.to_string()), bv(&b.to_string())]);
                let dr = lowered_in(&e, &c);
                assert_eq!(dr.width, 1, "{kind:?} {a}/{b}: width");
                let (val, kwn) = rails(t[i][j]);
                let n = props.len();
                emit!(model, "DEFINE r{n}v := {};", dr.val);
                emit!(model, "DEFINE r{n}k := {};", dr.kwn);
                props.push(format!("(r{n}v = 0ub1_{val}) & (r{n}k = 0ub1_{kwn})"));
            }
        }
    }
    model.push_str(&c.shared_defines());
    emit!(model, "INVARSPEC {};", props.join(" & "));
    assert_nuxmv_holds(&model);
}

/// The same tables under the merge, where `z` is not a code point: every `z`
/// operand is an `x` operand, and the answer is the cell the `x` row/column
/// gives. This is the whole of what the merge can say, and it is why the head
/// exists rather than a formula the producer inlines.
#[test]
fn the_merge_reads_every_z_driver_as_an_x_driver() {
    let mut model = String::from("MODULE main\nVAR dummy : boolean;\n");
    let c = ctx(&[]);
    let mut props = Vec::new();
    // `z` maps to the `x` row/column; the answer's own `z` (both drivers `z`)
    // maps to `x` for the same reason.
    let collapse = |c: char| if c == 'z' { 'x' } else { c };
    let row = |c: char| ORDER.iter().position(|&r| r == collapse(c)).unwrap();
    for kind in [NetKind::Wire, NetKind::WAnd, NetKind::WOr] {
        let t = table(kind);
        for a in ORDER {
            for b in ORDER {
                let e = resolve(kind, vec![bv(&a.to_string()), bv(&b.to_string())]);
                let dr = lowered_in(&e, &c);
                let (val, kwn) = rails(collapse(t[row(a)][row(b)]));
                let n = props.len();
                emit!(model, "DEFINE r{n}v := {};", dr.val);
                emit!(model, "DEFINE r{n}k := {};", dr.kwn);
                props.push(format!("(r{n}v = 0ub1_{val}) & (r{n}k = 0ub1_{kwn})"));
            }
        }
    }
    model.push_str(&c.shared_defines());
    emit!(model, "INVARSPEC {};", props.join(" & "));
    assert_nuxmv_holds(&model);
}

/// Per bit, not per word: a disagreement in one bit does not poison the rest.
/// The coarsening the inlined `==` chain had, and the reason `wire` is not
/// just "equal or x".
#[test]
fn a_wire_resolution_is_per_bit() {
    let mut model = String::from("MODULE main\nVAR dummy : boolean;\n");
    let c = split_ctx(&[]);
    let e = resolve(NetKind::Wire, vec![bv("0011"), bv("0111")]);
    let dr = lowered_in(&e, &c);
    emit!(model, "DEFINE v := {};", dr.val);
    emit!(model, "DEFINE k := {};", dr.kwn);
    model.push_str(&c.shared_defines());
    // 6.6.1 bit by bit: `0`/`0`, `0`/`1`, `1`/`1`, `1`/`1` -> `0x11`.
    emit!(model, "INVARSPEC (v = 0ub4_0011) & (k = 0ub4_1011);");
    assert_nuxmv_holds(&model);
}

/// The tri-state bus `con_tri.v` is: four drivers, three of them `z`, and the
/// enabled one is what the net shows. n-ary, and the fold's order is
/// irrelevant because every table in 6.6 is associative and commutative.
#[test]
fn one_enabled_driver_wins_over_three_z_drivers_in_any_position() {
    let mut model = String::from("MODULE main\nVAR dummy : boolean;\n");
    let c = split_ctx(&[]);
    let mut props = Vec::new();
    for enabled in 0..4 {
        let drivers = (0..4)
            .map(|i| if i == enabled { bv("10") } else { bv("zz") })
            .collect();
        let dr = lowered_in(&resolve(NetKind::Wire, drivers), &c);
        emit!(model, "DEFINE e{enabled}v := {};", dr.val);
        emit!(model, "DEFINE e{enabled}k := {};", dr.kwn);
        props.push(format!(
            "(e{enabled}v = 0ub2_10) & (e{enabled}k = 0ub2_11)"
        ));
    }
    // All four `z`: the net is `z`, not `x`.
    let dr = lowered_in(&resolve(NetKind::Wire, (0..4).map(|_| bv("zz")).collect()), &c);
    emit!(model, "DEFINE allzv := {};", dr.val);
    emit!(model, "DEFINE allzk := {};", dr.kwn);
    props.push("(allzv = 0ub2_11) & (allzk = 0ub2_00)".to_string());
    model.push_str(&c.shared_defines());
    emit!(model, "INVARSPEC {};", props.join(" & "));
    assert_nuxmv_holds(&model);
}

/// A driver ghost is a variable, so the drivers are rails and not constants:
/// the fold binds each step to a `DEFINE` rather than splicing the running
/// accumulator into the next step twice. Without it the text doubles per
/// driver.
#[test]
fn the_fold_binds_each_step_to_a_define() {
    let vars: Vec<(String, usize)> = (0..8).map(|i| (format!("top.w._d{i}"), 8)).collect();
    let refs: Vec<(&str, usize)> = vars.iter().map(|(n, w)| (n.as_str(), *w)).collect();
    let c = split_ctx(&refs);
    let drivers = (0..8)
        .map(|i| Expression::Var(format!("top.w._d{i}")))
        .collect();
    let dr = lowered_in(&resolve(NetKind::Wire, drivers), &c);
    let defines = c.shared_defines();
    assert!(
        defines.contains("DEFINE"),
        "the fold emitted no shared definition:\n{defines}"
    );
    // The head's own rails name the last binding rather than carrying seven
    // levels of nesting inline.
    assert!(
        dr.val.len() < 400 && dr.kwn.len() < 400,
        "eight drivers inlined instead of bound: val {} chars, kwn {} chars",
        dr.val.len(),
        dr.kwn.len()
    );
}
