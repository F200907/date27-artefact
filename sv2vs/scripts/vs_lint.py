#!/usr/bin/env python3
"""Structural checker for emitted VS IR: the regression scripts only look at
sv2vs's exit code, so this catches bugs a clean exit code hides — malformed
blocks, unbalanced parens, raw slang enum names in operator position, names
referenced in no trailer.

Grammar-shaped rules (token sets, arities, id/literal spelling) duplicate
../bmc_nuxmv/src/grammar.pest by hand and shrink as the Rust `vs_check` binary
takes over grammar conformance. Semantic rules — name closure, label
uniqueness, trailer well-formedness — are permanent; no pest grammar
expresses them.

Output lines carry a stable rule id (`path:line: error[undeclared-name]: …`)
so regression_lint.sh's histogram counts ids, not English.

Channels:

  error    — the IR is malformed on its own terms.
  contract — well-shaped IR grammar.pest does not yet accept but the emitter
             is entitled to produce; delete each entry as its rule lands.
  question — an open design question, surfaced once per file. Not a defect.
             Currently empty: `scalar-width-0` was the only entry and the
             question is settled (`( declared v[N] )` is always a bit count).

Usage:
    vs_lint.py FILE...            # lint IR files (use - for stdin)
    vs_lint.py --contract FILE... # also report pending grammar edits
    vs_lint.py --quiet FILE...    # exit code only

Exit 0 when clean, 1 when any error was reported.
"""

import re
import sys

# `always` is the kind a declared `always` keeps; sv2vs never infers
# `_comb`/`_ff`.
BLOCK_KINDS = {"initial", "always", "always_comb", "always_ff", "assign"}

BINARY = {
    "+", "-", "*", "**", "/", "%", "^", "&", "|", "&&", "||", ">>", "<<",
    "==", "===", "!=", "!==", "<=", "<", ">", ">=",
    # The signed reading of the seven heads whose answer
    # depends on it. Values stay unsigned words; signedness is a property of
    # the *operation* (LRM 1800-2023 11.8.1), spelled on the head. `>>s` is
    # Verilog's `>>>`.
    "/s", "%s", ">>s", "<s", "<=s", ">s", ">=s",
}
# `u&`/`u|`/`u^` are the reduction operators; nand/nor/xnor reductions lower to
# `( ~ ( u& … ) )` etc., so only these three appear.
UNARY = {"~", "!", "-", "u&", "u|", "u^"}

# The contract channel (see Report.gap / --contract) parks well-shaped IR the
# grammar does not yet accept. `implicit`, `event`, the `u&`/`u|`/`u^`
# reductions, and dynamic `select` bounds are now first-class in grammar.pest,
# so these dicts are empty; repopulate one only if the emitter grows a shape
# the grammar hasn't caught up to.
CONTRACT_BLOCK_KINDS = {}
CONTRACT_STMT_HEADS = {}
CONTRACT_EXPR_HEADS = {}

# How many operands each expression head takes. `-` is both negation and
# subtraction, so it is the one head with two legal arities; `concat` takes
# any number (grammar: `concat = { "concat" ~ expr* }`) and maps to None.
EXPR_ARITY = {op: {2} for op in BINARY}
EXPR_ARITY.update({op: {1} for op in UNARY})
EXPR_ARITY["-"] = {1, 2}
EXPR_ARITY.update({"?": {3}, "select": {3}, "mintypmax": {3}, "concat": None,
                    "call": None, "resolve": None})
STMT_HEADS = {"ls", "if", ":=", "<=", "noop", "delay", "call", "assert",
              "implicit", "event", "finish", "while", "dowhile", "forever"}
# `( resolve <kind> <driver>+ )`: the net kind is a keyword in the first
# operand position, not a name, so it never joins `referenced`.
NET_KINDS = {"wire", "wand", "wor"}

