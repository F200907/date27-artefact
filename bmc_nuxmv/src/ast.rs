#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BinaryOp {
    Add,
    Sub,
    Times,
    /// `**`. No SMV counterpart: the encoder unrolls it into `Times` stages,
    /// each truncated to the left operand's width (11.4.10).
    Power,
    Div,
    Mod,
    Xor,
    BitAnd,
    BitOr,
    LogicAnd,
    LogicOr,
    RightShift,
    LeftShift,
    Equal,
    CaseEqual,
    NotEqual,
    CaseNotEqual,
    LessThan,
    LessThanEqual,
    GreaterThan,
    GreaterThanEqual,
    /// The signed reading of the seven heads whose answer depends on it.
    /// Values are still unsigned words: signedness is carried by the operator
    /// (11.8.1) and by nothing else.
    DivSigned,
    ModSigned,
    RightShiftSigned,
    LessThanSigned,
    LessThanEqualSigned,
    GreaterThanSigned,
    GreaterThanEqualSigned,
}

impl BinaryOp {
    /// True for the seven signed heads. The encoder reads this to decide both
    /// `signed()` cast around the operation and the sign fill on any widening
    /// of its operands.
    pub fn is_signed(&self) -> bool {
        use BinaryOp::*;
        matches!(
            self,
            DivSigned
                | ModSigned
                | RightShiftSigned
                | LessThanSigned
                | LessThanEqualSigned
                | GreaterThanSigned
                | GreaterThanEqualSigned
        )
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnaryOp {
    BitNot,
    LogicNot,
    Negate,
    ReduceAnd,
    ReduceOr,
    ReduceXor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bit {
    One,
    Zero,
    X,
    Z,
}
impl From<bool> for Bit {
    fn from(value: bool) -> Self {
        if value { Self::One } else { Self::Zero }
    }
}

type BitVector = Vec<Bit>;

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Value {
    /// A bare `number` with no `'b` suffix (e.g. a delay amount).
    Number(usize),
    /// A sized literal `<width>'[s]b<bits>`. `bits` may be narrower than
    /// `width` (sv2vs truncates wide literals like `32'sb0`); zero-extend to
    /// `width`, never x-fill: the missing high bits are known 0.
    BV {
        width: usize,
        signed: bool,
        bits: BitVector,
    },
}

impl Value {
    /// The literal's bits zero-extended to its declared `width`, MSB first.
    /// A bare `Number` has no width, so it yields `None`.
    pub fn extended_bits(&self) -> Option<BitVector> {
        match self {
            Value::Number(_) => None,
            Value::BV { width, bits, .. } => {
                let pad = width.saturating_sub(bits.len());
                let mut out = vec![Bit::Zero; pad];
                out.extend_from_slice(bits);
                // Truncate to the low `width` bits, as Verilog does.
                let start = out.len().saturating_sub(*width);
                Some(out[start..].to_vec())
            }
        }
    }
}

/// Distinguishes two occurrences of a call to the same (nondeterministic or
/// impure) function: two `( call random )` are two independent values.
/// The id is the call's byte offset in the IR text, unique per occurrence
/// and monotone in occurrence order, which is all the encoder needs (it
/// keys one ghost input per site).
pub type SiteId = usize;

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Expression {
    Var(String),
    Value(Value),
    Call {
        name: String,
        args: Vec<Expression>,
        site: SiteId,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Expression>,
    },
    Conditional {
        cond: Box<Expression>,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    Select {
        min: Box<Expression>,
        max: Box<Expression>,
        value: Box<Expression>,
    },
    MinTypMax {
        min: Value,
        typ: Value,
        max: Value,
    },
    Concat(Vec<Expression>),
    /// LRM 6.6: what a net whose declared kind is `kind` shows when `drivers`
    /// drive it at once. One entry of that kind's table per bit; the drivers
    /// are the per-driver ghosts sv2vs renames each contribution's target to.
    Resolve {
        kind: NetKind,
        drivers: Vec<Expression>,
    },
}

/// The net kinds LRM 6.6 gives a resolution table for and the IR can spell.
/// `tri`/`triand`/`trior` are the same three tables under other names; the
/// pulled and constant kinds (`tri0`, `tri1`, `supply*`, `trireg`) are not
/// resolutions of the drivers alone and have no member here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NetKind {
    /// 6.6.1: agreeing drivers win, disagreeing known drivers give `x`, `z`
    /// yields to anything driven.
    Wire,
    /// 6.6.2, `wand`: the 4-valued `&` of the drivers, `z` the identity.
    WAnd,
    /// 6.6.2, `wor`: the 4-valued `|` of the drivers, `z` the identity.
    WOr,
}

impl From<usize> for Expression {
    fn from(value: usize) -> Self {
        let bits: Vec<_> = if value == 0 {
            vec![Bit::Zero]
        } else {
            let width = usize::BITS - value.leading_zeros();
            (0..width)
                .rev()
                .map(|i| Bit::from(value & (1usize << i) != 0))
                .collect()
        };
        let width = bits.len();
        Self::Value(Value::BV {
            width,
            signed: false,
            bits,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Statement {
    Skip,
    Assertion(Expression),
    BlockingAssign {
        left: Expression,
        right: Expression,
    },
    NonBlockingAssign {
        left: Expression,
        right: Expression,
    },
    Call {
        name: String,
        args: Vec<Expression>,
    },
    /// `$finish`: halts the whole simulation, not just this process.
    Finish,
    IfThenElse {
        cond: Expression,
        then_branch: Box<Statement>,
        else_branch: Box<Statement>,
    },
    Delay {
        time: Expression,
        stmt: Box<Statement>,
    },
    Event {
        items: Vec<EventItem>,
        stmt: Box<Statement>,
    },
    /// `while (e) S`: test first, then body, back to the test.
    ///
    /// An extension the semantics absorbs unchanged: `nxt_σ(i)` is already a
    /// state-dependent successor over locations, and a loop is just one that
    /// points backwards. No new state component, no new `step` rule, no new
    /// status.
    While {
        cond: Expression,
        body: Box<Statement>,
    },
    /// `do S while (e)`: body first, then the test (12.7.5).
    /// Its own head rather than `S ; while (e) S` so the body is not
    /// duplicated: a duplicated body doubles the process's position count,
    /// which `( atomic ... )` indexes into.
    DoWhile {
        cond: Expression,
        body: Box<Statement>,
    },
    /// `forever S`: a body with no exit. A terminator in the sense
    /// [`Statement::Finish`] is: it yields no exit hole, because control
    /// never leaves it (the subset has no `break`/`disable`).
    Forever {
        body: Box<Statement>,
    },
    List(Vec<Statement>),
}

#[derive(Debug, PartialEq, Eq)]
pub struct EventItem {
    pub edge: Edge,
    pub expr: Expression,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Edge {
    Level,
    Pos,
    Neg,
    /// `@(edge e)`: either direction.
    Both,
}

pub type Label = Vec<usize>;

#[derive(Debug, PartialEq, Eq)]
pub enum Block {
    Initial {
        label: Label,
        stmt: Statement,
    },
    Procedural {
        label: Label,
        kind: ProceduralKind,
        stmt: Statement,
    },
    ContAssign {
        label: Label,
        left: Expression,
        right: Expression,
    },
}

/// Which `always` flavour a [`Block::Procedural`] came from. All of these are a
/// plain always process semantically.
#[derive(Debug, PartialEq, Eq)]
pub enum ProceduralKind {
    AlwaysComb,
    AlwaysFf,
    Always,
}

/// `Bundled ⊆ 2^ContAssgn`: a set of `assign` blocks that fire together
/// as one micro-step.
pub type BundledSet = Vec<Label>;

/// `Atomic_l ⊆ 2^ℕ`: consecutive, 1-indexed statement positions inside
/// one process that may not be preempted; sets sharing a `label` are disjoint.
#[derive(Debug, PartialEq, Eq)]
pub struct AtomicSet {
    pub label: Label,
    pub positions: Vec<usize>,
}

/// A declaration initialiser (`logic a = 1'b1`), i.e. `σ₀(v) = e`.
#[derive(Debug, PartialEq, Eq)]
pub struct Init {
    pub variable: Variable,
    pub value: Value,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Variable {
    Scalar(String),
    Sized { name: String, size: usize },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Design {
    pub blocks: Vec<Block>,
    pub bundled: Vec<BundledSet>,
    pub atomics: Vec<AtomicSet>,
    pub inits: Vec<Init>,
    pub inputs: Vec<Variable>,
    pub declared: Vec<Variable>,
}

impl Design {
    pub fn new() -> Self {
        Design {
            blocks: Vec::new(),
            bundled: Vec::new(),
            atomics: Vec::new(),
            inits: Vec::new(),
            inputs: Vec::new(),
            declared: Vec::new(),
        }
    }
}

impl Default for Design {
    fn default() -> Self {
        Self::new()
    }
}
