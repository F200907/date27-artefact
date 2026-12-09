//! Semantic warnings computable from a [`Design`] AST alone, no encoder
//! involvement. `vs_check` only checks that IR parses and builds; these catch
//! two silent-degradation classes that pass it clean but degrade at encode
//! time: `Model::build` (`encode/model.rs`) dedupes `declared`/`inputs` by
//! name and lets the first width silently win, and `emit_init` only visits
//! `self.vars`, so an `( init v e )` for a name in neither trailer is never
//! looked up. Neither is fatal.

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::Design;
use crate::encode::{base_name, word_width};

/// Non-fatal defects `vs_check`'s parse+build pass does not catch. Order
/// matches detection order: width conflicts (in `declared`/`inputs` order),
/// then dangling inits (in `inits` order).
pub fn warnings(design: &Design) -> Vec<String> {
    let mut out = Vec::new();

    let mut first_width: BTreeMap<&str, usize> = BTreeMap::new();
    let mut flagged: BTreeSet<&str> = BTreeSet::new();
    for v in design.declared.iter().chain(design.inputs.iter()) {
        let name = base_name(v);
        let width = word_width(v);
        match first_width.get(name) {
            None => {
                first_width.insert(name, width);
            }
            Some(&first) if first != width && flagged.insert(name) => {
                out.push(format!(
                    "`{name}` is declared at conflicting widths ([{first}] and [{width}]); \
                     only [{first}] is encoded"
                ));
            }
            Some(_) => {}
        }
    }

    let known: BTreeSet<&str> = design
        .declared
        .iter()
        .chain(design.inputs.iter())
        .map(base_name)
        .collect();
    for init in &design.inits {
        let name = base_name(&init.variable);
        if !known.contains(name) {
            out.push(format!(
                "`( init {name} … )` names a variable in neither `declared` nor `inputs`; \
                 the initialiser is silently inert"
            ));
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(ir: &str) -> Design {
        crate::check(ir).expect("IR should parse")
    }

    #[test]
    fn no_warnings_on_clean_design() {
        let d = parse("( declared top.x[4] )\n( init top.x[4] 4'b1010 )");
        assert_eq!(warnings(&d), Vec::<String>::new());
    }

    #[test]
    fn duplicate_declared_same_width_is_silent() {
        let d = parse("( declared top.x[4] )\n( declared top.x[4] )");
        assert_eq!(warnings(&d), Vec::<String>::new());
    }

    #[test]
    fn duplicate_declared_conflicting_widths_warns_once() {
        let d = parse("( declared top.x[4] )\n( declared top.x[8] )");
        let w = warnings(&d);
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("top.x"), "{w:?}");
        assert!(w[0].contains('4') && w[0].contains('8'), "{w:?}");
    }

    #[test]
    fn conflicting_widths_across_declared_and_inputs_warns() {
        let d = parse("( declared top.a[4] )\n( inputs top.a[8] )");
        let w = warnings(&d);
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("top.a"), "{w:?}");
    }

    #[test]
    fn dangling_init_warns() {
        let d = parse("( init top.y 1'b1 )");
        let w = warnings(&d);
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("top.y"), "{w:?}");
    }

    #[test]
    fn init_matched_by_inputs_alone_is_not_dangling() {
        let d = parse("( inputs top.z[1] )\n( init top.z 1'b1 )");
        assert_eq!(warnings(&d), Vec::<String>::new());
    }

    #[test]
    fn each_class_triggers_only_its_own_warning() {
        // Width conflict on `top.x`, dangling init on `top.y`: one snippet,
        // one warning per class, nothing else.
        let d = parse("( declared top.x[4] )\n( declared top.x[8] )\n( init top.y 1'b1 )");
        let w = warnings(&d);
        assert_eq!(w.len(), 2, "{w:?}");
    }
}