# Mirrors grammar.pest's `id = ASCII_ALPHA ~ (ASCII_ALPHANUMERIC|"_"|".")*`
# EXACTLY: widening it would let unparseable IR (e.g. a stray `$name`) lint
# clean, the exact class of bug this script exists to catch.
ID_RE = re.compile(r"^[A-Za-z][A-Za-z0-9_.]*$")
LITERAL_RE = re.compile(r"^\d+'s?b[01xzXZ]+$")
BARE_NUM_RE = re.compile(r"^\d+$")
DECL_RE = re.compile(r"^([A-Za-z][A-Za-z0-9_.]*)\[(\d+)\]$")
LABEL_RE = re.compile(r"^\d+(\.\d+)*$")


class Report:
    """Findings for one input, split by channel. Each is (line, rule, msg);
    `rule` is the stable id downstream tooling counts."""

    def __init__(self):
        self.errors = []
        self.contract = []
        self.questions = []

    def error(self, line, rule, msg):
        self.errors.append((line, rule, msg))

    def gap(self, line, rule, msg):
        self.contract.append((line, rule, msg))

    def question(self, line, rule, msg):
        self.questions.append((line, rule, msg))


class Node:
    """A parenthesised form: head token plus children (Node or str)."""

    # One Node per parenthesis: testcases/array4.v alone reaches ~1.6M of
    # them, where a per-instance __dict__ costs ~290 MB of the peak RSS.
    __slots__ = ("line", "items")

    def __init__(self, line):
        self.line = line
        self.items = []

    @property
    def head(self):
        first = self.items[0] if self.items else None
        return first if isinstance(first, str) else None


def tokenize(text):
    line = 1
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c == "\n":
            line += 1
            i += 1
        elif c.isspace():
            i += 1
        elif c in "()":
            yield c, line
            i += 1
        else:
            j = i
            while j < n and not text[j].isspace() and text[j] not in "()":
                j += 1
            yield text[i:j], line
            i = j


def parse(text, rep):
    """Read every top-level form. Returns [] if the parens do not balance —
    the most valuable failure, since hand-written hoisting paren pairs are
    exactly what produces unbalanced output."""
    stack, tops = [], []
    for tok, line in tokenize(text):
        if tok == "(":
            node = Node(line)
            if stack:
                stack[-1].items.append(node)
            stack.append(node)
        elif tok == ")":
            if not stack:
                rep.error(line, "unbalanced", "')' with no open form")
                return []
            node = stack.pop()
            if not stack:
                tops.append(node)
        else:
            if not stack:
                rep.error(line, "unbalanced", f"token outside any form: {tok!r}")
                return []
            stack[-1].items.append(tok)
    if stack:
        rep.error(stack[-1].line, "unbalanced", "form never closed")
        return []
    return tops


def check_arity(node, rep, head, args, allowed):
    """Shared arity report so every keyword phrases it the same way. The rule
    id carries the keyword (`arity-delay`, not bare `arity`) so the histogram
    keeps one row per distinct bug instead of merging unrelated arity slips."""
    if allowed is None or len(args) in allowed:
        return True
    want = " or ".join(str(a) for a in sorted(allowed))
    slug = re.sub(r"[^a-z0-9]+", "", head.lower()) or "op"
    rep.error(node.line, f"arity-{slug}",
              f"{head} takes {want} operand(s), got {len(args)}")
    return False


def check_atom(atom, line, rep, referenced):
    if ID_RE.match(atom):
        referenced.add(atom)
    elif LITERAL_RE.match(atom) or BARE_NUM_RE.match(atom):
        pass
    else:
        rep.error(line, "bad-token", f"not a name or literal: {atom!r}")


def check_operand(item, line, rep, referenced):
    """An operand is either a bare atom or a nested expression form. Every
    expression position must go through here — open-coding the atom case at a
    call site risks a crash getting silently tallied as an IR defect instead
    (regression_lint.sh only looks at the exit code)."""
    if isinstance(item, str):
        check_atom(item, line, rep, referenced)
    else:
        check_expr(item, rep, referenced)


def check_event_item(item, line, rep, referenced):
    """One entry of an event list: either a bare operand (the level-sensitive
    `@(x)` form) or an edge-wrapped `( posedge e )` / `( negedge e )` /
    `( edge e )`. The edge wrapper is not an expression head, so it is matched
    here before check_operand sees it (else: a spurious `unknown-operator`)."""
    if isinstance(item, Node) and item.head in ("posedge", "negedge", "edge"):
        edge_args = item.items[1:]
        if check_arity(item, rep, item.head, edge_args, {1}):
            check_operand(edge_args[0], item.line, rep, referenced)
    else:
        check_operand(item, line, rep, referenced)


def check_expr(node, rep, referenced):
    """Checks a parenthesized expression form. Callers pass bare atoms to
    check_operand, not here."""
    if not node.items:
        rep.error(node.line, "empty-form",
                  "empty form '( )' where an expression was expected")
        return
    head = node.head
    if head is None:
        rep.error(node.line, "bad-head",
                  "expression form starts with a nested form, not an operator")
        return

    args = node.items[1:]
    if head not in EXPR_ARITY:
        # This is the raw-slang-enum-name detector: `( LogicalImplication a b )`
        # looks like a name, so only the head position gives it away.
        rep.error(node.line, "unknown-operator",
                  f"unknown operator in expression: {head!r}")
    check_arity(node, rep, head, args, EXPR_ARITY.get(head))

    # `select`'s bounds are arbitrary expressions (dynamic bit selects), so the
    # operand loop below checks them like any other expression.
    if head == "mintypmax":
        for i, b in enumerate(args[:3]):
            if not is_value(b):
                rep.error(node.line, "bad-operand",
                          f"mintypmax operand {i} must be a literal value")

    if head == "call":
        # `( call random … )` -- args[0] is the function name, not a variable
        # reference, same split as the statement-form `call` in check_stmt.
        if not args or not isinstance(args[0], str):
            rep.error(node.line, "bad-operand", "call needs a function name")
        for item in args[1:]:
            check_operand(item, node.line, rep, referenced)
        return

    if head == "resolve":
        # args[0] is the net kind; the rest are the drivers, at least one.
        if not args or args[0] not in NET_KINDS:
            rep.error(node.line, "bad-operand",
                      "resolve needs a net kind (" + "|".join(sorted(NET_KINDS)) + ")")
        if len(args) < 2:
            rep.error(node.line, "arity-resolve",
                      f"resolve takes a net kind and at least 1 driver, got {len(args)}")
        for item in args[1:]:
            check_operand(item, node.line, rep, referenced)
        return

    for item in args:
        check_operand(item, node.line, rep, referenced)


def is_value(item):
    """grammar.pest's `value`: a bare number or a sized binary literal."""
    return isinstance(item, str) and (
        LITERAL_RE.match(item) or BARE_NUM_RE.match(item)
    )


def check_stmt(node, rep, referenced):
    if isinstance(node, str):
        rep.error(0, "bad-head",
                  f"bare token where a statement was expected: {node!r}")
        return
    if not node.items:
        rep.error(node.line, "empty-form",
                  "empty form '( )' where a statement was expected")
        return
    head = node.head
    if head is None:
        rep.error(node.line, "bad-head",
                  "statement form starts with a nested form, not a keyword")
        return

    args = node.items[1:]

    if head not in STMT_HEADS:
        rep.error(node.line, "unknown-keyword",
                  f"unknown statement keyword: {head!r}")
        return

    if head == "ls":
        for a in args:
            check_stmt(a, rep, referenced)
    elif head == "if":
        if check_arity(node, rep, head, args, {2, 3}):
            check_operand(args[0], node.line, rep, referenced)
            for a in args[1:]:
                check_stmt(a, rep, referenced)
    elif head in (":=", "<="):
        if check_arity(node, rep, head, args, {2}):
            for a in args:
                check_operand(a, node.line, rep, referenced)
    elif head in ("noop", "finish"):
        # `( finish )` is `$finish`: operand-free, since the LRM's optional `n`
        # only selects a diagnostic message (grammar: `finish = { "finish" }`).
        check_arity(node, rep, head, args, {0})
    elif head == "delay":
        if check_arity(node, rep, head, args, {2}):
            check_operand(args[0], node.line, rep, referenced)
            check_stmt(args[1], rep, referenced)
    elif head == "call":
        if not args or not isinstance(args[0], str):
            rep.error(node.line, "bad-operand", "call needs a function name")
        for a in args[1:]:  # args[0] is a function name, not a variable
            check_operand(a, node.line, rep, referenced)
    elif head in ("while", "dowhile"):
        # `( while e stmt )` / `( dowhile e stmt )` -- guard then body, the
        # same two operands in both; only the flattener's order differs.
        if check_arity(node, rep, head, args, {2}):
            check_operand(args[0], node.line, rep, referenced)
            check_stmt(args[1], rep, referenced)
    elif head == "forever":
        # `( forever stmt )` -- no guard, hence no exit.
        if check_arity(node, rep, head, args, {1}):
            check_stmt(args[0], rep, referenced)
    elif head == "assert":
        if check_arity(node, rep, head, args, {1}):
            check_operand(args[0], node.line, rep, referenced)
    elif head == "implicit":
        # `( implicit stmt )` — the `@*` sensitivity form (grammar:
        # `implicit = { "implicit" ~ stmt }`).
        if check_arity(node, rep, head, args, {1}):
            check_stmt(args[0], rep, referenced)
    elif head == "event":
        # `( event ( sigs ) stmt )` -- strictly positional: guessing which
        # operand is the body by its head risks silently reclassifying an
        # unknown head as a signal list instead of reporting it.
        if check_arity(node, rep, head, args, {2}):
            if isinstance(args[0], Node):
                for sig in args[0].items:
                    check_event_item(sig, args[0].line, rep, referenced)
            else:
                rep.error(node.line, "bad-operand",
                          "event signal list is not a parenthesized form")
            check_stmt(args[1], rep, referenced)


def check_block(node, rep, referenced):
    items = node.items
    if len(items) < 3:
        # `( block 7 )` with no kind at all: an unclassifiable `always` block's
        # shape.
        rep.error(node.line, "block-no-body",
                  f"block has no body (got {len(items)} items)")
        return
    label = items[1]
    if not isinstance(label, str) or not LABEL_RE.match(label):
        rep.error(node.line, "bad-label",
                  f"block label is not a dotted number: {label!r}")
    body = items[2]
    if isinstance(body, str):
        rep.error(node.line, "block-no-body",
                  f"block body is a bare token: {body!r}")
        return
    kind = body.head
    if kind not in BLOCK_KINDS:
        rep.error(body.line, "unknown-block-kind",
                  f"unknown block kind: {kind!r}")
    if kind == "assign":
        # grammar: `cont_assign = { "assign" ~ expr ~ expr }`
        if check_arity(body, rep, "assign", body.items[1:], {2}):
            for a in body.items[1:]:
                check_operand(a, body.line, rep, referenced)
    else:
        for a in body.items[1:]:
            check_stmt(a, rep, referenced)
    if len(items) > 3:
        rep.error(node.line, "arity",
                  f"block has {len(items) - 2} bodies, expected 1")


def check_trailer(node, rep, names):
    """`names` is this trailer's own set: a name may legitimately appear in
    BOTH ( inputs ) and ( declared ) -- an input port is declared like any
    other -- so duplicate detection must not be shared between them."""
    for item in node.items[1:]:
        if not isinstance(item, str):
            rep.error(node.line, "bad-trailer-entry",
                      "trailer entry is a nested form")
            continue
        m = DECL_RE.match(item)
        if not m:
            rep.error(node.line, "bad-trailer-entry",
                      f"malformed trailer entry: {item!r}")
            continue
        name = m.group(1)
        if name in names:
            rep.error(node.line, "declared-twice",
                      f"{name} declared twice in ( {node.head} )")
        names.add(name)


def check_init(node, rep, referenced, inited):
    """`( init <variable> <value> )` -- the paper's sigma_0(v) = e, emitted for
    a declaration initializer. The target goes into
    `referenced` so the closure check below covers it.

    The duplicate check matters because the encoder keys inits by name in a
    BTreeMap, so a second init of the same name silently wins -- a generate
    loop declaring `reg [2:0] r = n;` produces exactly that (generate blocks
    contribute nothing to the flat prefix)."""
    args = node.items[1:]
    if not check_arity(node, rep, "init", args, {2}):
        return
    name, value = args
    if not isinstance(name, str) or not ID_RE.match(name):
        rep.error(node.line, "bad-operand",
                  f"init target is not a variable name: {name!r}")
        return
    if not is_value(value):
        rep.error(node.line, "bad-operand",
                  f"init value is not a literal: {value!r}")
    if name in inited:
        rep.error(node.line, "duplicate-init",
                  f"{name} initialised twice (the encoder keeps the last)")
    inited.add(name)
    referenced.add(name)


def lint(text, want_contract=False):
    rep = Report()
    tops = parse(text, rep)
    referenced = set()
    trailers = {}       # trailer head -> names declared in it
    seen_labels = {}
    inited = set()       # names given an initial value by an ( init ) form

    for node in tops:
        head = node.head
        if head == "block":
            label = node.items[1] if len(node.items) > 1 else None
            if isinstance(label, str):
                if label in seen_labels:
                    rep.error(node.line, "duplicate-label",
                              f"duplicate block label {label} "
                              f"(first at line {seen_labels[label]})")
                seen_labels[label] = node.line
            check_block(node, rep, referenced)
        elif head in ("inputs", "declared"):
            if head in trailers:
                rep.error(node.line, "duplicate-trailer",
                          f"second ( {head} ) trailer")
            check_trailer(node, rep, trailers.setdefault(head, set()))
        elif head == "init":
            check_init(node, rep, referenced, inited)
        elif head == "atomic":
            pass
        else:
            rep.error(node.line, "unknown-top-form",
                      f"unknown top-level form: {head!r}")

    if tops:
        for missing in ("inputs", "declared"):
            if missing not in trailers:
                rep.error(0, "missing-trailer", f"missing ( {missing} ) trailer")

    # The invariant that matters most: the IR is a flat namespace, so a name a
    # block reads or writes must appear in a trailer, or the BMC sees a free
    # variable.
    declared = set().union(*trailers.values()) if trailers else set()
    for name in sorted(referenced - declared):
        rep.error(0, "undeclared-name", f"referenced but never declared: {name}")

    if not want_contract:
        rep.contract = []
    return rep


def main(argv):
    want_contract = "--contract" in argv
    quiet = "--quiet" in argv
    paths = [a for a in argv[1:] if not a.startswith("--")]
    if not paths:
        print(__doc__.strip().splitlines()[0], file=sys.stderr)
        return 2

    failed = False
    for path in paths:
        try:
            text = sys.stdin.read() if path == "-" else open(path).read()
        except OSError as e:
            print(f"{path}: cannot read: {e}", file=sys.stderr)
            failed = True
            continue
        try:
            rep = lint(text, want_contract)
        except Exception as e:
            # A crash must never masquerade as a finding: regression_lint.sh
            # judges files by exit code, so an uncaught traceback would inflate
            # the invalid-IR count.
            print(f"{path}: LINTER BUG: {type(e).__name__}: {e}",
                  file=sys.stderr)
            failed = True
            continue
        if rep.errors:
            failed = True
        if quiet:
            continue
        for channel, findings in (("error", rep.errors),
                                  ("contract", rep.contract),
                                  ("question", rep.questions)):
            for line, rule, msg in findings:
                where = f"{path}:{line}" if line else path
                print(f"{where}: {channel}[{rule}]: {msg}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
